//! Semantic analysis and lowering from the AST to the Workshop IR.
//!
//! Name resolution, type checking and lowering happen in a single walk: each
//! expression is checked and lowered to (hash-consed) IR at once, which keeps
//! the compiler a single fast pass over the source.
//!
//! Locals are lowered to *virtual* variables (index >= 256) and assigned real
//! Workshop variables afterwards by [`crate::alloc`].

pub mod aliases;
mod auto;
mod bare;
pub(crate) mod call;
pub(crate) mod callers;
mod closure;
mod cont;
mod effects;
mod exhaust;
mod expr;
mod generics;
mod leaf_names;
mod list_start;
mod live;
mod mixed;
mod option;
mod order;
mod payload;
pub(crate) mod results;
mod scan;
mod shared;
mod sign;
pub(crate) mod spill;
pub(crate) mod stmt;
mod struct_arrays;
pub(crate) mod structs;
pub(crate) mod subcall;
mod sum;
mod testing;

pub use structs::{AggBind, Hazard, Leaf, StructDef, StructVar, Val};
pub use subcall::{SUB_OWNER_BASE, SubSig};

pub use testing::{
    DEFAULT_TEST_PLAYERS, MAX_TEST_PLAYERS, TEST_FAILED, TEST_PASSED, TEST_RULE, TestInfo,
    test_writes_in, tests,
};
pub(crate) mod strings;

use crate::types::{Base, Type, builtin_type};
pub use auto::{AutoFn, AutoSubs};
use overrust_catalog::{Catalog, EventId, catalog};
use overrust_syntax::ast::*;
use overrust_syntax::diag::suggest;
use overrust_syntax::{
    DiagExt, Diagnostic, Diagnostics, FxHashMap, Interner, SourceMap, Span, Sym,
};
use overrust_workshop::build::Builder;
use overrust_workshop::graph::{Look, any};
use overrust_workshop::{
    EventHeader, Expr, ExprId, Rule, Special, Src, Stmt, SubIdx, VarIdx, VarScope,
};

pub const MAX_VARS: usize = 128;
pub const MAX_SUBROUTINES: usize = 128;
/// The variables and subroutines a test's build may use: past the
/// Workshop's limits, for only the test's own part is kept, on the mode
/// compiled apart, and that is where the limits are judged
/// (`crate::stitch`). Subroutine numbers are one byte.
pub const TEST_ROOM: usize = 255;
pub const MAX_NAME_LEN: usize = 32;
pub const MAX_RULE_NAME_LEN: usize = 128;
/// Virtual (unallocated) variable indices start here.
pub const VIRTUAL_BASE: u16 = 256;

#[derive(Clone, Copy, Debug)]
pub enum ItemRef {
    Global(u16),
    Player(u16),
    Const(u16),
    Enum(u16),
    Fn(u16),
    /// A struct type.
    Struct(u16),
    /// A `global` or `player` variable of a struct type (or an array of
    /// one): one Workshop variable per leaf field.
    StructVar(u16),
    /// A trait.
    Trait(u16),
}

pub struct VarInfo {
    pub name: Sym,
    pub ty: Type,
    pub idx: VarIdx,
    pub span: Span,
}

#[derive(Clone, Copy)]
enum ConstState {
    Pending,
    InProgress,
    Done(ExprId, Type),
    Failed,
}

pub struct UserEnum {
    pub name: Sym,
    pub variants: Vec<(Sym, f64)>,
}

/// The catalog's name of the `left` event.
pub(crate) const LEFT_EVENT: &str = "player_left_match";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Context {
    Global,
    Player,
}

pub struct FnInfo {
    /// The item that declares the function: the `fn` itself, or the
    /// `impl` block holding it (then `inner` is its index there).
    pub item: usize,
    pub inner: Option<usize>,
    /// The struct whose `impl` declares it.
    pub of_struct: Option<u16>,
    /// The built-in type (or plain enum) whose `impl` declares it: what
    /// `Self` names there.
    pub self_ty: Option<Type>,
    /// The `impl` item it belongs to (a method, a provided method too):
    /// its type parameters and their bounds.
    pub impl_at: Option<usize>,
    pub sub: Option<SubIdx>,
    /// Storage context of a subroutine's locals.
    pub ctx: Context,
    /// Called from a player rule, but its locals are inferred global
    /// (it is also called from a global rule).
    pub mixed: bool,
    /// Run by `left` rules alone, or the copy made for them of one that
    /// other rules run too: its locals are global variables, since a
    /// player who left has none ([`Lowerer::sub_scope`]).
    pub left_code: bool,
    /// It, or a subroutine it runs, keeps locals on the event player: a
    /// `left` rule runs a copy ([`Lowerer::own_copy`]).
    pub player_code: bool,
    /// The copy for `left` rules, once one calls it.
    pub left_copy: Option<usize>,
    /// The subroutine this is such a copy of.
    pub copy_of: Option<usize>,
    /// A `left` rule runs it, directly or not (of a copy: the original).
    pub runs_on_left: bool,
    /// The copy the test being run calls, once it calls it.
    pub test_copy: Option<usize>,
    /// A copy made for the test being run ([`Lowerer::test_copy`]).
    pub for_test: bool,
    /// A copy the initial value of a global runs, directly or not: there
    /// is no player there.
    pub for_init: bool,
}

/// Scopes taken by [`Lowerer::take_scopes`].
pub(crate) struct SavedScopes {
    scopes: Vec<Vec<(Sym, Binding, Option<Span>)>>,
    scope_names: FxHashMap<Sym, u32>,
    vis_top: Option<u32>,
    vis_saved: Vec<Option<u32>>,
}

/// A local variable (lowered to a virtual variable).
#[derive(Clone, Debug)]
pub struct Local {
    pub name: Sym,
    pub ty: Type,
    pub scope: VarScope,
    /// Rule (or subroutine) the local belongs to.
    pub owner: u32,
    /// Live range in statement positions within the owner.
    pub start: u32,
    pub end: u32,
    /// True if the live range contains no yield point (a wait, or a call
    /// of a subroutine that may wait), so the slot may be shared with
    /// other rules.
    pub ephemeral: bool,
    /// While lowering: not ephemeral only because a subroutine call falls
    /// in the live range. Settled once every subroutine is lowered and it
    /// is known which of them may wait ([`Lowerer::settle_calls`]).
    pub call_yield: bool,
    /// A subroutine's parameter or result slot. Pinned while lowering;
    /// pooled with the subroutine's ephemeral locals if it never waits.
    pub conv: bool,
    /// Read by an action that keeps re-evaluating its arguments: stays
    /// pinned.
    pub reeval: bool,
    /// Read by an action that keeps re-evaluating its arguments (HUD text,
    /// effects, ...). Such a local gets a slot no other local ever uses, so
    /// the displayed value stays the local's value.
    pub pinned: bool,
    /// Substituted into its only read (`substitute.rs`): needs no slot.
    pub removed: bool,
    /// The counter of a `for` range that starts and steps at no less than
    /// 0 and whose body neither waits nor writes it: never negative while
    /// the body runs (`sign.rs`).
    pub counts_up: bool,
    /// Belongs to the test being run (its rule, or a copy it calls): never
    /// shares a variable with the mode's, so the mode's are named and
    /// placed as `compile` places them.
    pub apart: bool,
    /// For a removed local whose value was a variable's reading: that
    /// variable, which holds the local's value wherever the local is read.
    pub alias: Option<crate::debuginfo::Alias>,
}

#[derive(Clone, Copy, Debug)]
pub enum Binding {
    Local(u32),
    /// An inlined parameter or other substituted value.
    Value(ExprId, Type),
    /// The element (`index == false`) or index of the array lambda at `depth`.
    Lambda {
        depth: u32,
        index: bool,
        ty: Type,
    },
    /// A struct value: an entry of [`Lowerer::agg_binds`], one binding
    /// per leaf field.
    Agg(u32),
    /// A closure parameter of an inlined function: an entry of
    /// [`Lowerer::closures`] (see `closure.rs`).
    Closure(u32),
}

/// Short names for rule events (`rule "x" on died`), and the catalog
/// event each one stands for.
pub const EVENT_ALIASES: &[(&str, &str)] = &[
    ("global", "ongoing_global"),
    ("ongoing", "ongoing_global"),
    ("each_player", "ongoing_each_player"),
    ("player", "ongoing_each_player"),
    ("elimination", "player_earned_elimination"),
    ("final_blow", "player_dealt_final_blow"),
    ("dealt_damage", "player_dealt_damage"),
    ("took_damage", "player_took_damage"),
    ("died", "player_died"),
    ("death", "player_died"),
    ("dealt_healing", "player_dealt_healing"),
    ("received_healing", "player_received_healing"),
    ("joined", "player_joined_match"),
    ("left", "player_left_match"),
    ("dealt_knockback", "player_dealt_knockback"),
    ("received_knockback", "player_received_knockback"),
];

pub struct Lowerer<'a> {
    pub cat: &'static Catalog,
    pub sp: &'static Special,
    pub ast: &'a Ast,
    pub int: &'a mut Interner,
    pub sm: &'a SourceMap,
    pub diags: &'a mut Diagnostics,
    pub b: Builder,
    /// Every name some statement of a body assigns or passes to a call
    /// (`Lowerer::assigned_later`), by the body's span, collected on first
    /// use.
    pub(crate) assigned: std::cell::RefCell<FxHashMap<(u32, u32), FxHashMap<Sym, ()>>>,
    /// The first bare player variable each subroutine copy reads: E0407
    /// if an initial value turns out to run that copy too, whichever
    /// caller made it first ([`Lowerer::no_player_in_init_copies`]).
    pub(crate) player_reads: std::cell::RefCell<FxHashMap<usize, (Sym, Span)>>,
    /// See [`Lowered::mode_rules`].
    pub(crate) mode_rules: Option<usize>,

    /// Items by the package that declares them and their name.
    pub items: FxHashMap<(u16, Sym), ItemRef>,
    /// The enums without payloads, by the same key: they enter `items` after
    /// the variables, and hide an imported struct of their name before that
    /// too ([`Lowerer::names_struct`]).
    pub(crate) plain_enums: FxHashMap<(u16, Sym), ()>,
    pub globals: Vec<VarInfo>,
    pub players: Vec<VarInfo>,
    consts: Vec<(usize, ConstState)>,
    pub enums: Vec<UserEnum>,
    pub fns: Vec<FnInfo>,
    pub subroutine_names: Vec<Option<String>>,
    /// Codes `#[allow(...)]` silences, over the item it is on.
    pub allows: Vec<(Span, &'static str)>,
    pub structs: Vec<StructDef>,
    pub struct_vars: Vec<StructVar>,
    /// The leaves of struct-valued bindings (see [`Binding::Agg`]).
    pub agg_binds: Vec<AggBind>,
    /// Calling convention of each subroutine (indexed like `fns`; `None`
    /// for inlined functions).
    pub sub_sigs: Vec<Option<SubSig>>,
    /// Subroutine calls emitted: (owner, position, callee, call span).
    /// Subroutine calls: (caller owner, position, callee, span, start of
    /// the outermost enclosing loop).
    pub(crate) sub_calls: Vec<(u32, u32, usize, Span, Option<u32>)>,
    /// What E0464 knows of the control flow after each entry of
    /// `sub_calls` (see [`subcall::CallFlow`]).
    pub(crate) sub_flow: Vec<subcall::CallFlow>,
    /// Calls outside loops whose flow is still followed, per open block:
    /// indices into `sub_calls`.
    pub(crate) flow_frames: Vec<Vec<usize>>,
    /// Reads of subroutine-owned locals, with the position they were
    /// lowered at (for E0464, which needs reads, not live ranges).
    pub(crate) sub_reads: Vec<(u32, u32)>,
    /// `If` conditions whose reads were noted where they are evaluated.
    pub(crate) noted_conds: std::collections::HashSet<ExprId>,
    /// The name the source gives each local (for W0106, W0109 and W0112).
    pub(crate) local_names: FxHashMap<u32, Ident>,
    /// Subroutines whose shared locals W0106 or W0112 covers: W0109 does
    /// not say it again.
    pub(crate) shared_said: Vec<usize>,
    /// Whether calling each function (transitively) calls a subroutine.
    pub(crate) fn_calls_sub: Vec<bool>,
    /// The subroutine being lowered.
    pub(crate) cur_sub: Option<usize>,
    /// The struct whose method is being lowered (what `Self` names).
    pub(crate) cur_impl: Option<u16>,
    /// The types the type parameters of the function being lowered (and
    /// `Self`, in an `impl` of a built-in type) stand for.
    pub(crate) tenv: Vec<(Sym, Type)>,
    /// The traits of the program.
    pub(crate) traits: Vec<generics::TraitDef>,
    /// The traits each type implements: (trait, the type or, for an
    /// instance of a generic struct, the struct it is an instance of).
    pub(crate) trait_impls: std::collections::HashSet<(u16, Type)>,
    /// The methods of `impl` blocks of types that are not structs (built-in
    /// types and plain enums), by type.
    pub(crate) plain_methods: FxHashMap<Type, Vec<(Sym, usize)>>,
    /// The receiver of the method call being lowered, when it was lowered
    /// already to find its type: (the expression, its lowering).
    pub(crate) pre_recv: Option<(overrust_syntax::ast::ExprId, ExprId, Type)>,
    /// Instances of generic structs made so far, by template and type
    /// arguments.
    pub(crate) inst_cache: FxHashMap<(u16, Vec<Type>), u16>,
    /// Instances made before every `impl` was collected: their bounds are
    /// checked once it was.
    pub(crate) inst_pending: Vec<(u16, Vec<Type>, Span)>,
    pub(crate) impls_ready: bool,
    /// Instances being laid out inside one another (see [`MAX_INSTANCE_DEPTH`]).
    pub(crate) inst_depth: u32,
    /// Type arguments written on a struct in a path (`Pool::<Number>::new`).
    pub(crate) pending_struct_targs: Option<Vec<Type>>,
    /// The type the call being lowered is expected to give.
    pub(crate) call_expected: Option<Type>,
    /// The instance of a generic struct the callee is a method of.
    pub(crate) inferred_self: Option<u16>,
    /// Type arguments written at the call being lowered (`f::<Number>`).
    pub(crate) pending_targs: Option<Vec<Type>>,
    /// What a call's arguments gave its callee's type parameters.
    pub(crate) inferred_env: Option<Vec<(Sym, Type)>>,
    /// Inside an inlined function returning a struct early: the locals of
    /// its result's leaves.
    pub(crate) fn_exit_agg: Option<(Type, Vec<u32>)>,

    /// Names in scope at each statement, for the debugger: every binding
    /// made, linked to the one made before it in scope (a persistent
    /// list), and for each statement origin the binding on top.
    pub(crate) vis: Vec<VisNode>,
    /// Names and scopes are recorded only for debug information.
    debug_info: bool,
    /// `--experimental packed-structs`: every struct-typed global and
    /// player variable is packed (A5).
    pub(crate) packed_all: bool,
    /// Variables of each scope, and subroutines, this build may use:
    /// [`MAX_VARS`], or [`TEST_ROOM`] in a test's build.
    pub(crate) room: usize,
    /// The table `tr!` reads (`Options::translation`).
    pub(crate) translation: Option<&'static crate::po::Translation>,
    /// The tables `tr!` chooses among per player (`Options::per_player`).
    pub(crate) per_player: Option<&'static crate::viewer::PerPlayer>,
    /// W0438 was reported (once per program).
    pub(crate) per_player_noted: bool,
    vis_top: Option<u32>,
    vis_saved: Vec<Option<u32>>,
    pub(crate) vis_at: Vec<(Src, Option<u32>, u32)>,
    /// [`Visibility::at_owner`].
    pub(crate) vis_owner: Vec<u32>,
    /// [`Visibility::writes`] so far.
    pub(crate) vis_writes: Vec<(Src, u32)>,

    // ---- per-body state
    pub locals: Vec<Local>,
    /// Names in scope, with where each was declared (`None` for names the
    /// compiler introduces).
    scopes: Vec<Vec<(Sym, Binding, Option<Span>)>>,
    /// How many bindings in `scopes` each name has: a name with none is
    /// found without scanning them (a long rule's many locals).
    scope_names: FxHashMap<Sym, u32>,
    /// Name resolutions, when an index was requested (language server).
    pub index: Option<crate::index::Index>,
    /// Output blocks; statements are appended to the last one.
    blocks: Vec<Vec<Stmt>>,
    pub ctx: Context,
    /// Where the body being lowered keeps its locals: its context's
    /// variables, but global ones in a `left` rule ([`Lowerer::is_left`]).
    pub(crate) local_scope: VarScope,
    /// The body being lowered has no player to keep anything on (a `left`
    /// rule, the initial value of a global, a test, or a copy those run):
    /// subroutines it calls are such copies ([`Lowerer::own_copy`]).
    pub(crate) apart: bool,
    /// Vectors plus or minus a number, which are numbers: said where a
    /// vector was expected.
    pub(crate) vector_sums: std::collections::HashSet<Span>,
    /// The list literals of values of several types ([`mixed`]).
    pub(crate) mixed: FxHashMap<Span, mixed::Mixed>,
    /// What runs the body being lowered, when it is no subroutine's
    /// ([`callers::root`]).
    pub(crate) root: u8,
    /// The subroutine calls resolved so far.
    pub(crate) resolved: callers::Calls,
    /// The owners of the `left` rules, with their events' spans.
    pub(crate) left_owners: Vec<(u32, Span)>,
    /// Locals a loop reads again on its next turn (W0106, W0112).
    pub(crate) loop_kept: std::collections::HashSet<u32>,
    /// Locals an action goes on reading after it ran (W0112): those
    /// [`Self::pin_locals_in`] pins, but for a reevaluation of `None`.
    pub(crate) read_later: std::collections::HashSet<u32>,
    /// The player variables W0113 named, by rule.
    pub(crate) left_vars: std::collections::HashSet<(u32, Sym)>,
    owner: u32,
    /// Statement position counter within the current body.
    pos: u32,
    /// The source statement being lowered: what `emit` stamps on the
    /// statements it produces (source maps).
    pub(super) cur_src: Src,
    /// The call an inlined function body is being lowered for: the parent
    /// of the origins of its statements.
    pub(super) frame: Src,
    /// Positions in the current body of the actions that may wait.
    yields: Vec<u32>,
    /// Positions in the current body of subroutine calls.
    call_pos: Vec<u32>,
    /// Every action that may wait, as (owner, position).
    pub(crate) all_yields: Vec<(u32, u32)>,
    /// Whether a loop counter may prove an index not negative (`sign.rs`).
    trust_counters: bool,
    /// A loop's body was taken not to wait and does: what was lowered by
    /// that is thrown away ([`Again::WithoutCounters`]).
    counter_waited: bool,
    /// What a player variable was written on that is not known to be one
    /// player ([`Self::note_target`]).
    maybe_groups: std::collections::HashSet<ExprId>,
    /// The player variables the assignment being lowered writes on what may
    /// be several players ([`Self::for_target`]); empty for any other.
    group_target: Vec<VarIdx>,
    /// The same of an assignment to what the source declares one player.
    claimed: results::Claimed,
    /// Assignments lowered for one player ([`crate::groups::claims`]).
    pub(crate) claims: Vec<crate::groups::claims::Claim>,
    /// Calls of subroutines that never wait ([`Lowered::calls`]).
    pub(crate) nonwaiting_calls: Vec<(u32, u32, u32, u32)>,
    /// The positions each entry of `sub_calls` spans in its caller, from
    /// the first argument written to one past the last result copied.
    pub(crate) call_span: Vec<(u32, u32)>,
    /// Subroutines whose wait checks (W0106, W0112) wait until it is known
    /// which calls wait: (function, its first local, one past its last).
    pub(crate) sub_checks: Vec<(usize, usize, usize)>,
    /// Every wait, and call of a subroutine that may wait, as (owner,
    /// position), sorted ([`Self::settle_calls`]).
    pub(crate) wait_points: Vec<(u32, u32)>,
    /// Like `wait_points`, without the calls that only recurse: the waits
    /// another rule can run in (for W0106, W0110 and W0112).
    pub(crate) real_wait_points: Vec<(u32, u32)>,
    /// By function: the subroutine waits, or calls one that does.
    pub(crate) really_waits: Vec<bool>,
    /// Above 0 while the arguments of an action the game keeps evaluating
    /// are lowered (a HUD, an effect, `chase_*`, `wait_until`). Their reads
    /// stay live, so [`Self::settle`] copies nothing into a temporary there.
    /// Statements lowered meanwhile (an inlined body) run once, in order,
    /// and set it back to 0 for themselves.
    live_args: u32,
    /// [`Self::live_args`] where the innermost inlined function began: its
    /// own statements run once, before the action that holds the call.
    live_base: u32,
    /// Set inside an inlined body that a live argument called: the
    /// function whose statements run once where the game keeps evaluating
    /// (`Some(None)` when it is not a plain function).
    live_outer: Option<Option<usize>>,
    /// The item being lowered where statements have no source origin of
    /// their own (a variable's initial value): where errors about them go.
    item_at: Option<Span>,
    /// The item being lowered, to say which `#[each]` copy a diagnostic is
    /// about.
    cur_item: Option<usize>,
    /// The item that declared each name, for E0303.
    decl_item: FxHashMap<(u16, Sym), usize>,
    lambda_depth: u32,
    /// Closure parameters bound so far (B4).
    pub(crate) closures: Vec<closure::ClosureInfo>,
    /// The scopes of every inlined call being lowered, oldest first: where
    /// a closure literal passed to that call was written.
    pub(crate) closure_scopes: Vec<SavedScopes>,
    /// Above 0 while a closure passed to an inlined function is lowered
    /// where it is called.
    pub(crate) closure_body: u32,
    /// Closure bodies lowered since the outermost inlined call began (see
    /// [`closure::MAX_EXPANSIONS`]).
    pub(crate) closure_expansions: u32,
    /// Calls of functions that take a closure being lowered.
    pub(crate) closure_active: u32,
    /// Inside an inlined function that returns early: the local holding
    /// the result, if any. `return` stores into it and breaks out of the
    /// run-once loop the body is wrapped in.
    pub(crate) fn_exit: Option<Option<(u32, Type)>>,
    /// Extensions the settings block enables, and those warned about.
    extensions_on: Vec<String>,
    extensions_warned: Vec<&'static str>,
    /// Inline-function call stack (recursion detection).
    inline_stack: Vec<usize>,
    /// Function calls inlined so far (see [`MAX_INLINED`]).
    inlined: u32,
    /// With accounting: how often each function was called while lowering
    /// (`overrust stats --by-function`), by function index.
    fn_calls: Vec<u32>,
    /// Functions to lower as subroutines of their own (F2).
    pub(crate) auto_subs: AutoSubs,
    /// The functions that may be (see [`AutoFn`]), and the subroutine each
    /// was made.
    pub(crate) auto_fns: Vec<(usize, Option<SubIdx>)>,
    /// The subroutines named as the source writes them (a `#[subroutine]`
    /// function of the program's own): they keep their names
    /// ([`Self::unique_declared_subs`]).
    pub(crate) written_subs: Vec<usize>,
    /// By function index: whether its body, with what it inlines, runs a
    /// control action of its own (`abort()`, `r#loop()`, `skip(..)`, a
    /// `r#break()` outside its own loops, ...), which acts on the
    /// subroutine instead of the caller once the function is one (F2):
    /// `auto::RAW_LEAVES` and `auto::RAW_JUMPS`.
    pub(crate) raw_control: Vec<u8>,
    /// By function index: whether a call of it lies in a loop (of the
    /// caller or of a body the call is inlined into).
    pub(crate) hot_calls: Vec<bool>,
    /// The loops around the body being inlined, in the bodies it is
    /// inlined into (`loop_depth` counts its own).
    pub(crate) outer_loops: u32,
    account: bool,
    /// With accounting: the items that declare globals and players.
    init_spans: Vec<Span>,
    /// What the tests lowered for their diagnostics write.
    pub(crate) test_writes: Vec<(VarScope, u16)>,
    /// [`Lowerer::fn_emits`] of each function asked about.
    emits_memo: std::cell::RefCell<FxHashMap<usize, bool>>,
    /// Set by `block` before a `let Some(..) = .. else`: whether the rest
    /// of the block keeps the variable it tests (see `let_else`).
    let_rest: Option<bool>,
    /// Loop nesting depth (for `break`/`continue` validation).
    loop_depth: u32,
    /// Lowering a condition: statements cannot be emitted.
    in_condition: bool,
    /// Whether the current body is a subroutine (affects `return`).
    in_subroutine: bool,
    /// The event of the rule being lowered (None in subroutines, whose
    /// callers are unknown): event values are checked against it.
    pub(crate) rule_event: Option<overrust_catalog::EventId>,
    /// Declarations (by span) of the names read so far, for W0108.
    pub(crate) read_decls: std::collections::HashSet<Span>,
    pub rules: Vec<Rule>,
    owner_counter: u32,
    /// [`Lowered::owners`].
    owners: FxHashMap<u32, (String, Span)>,
    /// The spill stack of each scope (global, player), once one is needed.
    stacks: [Option<u32>; 2],
    /// Locals that hold a packed struct (A5), with their number of leaves.
    pub(crate) packed_locals: FxHashMap<u32, usize>,
    spills: Vec<spill::Spill>,
    /// Start positions of the loops currently being lowered.
    loop_starts: Vec<u32>,
    /// Index of the first local of the current owner.
    owner_first_local: usize,
    /// The `#[test]` function to compile into a rule (its index among the
    /// program's tests), if any.
    test: Option<usize>,
    /// Lowering a test: `assert` is allowed.
    pub(crate) in_test: bool,
    /// Lowering the test being run, or a copy it calls: its calls run
    /// copies of their own ([`Lowerer::test_copy`]).
    pub(crate) testing: bool,
    /// What the bodies of tests do counts ([`Lowerer::all_bodies`]): a
    /// test is being run, or the mode is lowered and they are checked.
    pub(crate) count_tests: bool,
    // Cached symbols
    sym: Syms,
}

pub struct Syms {
    pub subroutine: Sym,
    pub index: Sym,
    pub packed: Sym,
    pub disabled: Sym,
    pub team: Sym,
    pub player: Sym,
    pub format: Sym,
    pub self_: Sym,
    pub self_ty: Sym,
    pub underscore: Sym,
    pub global: Sym,
    pub test: Sym,
    pub ignore: Sym,
}

/// A name bound in a scope (see `Lowerer::vis`).
#[derive(Clone, Debug)]
pub struct VisNode {
    pub name: Sym,
    pub binding: Binding,
    /// Where the source declares it (`None` for names the compiler makes).
    pub decl: Option<Span>,
    /// The binding made before it that is still in scope.
    pub parent: Option<u32>,
    /// A subroutine's parameter: which of its leaves the body never names,
    /// so that no call passes them (empty for any other binding).
    pub unread: Vec<bool>,
}

/// What lowering leaves for the debugger: every binding, and the top
/// binding in scope at each statement origin.
#[derive(Default)]
pub struct Visibility {
    pub nodes: Vec<VisNode>,
    /// Per statement origin: the top binding in scope, and the position
    /// (in its body's numbering of locals' live ranges) of its first
    /// statement.
    pub at: Vec<(Src, Option<u32>, u32)>,
    /// Per entry of `at`: the body (an owner of locals) it is in.
    pub at_owner: Vec<u32>,
    /// The locals each statement writes: its origin, and the local.
    pub writes: Vec<(Src, u32)>,
    pub agg_binds: Vec<AggBind>,
    /// Per node: its type's name, its enum, and for a struct its leaves'
    /// names (`centre`, `pos.x`) and types.
    pub type_names: Vec<String>,
    pub type_enums: Vec<Option<u16>>,
    pub leaf_names: Vec<Vec<(String, crate::debuginfo::DebugTy)>>,
    /// Global and player variables of struct type (or arrays of one): one
    /// Workshop variable per leaf field.
    pub struct_vars: Vec<crate::debuginfo::DebugStructVar>,
    /// The program's enums: name, variants and their values.
    pub enums: Vec<(String, Vec<(String, f64)>)>,
    /// Per node: the number a value binding stands for, and the number
    /// each leaf of a struct stands for (while the expressions exist).
    pub consts: Vec<Option<String>>,
    pub leaf_consts: Vec<Vec<Option<String>>>,
    /// Per node: for each leaf of a struct stored at a constant index of a
    /// local (a packed struct local, A5), that index.
    pub leaf_index: Vec<Vec<Option<u32>>>,
    /// Per node: the variable a value binding reads, when it is one (an
    /// inlined function's parameter given a variable).
    pub aliases: Vec<Option<crate::debuginfo::Alias>>,
}

pub struct Lowered {
    pub rules: Vec<Rule>,
    /// Assignments that are right if their target is one player.
    pub claims: Vec<crate::groups::claims::Claim>,
    pub b: Builder,
    pub globals: Vec<VarInfo>,
    pub players: Vec<VarInfo>,
    pub locals: Vec<Local>,
    pub subroutine_names: Vec<Option<String>>,
    /// Codes `#[allow(...)]` silences, over the item it is on.
    pub allows: Vec<(Span, &'static str)>,
    /// Names in scope at each statement (for the debugger).
    pub vis: Visibility,
    /// The Workshop variable each local was given (`alloc.rs`), by local.
    pub local_slots: Vec<Option<u16>>,
    /// Calls of subroutines that never wait, as (caller's owner, first
    /// and one past the last position of the call, callee's owner). The
    /// call runs from the first argument written to the last result
    /// copied. The caller's ephemeral locals live during it keep their
    /// slots, so the allocator gives the callee's ephemeral locals, and
    /// its parameters and results, other ones.
    pub calls: Vec<(u32, u32, u32, u32)>,
    /// What each owner of locals is in the source (`rule "x"`, `fn f`)
    /// and where, for diagnostics that name the locals of a body.
    pub owners: FxHashMap<u32, (String, Span)>,
    /// The bodies that are copies of a subroutine made for `left` rules,
    /// with its name.
    pub left_copies: Vec<(u32, String)>,
    /// The function each subroutine is from, for the checks that name one.
    pub sub_fns: Vec<SubFn>,
    /// Re-entering calls that save values on a stack (A3).
    pub spills: Vec<spill::Spill>,
    /// Variables the struct variables take, and how many there are, by
    /// scope (global, player): for `stats --variables`.
    pub struct_leaves: [u32; 2],
    pub struct_vars: [u32; 2],
    /// Each function and how often it was called, when asked for
    /// ([`With::account`]).
    pub fn_table: Vec<crate::account::FnRow>,
    /// The items that declare a global or player variable, when asked for:
    /// the statements that set their initial values have their origin.
    pub init_spans: Vec<Span>,
    /// The global and player variables the `#[test]` functions write
    /// (in a build that is not for one test), for the analysis (W0609).
    pub test_writes: Vec<(VarScope, u16)>,
    /// Packed struct variables, by scope (each is one Workshop variable).
    pub struct_packed: [u32; 2],
    /// Variables of each scope this build may use (see `Lowerer::room`).
    pub room: usize,
    /// In a test's build, how many rules are the mode's: the test's
    /// copies and its rule come after them.
    pub mode_rules: Option<usize>,
    /// The functions that may be made subroutines of their own (F2).
    pub auto: Vec<AutoFn>,
}

/// A subroutine and the function it is from.
pub struct SubFn {
    pub sub: SubIdx,
    /// The subroutine it is a copy of (`FnInfo::copy_of`), or itself.
    pub of: SubIdx,
    /// The function's name in the source.
    pub name: String,
    /// It is a `#[subroutine(player)]`.
    pub on_player: bool,
}

pub fn lower(ast: &Ast, int: &mut Interner, sm: &SourceMap, diags: &mut Diagnostics) -> Lowered {
    lower_impl(ast, int, sm, diags, Mode::default()).0
}

/// Lowers the program with its `test`-th `#[test]` function (in
/// [`tests`] order) compiled into a final `Ongoing - Global` rule; with
/// `debug_info`, also what the debugger needs ([`Lowered::vis`]); with
/// `packed_all`, every struct packed (`--experimental packed-structs`).
pub fn lower_with_test(
    ast: &Ast,
    int: &mut Interner,
    sm: &SourceMap,
    diags: &mut Diagnostics,
    with: With,
) -> Lowered {
    let mode = Mode {
        test: with.test,
        debug_info: with.debug_info,
        packed_all: with.packed_all,
        roomy: with.roomy,
        translation: with.translation,
        per_player: with.per_player,
        account: with.account,
        auto_subs: with.auto_subs,
        ..Mode::default()
    };
    lower_impl(ast, int, sm, diags, mode).0
}

/// What [`lower_with_test`] lowers with.
#[derive(Clone, Copy, Default)]
pub struct With {
    /// The `#[test]` function compiled into a final rule.
    pub test: Option<usize>,
    /// Record names and scopes for the debugger.
    pub debug_info: bool,
    /// `--experimental packed-structs`.
    pub packed_all: bool,
    /// The table `tr!` translates with.
    pub translation: Option<&'static crate::po::Translation>,
    /// The tables `tr!` chooses among per player.
    pub per_player: Option<&'static crate::viewer::PerPlayer>,
    /// Record what `overrust stats --by-function` needs ([`Lowered::fn_table`]).
    pub account: bool,
    /// A test's build whose own part is kept on the mode compiled apart:
    /// it may use [`TEST_ROOM`] variables and subroutines.
    pub roomy: bool,
    /// Functions lowered as subroutines of their own (F2, `--goal size`).
    pub auto_subs: AutoSubs,
}

/// Lowers and records every name resolution in an index.
pub fn lower_indexed(
    ast: &Ast,
    int: &mut Interner,
    sm: &SourceMap,
    diags: &mut Diagnostics,
) -> (Lowered, crate::index::Index) {
    let mode = Mode {
        indexed: true,
        ..Mode::default()
    };
    let (l, ix) = lower_impl(ast, int, sm, diags, mode);
    (l, ix.unwrap_or_default())
}

/// How [`lower_impl`] lowers: recording an index, with a test, with
/// debug information, packing every struct variable.
#[derive(Clone, Copy, Default)]
struct Mode {
    indexed: bool,
    test: Option<usize>,
    debug_info: bool,
    packed_all: bool,
    roomy: bool,
    translation: Option<&'static crate::po::Translation>,
    per_player: Option<&'static crate::viewer::PerPlayer>,
    account: bool,
    auto_subs: AutoSubs,
}

fn lower_impl(
    ast: &Ast,
    int: &mut Interner,
    sm: &SourceMap,
    diags: &mut Diagnostics,
    mode: Mode,
) -> (Lowered, Option<crate::index::Index>) {
    let mut calls: Option<callers::Calls> = None;
    let mut trust_counters = true;
    loop {
        let last = (calls.as_ref()).is_some_and(|c| c.round >= callers::MAX_LOWERINGS);
        let mut said = diags.clone();
        match lower_by(ast, int, sm, &mut said, mode, trust_counters, calls, last) {
            Ok(done) => {
                note_private(ast, int, sm, &mut said.list[diags.list.len()..]);
                *diags = said;
                return done;
            }
            Err(Again::Calls(found)) => calls = Some(found),
            // From the start, once: nothing is trusted then.
            Err(Again::WithoutCounters) => (trust_counters, calls) = (false, None),
        }
    }
}

/// Says of a name not found that a package read by `use p::*` has it but
/// does not mark it `pub`, and suggests no such name for a misspelt one.
fn note_private(ast: &Ast, int: &Interner, sm: &SourceMap, said: &mut [Diagnostic]) {
    const NOT_FOUND: [&str; 11] = [
        "E0301", "E0330", "E0410", "E0413", "E0420", "E0440", "E0443", "E0453", "E0477", "E0484",
        "E0542",
    ];
    for d in said.iter_mut().filter(|d| NOT_FOUND.contains(&d.code)) {
        let owner =
            |name: &str| (int.get(name)).and_then(|s| ast.packages.private_in_globs(s, d.span));
        // The first name of a path or a call: `Mode` of `Mode::A`.
        let written = sm.snippet(d.span);
        let end = written
            .find(|c: char| !c.is_alphanumeric() && c != '_')
            .unwrap_or(written.len());
        let name = &written[..end];
        let note = owner(name).map(|pkg| {
            format!(
                "`{name}` is private to `{pkg}`: `use {pkg}::*` brings in only items marked `pub`"
            )
        });
        let hint = |h: &str| {
            let meant = h.strip_prefix("did you mean `")?.strip_suffix("`?")?;
            owner(meant)
        };
        let help: Vec<String> = (d.help.iter())
            .filter(|h| hint(h).is_none())
            .cloned()
            .collect();
        if help.len() < d.help.len() {
            d.help = help;
            d.fixes.clear();
        }
        d.notes.extend(note);
    }
}

/// Why a lowering must be done again.
enum Again {
    /// By the calls there are (see [`callers`]).
    Calls(callers::Calls),
    /// Without the proof from loop counters: a body taken not to wait does
    /// (see [`sign`]).
    WithoutCounters,
}

/// Lowers by `calls`, or by a guess of them; says why if it must be done
/// again. `trust_counters`: whether a loop counter may prove an index.
#[allow(clippy::too_many_arguments)]
fn lower_by(
    ast: &Ast,
    int: &mut Interner,
    sm: &SourceMap,
    diags: &mut Diagnostics,
    mode: Mode,
    trust_counters: bool,
    calls: Option<callers::Calls>,
    last: bool,
) -> Result<(Lowered, Option<crate::index::Index>), Again> {
    let Mode {
        indexed,
        test,
        debug_info,
        packed_all,
        roomy,
        translation,
        per_player,
        account,
        auto_subs,
    } = mode;
    let sym = Syms {
        subroutine: int.intern("subroutine"),
        index: int.intern("index"),
        packed: int.intern("packed"),
        disabled: int.intern("disabled"),
        team: int.intern("team"),
        player: int.intern("player"),
        format: int.intern("format"),
        self_: int.intern("self"),
        self_ty: int.intern("Self"),
        underscore: int.intern("_"),
        global: int.intern("global"),
        test: int.intern("test"),
        ignore: int.intern("ignore"),
    };
    let mut l = Lowerer {
        cat: catalog(),
        sp: Special::get(),
        ast,
        int,
        sm,
        diags,
        b: Builder::new(),
        assigned: Default::default(),
        player_reads: Default::default(),
        mode_rules: None,
        items: FxHashMap::default(),
        plain_enums: Default::default(),
        globals: Vec::new(),
        players: Vec::new(),
        consts: Vec::new(),
        enums: Vec::new(),
        fns: Vec::new(),
        subroutine_names: Vec::new(),
        allows: Vec::new(),
        structs: Vec::new(),
        struct_vars: Vec::new(),
        agg_binds: Vec::new(),
        sub_sigs: Vec::new(),
        sub_calls: Vec::new(),
        call_pos: Vec::new(),
        all_yields: Vec::new(),
        trust_counters,
        counter_waited: false,
        maybe_groups: Default::default(),
        group_target: Vec::new(),
        claimed: Default::default(),
        claims: Vec::new(),
        nonwaiting_calls: Vec::new(),
        call_span: Vec::new(),
        sub_checks: Vec::new(),
        wait_points: Vec::new(),
        real_wait_points: Vec::new(),
        really_waits: Vec::new(),
        sub_flow: Vec::new(),
        flow_frames: Vec::new(),
        sub_reads: Vec::new(),
        noted_conds: std::collections::HashSet::new(),
        local_names: FxHashMap::default(),
        shared_said: Vec::new(),
        fn_calls_sub: Vec::new(),
        cur_sub: None,
        cur_impl: None,
        tenv: Vec::new(),
        traits: Vec::new(),
        trait_impls: Default::default(),
        plain_methods: FxHashMap::default(),
        pre_recv: None,
        inst_cache: FxHashMap::default(),
        inst_pending: Vec::new(),
        impls_ready: false,
        inst_depth: 0,
        pending_struct_targs: None,
        call_expected: None,
        inferred_self: None,
        pending_targs: None,
        inferred_env: None,
        fn_exit_agg: None,
        locals: Vec::new(),
        scopes: Vec::new(),
        scope_names: FxHashMap::default(),
        vis: Vec::new(),
        debug_info,
        packed_all,
        room: if roomy { TEST_ROOM } else { MAX_VARS },
        translation,
        per_player,
        per_player_noted: false,
        vis_top: None,
        vis_saved: Vec::new(),
        vis_at: Vec::new(),
        vis_owner: Vec::new(),
        vis_writes: Vec::new(),
        index: None,
        blocks: Vec::new(),
        ctx: Context::Global,
        local_scope: VarScope::Global,
        apart: false,
        vector_sums: Default::default(),
        mixed: Default::default(),
        root: 0,
        resolved: Default::default(),
        left_owners: Vec::new(),
        left_vars: Default::default(),
        loop_kept: Default::default(),
        read_later: Default::default(),
        owner: 0,
        pos: 0,
        cur_src: Src::NONE,
        frame: Src::NONE,
        yields: Vec::new(),
        live_args: 0,
        live_base: 0,
        live_outer: None,
        item_at: None,
        cur_item: None,
        decl_item: FxHashMap::default(),
        lambda_depth: 0,
        closures: Vec::new(),
        closure_scopes: Vec::new(),
        closure_body: 0,
        closure_expansions: 0,
        closure_active: 0,
        fn_exit: None,
        extensions_on: ast
            .items
            .iter()
            .find_map(|it| match &it.kind {
                ItemKind::Settings { raw } => Some(crate::settings::extensions(sm.snippet(*raw))),
                _ => None,
            })
            .unwrap_or_default(),
        extensions_warned: Vec::new(),
        inline_stack: Vec::new(),
        inlined: 0,
        fn_calls: Vec::new(),
        auto_subs,
        auto_fns: Vec::new(),
        written_subs: Vec::new(),
        raw_control: Vec::new(),
        hot_calls: Vec::new(),
        outer_loops: 0,
        init_spans: Vec::new(),
        test_writes: Vec::new(),
        account,
        emits_memo: Default::default(),
        let_rest: None,
        loop_depth: 0,
        in_condition: false,
        in_subroutine: false,
        rule_event: None,
        read_decls: Default::default(),
        rules: Vec::new(),
        owner_counter: 0,
        owners: FxHashMap::default(),
        stacks: [None; 2],
        packed_locals: FxHashMap::default(),
        spills: Vec::new(),
        loop_starts: Vec::new(),
        owner_first_local: 0,
        test,
        in_test: false,
        testing: false,
        count_tests: false,
        sym,
    };
    if indexed {
        l.index = Some(crate::index::Index::default());
    }
    l.collect();
    l.check_attrs();
    l.index_declarations();
    let used = calls.unwrap_or_else(|| l.guess_calls());
    l.apply_calls(&used);
    l.resolved = l.no_calls();
    l.scan_sub_calls();
    l.declare_sub_sigs(&used);
    l.lower_inits();
    l.lower_rules();
    let next = l.lower_subroutines(0);
    l.no_player_in_init_copies();
    l.lower_tests(next);
    if l.counter_waited {
        // Unit tests make the check miss on purpose.
        #[cfg(not(test))]
        debug_assert!(!l.counter_waited, "a loop body taken not to wait does");
        return Err(Again::WithoutCounters);
    }
    if let Some(calls) = l.recorded_calls(&used) {
        if !last {
            return Err(Again::Calls(calls));
        }
        l.err(
            "E0505",
            "internal error: who runs each subroutine is not settled",
            Span::DUMMY,
        )
        .with_note("please report this, with the program if you can");
    }
    let reach = l.settle_calls();
    let spills = l.check_recursion(&reach);
    l.place_spills(spills);
    l.start_lists();
    l.warn_shared_waits(&reach);
    if indexed {
        l.index_functions();
    }
    l.warn_mixed_lists();
    let mut index = l.index.take();
    if let Some(ix) = index.as_mut() {
        ix.finish();
    }
    let vis = if debug_info {
        l.visibility()
    } else {
        Visibility::default()
    };
    let mut struct_packed = [0; 2];
    let (mut struct_leaves, mut struct_vars) = ([0; 2], [0; 2]);
    for sv in &l.struct_vars {
        let i = usize::from(!sv.global);
        struct_packed[i] += u32::from(sv.packed);
        struct_leaves[i] += sv.leaves.len() as u32;
        struct_vars[i] += 1;
    }
    let fn_table = if account { l.fn_table() } else { Vec::new() };
    let auto = l.auto_table();
    let init_spans = std::mem::take(&mut l.init_spans);
    let sub_fns = l.sub_fns();
    let left_copies = (l.fns.iter().enumerate())
        .filter_map(|(fi, f)| {
            let of = l.fn_decl(f.copy_of?).name.sym;
            Some((subcall::SUB_OWNER_BASE + fi as u32, l.name(of).to_string()))
        })
        .collect();
    Ok((
        Lowered {
            rules: l.rules,
            claims: l.claims,
            b: l.b,
            globals: l.globals,
            players: l.players,
            locals: l.locals,
            subroutine_names: l.subroutine_names,
            allows: l.allows,
            vis,
            local_slots: Vec::new(),
            calls: l.nonwaiting_calls,
            owners: l.owners,
            left_copies,
            sub_fns,
            spills: l.spills,
            struct_leaves,
            struct_vars,
            fn_table,
            init_spans,
            test_writes: l.test_writes,
            struct_packed,
            mode_rules: l.mode_rules,
            room: l.room,
            auto,
        },
        index,
    ))
}

impl<'a> Lowerer<'a> {
    // ---------------------------------------------------------------- utils

    pub fn name(&self, s: Sym) -> &str {
        self.int.resolve(s)
    }

    pub fn err(
        &mut self,
        code: &'static str,
        msg: impl Into<String>,
        span: Span,
    ) -> &mut Diagnostic {
        let n = self.diags.list.len();
        self.diags.push(Diagnostic::error(code, msg, span));
        self.left_copy_note(n);
        self.copy_note()
    }

    pub fn warn(
        &mut self,
        code: &'static str,
        msg: impl Into<String>,
        span: Span,
    ) -> &mut Diagnostic {
        let n = self.diags.list.len();
        self.diags.push(Diagnostic::warning(code, msg, span));
        self.left_copy_note(n);
        self.copy_note()
    }

    /// Says of a diagnostic just added (there were `before`) that it is
    /// about the copy of a subroutine made for `left` rules: the author
    /// wrote only one.
    fn left_copy_note(&mut self, before: usize) {
        if let Some(note) = self.cur_sub.and_then(|f| self.about_copy(f))
            && self.diags.list.len() > before
            && let Some(d) = self.diags.list.last_mut()
        {
            d.notes.push(note);
        }
    }

    /// What to note of subroutine `fi` where it is such a copy.
    pub(crate) fn about_copy(&self, fi: usize) -> Option<String> {
        let n = self.sub_name(self.fns[fi].copy_of?);
        Some(format!(
            "in the copy of `{n}` that runs where there is no player to keep its locals on (a `left` rule, the initial value of a global, a test): they are global variables there; other rules run `{n}` itself"
        ))
    }

    /// The diagnostic just pushed, noting the alternatives of the
    /// `#[each]` copy it is about.
    fn copy_note(&mut self) -> &mut Diagnostic {
        let note = self
            .cur_item
            .and_then(|i| self.ast.expanded.get(&i))
            .map(|e| format!("in the copy made with {}", e.label));
        // Inside a generic function: which types it was lowered with.
        let with: Vec<String> = self
            .tenv
            .iter()
            .filter(|(n, _)| *n != self.sym.self_ty)
            .map(|(n, t)| {
                let mut s = self.ty_str(*t);
                if s.chars().count() > 60 {
                    s = s.chars().take(57).collect::<String>() + "...";
                }
                format!("{} = {}", self.name(*n), s)
            })
            .collect();
        let inst =
            (!with.is_empty()).then(|| format!("in the instantiation with {}", with.join(", ")));
        let d = self.diags.list.last_mut().unwrap();
        d.notes.extend(note);
        d.notes.extend(inst);
        d
    }

    /// Every function with its qualified name (`std::timer::Countdown::start`),
    /// where it is declared and how often it was called.
    pub(crate) fn fn_table(&self) -> Vec<crate::account::FnRow> {
        let mut out = Vec::with_capacity(self.fns.len());
        for fi in 0..self.fns.len() {
            if self.fns[fi].copy_of.is_some() {
                break; // copies come last
            }
            let item = self.fn_item(fi);
            let ItemKind::Fn(f) = &item.kind else {
                continue;
            };
            let info = &self.fns[fi];
            let owner = match (&self.ast.items[info.item].kind, info.inner) {
                (ItemKind::Impl { ty, .. }, Some(_)) => Some(ty.sym),
                (ItemKind::Trait { name, .. }, Some(_)) => Some(name.sym),
                _ => None,
            };
            let package = match self.ast.packages.of(item.span) {
                0 => String::new(),
                p => self.ast.packages.names[usize::from(p)].clone(),
            };
            let mut name = String::new();
            if !package.is_empty() {
                name.push_str(&package);
                name.push_str("::");
            }
            if let Some(o) = owner {
                name.push_str(self.name(o));
                name.push_str("::");
            }
            name.push_str(self.name(f.name.sym));
            out.push(crate::account::FnRow {
                name,
                package,
                span: item.span,
                calls: self.fn_calls.get(fi).copied().unwrap_or(0),
                subroutine: info.sub.is_some(),
            });
        }
        out
    }

    /// The item declaring function `fi` (for a method, its own item in
    /// the `impl` block).
    pub fn fn_item(&self, fi: usize) -> &'a Item {
        let ast: &'a Ast = self.ast;
        let info = &self.fns[fi];
        let it = &ast.items[info.item];
        match (info.inner, &it.kind) {
            (Some(j), ItemKind::Impl { items, .. } | ItemKind::Trait { items, .. }) => &items[j],
            _ => it,
        }
    }

    /// The declaration of function `fi`.
    pub fn fn_decl(&self, fi: usize) -> &'a FnDecl {
        match &self.fn_item(fi).kind {
            ItemKind::Fn(f) => f,
            _ => unreachable!("functions are `fn` items"),
        }
    }

    pub fn ty_str(&self, t: Type) -> String {
        let names = |i: u16| {
            let s = if i & crate::types::STRUCT_NAME != 0 {
                self.structs[(i & !crate::types::STRUCT_NAME) as usize].name
            } else {
                self.enums[i as usize].name
            };
            self.int.resolve(s).to_string()
        };
        t.display(&names, self.cat).to_string()
    }

    pub fn resolve_type(&mut self, t: &overrust_syntax::ast::Type) -> Type {
        match &t.kind {
            TypeKind::Array(inner) => self.resolve_array(inner),
            TypeKind::Option(inner) => self.resolve_option(inner),
            TypeKind::Generic { name, args } => self.resolve_generic(t, *name, args),
            TypeKind::Fn { .. } => {
                self.err(
                    "E0532",
                    "a closure type can only be the type of a parameter of an inlined function",
                    t.span,
                )
                .with_note("closures are substituted where the function is called; none is stored at run time")
                .with_help("pass the closure straight to a function: `count_where(arr, |x| x > 3)`");
                Type::ERROR
            }
            TypeKind::Named(id) => {
                let n = self.name(id.sym).to_string();
                if let Some(t) = self.tenv_get(id.sym) {
                    return t;
                }
                if let Some(t) = builtin_type(&n) {
                    return t;
                }
                if let Some(ItemRef::Enum(e)) = self.item(id).copied() {
                    self.note_item(id.span, ItemRef::Enum(e));
                    return Type::of(Base::Enum(e));
                }
                if let Some(ItemRef::Struct(si)) = self.item(id).copied() {
                    self.note_item(id.span, ItemRef::Struct(si));
                    if !self.structs[si as usize].generics.is_empty() {
                        return self.needs_type_args(id, si);
                    }
                    return Type::of(Base::Struct(si));
                }
                if n == "Self"
                    && let Some(t) = self.self_type()
                {
                    return t;
                }
                let cands = [
                    "Any",
                    "Number",
                    "Bool",
                    "String",
                    "Vector",
                    "Player",
                    "Team",
                    "Hero",
                    "Button",
                    "Color",
                    "Map",
                    "GameMode",
                    "EntityId",
                    "TextId",
                    "DamageModId",
                    "HealModId",
                    "DamageOverTimeId",
                    "HealOverTimeId",
                    "HealthPoolId",
                ];
                let s = suggest(&n, cands);
                let is_trait = matches!(self.item(id), Some(ItemRef::Trait(_)));
                let d = self.err("E0301", format!("unknown type `{n}`"), id.span);
                if is_trait {
                    d.help.push(format!(
                        "`{n}` is a trait, not a type: write a type parameter, `fn f<T: {n}>(x: T)`"
                    ));
                }
                if let Some(s) = s {
                    d.did_you_mean(s);
                }
                Type::ERROR
            }
        }
    }

    pub fn emit(&mut self, mut s: Stmt) {
        self.check_bare_constants(&s);
        s.stamp(self.cur_src);
        self.pos += 1;
        self.touch_locals_in(&s);
        if let Some(b) = self.blocks.last_mut() {
            b.push(s);
        }
    }

    /// Keeps every local that `s` reads live up to `s`. A value can be
    /// computed into a local well before the statement that uses it is
    /// emitted: in `f(0) + f(1)` with an early-returning `f`, both results
    /// are read by the one statement after both calls, so their locals must
    /// not share a slot.
    fn touch_locals_in(&mut self, s: &Stmt) {
        if self.cur_sub.is_some() {
            self.note_stmt_reads(s);
        }
        let mut stack: Vec<ExprId> = match s {
            Stmt::Action { args, .. } => args.to_vec(),
            Stmt::If { cond, elifs, .. } => {
                let mut v = vec![*cond];
                v.extend(elifs.iter().map(|(c, _)| *c));
                v
            }
            Stmt::While { cond, .. } => vec![*cond],
            Stmt::For {
                player,
                start,
                stop,
                step,
                ..
            } => {
                let mut v = vec![*start, *stop, *step];
                v.extend(*player);
                v
            }
        };
        let mut seen: std::collections::HashSet<ExprId> = std::collections::HashSet::new();
        while let Some(id) = stack.pop() {
            if !seen.insert(id) {
                continue;
            }
            match self.b.get(id) {
                Expr::Global(v) => self.touch_virtual(*v),
                Expr::VarRef(_, v) => {
                    let v = *v;
                    self.note_write(s, v);
                    self.touch_virtual(v);
                }
                Expr::Player(p, v) => {
                    let (p, v) = (*p, *v);
                    stack.push(p);
                    self.touch_virtual(v);
                }
                Expr::Value(_, args) => stack.extend(args.iter().copied()),
                _ => {}
            }
        }
        if let Stmt::For { var, .. } = s {
            self.note_write(s, *var);
        }
    }

    /// `s` writes `v`: noted for the debugger when it is a local.
    fn note_write(&mut self, s: &Stmt, v: VarIdx) {
        if self.debug_info && v.0 >= VIRTUAL_BASE {
            self.vis_writes
                .push((s.src(), u32::from(v.0 - VIRTUAL_BASE)));
        }
    }

    /// E0464 needs to know where a subroutine's own variables are read:
    /// a statement reads them when it runs, wherever its value was built.
    fn note_stmt_reads(&mut self, s: &Stmt) {
        let es: Vec<ExprId> = match s {
            Stmt::Action { args, .. } => args.to_vec(),
            Stmt::If { cond, elifs, .. } => {
                // The main condition runs before the body: `if_stmt`
                // notes it there. Otherwise this position is later than
                // the real one, which only makes E0464 stricter.
                let mut v: Vec<ExprId> = (elifs.iter().map(|(c, _)| *c))
                    .filter(|c| !self.noted_conds.contains(c))
                    .collect();
                if !self.noted_conds.contains(cond) {
                    v.push(*cond);
                }
                v
            }
            Stmt::While { cond, .. } => vec![*cond],
            Stmt::For {
                player,
                start,
                stop,
                step,
                ..
            } => {
                let mut v = vec![*start, *stop, *step];
                v.extend(*player);
                v
            }
        };
        for e in es {
            self.note_sub_reads(e);
        }
        // A `For` reads its counter on every iteration, after the body: a
        // call in the body must not lose it (A3 saves it; E0464 before).
        if let Stmt::For { var, .. } = s
            && var.0 >= VIRTUAL_BASE
            && var.0 != u16::MAX
        {
            let l = u32::from(var.0 - VIRTUAL_BASE);
            if (l as usize) < self.locals.len()
                && self.locals[l as usize].owner >= subcall::SUB_OWNER_BASE
            {
                self.sub_reads.push((l, self.pos));
            }
        }
    }

    /// In a subroutine, records the reads of an `If` or `else if` condition
    /// where it is evaluated: before its arm, after the arms before it.
    pub(crate) fn note_cond_here(&mut self, c: ExprId) {
        if self.cur_sub.is_some() {
            self.note_sub_reads(c);
            self.noted_conds.insert(c);
        }
    }

    /// Records the reads of subroutine-owned locals in `e` at this position.
    pub(crate) fn note_sub_reads(&mut self, e: ExprId) {
        let (locals, reads, pos) = (&self.locals, &mut self.sub_reads, self.pos);
        any(&self.b.prog, e, |_, node| {
            if let Expr::Global(v) | Expr::Player(_, v) = node
                && v.0 != u16::MAX
                && let Some(l) = v.0.checked_sub(VIRTUAL_BASE)
                && locals
                    .get(usize::from(l))
                    .is_some_and(|x| x.owner >= subcall::SUB_OWNER_BASE)
            {
                reads.push((u32::from(l), pos));
            }
            Look::Inside
        });
    }

    /// `touch_local` for a variable index that may be a local's, keeping
    /// its ephemeral flag right if the longer range now crosses a wait.
    fn touch_virtual(&mut self, v: VarIdx) {
        if v.0 < VIRTUAL_BASE || v.0 == u16::MAX {
            return;
        }
        let id = u32::from(v.0 - VIRTUAL_BASE);
        if id as usize >= self.locals.len() {
            return;
        }
        // A subroutine's parameter or result read or written by a caller
        // (`subcall`): its live range is the subroutine's, not the caller's.
        if self.locals[id as usize].owner != self.owner {
            return;
        }
        self.touch_local(id);
        let l = &self.locals[id as usize];
        if l.ephemeral || l.call_yield {
            let (wait, call) = self.crossings(l.start, l.end);
            let l = &mut self.locals[id as usize];
            l.ephemeral &= !wait && !call;
            l.call_yield = !wait && call;
        }
    }

    /// Whether a wait, and whether a subroutine call, of the current body
    /// falls in `[start, end)`.
    pub(crate) fn crossings(&self, start: u32, end: u32) -> (bool, bool) {
        let within = |&y: &u32| y >= start && y < end;
        (
            self.yields.iter().any(within),
            self.call_pos.iter().any(within),
        )
    }

    /// A wait (or an action that may wait) at the current position.
    pub fn mark_yield(&mut self) {
        self.yields.push(self.pos);
        self.all_yields.push((self.owner, self.pos));
    }

    /// A call of a subroutine at the current position: a wait if the
    /// subroutine may wait, which is known once all are lowered.
    pub fn mark_call(&mut self) {
        self.call_pos.push(self.pos);
    }

    pub fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
        self.vis_saved.push(self.vis_top);
    }

    /// What the debugger needs of the bindings recorded (see
    /// [`Visibility`]).
    fn visibility(&mut self) -> Visibility {
        let enum_of = |t: Type| match t.base {
            Base::Enum(i) => Some(i),
            _ => None,
        };
        let debug_ty = |l: &Self, t: Type| crate::debuginfo::DebugTy {
            name: l.ty_str(t),
            enum_of: enum_of(t),
        };
        let mut type_names = Vec::with_capacity(self.vis.len());
        let mut type_enums = Vec::with_capacity(self.vis.len());
        let mut leaf_names = Vec::with_capacity(self.vis.len());
        // The values names stand for, evaluated by the simulator (all in
        // one go: one simulator for the whole program).
        let mut wanted: Vec<ExprId> = Vec::new();
        let mut want = |l: &Self, e: ExprId| -> Option<usize> {
            let ok = matches!(l.b.prog.expr(e), Expr::Num(_)) || crate::opt::is_constant(&l.b, e);
            ok.then(|| {
                wanted.push(e);
                wanted.len() - 1
            })
        };
        let aliases: Vec<Option<crate::debuginfo::Alias>> = self
            .vis
            .iter()
            .map(|n| match n.binding {
                Binding::Value(e, _) => {
                    crate::debuginfo::alias_of(&self.b.prog, self.sp.event_player, e)
                }
                _ => None,
            })
            .collect();
        let mut const_ix = Vec::with_capacity(self.vis.len());
        let mut leaf_ix = Vec::with_capacity(self.vis.len());
        let mut leaf_index: Vec<Vec<Option<u32>>> = Vec::with_capacity(self.vis.len());
        for n in &self.vis {
            leaf_index.push(match n.binding {
                Binding::Agg(a) => self.agg_binds.get(a as usize).map_or_else(Vec::new, |agg| {
                    (agg.leaves.iter())
                        .map(|leaf| match leaf {
                            structs::Leaf::P(stmt::Place {
                                base: stmt::PlaceBase::Local(_),
                                index: Some(i),
                                ..
                            }) => match self.b.get(*i) {
                                Expr::Num(k) if *k >= 0.0 && k.fract() == 0.0 => Some(*k as u32),
                                _ => None,
                            },
                            _ => None,
                        })
                        .collect()
                }),
                _ => Vec::new(),
            });
            const_ix.push(match n.binding {
                Binding::Value(e, _) => want(self, e),
                _ => None,
            });
            leaf_ix.push(match n.binding {
                Binding::Agg(a) => self.agg_binds.get(a as usize).map_or_else(Vec::new, |agg| {
                    agg.leaves
                        .iter()
                        .map(|leaf| match leaf {
                            structs::Leaf::V(e, _) => want(self, *e),
                            structs::Leaf::P(_) => None,
                        })
                        .collect()
                }),
                _ => Vec::new(),
            });
        }
        let values = if wanted.is_empty() {
            Vec::new()
        } else {
            overrust_workshop::sim::eval_with(&self.b.prog, &wanted, &[])
        };
        let text = |i: Option<usize>| i.and_then(|i| values.get(i)).map(ToString::to_string);
        let consts: Vec<Option<String>> = const_ix.into_iter().map(text).collect();
        let leaf_consts: Vec<Vec<Option<String>>> = leaf_ix
            .into_iter()
            .map(|v| v.into_iter().map(text).collect())
            .collect();
        for n in &self.vis {
            let t = self.binding_type(n.binding);
            type_names.push(self.ty_str(t));
            type_enums.push(enum_of(t));
            let leaves = match (n.binding, t.base) {
                (Binding::Agg(_), Base::Struct(s)) => self.structs[s as usize]
                    .leaves
                    .iter()
                    .map(|leaf| {
                        let path: Vec<&str> =
                            leaf.path.iter().map(|&p| self.int.resolve(p)).collect();
                        (path.join("."), debug_ty(self, leaf.ty))
                    })
                    .collect(),
                _ => Vec::new(),
            };
            leaf_names.push(leaves);
        }
        let struct_vars = self
            .struct_vars
            .iter()
            .map(|sv| crate::debuginfo::DebugStructVar {
                name: self.int.resolve(sv.name).to_string(),
                scope: if sv.global {
                    VarScope::Global
                } else {
                    VarScope::Player
                },
                ty: debug_ty(self, sv.ty),
                // The same leaves, in the same order, as the variables
                // were made from (`collect_struct_vars`).
                fields: self
                    .leaf_paths(sv.ty)
                    .into_iter()
                    .enumerate()
                    .map(|(k, (path, lt))| {
                        let path: Vec<&str> = path.iter().map(|&p| self.int.resolve(p)).collect();
                        let at = if sv.packed { k as u16 } else { sv.leaves[k].0 };
                        (path.join("."), debug_ty(self, lt), at)
                    })
                    .collect(),
                packed: sv.packed.then(|| sv.leaves[0].0),
            })
            .collect();
        let enums = self
            .enums
            .iter()
            .map(|e| {
                let vs = e
                    .variants
                    .iter()
                    .map(|&(s, v)| (self.int.resolve(s).to_string(), v))
                    .collect();
                (self.int.resolve(e.name).to_string(), vs)
            })
            .collect();
        Visibility {
            nodes: std::mem::take(&mut self.vis),
            at: std::mem::take(&mut self.vis_at),
            at_owner: std::mem::take(&mut self.vis_owner),
            writes: std::mem::take(&mut self.vis_writes),
            agg_binds: std::mem::take(&mut self.agg_binds),
            type_names,
            type_enums,
            leaf_names,
            struct_vars,
            enums,
            consts,
            leaf_consts,
            leaf_index,
            aliases,
        }
    }

    /// Drops the innermost scope without finalising its locals (a
    /// closure's scope, which holds none).
    pub(crate) fn drop_scope(&mut self) {
        if let Some(scope) = self.scopes.pop() {
            for (sym, _, _) in scope {
                self.unname(sym);
            }
        }
        self.vis_top = self.vis_saved.pop().flatten();
    }

    /// Takes every scope away (a fresh lexical context: an inlined body, a
    /// constant), to be given back with [`Self::put_scopes`].
    pub(crate) fn take_scopes(&mut self) -> SavedScopes {
        SavedScopes {
            scopes: std::mem::take(&mut self.scopes),
            scope_names: std::mem::take(&mut self.scope_names),
            vis_top: self.vis_top.take(),
            vis_saved: std::mem::take(&mut self.vis_saved),
        }
    }

    pub(crate) fn put_scopes(&mut self, s: SavedScopes) {
        self.scopes = s.scopes;
        self.scope_names = s.scope_names;
        self.vis_top = s.vis_top;
        self.vis_saved = s.vis_saved;
    }

    /// The origin of a statement of the source, noting the names in scope
    /// there.
    pub(crate) fn origin_at(&mut self, span: Span) -> Src {
        let at = self.b.prog.origin(span, self.frame);
        // The statement's first action is emitted at the next position.
        if self.debug_info {
            self.vis_at.push((at, self.vis_top, self.pos + 1));
            self.vis_owner.push(self.owner);
        }
        at
    }

    fn note_visible(&mut self, name: Sym, binding: Binding, decl: Option<Span>) {
        if !self.debug_info || matches!(binding, Binding::Lambda { .. } | Binding::Closure(_)) {
            return;
        }
        self.vis.push(VisNode {
            name,
            binding,
            decl,
            parent: self.vis_top,
            unread: Vec::new(),
        });
        self.vis_top = Some(self.vis.len() as u32 - 1);
    }
    /// Pops a scope, finalising the live ranges of its locals.
    ///
    /// A local is live on `[start, end)`, where `end` is one past its last
    /// use (extended over enclosing loops by [`Self::end_loop`]). It is
    /// ephemeral if no yield point falls inside that range.
    pub fn pop_scope(&mut self) {
        self.vis_top = self.vis_saved.pop().flatten();
        if let Some(scope) = self.scopes.pop() {
            for (sym, b, span) in scope {
                self.unname(sym);
                if let Some(span) = span
                    && !matches!(b, Binding::Lambda { .. })
                    && !self.read_decls.contains(&span)
                {
                    let n = self.name(sym).to_string();
                    // Once per declaration, however often it is inlined.
                    // A receiver makes a method, used or not.
                    if self.read_decls.insert(span) && !n.starts_with('_') && n != "self" {
                        self.warn("W0108", format!("unused variable `{n}`"), span)
                            .with_help(format!(
                                "it is never read; remove it, or name it `_{n}` if that is deliberate"
                            ));
                    }
                }
                if let Binding::Local(id) = b {
                    let l = &self.locals[id as usize];
                    let (wait, call) = self.crossings(l.start, l.end);
                    let l = &mut self.locals[id as usize];
                    l.ephemeral = !wait && !call && !l.pinned;
                    l.call_yield = !wait && call && !l.pinned;
                }
            }
        }
    }

    /// Pins every local read (transitively) by expression `e`.
    pub fn pin_locals_in(&mut self, e: ExprId, later: bool) {
        let (locals, read_later) = (&mut self.locals, &mut self.read_later);
        any(&self.b.prog, e, |_, node| {
            if let Expr::Global(v) | Expr::Player(_, v) = node
                && v.0 != u16::MAX
                && let Some(local) = v.0.checked_sub(VIRTUAL_BASE)
                && let Some(l) = locals.get_mut(usize::from(local))
            {
                l.pinned = true;
                l.reeval = true;
                if later {
                    read_later.insert(u32::from(local));
                }
            }
            Look::Inside
        });
    }

    /// Records a use (read or write) of local `id` at the current position.
    pub fn touch_local(&mut self, id: u32) {
        let pos = self.pos + 1;
        let l = &mut self.locals[id as usize];
        l.end = l.end.max(pos);
    }

    /// [`Self::touch_local`] for what a `for` itself reads between turns
    /// (its counter, the array it runs over), once its body is lowered: a
    /// wait that ends the body is crossed too.
    pub(crate) fn touch_loop_local(&mut self, id: u32) {
        self.touch_local(id);
        self.loop_kept.insert(id);
    }

    /// Marks the start of a loop (before its condition is lowered).
    pub fn begin_loop(&mut self) {
        self.loop_starts.push(self.pos);
        self.loop_depth += 1;
    }

    /// Ends a loop: a local defined before the loop and used inside it is
    /// read again by the next iteration, so it stays live to the loop's end.
    pub fn end_loop(&mut self) {
        self.loop_depth -= 1;
        let Some(ls) = self.loop_starts.pop() else {
            return;
        };
        // Called after the loop statement is emitted: `pos` is one past it.
        let end = self.pos;
        for (i, l) in (self.locals.iter_mut().enumerate()).skip(self.owner_first_local) {
            if l.start < ls && l.end > ls {
                l.end = l.end.max(end);
                self.loop_kept.insert(i as u32);
            }
        }
        // A subroutine's parameters are created before its body.
        let slots = self
            .cur_sub
            .and_then(|fi| self.sub_sigs[fi].as_ref())
            .map(|s| s.slots());
        for id in slots.into_iter().flatten() {
            let l = &mut self.locals[id as usize];
            if l.start < ls && l.end > ls {
                l.end = l.end.max(end);
                self.loop_kept.insert(id);
            }
        }
    }
    /// Binds a name the compiler introduces.
    pub fn bind(&mut self, name: Sym, b: Binding) {
        if let Some(s) = self.scopes.last_mut() {
            s.push((name, b, None));
            *self.scope_names.entry(name).or_default() += 1;
            self.note_visible(name, b, None);
        }
    }

    /// Binds a name declared in the source (a `let`, a loop variable, a
    /// parameter) and records the declaration.
    pub fn bind_at(&mut self, name: Ident, b: Binding, param: bool) {
        self.note_local_name(name, b);
        if let Some(s) = self.scopes.last_mut() {
            s.push((name.sym, b, Some(name.span)));
            *self.scope_names.entry(name.sym).or_default() += 1;
            self.note_visible(name.sym, b, Some(name.span));
        }
        if self.index.is_some() {
            let ty = self.binding_type(b);
            let n = self.name(name.sym).to_string();
            self.note_local(name.span, &n, ty, Some(name.span), param);
        }
    }

    /// A binding of `sym` left the scopes.
    fn unname(&mut self, sym: Sym) {
        if let Some(n) = self.scope_names.get_mut(&sym) {
            *n -= 1;
            if *n == 0 {
                self.scope_names.remove(&sym);
            }
        }
    }

    pub fn lookup(&self, name: Sym) -> Option<Binding> {
        self.lookup_decl(name).map(|(b, _)| b)
    }

    /// A binding and where it was declared.
    pub fn lookup_decl(&self, name: Sym) -> Option<(Binding, Option<Span>)> {
        if !self.scope_names.contains_key(&name) {
            return None;
        }
        self.scopes
            .iter()
            .rev()
            .flat_map(|s| s.iter().rev())
            .find(|(n, _, _)| *n == name)
            .map(|(_, b, d)| (*b, *d))
    }

    pub fn binding_type(&self, b: Binding) -> Type {
        match b {
            Binding::Local(id) => self.locals[id as usize].ty,
            Binding::Value(_, t) => t,
            Binding::Lambda { ty, .. } => ty,
            Binding::Agg(a) => self.agg_binds[a as usize].ty,
            Binding::Closure(_) => Type::ANY,
        }
    }

    /// Records every item's own name, so hovering a declaration shows it.
    fn index_declarations(&mut self) {
        if self.index.is_none() {
            return;
        }
        let names: Vec<(Ident, ItemRef)> = self
            .ast
            .items
            .iter()
            .filter_map(|it| match &it.kind {
                ItemKind::Global(d) | ItemKind::Player(d) => Some(d.name),
                ItemKind::Const { name, .. } | ItemKind::Enum { name, .. } => Some(*name),
                ItemKind::Fn(f) => Some(f.name),
                ItemKind::Struct { name, .. } | ItemKind::Trait { name, .. } => Some(*name),
                _ => None,
            })
            .filter_map(|n| self.item(&n).map(|r| (n, *r)))
            .collect();
        for (n, r) in names {
            // Only the declaration that won (duplicates are errors).
            self.note_item(n.span, r);
        }
        let variants: Vec<(Ident, Ident, Option<f64>)> = self
            .ast
            .items
            .iter()
            .filter_map(|it| match &it.kind {
                ItemKind::Enum { name, variants } => Some((name, variants)),
                _ => None,
            })
            .flat_map(|(name, vs)| {
                let ei = match self.item(name) {
                    Some(ItemRef::Enum(e)) => Some(*e),
                    _ => None,
                };
                vs.iter().map(move |v| (*name, v.name, ei))
            })
            .map(|(en, v, ei)| {
                let val = ei.and_then(|e| {
                    self.enums[e as usize]
                        .variants
                        .iter()
                        .find(|(s, _)| *s == v.sym)
                        .map(|(_, x)| *x)
                });
                (en, v, val)
            })
            .collect();
        for (en, v, val) in variants {
            let (a, b) = (self.name(en.sym).to_string(), self.name(v.sym).to_string());
            self.note_variant(v.span, &a, &b, Some(v.span), val);
        }
        let events: Vec<(Span, String)> = self
            .ast
            .items
            .iter()
            .filter_map(|it| match &it.kind {
                ItemKind::Rule(r) => r.event.as_ref(),
                _ => None,
            })
            .map(|e| {
                (
                    e.name.span,
                    Self::event_alias(self.name(e.name.sym)).to_string(),
                )
            })
            .collect();
        for (s, e) in events {
            self.note_event(s, &e);
        }
    }

    /// Hover text of a constant: its declaration and type.
    pub(crate) fn const_detail(&self, ci: u16) -> Option<(Span, String)> {
        let (item, state) = *self.consts.get(ci as usize)?;
        let ItemKind::Const { name, ty, value } = &self.ast.items[item].kind else {
            return None;
        };
        let t = match (state, ty) {
            (ConstState::Done(_, t), _) => self.ty_str(t),
            (_, Some(t)) => self.sm.snippet(t.span).to_string(),
            _ => "?".into(),
        };
        let v = self.sm.snippet(self.ast.expr(*value).span);
        Some((
            name.span,
            format!("const {}: {t} = {v}", self.name(name.sym)),
        ))
    }

    /// Creates a new local in the current body's storage context.
    pub fn new_local(&mut self, name: Sym, ty: Type) -> u32 {
        let id = self.locals.len() as u32;
        let scope = self.local_scope;
        self.locals.push(Local {
            name,
            ty,
            scope,
            owner: self.owner,
            start: self.pos,
            end: self.pos + 1,
            ephemeral: false,
            apart: self.testing,
            call_yield: false,
            conv: false,
            reeval: false,
            pinned: false,
            removed: false,
            counts_up: false,
            alias: None,
        });
        id
    }

    pub fn local_var(&self, id: u32) -> VarIdx {
        VarIdx(VIRTUAL_BASE + id as u16)
    }

    /// IR expression reading local `id`.
    pub fn read_local(&mut self, id: u32) -> ExprId {
        self.touch_local(id);
        if self.locals[id as usize].owner >= subcall::SUB_OWNER_BASE {
            self.sub_reads.push((id, self.pos));
        }
        let v = self.local_var(id);
        match self.locals[id as usize].scope {
            VarScope::Global => self.b.add(Expr::Global(v)),
            VarScope::Player => {
                let ep = self.b.value0(self.sp.event_player);
                self.b.add(Expr::Player(ep, v))
            }
        }
    }

    /// `Set Global/Player Variable` for local `id`.
    pub fn write_local(&mut self, id: u32, value: ExprId) {
        self.touch_local(id);
        let v = self.local_var(id);
        let stmt = match self.locals[id as usize].scope {
            VarScope::Global => {
                let r = self.b.add(Expr::VarRef(VarScope::Global, v));
                action(self.sp.set_global_var, &[r, value])
            }
            VarScope::Player => {
                let ep = self.b.value0(self.sp.event_player);
                let r = self.b.add(Expr::VarRef(VarScope::Player, v));
                action(self.sp.set_player_var, &[ep, r, value])
            }
        };
        self.emit(stmt);
    }

    pub(crate) fn begin_body(&mut self, ctx: Context) -> u32 {
        self.owner_counter += 1;
        self.owner = self.owner_counter;
        self.ctx = ctx;
        self.apart = false;
        self.root = match ctx {
            Context::Global => callers::root::GLOBAL,
            Context::Player => callers::root::PLAYER,
        };
        self.local_scope = match ctx {
            Context::Global => VarScope::Global,
            Context::Player => VarScope::Player,
        };
        self.pos = 0;
        self.yields.clear();
        self.call_pos.clear();
        self.loop_starts.clear();
        self.owner_first_local = self.locals.len();
        self.lambda_depth = 0;
        self.loop_depth = 0;
        self.scopes.clear();
        self.scope_names.clear();
        self.vis_top = None;
        self.vis_saved.clear();
        self.flow_frames = vec![Vec::new()];
        self.push_scope();
        self.blocks.push(Vec::new());
        self.owner
    }

    pub(crate) fn end_body(&mut self) -> Vec<Stmt> {
        while !self.scopes.is_empty() {
            self.pop_scope();
        }
        // Temporaries bound to no name (a call's copied result, ...) are
        // settled like the named locals `pop_scope` settles.
        for id in self.owner_first_local..self.locals.len() {
            let l = &self.locals[id];
            if l.owner != self.owner || l.pinned || l.ephemeral || l.call_yield {
                continue;
            }
            let (wait, call) = self.crossings(l.start, l.end);
            let l = &mut self.locals[id];
            l.ephemeral = !wait && !call;
            l.call_yield = !wait && call;
        }
        self.blocks.pop().unwrap_or_default()
    }

    // --------------------------------------------------------- collection

    fn check_ident_name(&mut self, id: Ident, what: &str) {
        let n = self.name(id.sym);
        if !crate::names::is_workshop_name(n) {
            let n = n.to_string();
            self.err("E0302", format!("{what} name `{n}` is not a valid Workshop name"), id.span)
                .with_note(format!("Workshop names must be ASCII letters, digits or `_`, at most {MAX_NAME_LEN} characters"));
        }
    }

    fn declare(&mut self, id: Ident, r: ItemRef) {
        let key = (self.ast.packages.of(id.span), id.sym);
        if self.items.contains_key(&key) {
            let n = self.name(id.sym).to_string();
            let first = self
                .decl_item
                .get(&key)
                .and_then(|i| self.ast.expanded.get(i))
                .map(|e| format!("`{n}` is also made by the copy with {}", e.label));
            let d = self.err("E0303", format!("`{n}` is defined more than once"), id.span);
            d.notes.extend(first);
            return;
        }
        if let Some(i) = self.cur_item {
            self.decl_item.insert(key, i);
        }
        self.items.insert(key, r);
    }

    /// The item `id` names where it is written: one of its own package's,
    /// or another package's through a path or `use`.
    pub fn item(&self, id: &Ident) -> Option<&ItemRef> {
        if !self.ast.packages.any() {
            return self.items.get(&(0, id.sym));
        }
        let key = self
            .ast
            .packages
            .resolve(id.sym, id.span, |p, s| self.items.contains_key(&(p, s)))?;
        self.items.get(&key)
    }

    /// An item named `sym` in any package, for questions that need only a
    /// cautious answer ("may this call write its receiver?").
    pub fn item_named(&self, sym: Sym) -> Option<&ItemRef> {
        if !self.ast.packages.any() {
            return self.items.get(&(0, sym));
        }
        // A package only tests read is not there while the mode is
        // decided (see `tests_only`).
        self.items
            .iter()
            .find(|((p, s), _)| *s == sym && !self.tests_only_package(*p))
            .map(|(_, r)| r)
    }

    /// The name a variable or subroutine has in the Workshop: its own, or
    /// for a dependency's, prefixed with the package (`kit_timer`).
    pub fn workshop_name(&self, id: Ident) -> Sym {
        let p = &self.ast.packages;
        if !p.any() {
            return id.sym;
        }
        p.workshop_names
            .get(&(p.of(id.span), id.sym))
            .copied()
            .unwrap_or(id.sym)
    }

    /// Warns (W0511) when a catalog variant needs a Workshop extension the
    /// settings block does not enable; once per extension.
    pub(crate) fn check_extension(&mut self, e: overrust_catalog::EnumId, v: u16, span: Span) {
        let Some(x) = self.cat.extension_of(e, v) else {
            return;
        };
        if self
            .extensions_on
            .iter()
            .any(|on| on.eq_ignore_ascii_case(x))
            || self.extensions_warned.contains(&x)
        {
            return;
        }
        self.extensions_warned.push(x);
        let wname = self.cat.enum_(e).variants[v as usize].wname;
        self.warn(
            "W0511",
            format!("`{wname}` needs the Workshop extension `{x}`"),
            span,
        )
        .with_help(format!("enable it: `settings {{ extensions {{ {x} }} }}`"));
    }

    /// Every item attribute must be one the item takes: an unknown one
    /// (`#[priority]`) would otherwise be dropped without a word.
    fn check_attrs(&mut self) {
        let ast = self.ast;
        let methods = ast.items.iter().flat_map(|it| match &it.kind {
            ItemKind::Impl { items, .. } | ItemKind::Trait { items, .. } => items.as_slice(),
            _ => &[],
        });
        let all: Vec<(&Item, bool)> = (ast.items.iter().map(|it| (it, false)))
            .chain(methods.map(|it| (it, true)))
            .collect();
        for (item, method) in all {
            let (what, takes): (&str, &[&str]) = match &item.kind {
                ItemKind::Global(_) | ItemKind::Player(_) => ("a variable", &["index"]),
                ItemKind::Fn(_) if method => ("a method", &["subroutine", "disabled", "allow"]),
                ItemKind::Fn(_) => (
                    "a function",
                    &["subroutine", "disabled", "test", "ignore", "allow"],
                ),
                ItemKind::Struct { .. } => ("a struct", &["packed"]),
                ItemKind::Impl { .. } => ("an `impl` block", &[]),
                ItemKind::Trait { .. } => ("a trait", &[]),
                ItemKind::Rule(_) => ("a rule", &["disabled", "allow"]),
                ItemKind::Const { .. } => ("a constant", &[]),
                ItemKind::Enum { .. } => ("an enum", &[]),
                _ => ("this item", &[]),
            };
            for a in &item.attrs {
                let n = self.name(a.name.sym).to_string();
                if n == "allow" && takes.contains(&"allow") {
                    self.allow(item.span, a);
                    continue;
                }
                if takes.contains(&n.as_str()) {
                    continue;
                }
                let help = if takes.is_empty() {
                    format!("{what} takes no attributes")
                } else {
                    let list: Vec<String> = takes.iter().map(|t| format!("`#[{t}]`")).collect();
                    let (last, rest) = list.split_last().expect("not empty");
                    match rest {
                        [] => format!("{what} takes {last}"),
                        _ => format!("{what} takes {} or {last}", rest.join(", ")),
                    }
                };
                self.err(
                    "E0114",
                    format!("unknown attribute `#[{n}]` on {what}"),
                    a.span,
                )
                .with_help(help);
            }
        }
    }

    /// `#[allow(W0605, ...)]`: the static analysis does not report these
    /// codes inside the item.
    fn allow(&mut self, span: Span, a: &overrust_syntax::ast::Attr) {
        if a.args.is_empty() {
            self.err("E0117", "`#[allow]` needs the codes it silences", a.span)
                .with_help("e.g. `#[allow(W0605)]`");
        }
        for arg in &a.args {
            let code = match &self.ast.expr(arg.value).kind {
                ExprKind::Name(id) => {
                    let n = self.name(id.sym).to_string();
                    overrust_workshop::analysis::CODES
                        .iter()
                        .chain(&[
                            overrust_workshop::rule_size::WARNING_CODE,
                            shared::CODE,
                            shared::STACK_CODE,
                            live::FROZEN,
                            crate::leftcheck::EVENT_READS,
                            results::SEVERAL,
                            mixed::CODE,
                            overrust_workshop::check::NAME_CLASH,
                            overrust_workshop::check::DISABLED_REPEAT,
                        ])
                        .find(|c| c.eq_ignore_ascii_case(&n))
                        .copied()
                }
                _ => None,
            };
            match code {
                Some(c) => self.allows.push((span, c)),
                None => {
                    let list = format!(
                        "{}, {}, {}, {}, {}, {}, {}, {}, {}, {}",
                        overrust_workshop::analysis::CODES.join(", "),
                        overrust_workshop::rule_size::WARNING_CODE,
                        shared::CODE,
                        shared::STACK_CODE,
                        live::FROZEN,
                        crate::leftcheck::EVENT_READS,
                        results::SEVERAL,
                        mixed::CODE,
                        overrust_workshop::check::NAME_CLASH,
                        overrust_workshop::check::DISABLED_REPEAT
                    );
                    self.err(
                        "E0117",
                        "`#[allow]` takes the codes of the static analysis, W0503, W0109, W0110, W0114, W0115, W0116, W0117, W0512 or W0513",
                        self.ast.expr(arg.value).span,
                    )
                    .with_help(format!("one of {list}"));
                }
            }
        }
    }

    fn pinned_index(&mut self, item: &Item) -> Option<u16> {
        let a = item.attr(self.sym.index)?;
        if let Some(arg) = a.args.first()
            && let ExprKind::Num(n) = self.ast.expr(arg.value).kind
            && n >= 0.0
            && n < MAX_VARS as f64
            && n.fract() == 0.0
        {
            return Some(n as u16);
        }
        self.err("E0304", "`#[index(n)]` requires an integer 0..=127", a.span);
        None
    }

    fn collect(&mut self) {
        let ast = self.ast;
        self.collect_struct_names();
        // Pinned indices first so automatic allocation can avoid them.
        let mut used_g = [false; TEST_ROOM];
        let mut used_p = [false; TEST_ROOM];
        let mut pending_vars: Vec<(usize, bool, Option<u16>)> = Vec::new();
        // Variables of a struct type get their leaves' variables after
        // every other variable, which keeps those where they were.
        let mut struct_vars: Vec<usize> = Vec::new();
        for (i, item) in ast.items.iter().enumerate() {
            match &item.kind {
                ItemKind::Global(d) | ItemKind::Player(d)
                    if d.ty.as_ref().is_some_and(|t| self.names_struct(t)) =>
                {
                    struct_vars.push(i);
                }
                ItemKind::Global(_) | ItemKind::Player(_) => {
                    let global = matches!(item.kind, ItemKind::Global(_));
                    let pin = self.pinned_index(item);
                    if let Some(p) = pin {
                        let used = if global { &mut used_g } else { &mut used_p };
                        if used[p as usize] {
                            self.err(
                                "E0305",
                                format!("variable index {p} is pinned twice"),
                                item.span,
                            );
                        }
                        used[p as usize] = true;
                    }
                    pending_vars.push((i, global, pin));
                }
                _ => {}
            }
        }
        let (mut next_g, mut next_p) = (0usize, 0usize);
        self.cur_item = None;
        for (i, global, pin) in pending_vars {
            let item = &ast.items[i];
            let (ItemKind::Global(d) | ItemKind::Player(d)) = &item.kind else {
                continue;
            };
            self.cur_item = Some(i);
            self.check_ident_name(d.name, "variable");
            let idx = match pin {
                Some(p) => p,
                None => {
                    let (used, next) = if global {
                        (&mut used_g, &mut next_g)
                    } else {
                        (&mut used_p, &mut next_p)
                    };
                    while *next < self.room && used[*next] {
                        *next += 1;
                    }
                    if *next >= self.room {
                        self.err(
                            "E0306",
                            format!(
                                "too many {} variables (the Workshop allows {MAX_VARS})",
                                if global { "global" } else { "player" }
                            ),
                            d.name.span,
                        );
                        continue;
                    }
                    used[*next] = true;
                    *next as u16
                }
            };
            let ty = match &d.ty {
                Some(t) => self.resolve_type_deferred(t),
                None => Type::ANY,
            };
            let info = VarInfo {
                name: self.workshop_name(d.name),
                ty,
                idx: VarIdx(idx),
                span: d.name.span,
            };
            if global {
                self.globals.push(info);
                self.declare(d.name, ItemRef::Global(self.globals.len() as u16 - 1));
            } else {
                self.players.push(info);
                self.declare(d.name, ItemRef::Player(self.players.len() as u16 - 1));
            }
        }

        self.cur_item = None;
        for (i, item) in ast.items.iter().enumerate() {
            self.cur_item = Some(i);
            match &item.kind {
                ItemKind::Const { name, .. } => {
                    self.consts.push((i, ConstState::Pending));
                    self.declare(*name, ItemRef::Const(self.consts.len() as u16 - 1));
                }
                ItemKind::Enum { name, variants } => {
                    let mut vs = Vec::new();
                    let mut next = 0.0;
                    for v in variants {
                        let val = match v.value {
                            Some(e) => match self.ast.expr(e).kind {
                                ExprKind::Num(n) => n,
                                _ => {
                                    self.err(
                                        "E0307",
                                        "enum discriminants must be number literals",
                                        self.ast.expr(e).span,
                                    );
                                    next
                                }
                            },
                            None => next,
                        };
                        if vs.iter().any(|(s, _)| *s == v.name.sym) {
                            let n = self.name(v.name.sym).to_string();
                            self.err("E0308", format!("duplicate variant `{n}`"), v.name.span);
                        }
                        vs.push((v.name.sym, val));
                        next = val + 1.0;
                    }
                    self.enums.push(UserEnum {
                        name: name.sym,
                        variants: vs,
                    });
                    match self.structs.iter().position(|s| s.is_enum && s.item == i) {
                        // An enum with payloads was declared as a struct
                        // type (`collect_struct_names`).
                        Some(si) => self.structs[si].enum_idx = Some(self.enums.len() as u16 - 1),
                        None => self.declare(*name, ItemRef::Enum(self.enums.len() as u16 - 1)),
                    }
                }
                ItemKind::Fn(f) => {
                    let sub = if item.attr(self.sym.subroutine).is_some() && f.generics.is_empty() {
                        self.check_ident_name(f.name, "subroutine");
                        if self.subroutine_names.len() >= self.room {
                            self.err(
                                "E0309",
                                format!(
                                    "too many subroutines (the Workshop allows {MAX_SUBROUTINES})"
                                ),
                                f.name.span,
                            );
                            None
                        } else {
                            let n = self.workshop_name(f.name);
                            if n == f.name.sym {
                                self.written_subs.push(self.subroutine_names.len());
                            }
                            self.subroutine_names.push(Some(self.name(n).to_string()));
                            Some(SubIdx(self.subroutine_names.len() as u8 - 1))
                        }
                    } else {
                        let n = self.workshop_name(f.name);
                        let n = self.name(n).to_string();
                        self.auto_sub(item, f, None, n)
                    };
                    self.check_closure_decl(f, sub.is_some());
                    self.check_generic_decl(f, item.attr(self.sym.subroutine).is_some());
                    self.fns.push(FnInfo {
                        item: i,
                        inner: None,
                        of_struct: None,
                        self_ty: None,
                        impl_at: None,
                        sub,
                        ctx: Context::Global,
                        mixed: false,
                        left_code: false,
                        player_code: false,
                        left_copy: None,
                        test_copy: None,
                        for_test: false,
                        for_init: false,
                        copy_of: None,
                        runs_on_left: false,
                    });
                    self.declare(f.name, ItemRef::Fn(self.fns.len() as u16 - 1));
                }
                ItemKind::Trait { name, items } => self.collect_trait(i, *name, items),
                _ => {}
            }
        }
        self.cur_item = None;
        self.layout_structs();
        self.collect_impls();
        self.unique_declared_subs();
        self.name_auto_subs();
        self.check_declared_bounds();
        self.finish_collecting_instances();
        self.collect_struct_vars(&struct_vars, &mut used_g, &mut used_p, next_g, next_p);
        // Resolve deferred global/player types now that enums are known.
        for g in 0..self.globals.len() {
            self.fix_var_type(true, g);
        }
        for p in 0..self.players.len() {
            self.fix_var_type(false, p);
        }
    }

    /// Types of variables may name enums declared later; they are resolved
    /// after collection (see `fix_var_type`).
    fn resolve_type_deferred(&mut self, _t: &overrust_syntax::ast::Type) -> Type {
        Type::ANY
    }

    fn fix_var_type(&mut self, global: bool, i: usize) {
        let sym = if global {
            self.globals[i].name
        } else {
            self.players[i].name
        };
        let item = self.ast.items.iter().find(|it| match &it.kind {
            ItemKind::Global(d) if global => d.name.sym == sym,
            ItemKind::Player(d) if !global => d.name.sym == sym,
            _ => false,
        });
        let Some(item) = item else { return };
        let (ItemKind::Global(d) | ItemKind::Player(d)) = &item.kind else {
            return;
        };
        if let Some(t) = &d.ty {
            let ty = self.resolve_type(t);
            if global {
                self.globals[i].ty = ty
            } else {
                self.players[i].ty = ty
            }
        }
    }

    /// Lowers a `const` on demand (with cycle detection).
    pub fn const_value(&mut self, ci: u16, span: Span) -> (ExprId, Type) {
        let (item, state) = self.consts[ci as usize];
        match state {
            ConstState::Done(e, t) => return (e, t),
            ConstState::Failed => return (self.b.null(), Type::ERROR),
            ConstState::InProgress => {
                self.err("E0311", "constant depends on itself", span);
                self.consts[ci as usize].1 = ConstState::Failed;
                return (self.b.null(), Type::ERROR);
            }
            ConstState::Pending => {}
        }
        self.consts[ci as usize].1 = ConstState::InProgress;
        let ItemKind::Const { ty, value, .. } = &self.ast.items[item].kind else {
            unreachable!()
        };
        let declared = ty.as_ref().map(|t| self.resolve_type(t));
        // Constants are lowered in an isolated, statement-free context.
        let saved_cond = std::mem::replace(&mut self.in_condition, true);
        let saved_scopes = self.take_scopes();
        let (e, t) = self.expr(*value, declared);
        self.put_scopes(saved_scopes);
        self.in_condition = saved_cond;
        let e = crate::opt::fold_expr(&mut self.b, e);
        if !crate::opt::is_constant(&self.b, e) {
            self.err(
                "E0312",
                "constant value must be computable at compile time",
                self.ast.expr(*value).span,
            )
            .with_help("use a `global` variable for values that depend on the game state");
        }
        let t = match declared {
            Some(d) => {
                if !d.accepts(t) {
                    let (ds, ts) = (self.ty_str(d), self.ty_str(t));
                    self.err(
                        "E0313",
                        format!("mismatched types: expected `{ds}`, found `{ts}`"),
                        self.ast.expr(*value).span,
                    );
                } else {
                    self.check_mixed(d, self.ast.expr(*value).span);
                }
                d
            }
            None => t,
        };
        self.consts[ci as usize].1 = ConstState::Done(e, t);
        (e, t)
    }

    // ------------------------------------------------------- subroutines

    /// Collects subroutine fns called (directly or through inline fns).
    pub(super) fn scan_calls_block(&self, b: &Block, out: &mut Vec<usize>, seen: &mut Vec<usize>) {
        for s in &b.stmts {
            self.scan_calls_stmt(s, out, seen);
        }
    }
    fn scan_calls_stmt(
        &self,
        s: &overrust_syntax::ast::Stmt,
        out: &mut Vec<usize>,
        seen: &mut Vec<usize>,
    ) {
        use overrust_syntax::ast::StmtKind as K;
        match &s.kind {
            K::Let { init: Some(e), .. } => self.scan_calls_expr(*e, out, seen),
            K::Assign { target, value, .. } => {
                self.scan_calls_expr(*target, out, seen);
                self.scan_calls_expr(*value, out, seen);
            }
            K::Expr(e) => self.scan_calls_expr(*e, out, seen),
            K::LetElse { init, els, .. } => {
                self.scan_calls_expr(*init, out, seen);
                self.scan_calls_block(els, out, seen);
            }
            K::If {
                cond, then, els, ..
            } => {
                self.scan_calls_expr(*cond, out, seen);
                self.scan_calls_block(then, out, seen);
                match els {
                    Some(Else::Block(b)) => self.scan_calls_block(b, out, seen),
                    Some(Else::If(s)) => self.scan_calls_stmt(s, out, seen),
                    None => {}
                }
            }
            K::While { cond, body } => {
                self.scan_calls_expr(*cond, out, seen);
                self.scan_calls_block(body, out, seen);
            }
            K::For {
                iter, step, body, ..
            } => {
                self.scan_calls_expr(*iter, out, seen);
                if let Some(s) = step {
                    self.scan_calls_expr(*s, out, seen);
                }
                self.scan_calls_block(body, out, seen);
            }
            K::Loop { body } | K::Block(body) => self.scan_calls_block(body, out, seen),
            K::Match { scrutinee, arms } => {
                self.scan_calls_expr(*scrutinee, out, seen);
                for a in arms {
                    self.scan_calls_block(&a.body, out, seen);
                }
            }
            K::Return(Some(e)) => self.scan_calls_expr(*e, out, seen),
            _ => {}
        }
    }
    pub(super) fn scan_calls_expr(
        &self,
        e: overrust_syntax::ast::ExprId,
        out: &mut Vec<usize>,
        seen: &mut Vec<usize>,
    ) {
        let ex = self.ast.expr(e);
        let visit = |fi: usize, out: &mut Vec<usize>, seen: &mut Vec<usize>| {
            let sub = self.fns[fi].sub.is_some();
            if sub {
                out.push(fi);
            }
            if !seen.contains(&fi) {
                seen.push(fi);
                // The caller evaluates the defaults, of a subroutine too.
                for d in self.fn_decl(fi).params.iter().filter_map(|p| p.default) {
                    self.scan_calls_expr(d, out, seen);
                }
                if !sub {
                    self.scan_calls_block(&self.fn_decl(fi).body, out, seen);
                }
            }
        };
        let visit_fn = |id: Ident, out: &mut Vec<usize>, seen: &mut Vec<usize>| {
            if let Some(ItemRef::Fn(fi)) = self.item(&id) {
                visit(*fi as usize, out, seen);
            }
        };
        match &ex.kind {
            ExprKind::Call { callee, args } => {
                match &self.ast.expr(*callee).kind {
                    ExprKind::Name(id) => visit_fn(*id, out, seen),
                    ExprKind::Path(segs) => {
                        if let Some(fi) = self.path_fn(segs) {
                            visit(fi, out, seen);
                        }
                    }
                    _ => {}
                }
                for a in args {
                    // `start_rule(foo)` passes a subroutine by name.
                    if let ExprKind::Name(id) = self.ast.expr(a.value).kind
                        && let Some(ItemRef::Fn(fi)) = self.item(&id)
                        && self.fns[*fi as usize].sub.is_some()
                    {
                        out.push(*fi as usize);
                    }
                    self.scan_calls_expr(a.value, out, seen);
                }
            }
            ExprKind::MethodCall { recv, method, args } => {
                visit_fn(*method, out, seen);
                self.scan_calls_expr(*recv, out, seen);
                for a in args {
                    self.scan_calls_expr(a.value, out, seen);
                }
            }
            ExprKind::Field { base, .. } => self.scan_calls_expr(*base, out, seen),
            ExprKind::Index { base, index } => {
                self.scan_calls_expr(*base, out, seen);
                self.scan_calls_expr(*index, out, seen);
            }
            ExprKind::Unary { expr, .. }
            | ExprKind::Paren(expr)
            | ExprKind::Cast { expr, .. }
            | ExprKind::Try(expr) => self.scan_calls_expr(*expr, out, seen),
            ExprKind::Binary { lhs, rhs, .. }
            | ExprKind::Range {
                lo: lhs, hi: rhs, ..
            } => {
                self.scan_calls_expr(*lhs, out, seen);
                self.scan_calls_expr(*rhs, out, seen);
            }
            ExprKind::Array(xs) => {
                for &x in xs {
                    self.scan_calls_expr(x, out, seen);
                }
            }
            ExprKind::If {
                cond, then, els, ..
            } => {
                self.scan_calls_expr(*cond, out, seen);
                self.scan_calls_expr(*then, out, seen);
                self.scan_calls_expr(*els, out, seen);
            }
            ExprKind::Match { scrutinee, arms } => {
                self.scan_calls_expr(*scrutinee, out, seen);
                for a in arms {
                    for &p in &a.patterns {
                        self.scan_calls_expr(p, out, seen);
                    }
                    self.scan_calls_expr(a.value, out, seen);
                }
            }
            ExprKind::Lambda { body, .. } => self.scan_calls_expr(*body, out, seen),
            ExprKind::Macro { args, .. } => {
                for a in args {
                    self.scan_calls_expr(a.value, out, seen);
                }
            }
            _ => {}
        }
    }

    // --------------------------------------------------------------- rules

    pub fn event_alias(name: &str) -> &str {
        EVENT_ALIASES
            .iter()
            .find(|(alias, _)| *alias == name)
            .map_or(name, |(_, ev)| ev)
    }

    fn event_id(&self, r: &RuleDecl) -> Option<EventId> {
        match &r.event {
            None => self.cat.event_by_ident("ongoing_global"),
            Some(ev) => self
                .cat
                .event_by_ident(Self::event_alias(self.name(ev.name.sym))),
        }
    }

    fn rule_context(&self, r: &RuleDecl) -> Context {
        match self.event_id(r) {
            Some(e) if self.cat.event(e).player => Context::Player,
            _ => Context::Global,
        }
    }

    /// Whether `r` runs on `left`. The game drops every write to the
    /// leaver's player variables there, and each reads 0 (in game,
    /// 2026-12-13, facts pastes P8 and P9): such a rule's locals are
    /// global variables.
    fn is_left(&self, r: &RuleDecl) -> bool {
        self.event_id(r)
            .is_some_and(|e| self.cat.event(e).ident == LEFT_EVENT)
    }

    /// W0113: the leaver's own player variable `id`, used in a `left` rule
    /// on the player `pl`. Said once for each variable in a rule.
    pub(crate) fn warn_left_var(&mut self, pl: ExprId, id: Ident) {
        let left = self.left_owners.last().is_some_and(|l| l.0 == self.owner);
        let leaver = matches!(self.b.get(pl), Expr::Value(f, a)
            if *f == self.sp.event_player && a.is_empty());
        if !left || !leaver || !self.left_vars.insert((self.owner, id.sym)) {
            return;
        }
        let n = self.name(id.sym).to_string();
        self.warn("W0113", crate::leftcheck::message(&n), id.span)
            .with_note(crate::leftcheck::LEAVER_NOTE)
            .with_help(crate::leftcheck::LEAVER_HELP);
    }

    /// Where subroutine `fi` keeps its locals, parameters and results.
    pub(crate) fn sub_scope(&self, fi: usize) -> VarScope {
        let f = &self.fns[fi];
        if f.ctx == Context::Global || f.left_code {
            VarScope::Global
        } else {
            VarScope::Player
        }
    }

    /// Event filter argument: matches an identifier or path's last segment
    /// against the variants of `enum_name` (case-insensitive, `_` ignored).
    fn event_filter(&mut self, arg: &Arg, enums: &[&str]) -> Option<String> {
        let e = self.ast.expr(arg.value);
        let raw = match &e.kind {
            ExprKind::Name(id) => self.name(id.sym).to_string(),
            ExprKind::Path(segs) => self.name(segs.last()?.sym).to_string(),
            ExprKind::Call { callee, args } if args.len() == 1 => {
                // slot(3)
                let ExprKind::Name(id) = self.ast.expr(*callee).kind else {
                    return None;
                };
                let ExprKind::Num(n) = self.ast.expr(args[0].value).kind else {
                    return None;
                };
                if self.name(id.sym) != "slot" {
                    return None;
                }
                format!("slot{}", n as i64)
            }
            _ => return None,
        };
        let norm = |s: &str| {
            s.chars()
                .filter(|c| *c != '_' && *c != ' ')
                .flat_map(char::to_lowercase)
                .collect::<String>()
        };
        let want = norm(&raw);
        for en in enums {
            let Some(eid) = self.cat.enum_by_name(en) else {
                continue;
            };
            for v in &self.cat.enum_(eid).variants {
                if norm(v.ident) == want || norm(v.wname) == want {
                    return Some(v.wname.to_string());
                }
            }
        }
        None
    }

    fn rule_header(&mut self, r: &RuleDecl, span: Span) -> Option<EventHeader> {
        let Some(eid) = self.event_id(r) else {
            let ev = r.event.as_ref().unwrap();
            let n = self.name(ev.name.sym).to_string();
            let cands: Vec<&str> = (self.cat.events.iter().map(|e| e.ident))
                .chain(EVENT_ALIASES.iter().map(|(a, _)| *a))
                .collect();
            let s = suggest(&n, cands);
            let d = self.err("E0320", format!("unknown event `{n}`"), ev.name.span);
            if let Some(s) = s {
                d.did_you_mean(s);
            }
            return None;
        };
        let ev = self.cat.event(eid);
        if ev.ident == "subroutine" {
            self.err(
                "E0321",
                "use `#[subroutine] fn name() { ... }` to declare a subroutine",
                span,
            );
            return None;
        }
        if !ev.player {
            if let Some(spec) = &r.event
                && !spec.args.is_empty()
            {
                self.err(
                    "E0322",
                    format!("event `{}` takes no filters", ev.ident),
                    spec.span,
                );
            }
            return Some(EventHeader::Global(eid));
        }
        let mut team = "All".to_string();
        let mut player = "All".to_string();
        if let Some(spec) = &r.event {
            for (i, a) in spec.args.iter().enumerate() {
                let key = a.name.map(|n| self.name(n.sym).to_string());
                let is_team = match key.as_deref() {
                    Some("team") => true,
                    Some("player") | Some("hero") | Some("slot") => false,
                    Some(other) => {
                        let other = other.to_string();
                        self.err(
                            "E0323",
                            format!("unknown event filter `{other}`"),
                            a.name.unwrap().span,
                        )
                        .with_help("event filters are `team` and `player` (a slot or hero)");
                        continue;
                    }
                    None => i == 0,
                };
                let sp = self.ast.expr(a.value).span;
                if is_team {
                    match self.event_filter(a, &["EventTeam"]) {
                        Some(t) => team = t,
                        None => {
                            self.err("E0324", "invalid team filter", sp)
                                .with_help("expected `all`, `team1` or `team2`");
                        }
                    }
                } else {
                    match self.event_filter(a, &["PlayerSlot", "Hero"]) {
                        Some(p) => player = p,
                        None => {
                            self.err("E0325", "invalid player filter", sp).with_help("expected `all`, `slot0`..`slot11`, `slot(n)` or a hero such as `Ana`");
                        }
                    }
                }
            }
        }
        Some(EventHeader::Player {
            event: eid,
            team: team.into(),
            player: player.into(),
        })
    }

    fn lower_rules(&mut self) {
        let ast = self.ast;
        for (i, item) in ast.items.iter().enumerate() {
            let ItemKind::Rule(r) = &item.kind else {
                continue;
            };
            self.cur_item = Some(i);
            let Some(header) = self.rule_header(r, item.span) else {
                continue;
            };
            let ctx = if matches!(header, EventHeader::Player { .. }) {
                Context::Player
            } else {
                Context::Global
            };
            let name = match &r.name {
                Some((n, sp)) => {
                    if n.chars().count() > MAX_RULE_NAME_LEN {
                        self.err(
                            "E0326",
                            format!("rule name is longer than {MAX_RULE_NAME_LEN} characters"),
                            *sp,
                        );
                    }
                    n.clone()
                }
                None => {
                    let suffix = ast.expanded.get(&i).map_or("", |e| e.suffix.as_str());
                    format!("{}{suffix}", self.default_rule_name(item.span, i))
                }
            };
            // A dependency's rules say whose they are in the game.
            let name = match self.ast.packages.of(item.span) {
                0 => name,
                p => format!("{}: {name}", self.ast.packages.names[usize::from(p)]),
            };
            self.begin_body(ctx);
            if self.is_left(r) {
                self.local_scope = VarScope::Global;
                self.apart = true;
                self.root = callers::root::LEFT;
                let at = r.event.as_ref().map_or(item.span, |e| e.name.span);
                self.left_owners.push((self.owner, at));
            }
            self.owners
                .insert(self.owner, (format!("rule \"{name}\""), item.span));
            self.in_subroutine = false;
            self.rule_event = match &header {
                EventHeader::Player { event, .. } => Some(*event),
                EventHeader::Global(e) => Some(*e),
                EventHeader::Subroutine(_) => None,
            };
            let conditions = match r.cond {
                Some(c) => {
                    let conds = self.lower_conditions(c);
                    self.check_bare_conditions(&conds, self.span_of(c));
                    conds
                }
                None => Vec::new(),
            };
            self.block(&r.body);
            let actions = self.end_body();
            let disabled = item.attr(self.sym.disabled).is_some();
            self.rules.push(Rule {
                name,
                event: header,
                conditions,
                actions,
                disabled,
                origin: Some(item.span),
            });
        }
        self.cur_item = None;
    }

    fn default_rule_name(&self, span: Span, _i: usize) -> String {
        match self.sm.lookup(span.lo) {
            Some(f) => {
                let file = self.sm.file(f);
                let (line, _) = file.line_col(span.lo - file.base);
                let base = file.name.rsplit(['/', '\\']).next().unwrap_or(&file.name);
                format!("{base}:{}", line + 1)
            }
            None => "rule".to_string(),
        }
    }

    fn lower_conditions(&mut self, c: overrust_syntax::ast::ExprId) -> Vec<ExprId> {
        // Split top-level `&&` into separate Workshop conditions.
        let mut parts = Vec::new();
        let mut stack = vec![c];
        while let Some(e) = stack.pop() {
            match self.ast.expr(e).kind {
                ExprKind::Binary {
                    op: BinOp::And,
                    lhs,
                    rhs,
                } => {
                    stack.push(rhs);
                    stack.push(lhs);
                }
                ExprKind::Paren(inner)
                    if matches!(
                        self.ast.expr(inner).kind,
                        ExprKind::Binary { op: BinOp::And, .. }
                    ) =>
                {
                    stack.push(inner)
                }
                _ => parts.push(e),
            }
        }
        self.in_condition = true;
        let mut out = Vec::new();
        for p in parts {
            let (e, t) = self.expr(p, Some(Type::BOOL));
            self.expect_bool(t, self.ast.expr(p).span);
            out.push(e);
        }
        self.in_condition = false;
        out
    }

    /// Whether a bare player variable has a player to read: in a player
    /// rule, or a subroutine run with one. The copy the initial values of
    /// globals run has none, unless a `left` rule runs it too (its leaver
    /// is one): there it is E0407, as in a global rule. (A test reads the
    /// variables of no player, 0, as before.)
    pub(crate) fn has_player(&self, name: Sym, span: Span) -> bool {
        if self.ctx != Context::Player {
            return false;
        }
        let Some(fi) = self.cur_sub else { return true };
        let f = &self.fns[fi];
        if f.for_init {
            return false;
        }
        // An initial value may reach this copy after its body is lowered
        // (a `left` rule made it first): checked once all are lowered.
        if (f.copy_of.is_some() || f.left_code) && !f.for_test {
            self.player_reads
                .borrow_mut()
                .entry(fi)
                .or_insert((name, span));
        }
        true
    }

    /// E0407 for each copy an initial value runs that reads a bare player
    /// variable: there is no player there ([`Self::has_player`]).
    fn no_player_in_init_copies(&mut self) {
        let mut reads: Vec<(usize, (Sym, Span))> = self.player_reads.take().into_iter().collect();
        reads.sort_unstable_by_key(|&(fi, _)| fi);
        for (fi, (sym, span)) in reads {
            if !self.fns[fi].for_init {
                continue;
            }
            let n = self.name(sym).to_string();
            self.err(
                "E0407",
                format!("player variable `{n}` used without a player"),
                span,
            )
            .with_note(
                "the initial value of a global runs this subroutine, where there is no player",
            )
            .with_help(format!("write `some_player.{n}`"));
        }
    }

    /// Binds `name` to the value `e`, declared as `ty`.
    pub fn bind_value(&mut self, name: Ident, e: ExprId, ty: Type, inline: bool) {
        self.bind_at(name, Binding::Value(e, ty), inline);
    }

    pub fn expect_bool(&mut self, t: Type, span: Span) {
        if !Type::BOOL.accepts(t) {
            let ts = self.ty_str(t);
            self.err("E0327", format!("expected `Bool`, found `{ts}`"), span)
                .with_help("compare explicitly, e.g. `x != 0`");
        }
    }

    /// Generates initialisation rules for `global x = ...` / `player x = ...`.
    fn lower_inits(&mut self) {
        let ast = self.ast;
        for global in [true, false] {
            let ctx = if global {
                Context::Global
            } else {
                Context::Player
            };
            self.begin_body(ctx);
            if global {
                self.root = callers::root::ASIDE;
                self.apart = true;
            }
            let mut any = false;
            for (at, item) in ast.items.iter().enumerate() {
                self.cur_item = Some(at);
                let d = match (&item.kind, global) {
                    (ItemKind::Global(d), true) | (ItemKind::Player(d), false) => d,
                    _ => continue,
                };
                if self.account {
                    self.init_spans.push(item.span);
                    self.cur_src = self.origin_at(item.span);
                }
                let Some(init) = d.init else {
                    // A packed struct variable is an array from the start.
                    if let Some(ItemRef::StructVar(k)) = self.item(&d.name).copied() {
                        any |= self.init_packed_zero(k);
                    }
                    continue;
                };
                let Some(r) = self.item(&d.name).copied() else {
                    continue;
                };
                self.item_at = Some(self.ast.expr(init).span);
                let (vi, ty) = match r {
                    ItemRef::Global(i) => {
                        (self.globals[i as usize].idx, self.globals[i as usize].ty)
                    }
                    ItemRef::Player(i) => {
                        (self.players[i as usize].idx, self.players[i as usize].ty)
                    }
                    ItemRef::StructVar(k) => {
                        any |= self.init_struct_var(k, init);
                        continue;
                    }
                    _ => continue,
                };
                let (v, vt) = self.expr(init, Some(ty));
                self.check_assign(ty, vt, self.ast.expr(init).span);
                if ty.is_any() && !vt.is_any() {
                    // Infer the variable's type from its initialiser.
                    match r {
                        ItemRef::Global(i) if d.ty.is_none() => self.globals[i as usize].ty = vt,
                        ItemRef::Player(i) if d.ty.is_none() => self.players[i as usize].ty = vt,
                        _ => {}
                    }
                }
                // Variables start at 0, making a zero initialiser
                // redundant: globals (verified in game, check A2) and the
                // variables of a player who joins (check P1).
                if matches!(self.b.get(v), Expr::Num(n) if *n == 0.0) {
                    continue;
                }
                any = true;
                let s = if global {
                    let r = self.b.add(Expr::VarRef(VarScope::Global, vi));
                    action(self.sp.set_global_var, &[r, v])
                } else {
                    let ep = self.b.value0(self.sp.event_player);
                    let r = self.b.add(Expr::VarRef(VarScope::Player, vi));
                    action(self.sp.set_player_var, &[ep, r, v])
                };
                self.emit(s);
            }
            self.cur_src = Src::NONE;
            self.item_at = None;
            self.cur_item = None;
            let actions = self.end_body();
            if any {
                let rule = self.init_rule(global, actions);
                self.rules.push(rule);
            }
        }
    }

    /// The generated rule of the globals' or the players' initial values.
    pub(crate) fn init_rule(&self, global: bool, actions: Vec<Stmt>) -> Rule {
        let all = "All";
        let event = if global {
            EventHeader::Global(self.cat.event_by_ident("ongoing_global").unwrap())
        } else {
            // Player Joined Match, listed after the globals' initialiser and
            // before every rule of the program: an Ongoing - Each Player rule
            // ran after a Player Joined Match rule and wiped what it set.
            // This runs before the player's own rules, for the host at the
            // start and for a dummy bot alike (sitting 2026-12-06, row 2j: D4
            // and D9). Ongoing - Global rules make their first pass before
            // any player is in the match, so it reads the globals'
            // initialised values (request s1-init-order).
            EventHeader::Player {
                event: self.cat.event_by_ident("player_joined_match").unwrap(),
                team: all.into(),
                player: all.into(),
            }
        };
        Rule {
            name: if global { INIT_GLOBALS } else { INIT_PLAYERS }.into(),
            event,
            conditions: Vec::new(),
            actions,
            disabled: false,
            origin: None,
        }
    }

    pub fn check_assign(&mut self, expected: Type, actual: Type, span: Span) -> bool {
        if expected.accepts(actual) {
            return self.check_mixed(expected, span);
        }
        let lost = self.vector_sums.contains(&span);
        let (es, as_) = (self.ty_str(expected), self.ty_str(actual));
        let d = self.err(
            "E0313",
            format!("mismatched types: expected `{es}`, found `{as_}`"),
            span,
        );
        if let Some(h) = option::unwrap_help(expected, actual) {
            d.help.push(h.into());
        }
        if expected == Type::VECTOR && lost {
            d.notes.push("a vector plus or minus a number is a number in the game, with the vector counted as 0 (measured in game, 2026-12-13)".into());
            d.help
                .push("add a vector instead: `v + vector(1, 1, 1)`".into());
        }
        false
    }
}

/// The generated rules of the variables' initial values.
pub(crate) const INIT_GLOBALS: &str = crate::tables::INIT_RULE;
pub(crate) const INIT_PLAYERS: &str = "OverRust: initialize player variables";

/// Inlined calls beyond which a program stops being lowered: functions
/// that each call the next twice double the work per level, and so many
/// inlined bodies could not fit in the Workshop's element limit anyway.
pub const MAX_INLINED: u32 = 100_000;

pub fn action(id: overrust_catalog::ActionId, args: &[ExprId]) -> Stmt {
    Stmt::Action {
        id,
        args: args.into(),
        disabled: false,
        comment: None,
        src: Src::NONE,
    }
}
