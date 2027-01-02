//! The OverRust compiler.
//!
//! Pipeline: parse (all modules) → lower (resolve + type check + IR) →
//! optimise → allocate variables → count elements → emit Workshop text.

pub mod account;
pub mod alloc;
pub mod analysis;
mod autosub;
mod boolheld;
mod boolvars;
pub mod condorder;
mod constforms;
mod control;
pub mod debuginfo;
mod debugwrites;
pub mod decompile;
pub mod defaults;
mod demorgan;
pub mod experimental;
pub mod goal;
mod groups;
mod hoist;
pub mod index;
mod late;
mod leftcheck;
pub mod lower;
mod names;
mod nulldestroy;
mod numvars;
pub mod opt;
mod outline;
pub mod overpy;
pub mod packages;
mod packstrings;
pub mod passes;
pub mod po;
pub mod refused;
/// Research aid (the `size_work` example): not the compiler's path, and
/// built only with the `research` feature.
#[cfg(feature = "research")]
pub mod research;
mod scoped;
pub mod serverload;
pub mod settings;
use scoped::joined;
mod skipif;
pub mod srcmap;
pub mod stdcosts;
pub mod stdlib;
mod stitch;
pub mod strmerge;
mod substitute;
mod tables;
mod temps;
pub mod types;
mod unique;
mod unnest;
mod untested;
pub use untested::mode_differs;
pub mod viewer;

use overrust_syntax::ast::{Ast, ExprKind, ItemKind};
use overrust_syntax::{Diagnostic, Diagnostics, FileId, Interner, SourceMap, Span, parser};
use overrust_workshop::count::{Counter, Counts, ELEMENT_LIMIT, count};
use overrust_workshop::emit::emit_checked;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::{ConditionModel, Profile, envelope};
use overrust_workshop::{EmitOptions, Origin, Src};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub optimize: bool,
    pub emit: EmitOptions,
    /// Optimisations relying on unverified game behaviour (all off by default).
    pub experimental: experimental::Experimental,
    /// Output that other Workshop tools also read (WrightKit, for one):
    /// every block's `End` is written, and `emit.portable` is set.
    pub portable: bool,
    /// How to trade elements against work (`--goal`).
    pub goal: goal::Goal,
    /// Worlds profile-guided decisions must pay in (`--scenario`); empty:
    /// the default set.
    pub scenarios: ScenarioSet,
    /// The `#[test]` function (by its index in [`Compilation::tests`]) to
    /// compile into a final rule; `None`: tests are left out.
    pub test: Option<usize>,
    /// What `element_count!()` reads: in a test's build, the count of the
    /// mode as `compile` gives it, so the test sees the number the game
    /// will (`overrust test` sets it). `None`: this build's own count.
    pub mode_elements: Option<u32>,
    /// The default passes that run when `optimize` is set (`--no-opt=NAME`
    /// turns one off).
    pub passes: passes::Passes,
    /// Which static-analysis findings to report.
    pub analysis: analysis::Level,
    /// The work a rule may do between two waits before W0602.
    pub tick_budget: f64,
    /// Also run the program in simulated games for the analysis
    /// (`analyze --simulate`: W0650-W0654).
    pub simulate: Option<overrust_workshop::analysis::Simulate>,
    /// Measure each rule's heaviest stretch of work between waits
    /// (`Compilation::analysis`), as `analyze` lists them.
    pub stretches: bool,
    /// Build [`Compilation::debug`] (the debugger's view of variables).
    pub debug_info: bool,
    /// Build of [`Compilation::debug`] only what tells apart the places a
    /// shared statement runs for (`shared`, `in_place`). Unlike
    /// [`Self::debug_info`], a test's build stays as it is without.
    pub places: bool,
    /// Gives every local a Workshop variable of its own, with no sharing
    /// between locals or rules. A testing aid: a program must behave the
    /// same either way, which checks the live ranges slot sharing relies
    /// on. It can run out of variables where sharing would not.
    pub isolate_locals: bool,
    /// Prices of the work classes measured in game (`cost --prices`;
    /// `sim::prices`). Profile-guided decisions (`hoist`, `outline`,
    /// `condition-order`) keep their fixed weights (`VALUE_WEIGHT`) for
    /// now: nothing reads this yet, so the default output is unchanged. A
    /// later change can price their decisions with it.
    pub prices: Option<&'static overrust_workshop::sim::prices::Prices>,
    /// The table `tr!` translates with (`--translation FILE.po`); `None`:
    /// every `tr!` writes its source text, as `format!` does.
    pub translation: Option<&'static po::Translation>,
    /// The tables `tr!` chooses among for each player at run time
    /// (`--per-player-language`); `translation` is then `None`.
    pub per_player: Option<&'static viewer::PerPlayer>,
    /// OverPy's `__script__` macros run, with Node.js
    /// (`--allow-scripts`); otherwise they are refused.
    pub allow_scripts: bool,
    /// OverPy's `#!postCompileHook` runs over the output, with Node.js
    /// (`--allow-hooks`); otherwise it is refused.
    pub allow_hooks: bool,
    /// Records what `overrust stats --by-function` needs ([`Compilation::account`]);
    /// nothing it records changes the output.
    pub account: bool,
    /// A build only looked at, never given out (`explain`'s baselines, the
    /// editor's unoptimised costs, `simulate --no-opt`): what the game
    /// refuses at import (E0506, E0507) is not checked, as in a test's
    /// build. `compile --no-opt` is checked: its output can be pasted.
    pub unshipped: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            optimize: true,
            emit: EmitOptions::default(),
            experimental: experimental::Experimental::default(),
            portable: false,
            goal: goal::Goal::default(),
            scenarios: ScenarioSet::default(),
            test: None,
            mode_elements: None,
            passes: passes::Passes::default(),
            analysis: analysis::Level::default(),
            tick_budget: overrust_workshop::analysis::DEFAULT_TICK_BUDGET,
            simulate: None,
            stretches: false,
            debug_info: false,
            places: false,
            isolate_locals: false,
            prices: None,
            translation: None,
            per_player: None,
            allow_scripts: false,
            allow_hooks: false,
            account: false,
            unshipped: false,
        }
    }
}

/// Loads module files (`mod foo;` → `foo.ovr` next to the parent file),
/// and says which packages the program depends on.
pub trait FileLoader {
    fn load(&self, path: &Path) -> std::io::Result<String>;

    /// The program's dependencies, resolved: none unless the program has a
    /// manifest. The standard library is not listed; it is built in.
    fn packages(&self) -> Vec<PackageInfo> {
        Vec::new()
    }

    /// The names of the packages the program's own code may use.
    fn root_deps(&self) -> Vec<String> {
        Vec::new()
    }
}

/// A resolved dependency: its name in the program, the file its items
/// start from, and the names of the packages it may use itself.
#[derive(Clone, Debug)]
pub struct PackageInfo {
    pub name: String,
    pub entry: PathBuf,
    pub deps: Vec<String>,
}

/// Finds the dependencies of the program whose root file is the given path:
/// its packages and the names its own code may use. The command-line tool
/// supplies it to the editor and debugger servers, which do not resolve
/// packages themselves.
pub type PackageSource =
    std::sync::Arc<dyn Fn(&Path) -> Result<(Vec<PackageInfo>, Vec<String>), String> + Send + Sync>;

/// The stack size for threads that compile or simulate. The parser, the
/// lowering and the simulator recurse over expressions, so a pathological
/// program (a chain of 10,000 `||`) needs far more than the 1 MiB main
/// thread of Windows. The memory is reserved, not used, until it is needed.
pub const STACK_SIZE: usize = 512 << 20;

/// The name of the file on disk that `path` reaches only by ignoring case
/// (`helper.ovr` for `Helper.ovr`), if there is one and no exact match.
fn case_mismatch(path: &Path) -> Option<String> {
    let want = path.file_name()?.to_str()?;
    let dir = match path.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    let mut other = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str() else { continue };
        if name == want {
            return None;
        }
        if name.eq_ignore_ascii_case(want) {
            other = Some(name.to_string());
        }
    }
    other
}

pub struct FsLoader;

/// The text of a source file. Where it is not UTF-8 the error names the line.
pub fn source_text(path: &std::path::Path) -> std::io::Result<String> {
    use std::io::{Error, ErrorKind::InvalidData};
    String::from_utf8(std::fs::read(path)?).map_err(|e| {
        let before = &e.as_bytes()[..e.utf8_error().valid_up_to()];
        let line = 1 + before.iter().filter(|&&b| b == b'\n').count();
        Error::new(
            InvalidData,
            format!("line {line} is not UTF-8 text; save the file as UTF-8"),
        )
    })
}

impl FileLoader for FsLoader {
    fn load(&self, path: &Path) -> std::io::Result<String> {
        source_text(path)
    }
}

/// In-memory loader for tests, the language server and the browser.
#[derive(Default)]
pub struct MemLoader {
    pub files: Vec<(PathBuf, String)>,
    /// Dependencies, as [`FileLoader::packages`] gives them.
    pub packages: Vec<PackageInfo>,
    /// The packages the program's own code may use.
    pub root_deps: Vec<String>,
}

impl FileLoader for MemLoader {
    fn load(&self, path: &Path) -> std::io::Result<String> {
        self.files
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, s)| s.clone())
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "not found"))
    }

    fn packages(&self) -> Vec<PackageInfo> {
        self.packages.clone()
    }

    fn root_deps(&self) -> Vec<String> {
        self.root_deps.clone()
    }
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Timings {
    pub parse: Duration,
    pub lower: Duration,
    pub optimize: Duration,
    pub alloc: Duration,
    pub emit: Duration,
}

pub struct Compilation {
    /// Workshop text, present when compilation succeeded.
    pub output: Option<String>,
    pub diags: Diagnostics,
    pub counts: Counts,
    pub alloc: alloc::AllocStats,
    pub timings: Timings,
    /// The most expensive rules by element count, heaviest first (at most 10).
    pub heaviest: Vec<(String, u32)>,
    /// Every rule's estimated size in the game's KB, largest first
    /// (`overrust_workshop::rule_size::by_rule`; provisional).
    pub rule_sizes: Vec<(String, f64)>,
    /// Names of the experimental optimisations that were enabled.
    pub experimental: Vec<&'static str>,
    /// For each emitted rule, in order: its name and the source item it
    /// came from (`None` for generated rules).
    pub rules: Vec<(String, Option<Span>)>,
    /// Source map: each line of `output` (0-based) that holds an action
    /// with a known origin, and that origin, in output order. Empty for
    /// OverPy input.
    pub lines: Vec<(u32, Src)>,
    /// The origins `lines` refers to (see [`overrust_workshop::Origin`]).
    pub origins: Vec<Origin>,
    /// The program's `#[test]` functions in source order.
    pub tests: Vec<lower::TestInfo>,
    /// What the static analysis looked at.
    pub analysis: analysis::Summary,
    /// Names in scope and where their values are, with
    /// [`Options::debug_info`] (or a part of it: [`Options::places`]).
    pub debug: Option<debuginfo::DebugInfo>,
    /// What each package costs, the program first; empty for a program
    /// without dependencies.
    pub packages: Vec<PackageCost>,
    /// What the accounting needs, with [`Options::account`].
    pub account: Option<account::Data>,
}

/// What one package of a program costs in the Workshop: the rules it
/// declares and their elements, and the variables it declares. Functions
/// are inlined, so their elements count in the rules that call them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PackageCost {
    /// `""` for the program itself, else the package's name (`kit`,
    /// `std::timer`).
    pub name: String,
    pub rules: u32,
    pub elements: u32,
    pub globals: u32,
    pub players: u32,
}

/// The cost of each package, from the emitted rules (by the item each
/// came from) and the declared variables (by where each is declared).
/// Generated rules count for the program.
fn package_costs(
    prog: &overrust_workshop::Program,
    lowered: &lower::Lowered,
    ast: &Ast,
) -> Vec<PackageCost> {
    let pk = &ast.packages;
    if !pk.any() {
        return Vec::new();
    }
    let mut out: Vec<PackageCost> = pk
        .names
        .iter()
        .map(|n| PackageCost {
            name: n.clone(),
            ..Default::default()
        })
        .collect();
    let counter = Counter::new(prog);
    for r in &prog.rules {
        let p = r.origin.map_or(0, |s| usize::from(pk.of(s)));
        out[p].rules += 1;
        out[p].elements = out[p].elements.saturating_add(counter.rule(r).elements);
    }
    let mut seen = std::collections::HashSet::new();
    for g in &lowered.globals {
        if seen.insert((0, g.idx.0)) {
            out[usize::from(pk.of(g.span))].globals += 1;
        }
    }
    for v in &lowered.players {
        if seen.insert((1, v.idx.0)) {
            out[usize::from(pk.of(v.span))].players += 1;
        }
    }
    out
}

const HEAVIEST: usize = 10;

/// Simulated ticks (5 seconds) profiled to price hoisting and outlining.
const PROFILE_TICKS: u32 = 313;

/// Variable index used by `element_count!()` until the count is known. It
/// is a variable read (never folded) with the same element cost as a
/// number literal, so substituting the count does not change the count.
pub const ELEMENT_COUNT_PLACEHOLDER: u16 = u16::MAX;

fn fill_element_count(prog: &mut overrust_workshop::Program, n: u32) {
    for e in prog.exprs.iter_mut() {
        if matches!(e, overrust_workshop::Expr::Global(v) if v.0 == ELEMENT_COUNT_PLACEHOLDER) {
            *e = overrust_workshop::Expr::Num(f64::from(n));
        }
    }
}

/// W0503: a rule whose size, as the game measures it, may reach its limit
/// (see `overrust_workshop::rule_size`; the model is provisional, so the
/// warning fires on an upper bound, well before the game refuses).
fn check_rule_sizes(
    prog: &overrust_workshop::Program,
    allows: &[analysis::Allow],
    diags: &mut Diagnostics,
) {
    use overrust_workshop::rule_size::{
        RULE_LIMIT_KB, Shape, WARNING_CODE, estimate_kb, may_exceed_limit,
    };
    for r in &prog.rules {
        let c = Shape::of(prog, r);
        if !may_exceed_limit(&c) {
            continue;
        }
        // `#[allow(W0503)]` on the rule: its size was read in game.
        let allowed = allows.iter().any(|&(sp, code)| {
            code == WARNING_CODE && r.origin.is_some_and(|o| sp.lo <= o.lo && o.lo < sp.hi)
        });
        if allowed {
            continue;
        }
        diags.push(
            Diagnostic::warning(
                WARNING_CODE,
                format!(
                    "rule \"{}\" is near or over the game's size limit of {RULE_LIMIT_KB} KB per rule (estimate {:.0} KB, fitted to in-game readings and provisional)",
                    r.name,
                    estimate_kb(&c),
                ),
                r.origin.unwrap_or(Span::DUMMY),
            )
            .with_help("the game refuses a rule of 98 KB or more on import (\"CUSTOM GAME SETTINGS TOO LARGE\"); split it into several rules or subroutines. A rule read in game can carry `#[allow(W0503)]`. The estimate can be up to 15% low for a rule made mostly of global or player variable reads, comments or subroutine calls"),
        );
    }
}

fn heaviest_rules(prog: &overrust_workshop::Program) -> Vec<(String, u32)> {
    let counter = Counter::new(prog);
    let mut v: Vec<(String, u32)> = prog
        .rules
        .iter()
        .map(|r| (r.name.to_string(), counter.rule(r).elements))
        .collect();
    v.sort_by_key(|a| std::cmp::Reverse(a.1));
    v.truncate(HEAVIEST);
    v
}

/// What the language server needs from a program: diagnostics from
/// parsing and checking, the syntax tree and every name resolution.
pub struct Analysis {
    pub diags: Diagnostics,
    pub ast: Ast,
    pub interner: Interner,
    pub index: index::Index,
}

/// Parses and checks the program whose root file is in `sm`, without
/// optimising or emitting. Names are resolved even when the source has
/// syntax errors, so hover and go-to-definition keep working while typing;
/// checking diagnostics are kept only for a program that parses, since an
/// incomplete tree would produce spurious ones.
pub fn analyze(sm: &mut SourceMap, root: FileId, loader: &dyn FileLoader) -> Analysis {
    let mut diags = Diagnostics::new();
    let mut interner = Interner::new();
    let mut ast = Ast::default();
    parse_all(sm, root, loader, &mut ast, &mut interner, &mut diags, false);
    let mut check = Diagnostics::new();
    let (_, index) = lower::lower_indexed(&ast, &mut interner, sm, &mut check);
    if !diags.has_errors() {
        diags.extend(check);
    }
    diags.dedup();
    Analysis {
        diags,
        ast,
        interner,
        index,
    }
}

/// Compiles the program whose root file is already in `sm`.
pub fn compile(
    sm: &mut SourceMap,
    root: FileId,
    loader: &dyn FileLoader,
    opts: Options,
) -> Compilation {
    compile_full(sm, root, loader, opts, false).0
}

/// The final IR of a compilation, the packages its rules come from, and
/// which of its variable slots (globals, players) hold a variable the
/// source declares.
type Kept = (overrust_workshop::Program, Vec<u16>, [Vec<bool>; 2]);

/// Folds the lowered program, and takes locals away, as `opts` say.
fn folded(l: &mut lower::Lowered, opts: &Options) {
    if opts.optimize && opts.passes.fold() {
        let experimental = opts.experimental.with_passes(opts.passes);
        opt::optimize(&mut l.b, &mut l.rules, experimental);
    }
    temps::locals(l, opts);
}

/// [`compile`], and with `keep` the final IR it emitted, when it
/// succeeded.
fn compile_full(
    sm: &mut SourceMap,
    root: FileId,
    loader: &dyn FileLoader,
    opts: Options,
    keep: bool,
) -> (Compilation, Option<Kept>) {
    let mut diags = Diagnostics::new();
    let mut timings = Timings::default();
    let mut int = Interner::new();
    let mut ast = Ast::default();

    let t = Instant::now();
    let plain = opts.test.is_none();
    let mode = parse_all(sm, root, loader, &mut ast, &mut int, &mut diags, plain);
    timings.parse = t.elapsed();
    let fail = |mut diags: Diagnostics, timings| {
        diags.dedup();
        Compilation {
            output: None,
            diags,
            counts: Counts::default(),
            alloc: Default::default(),
            timings,
            heaviest: Vec::new(),
            rule_sizes: Vec::new(),
            experimental: opts.experimental.enabled(),
            rules: Vec::new(),
            lines: Vec::new(),
            origins: Vec::new(),
            tests: Vec::new(),
            analysis: analysis::Summary::default(),
            debug: None,
            packages: Vec::new(),
            account: None,
        }
    };
    if diags.has_errors() {
        return (fail(diags, timings), None);
    }

    let t = Instant::now();
    let tests = lower::tests(&ast, &mut int);
    let with = lower::With {
        test: opts.test,
        debug_info: opts.debug_info,
        packed_all: opts.experimental.packed_structs,
        translation: opts.translation,
        per_player: opts.per_player,
        account: opts.account,
        roomy: opts.test.is_some() && !opts.debug_info,
        auto_subs: lower::AutoSubs::default(),
    };
    // The mode never sees its tests; they are checked on their own.
    let mut tests_said = None;
    let (ast, tested) = match mode {
        Some(mode) => (mode, Some(ast)),
        None => (ast, None),
    };
    if let Some(tested) = tested {
        let mut said = diags.clone();
        // Checked for errors only. Whether a test fits in what the mode
        // leaves is judged when it runs (`stitch`), so what only tests
        // bring in (a helper package's variables) counts against no limit
        // here: the mode compiles as if there were no tests (N7).
        let checked = lower::With {
            roomy: true,
            ..with
        };
        let t = lower::lower_with_test(&tested, &mut int, sm, &mut said, checked);
        // Errors are told once, as of the whole program.
        if said.has_errors() {
            return (fail(said, timings), None);
        }
        tests_said = Some((said, t));
    }
    let as_written = with;
    // F2: which functions to make subroutines, by compiling with each.
    let with = if opts.optimize && opts.goal == goal::Goal::Size && plain {
        autosub::auto_subs(&ast, &mut int, sm, &opts, with, &diags)
    } else {
        with
    };
    let mut lowered = lower::lower_with_test(&ast, &mut int, sm, &mut diags, with);
    if let Some((said, t)) = tests_said {
        lowered.test_writes = lower::test_writes_in(&t, &lowered);
        diags.extend(said);
        diags.dedup();
    }
    timings.lower = t.elapsed();
    if diags.has_errors() {
        return (fail(diags, timings), None);
    }

    check_claims(&lowered, &mut diags);
    let t = Instant::now();
    folded(&mut lowered, &opts);
    timings.optimize = t.elapsed();

    let global = leftcheck::global_rules(&lowered, &opts, &mut diags);
    let source = leftcheck::Source {
        ast: &ast,
        sm,
        opts: &opts,
        with: as_written,
    };
    leftcheck::event_reads(&lowered, &mut int, &source, &global, &mut diags);
    check_event_values(&lowered, &mut diags);
    leftcheck::run(&lowered, &int, &mut diags);
    if diags.has_errors() {
        return (fail(diags, timings), None);
    }

    let t = Instant::now();
    let alloc = alloc::allocate(&mut lowered, &int, opts.isolate_locals, &mut diags);
    timings.alloc = t.elapsed();
    if diags.has_errors() {
        return (fail(diags, timings), None);
    }

    let t = Instant::now();
    let mut prog = std::mem::take(&mut lowered.b.prog);
    // In a test's build, the test's own rules: they follow the mode's.
    let tail = lowered.mode_rules.map(|n| lowered.rules.len() - n);
    prog.rules = std::mem::take(&mut lowered.rules);
    prog.mode_rules = lowered.mode_rules;
    prog.subroutine_names = lowered.subroutine_names.clone();
    prog.settings = settings_text(&ast, sm, &mut diags);
    let names_before = prog.global_names.clone();
    let pooled = temps::pooled(&lowered, &opts);
    let whole = finish_passes(&mut prog, &opts, &mut diags, Some(&pooled), true);
    let declared = |list: &[lower::VarInfo]| {
        let mut v = vec![false; lower::TEST_ROOM];
        for g in list {
            if let Some(x) = v.get_mut(usize::from(g.idx.0)) {
                *x = true;
            }
        }
        v
    };
    let whole = whole.map(|p| finish_whole(p, &opts, true));
    let summary = analysis::run(
        whole.as_ref().unwrap_or(&prog),
        analysis::Input {
            level: opts.analysis,
            tick_budget: opts.tick_budget,
            simulate: opts.simulate,
            user_globals: Some(declared(&lowered.globals)),
            user_players: Some(declared(&lowered.players)),
            allows: &lowered.allows,
            stretches: opts.stretches,
            written_by_tests: lowered.test_writes.clone(),
        },
        &mut diags,
    );
    // After analysis, which reads constants as written in the source.
    overrust_workshop::numbers::split_long_numbers(&mut prog);
    let counts = count(&prog);
    let alloc = alloc.with_global_use(&prog, &names_before);
    fill_element_count(&mut prog, opts.mode_elements.unwrap_or(counts.elements));
    // A test runs on the mode as `compile` gives it (see `stitch`). The
    // debugger's builds keep the program as lowered, whose debug
    // information names the slots of this build.
    let stitched = match tail {
        Some(tail) if !opts.debug_info && !diags.has_errors() => {
            let pk = &ast.packages;
            match onto_mode(sm, root, loader, &opts, &prog, tail, &lowered, pk) {
                Ok(p) => {
                    prog = p;
                    true
                }
                Err(why) => {
                    // At the test that does not fit (round 9, LOW 1).
                    let at = opts
                        .test
                        .and_then(|i| tests.get(i))
                        .map_or(Span::DUMMY, |t| t.span);
                    diags.push(Diagnostic::error("E0476", why, at));
                    false
                }
            }
        }
        _ => false,
    };
    // The mode's limits were judged when it was compiled on its own; the
    // test's rules run only in the simulator.
    if stitched {
    } else if over_element_limit(counts.elements) {
        diags.push(
            Diagnostic::error(
                "E0501",
                format!(
                    "the program uses {} elements, over the Workshop limit of {ELEMENT_LIMIT}",
                    counts.elements
                ),
                Span::DUMMY,
            )
            .with_help(over_limit_help(opts.goal)),
        );
    }
    if !stitched {
        check_rule_sizes(&prog, &lowered.allows, &mut diags);
    }
    // A test's build is run, not pasted: what it shares with the mode
    // (a setting both read) is not a repeat.
    if opts.test.is_none() && !opts.unshipped {
        unique::check(
            &prog,
            &prog.rules,
            None,
            unique::Stage::Source,
            &lowered.allows,
            &mut diags,
        );
    }
    let debug = if opts.debug_info {
        Some(debuginfo::build(
            &lowered,
            &ast,
            &int,
            &prog,
            &pooled.moved(),
        ))
    } else {
        opts.places.then(|| debuginfo::places(&prog))
    };
    let (output, lines) = emit_in_language(&prog, counts.elements, opts.emit, &mut diags);
    timings.emit = t.elapsed();
    let kept_text = (opts.account && !output.is_empty()).then(|| output.clone());
    let output = (!diags.has_errors()).then_some(output);
    let heaviest = heaviest_rules(&prog);
    let rule_sizes = overrust_workshop::rule_size::by_rule(&prog);
    let packages = package_costs(&prog, &lowered, &ast);
    let account = opts.account.then(|| account::Data {
        fns: std::mem::take(&mut lowered.fn_table),
        subroutines: lowered.subroutine_names.iter().flatten().count() as u32,
        inits: std::mem::take(&mut lowered.init_spans),
        text: kept_text.filter(|_| output.is_none()),
    });
    let rules = prog
        .rules
        .iter()
        .map(|r| (r.name.clone(), r.origin))
        .collect();
    diags.dedup();
    let origins = if keep {
        prog.origins.clone()
    } else {
        std::mem::take(&mut prog.origins)
    };
    let ok = output.is_some();
    let c = Compilation {
        output,
        diags,
        counts,
        alloc,
        timings,
        heaviest,
        rule_sizes,
        experimental: opts.experimental.enabled(),
        rules,
        lines,
        origins,
        tests,
        analysis: summary,
        debug,
        packages,
        account,
    };
    let kept = (keep && ok).then(|| {
        let mut pkgs: Vec<u16> = (prog.rules.iter())
            .filter_map(|r| r.origin)
            .map(|at| ast.packages.of(at))
            .collect();
        pkgs.sort_unstable();
        pkgs.dedup();
        let declared = [&lowered.globals, &lowered.players].map(|list| {
            let mut v = vec![false; lower::TEST_ROOM];
            for g in list.iter() {
                if let Some(x) = v.get_mut(usize::from(g.idx.0)) {
                    *x = true;
                }
            }
            v
        });
        (prog, pkgs, declared)
    });
    (c, kept)
}

/// The test's build `prog`, whose last `tail` rules are the test's own,
/// on the mode compiled as `compile` compiles it (with the Inspector on,
/// as every test's build has it).
#[allow(clippy::too_many_arguments)]
fn onto_mode(
    sm: &mut SourceMap,
    root: FileId,
    loader: &dyn FileLoader,
    opts: &Options,
    prog: &overrust_workshop::Program,
    tail: usize,
    lowered: &lower::Lowered,
    pk: &overrust_syntax::ast::Packages,
) -> Result<overrust_workshop::Program, String> {
    let mut x = opts.experimental;
    x.inspector_off = false;
    let mode_opts = Options {
        test: None,
        debug_info: false,
        account: false,
        experimental: x,
        ..*opts
    };
    let (c, mode) = compile_full(sm, root, loader, mode_opts, true);
    let Some((mode, in_mode, declared)) = mode else {
        let first = c
            .diags
            .list
            .iter()
            .find(|d| d.severity == overrust_syntax::diag::Severity::Error);
        return Err(match first {
            Some(d) => format!(
                "the mode itself does not compile ({}: {})",
                d.code, d.message
            ),
            None => "the mode itself does not compile".into(),
        });
    };
    // A package's rules are in a build when that build uses the package:
    // those of one the mode does not use are the test's helpers.
    let helper = |at: Span| {
        let p = pk.of(at);
        p != 0 && !in_mode.contains(&p)
    };
    stitch::onto_mode(
        mode,
        prog,
        tail,
        [&lowered.globals, &lowered.players],
        declared,
        helper,
    )
}

/// W0116 for what the source declares one player and the program gives
/// several ([`groups::claims`]).
fn check_claims(l: &lower::Lowered, diags: &mut Diagnostics) {
    use lower::results::SEVERAL;
    for span in groups::claims::wrong(&l.b.prog, &l.rules, &l.claims) {
        let allowed = |&(sp, c): &(Span, &str)| c == SEVERAL && sp.lo <= span.lo && span.lo < sp.hi;
        if l.allows.iter().any(allowed) {
            continue;
        }
        diags.push(
            Diagnostic::warning(
                SEVERAL,
                "this is declared `Player` and can hold several players: the assignment is right \
                 for one only",
                span,
            )
            .with_note(
                "the program gives it an array of players, through an `Any` or a cast; what is \
                 written may differ from player to player, or be the first one's for all",
            )
            .with_help("write it for each player: `for p in players { p.x = ..; }`"),
        );
    }
}

/// E0504: a value of a player event (`Event Player`, `Victim`, ...) in an
/// `Ongoing - Global` rule. The game refuses to paste such a mode.
/// Lowering reports these where the value is written; this backstop on the
/// final IR catches any that reach a global rule another way.
fn check_event_values(lowered: &lower::Lowered, diags: &mut Diagnostics) {
    use overrust_workshop::check::event_values_in_global_rule;
    // Said already, perhaps as a warning (`leftcheck::global_rules`, in a
    // build only looked at): an error here would fail that build.
    if diags.list.iter().any(|d| d.code == "E0504") {
        return;
    }
    for rule in &lowered.rules {
        for v in event_values_in_global_rule(&lowered.b.prog, rule) {
            let name = overrust_catalog::catalog().value(v).ident;
            diags.push(
                Diagnostic::error(
                    "E0504",
                    format!("`{name}` is not allowed in a global rule: it has no event player"),
                    rule.origin.unwrap_or(Span::DUMMY),
                )
                .with_note(
                    "the game refuses to paste a mode that uses it in an `Ongoing - Global` rule",
                )
                .with_help("use a player rule (`on each_player(...)`), or pass the player in"),
            );
        }
    }
}

fn settings_text(ast: &Ast, sm: &SourceMap, diags: &mut Diagnostics) -> Option<String> {
    let mut found: Option<(String, Span)> = None;
    for item in &ast.items {
        if let ItemKind::Settings { raw } = &item.kind {
            if let Some((_, prev)) = &found {
                diags.push(
                    Diagnostic::error("E0502", "only one `settings` block is allowed", item.span)
                        .with_secondary(*prev, "first defined here"),
                );
                continue;
            }
            let text = sm.snippet(*raw).to_string();
            settings::check(&text, raw.lo, diags);
            found = Some((text, item.span));
        }
    }
    found.map(|(s, _)| s)
}

/// Parses the program: its root file, the files its `mod`s name, its
/// dependencies' files, and the standard library modules any of them
/// mention. Then resolves names across packages ([`packages::isolate`]).
/// With `plain`, also gives the program without its tests, if it has any.
/// The tests of a dependency are left out always: they are its own
/// business.
fn parse_all(
    sm: &mut SourceMap,
    root: FileId,
    loader: &dyn FileLoader,
    ast: &mut Ast,
    int: &mut Interner,
    diags: &mut Diagnostics,
    plain: bool,
) -> Option<Ast> {
    let deps = loader.packages();
    let mut names = vec![String::new()];
    names.extend(deps.iter().map(|d| d.name.clone()));
    let mut visible = vec![loader.root_deps()];
    visible.extend(deps.iter().map(|d| d.deps.clone()));
    let mut files: Vec<(u32, u32, u16)> = Vec::new();
    let mut queue = vec![(root, 0u16)];
    let mut loaded: Vec<PathBuf> = vec![PathBuf::from(&sm.file(root).name)];
    let mut next_dep = 0;
    let mut next_std = 0;
    // The first package read only because a test names it.
    let mut for_tests: Option<usize> = None;
    loop {
        let Some((fid, pkg)) = queue.pop() else {
            // Files of the next dependency, then the standard modules
            // mentioned so far, until nothing new is mentioned.
            if let Some(d) = deps.get(next_dep) {
                next_dep += 1;
                match loader.load(&d.entry) {
                    Ok(src) => {
                        loaded.push(d.entry.clone());
                        let id = sm.add(d.entry.to_string_lossy().into_owned(), src);
                        queue.push((id, next_dep as u16));
                    }
                    Err(e) => diags.push(
                        Diagnostic::error(
                            "E0518",
                            format!("cannot load package `{}`: {e}", d.name),
                            Span::DUMMY,
                        )
                        .with_note(format!("looked for `{}`", d.entry.display())),
                    ),
                }
                continue;
            }
            // What only tests mention comes last, so that the order of the
            // others is the same without them.
            let tests = untested::Tests::find(&ast.items, int, |_| true);
            let mut wanted = stdlib::mentioned(ast, int, next_std, |s| !tests.hold(s));
            next_std = ast.items.len();
            let new = |m: &String| !names.contains(&format!("std::{m}"));
            if !wanted.iter().any(|m| new(m) && stdlib::source(m).is_some()) {
                wanted = stdlib::mentioned(ast, int, next_std, |s| tests.hold(s));
                // From here on, only the tests need what is read.
                for_tests.get_or_insert(names.len());
            }
            let mut any = false;
            for m in wanted {
                let full = format!("std::{m}");
                if names.contains(&full) {
                    continue;
                }
                let Some(src) = stdlib::source(&m) else {
                    continue;
                };
                names.push(full);
                // A standard module may use any other.
                visible.push(Vec::new());
                let id = sm.add(format!("<std>/{m}.ovr"), src);
                queue.push((id, (names.len() - 1) as u16));
                any = true;
            }
            if !any {
                break;
            }
            continue;
        };
        let (text, base, name) = {
            let f = sm.file(fid);
            (f.text.clone(), f.base, f.name.clone())
        };
        files.push((base, base + text.len() as u32 + 1, pkg));
        let before = ast.items.len();
        parser::parse_file(&text, base, ast, int, diags);
        overrust_syntax::expand::expand(ast, before, int, diags);
        let dir = Path::new(&name)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default();
        let mods: Vec<(String, Span)> = ast.items[before..]
            .iter()
            .filter_map(|it| match &it.kind {
                ItemKind::Mod { name } => Some((int.resolve(name.sym).to_string(), it.span)),
                _ => None,
            })
            .collect();
        for (m, span) in mods {
            let path = dir.join(format!("{m}.ovr"));
            if loaded.contains(&path) {
                continue;
            }
            let src = if name.starts_with("<std>/") {
                Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    "a standard module has no `mod` files",
                ))
            } else if let Some(actual) = case_mismatch(&path) {
                // Windows and macOS find `helper.ovr` for `mod Helper;`;
                // Linux does not. Refuse it everywhere so a program builds
                // the same on every system.
                Err(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("the file is named `{actual}`; the name must match its case"),
                ))
            } else {
                loader.load(&path)
            };
            match src {
                Ok(src) => {
                    loaded.push(path.clone());
                    let id = sm.add(path.to_string_lossy().into_owned(), src);
                    queue.push((id, pkg));
                }
                Err(e) => diags.push(
                    Diagnostic::error("E0503", format!("cannot load module `{m}`: {e}"), span)
                        .with_note(format!("looked for `{}`", path.display())),
                ),
            }
        }
    }
    files.sort_unstable();
    if names.len() > 1 {
        ast.packages.files = files.clone();
        ast.packages.tests_only_from = for_tests.and_then(|f| u16::try_from(f).ok());
        let pk = &ast.packages;
        let theirs = untested::Tests::find(&ast.items, int, |s| pk.of(s) != 0);
        theirs.remove_from(ast);
    }
    let tests = untested::Tests::find(&ast.items, int, |_| true);
    let mut mode = (plain && !tests.is_empty()).then(|| {
        let mut mode = ast.clone();
        tests.remove_from(&mut mode);
        if let Some(first) = for_tests {
            without_packages_from(&mut mode, first, &files);
        }
        mode
    });
    if let Some(mode) = &mut mode {
        let n = for_tests.unwrap_or(names.len());
        resolve_packages(mode, int, &names[..n], &visible[..n], diags);
    }
    resolve_packages(ast, int, &names, &visible, diags);
    mode
}

/// The program as if packages from `first` on (read only for tests) had
/// never been read: their items gone, their expressions saying nothing,
/// and no record of their files.
fn without_packages_from(ast: &mut Ast, first: usize, files: &[(u32, u32, u16)]) {
    let theirs = |s: Span| {
        (files.iter()).any(|&(lo, hi, p)| usize::from(p) >= first && s.lo >= lo && s.lo < hi)
    };
    for e in &mut ast.exprs {
        if theirs(e.span) {
            e.kind = ExprKind::Error;
        }
    }
    let keep: Vec<bool> = ast.items.iter().map(|it| !theirs(it.span)).collect();
    untested::retain_items(ast, &keep);
    ast.packages.files = if first > 1 {
        files
            .iter()
            .filter(|f| usize::from(f.2) < first)
            .copied()
            .collect()
    } else {
        Vec::new()
    };
}

/// Resolves names across `names`, each package seeing `visible` and the
/// standard modules read ([`packages::isolate`]); nothing for a program
/// of one package, unless it has a `use`, which then names no package.
fn resolve_packages(
    ast: &mut Ast,
    int: &mut Interner,
    names: &[String],
    visible: &[Vec<String>],
    diags: &mut Diagnostics,
) {
    let has_use = || {
        ast.items
            .iter()
            .any(|it| matches!(it.kind, ItemKind::Use(_)))
    };
    if names.len() <= 1 && !has_use() {
        return;
    }
    let std_names: Vec<(String, u16)> = names
        .iter()
        .enumerate()
        .filter(|(_, n)| n.starts_with("std::"))
        .map(|(i, n)| (n.clone(), i as u16))
        .collect();
    let deps = visible
        .iter()
        .map(|v| {
            v.iter()
                .filter_map(|d| {
                    names
                        .iter()
                        .position(|n| n == d)
                        .map(|i| (d.clone(), i as u16))
                })
                .chain(std_names.iter().cloned())
                .collect()
        })
        .collect();
    packages::isolate(ast, int, names, &packages::Visible { deps }, diags);
}

/// E0474 for each value only tests have (`shown_string` and its kin, tagged
/// `test`) that Workshop IR names: only `overrust test` runs them, and the
/// game refuses text that has one (a `compile --test` build, say).
fn refuse_test_values(prog: &overrust_workshop::Program, diags: &mut Diagnostics) {
    let c = overrust_catalog::catalog();
    let mut named: Vec<overrust_catalog::ValueId> = Vec::new();
    for e in &prog.exprs {
        if let overrust_workshop::ir::Expr::Value(v, _) = e
            && c.value(*v).tags.has(overrust_catalog::Tags::TEST)
            && !named.contains(v)
        {
            named.push(*v);
        }
    }
    for v in named {
        let f = c.value(v);
        diags.push(
            Diagnostic::error(
                "E0474",
                format!(
                    "`{}` (`{}`) can only be used in a `#[test]` function",
                    f.wname, f.ident
                ),
                Span::DUMMY,
            )
            .with_help("it reads the simulator, which only `overrust test` runs; the game has no such value. This text is a test build (`compile --test`), not a mode"),
        );
    }
}

/// E0302 for each name Workshop text or OverPy gives a variable or
/// subroutine that is not a Workshop name ([`names::is_workshop_name`]):
/// a name is kept as written, never changed, as for OverRust source.
fn refuse_bad_names(prog: &overrust_workshop::Program, diags: &mut Diagnostics) {
    for n in &prog.reading.names {
        if !names::is_workshop_name(&n.name) {
            diags.push(
                Diagnostic::error(
                    "E0302",
                    format!("{} name `{}` is not a valid Workshop name", n.what, n.name),
                    n.at,
                )
                .with_note(format!(
                    "Workshop names must be ASCII letters, digits or `_`, at most {} characters",
                    lower::MAX_NAME_LEN
                )),
            );
        }
    }
}

/// E0302 for each name `prog`, as read, gives a variable or subroutine
/// that the Workshop does not take: what compiling it reports of names,
/// for a command that measures the text as written (`stats`).
pub fn check_names(prog: &overrust_workshop::Program, diags: &mut Diagnostics) {
    refuse_bad_names(prog, diags);
}

/// What [`compile_program`] reports of `prog` as read that the game
/// refuses at import (E0506, E0507) or may refuse (W0512, W0513), without
/// compiling it: for an editor, which shows a program's diagnostics as it
/// is written.
pub fn check_import(prog: &overrust_workshop::Program, diags: &mut Diagnostics) {
    refuse_bad_names(prog, diags);
    unique::check(
        prog,
        &prog.rules,
        Some(&prog.reading),
        unique::Stage::Read,
        &[],
        diags,
    );
}

/// Compiles a program that is already Workshop IR (read from Workshop text
/// or from another language): its variables and subroutines keep their
/// names and slots, and it goes through the same optimisations, counting
/// and emission as OverRust source.
pub fn compile_program(prog: overrust_workshop::Program, opts: Options) -> Compilation {
    let mut diags = Diagnostics::new();
    refuse_test_values(&prog, &mut diags);
    refuse_bad_names(&prog, &mut diags);
    let mut timings = Timings::default();
    let t = Instant::now();
    let mut prog = prog;
    // As read: the text itself is what the game would refuse, whatever
    // the passes below make of it. A build never given out is not.
    let refused = opts.unshipped
        || unique::check(
            &prog,
            &prog.rules,
            Some(&prog.reading),
            unique::Stage::Read,
            &[],
            &mut diags,
        );
    // What the reader noted describes the program as read: the passes below
    // change it, and the note must not be taken for theirs.
    prog.reading = Default::default();
    if opts.optimize && opts.passes.fold() {
        let mut rules = std::mem::take(&mut prog.rules);
        let mut b = overrust_workshop::build::Builder::from_program(prog);
        opt::optimize(
            &mut b,
            &mut rules,
            opts.experimental.with_passes(opts.passes),
        );
        prog = b.prog;
        prog.rules = rules;
    }
    timings.optimize = t.elapsed();
    let t = Instant::now();
    let names_before = prog.global_names.clone();
    let whole = finish_passes(&mut prog, &opts, &mut diags, None, true);
    let whole = whole.map(|p| finish_whole(p, &opts, false));
    let summary = analysis::run(
        whole.as_ref().unwrap_or(&prog),
        analysis::Input {
            level: opts.analysis,
            tick_budget: opts.tick_budget,
            simulate: opts.simulate,
            user_globals: None,
            user_players: None,
            allows: &[],
            stretches: opts.stretches,
            written_by_tests: Vec::new(),
        },
        &mut diags,
    );
    overrust_workshop::numbers::split_long_numbers(&mut prog);
    let counts = count(&prog);
    if over_element_limit(counts.elements) {
        diags.push(
            Diagnostic::error(
                "E0501",
                format!(
                    "the program uses {} elements, over the Workshop limit of {ELEMENT_LIMIT}",
                    counts.elements
                ),
                Span::DUMMY,
            )
            .with_help(over_limit_help(opts.goal)),
        );
    }
    check_rule_sizes(&prog, &[], &mut diags);
    if !refused {
        unique::check(
            &prog,
            &prog.rules,
            None,
            unique::Stage::Compiled,
            &[],
            &mut diags,
        );
    }
    let (output, lines) = emit_in_language(&prog, counts.elements, opts.emit, &mut diags);
    timings.emit = t.elapsed();
    let output = (!diags.has_errors()).then_some(output);
    let heaviest = heaviest_rules(&prog);
    let rule_sizes = overrust_workshop::rule_size::by_rule(&prog);
    let rules = prog
        .rules
        .iter()
        .map(|r| (r.name.clone(), r.origin))
        .collect();
    Compilation {
        output,
        diags,
        counts,
        alloc: alloc::AllocStats::default().with_global_use(&prog, &names_before),
        timings,
        heaviest,
        rule_sizes,
        experimental: opts.experimental.enabled(),
        rules,
        lines,
        origins: std::mem::take(&mut prog.origins),
        tests: Vec::new(),
        analysis: summary,
        debug: None,
        packages: Vec::new(),
        account: None,
    }
}

/// Convenience: compile a single in-memory source string.
pub fn compile_str(name: &str, src: &str, opts: Options) -> (Compilation, SourceMap) {
    let mut sm = SourceMap::new();
    let root = sm.add(name, src);
    let c = compile(&mut sm, root, &MemLoader::default(), opts);
    (c, sm)
}

/// Whether a program of `elements` elements is over the Workshop's limit
/// (E0501): the one test of it, wherever a build is judged or weighed.
pub(crate) fn over_element_limit(elements: u32) -> bool {
    elements > ELEMENT_LIMIT
}

/// What to do about E0501. The fallback at the other goals leaves out what
/// only the size goal does (see [`optimize_within_limit`]).
fn over_limit_help(goal: goal::Goal) -> &'static str {
    if goal == goal::Goal::Size {
        "run `overrust stats` to see which rules are heaviest"
    } else {
        "try `--goal size`, which can make a program with much repeated code far smaller; `overrust stats` shows which rules are heaviest"
    }
}

/// The last nesting pass: [`unnest::unnest`], unless
/// [`optimize_within_limit`] has done it already (`nested`, what the pass
/// reported then, reported now in the same order).
fn nest_out(
    prog: &mut overrust_workshop::Program,
    nested: Option<Diagnostics>,
    diags: &mut Diagnostics,
    types: bool,
) {
    match nested {
        Some(d) => d.list.into_iter().for_each(|x| diags.push(x)),
        None => {
            unnest::unnest(prog, diags, types);
        }
    }
}

/// The passes from the allocated program to the final IR: optimised for
/// the goal, array functions nested out, the `Skip If` forms. The result is
/// the program before outlining, if it was outlined. `pooled`: a program
/// from source (its types known), and its pooled temporaries.
///
/// `weigh`: under `--goal size`, finish the program without hoisting too,
/// and with hoisting after outlining, and keep the smallest
/// ([`fewest_hoisted`]). A build that is given out weighs; F2's trials
/// (`autosub::trial`) do not, and compare its sets of subroutines as
/// hoisted first.
fn finish_passes(
    prog: &mut overrust_workshop::Program,
    opts: &Options,
    diags: &mut Diagnostics,
    pooled: Option<&temps::Pooled>,
    weigh: bool,
) -> Option<overrust_workshop::Program> {
    let (nested, whole) = if opts.optimize {
        optimize_within_limit(prog, opts, diags, pooled, weigh)
    } else {
        (None, None)
    };
    finish_tail(prog, opts, nested, diags, pooled);
    whole
}

/// The passes of [`finish_passes`] after the optimisations, which
/// [`finished`] runs on each program it weighs too: the temporaries
/// forwarded, array functions nested out (`nested`: done already, and what
/// it said), checked, `Destroy` of nothing dropped, the `Skip If` forms and
/// the short steps of `For`.
fn finish_tail(
    prog: &mut overrust_workshop::Program,
    opts: &Options,
    nested: Option<Diagnostics>,
    diags: &mut Diagnostics,
    pooled: Option<&temps::Pooled>,
) {
    if let Some(t) = pooled {
        temps::forward_in(prog, opts, t);
    }
    // Last, whatever put an array function inside another's closure there.
    nest_out(prog, nested, diags, pooled.is_some());
    unnest::verify(prog, diags);
    nulldestroy::run(prog);
    // Verified in game (check A7): blocks that close a rule need no `End`.
    prog.omit_trailing_end = !opts.portable;
    if opts.optimize && skipif::wanted(opts) {
        skipif::run(prog);
    }
    // After the last pass that writes a variable (`nest_out` stores the parts
    // it moves in new ones): the proof is of what the output writes.
    if opts.optimize && constforms::steps_wanted(opts) {
        constforms::run_steps(prog);
    }
}

/// The program as it was before outlining, finished as the output is, for
/// the static analysis. An outlined subroutine stands for code of several
/// rules but has one place in the source, so in the output a finding in one
/// rule would hide the same finding in another, and `#[allow]` on one would
/// silence both.
fn finish_whole(
    mut prog: overrust_workshop::Program,
    opts: &Options,
    types: bool,
) -> overrust_workshop::Program {
    // What the pass reports is about this copy; the output's was reported.
    unnest::unnest(&mut prog, &mut Diagnostics::new(), types);
    nulldestroy::run(&mut prog);
    prog.omit_trailing_end = !opts.portable;
    if skipif::wanted(opts) {
        skipif::run(&mut prog);
    }
    prog
}

/// [`sized_checked`]'s count: what the tests of the limit compare.
#[cfg(test)]
fn sized(prog: &overrust_workshop::Program, types: bool) -> u32 {
    sized_checked(prog, types).0
}

/// The elements `prog` will have once [`unnest::unnest`] has moved what it
/// must into temporaries, which the limit is judged on, and whether the
/// pass reported an error (E0500, no global variable left for a temporary,
/// say).
fn sized_checked(prog: &overrust_workshop::Program, types: bool) -> (u32, bool) {
    let mut p = prog.clone();
    let mut d = Diagnostics::new();
    unnest::unnest(&mut p, &mut d, types);
    (count(&p).elements, d.has_errors())
}

/// Whether the variant with constant tables is the one to keep: it must
/// finish without error and have fewer elements than the plain one. A tie,
/// or an error in the variant, keeps the plain program. (Where the plain
/// program itself fails and the variant does not, the variant is kept.)
fn keep_tables(
    with: &overrust_workshop::Program,
    plain: &overrust_workshop::Program,
    types: bool,
) -> bool {
    let (n_with, bad_with) = sized_checked(with, types);
    let (n_plain, bad_plain) = sized_checked(plain, types);
    !bad_with && (bad_plain || n_with < n_plain)
}

/// Profile-guided passes on the final IR. A profile is taken only when a
/// decision depends on one, and covers every scenario: costs are charged
/// at the most any scenario shows and savings credited at the least.
/// Runs [`optimize_ir`]; if a goal that spends elements for speed takes
/// the program over the element limit, optimises for size instead (with a
/// warning). The copy this needs is kept only for programs large enough
/// to be at risk.
///
/// For such a program that stays within the limit, the first result is the
/// nesting pass's report: the pass has been run (see [`nest_out`]). The
/// second is the program before outlining, if it was outlined.
fn optimize_within_limit(
    prog: &mut overrust_workshop::Program,
    opts: &Options,
    diags: &mut Diagnostics,
    pooled: Option<&temps::Pooled>,
    weigh: bool,
) -> (Option<Diagnostics>, Option<overrust_workshop::Program>) {
    let types = pooled.is_some();
    let at_risk = opts.goal != goal::Goal::Size && count(prog).elements > ELEMENT_LIMIT / 4;
    let before = at_risk.then(|| prog.clone());
    let whole = optimize_ir(prog, opts, pooled, true, weigh);
    let Some(before) = before else {
        return (None, whole);
    };
    // The limit is judged on the program as nested out, which is also the
    // program the caller makes next: it is made here, in place, and kept
    // when it fits, with what the pass said (the caller skips the pass).
    let mut d = Diagnostics::new();
    unnest::unnest(prog, &mut d, types);
    let n = count(prog).elements;
    if !over_element_limit(n) {
        return (Some(d), whole);
    }
    *prog = before;
    let whole = optimize_ir(
        prog,
        &Options {
            goal: goal::Goal::Size,
            ..*opts
        },
        pooled,
        // De Morgan splits (it reads this goal); outlining, inlining and
        // `Skip If` follow the goal asked for.
        false,
        weigh,
    );
    diags.push(Diagnostic::warning(
        "W0502",
        format!(
            "optimising for the chosen goal gave {n} elements, over the Workshop limit of {ELEMENT_LIMIT}: optimised for size instead, without sharing repeated code in subroutines, which only `--goal size` does"
        ),
        Span::DUMMY,
    ));
    (None, whole)
}

/// Profiles `p` in each scenario. The scenarios are independent: with
/// `threads`, each runs on a thread of its own, and one that cannot get a
/// thread (WebAssembly has none) runs here instead. The simulator is
/// deterministic, so the profiles are the same either way.
///
/// With a `model`, the condition statistics and patterns count only the
/// checks that model makes; the counts and values are the same either way
/// (`a_condition_model_changes_only_the_condition_statistics`).
///
/// Only runs that went the whole way are kept. A run the simulator stopped
/// (on the tick budget, say) covers a fraction of the time, often one
/// overloaded tick, and [`envelope`] would scale it to the others'
/// duration: its counts would decide alone. With no complete run the
/// result is empty, and the passes decide as without a profile.
#[cfg(test)]
fn profile_all(
    p: &overrust_workshop::Program,
    worlds: &[&'static overrust_workshop::sim::scenario::Scenario],
    threads: bool,
    model: Option<ConditionModel>,
) -> Vec<Profile> {
    profile_scenarios(p, worlds, threads, model, false, PROFILE_TICKS)
}

/// [`profile_all`]; with `lean`, only the counts of runs are kept (see
/// `sim::profile_counts`), which is all hoisting reads. `ticks` is how long
/// each scenario runs.
fn profile_scenarios(
    p: &overrust_workshop::Program,
    worlds: &[&'static overrust_workshop::sim::scenario::Scenario],
    threads: bool,
    model: Option<ConditionModel>,
    lean: bool,
    ticks: u32,
) -> Vec<Profile> {
    let one = |s: &overrust_workshop::sim::scenario::Scenario| {
        // Same-tick join: see `Scenario::config_for_decisions`.
        let cfg = s.config_for_decisions(ticks);
        let (outcome, profile) = match model {
            None if lean => overrust_workshop::sim::profile_counts(p, &cfg),
            Some(m) => overrust_workshop::sim::profile_model(p, &cfg, m),
            None => overrust_workshop::sim::profile(p, &cfg),
        };
        outcome.stop.is_none().then_some(profile)
    };
    per_scenario(worlds, threads, one)
}

/// Profiles of the condition statistics and patterns of the rules `read`
/// names, under `model`, over `late::LONGEST` ticks in every scenario
/// (each on a thread): `sim::profile_conditions`, all condition ordering
/// reads. A scenario whose run stopped is left out.
fn condition_profiles(
    p: &overrust_workshop::Program,
    worlds: &[&'static overrust_workshop::sim::scenario::Scenario],
    model: ConditionModel,
    read: &[bool],
) -> Vec<Profile> {
    per_scenario(worlds, true, |s| {
        let cfg = s.config_for_decisions(late::LONGEST);
        let (outcome, profile) = overrust_workshop::sim::profile_conditions(p, &cfg, model, read);
        outcome.stop.is_none().then_some(profile)
    })
}

/// `one` of each scenario, those it gives, in order: each on a thread of
/// its own with `threads`.
fn per_scenario<T: Send>(
    worlds: &[&'static overrust_workshop::sim::scenario::Scenario],
    threads: bool,
    one: impl Fn(&overrust_workshop::sim::scenario::Scenario) -> Option<T> + Sync,
) -> Vec<T> {
    let one = &one;
    if !threads {
        return worlds.iter().filter_map(|s| one(s)).collect();
    }
    std::thread::scope(|sc| {
        let hs: Vec<_> = worlds
            .iter()
            .map(|&s| {
                std::thread::Builder::new()
                    .stack_size(STACK_SIZE)
                    .spawn_scoped(sc, move || one(s))
                    .map_err(|_| s)
            })
            .collect();
        hs.into_iter()
            .filter_map(|h| match h {
                Ok(h) => joined(h),
                Err(s) => one(s),
            })
            .collect()
    })
}

/// The work of `a` and of `b` over `ticks` in every scenario: actions and a
/// quarter of the values they evaluate (what hoisting prices), summed over
/// the scenarios, all run together. None if a run stopped.
fn measure_work(
    (a, b): (&overrust_workshop::Program, &overrust_workshop::Program),
    worlds: &[&'static overrust_workshop::sim::scenario::Scenario],
    ticks: u32,
) -> Option<(f64, f64)> {
    let one = |p: &overrust_workshop::Program, s: &overrust_workshop::sim::scenario::Scenario| {
        let o = overrust_workshop::sim::simulate(p, &s.config_for_decisions(ticks));
        o.stop
            .is_none()
            .then_some(o.cost.actions as f64 + o.cost.values as f64 * 0.25)
    };
    std::thread::scope(|sc| {
        let hs: Vec<_> = [a, b]
            .into_iter()
            .flat_map(|p| worlds.iter().map(move |&s| (p, s)))
            .map(|(p, s)| {
                std::thread::Builder::new()
                    .stack_size(STACK_SIZE)
                    .spawn_scoped(sc, move || one(p, s))
                    .map_err(|_| (p, s))
            })
            .collect();
        let work: Option<Vec<f64>> = hs
            .into_iter()
            .map(|h| match h {
                Ok(h) => joined(h),
                Err((p, s)) => one(p, s),
            })
            .collect();
        let work = work?;
        let (x, y) = work.split_at(worlds.len());
        Some((x.iter().sum(), y.iter().sum()))
    })
}

/// The envelope of `ps`, or none when no run went the whole way.
/// Rule-ticks that the longer profile and the measured decisions have
/// simulated in this process: a count to test the cost of a compile by.
#[doc(hidden)]
pub fn late_simulated_rule_ticks() -> u64 {
    late::simulated()
}

pub(crate) fn envelope_of(ps: &[Profile]) -> Option<Profile> {
    (!ps.is_empty()).then(|| envelope(ps))
}

/// The passes on the final IR. The result is the program before outlining,
/// if it was outlined.
///
/// In a test's build the test's own rules (its copies and its rule) are set
/// aside meanwhile: these passes decide over the whole program (what to
/// simulate, hoist, outline or put in a table), and the mode must come out
/// as `compile` gives it. The test's rules keep the IR as lowered.
fn optimize_ir(
    prog: &mut overrust_workshop::Program,
    opts: &Options,
    pooled: Option<&temps::Pooled>,
    size_outlines: bool,
    weigh: bool,
) -> Option<overrust_workshop::Program> {
    prog.shared = (opts.debug_info || opts.places).then(Default::default);
    let tail = match prog.mode_rules {
        Some(n) if n <= prog.rules.len() => prog.rules.split_off(n),
        _ => Vec::new(),
    };
    let mut whole = optimize_mode(prog, opts, pooled, size_outlines, weigh);
    if let Some(w) = whole.as_mut() {
        w.rules.extend(tail.iter().cloned());
    }
    prog.rules.extend(tail);
    whole
}

/// [`optimize_ir`] on the mode's rules.
fn optimize_mode(
    prog: &mut overrust_workshop::Program,
    opts: &Options,
    pooled: Option<&temps::Pooled>,
    size_outlines: bool,
    weigh: bool,
) -> Option<overrust_workshop::Program> {
    let types = pooled.is_some();
    // A test or debug build keeps the Inspector recording (O10).
    let mut x = opts.experimental;
    x.inspector_off &= opts.test.is_none();
    serverload::rewrite(prog, &x, &opts.passes);
    // B6: before hoisting, which then sees the table's reads. The passes
    // after it can share the same arrays (hoisting does), which `share`
    // only estimates: the program is finished both ways and the smaller
    // kept (the one without tables on a tie or if the tables' variant
    // cannot be finished: `keep_tables`), so the flag never gives the
    // output more elements. That leaves the reserve in `tables` a hint
    // only: a variant that hoisting leaves no slot for nesting is dropped.
    if opts.experimental.const_tables {
        let mut with = prog.clone();
        if tables::share(&mut with) > 0 {
            let whole_with = optimize_passes(&mut with, opts, pooled, size_outlines, weigh);
            let whole = optimize_passes(prog, opts, pooled, size_outlines, weigh);
            if keep_tables(&with, prog, types) {
                *prog = with;
                return whole_with;
            }
            return whole;
        }
    }
    optimize_passes(prog, opts, pooled, size_outlines, weigh)
}

/// Elements of `rules` as the game's editor counts them.
fn program_elements(
    prog: &overrust_workshop::Program,
    rules: &[overrust_workshop::ir::Rule],
) -> u32 {
    let counter = Counter::new(prog);
    rules
        .iter()
        .map(|r| counter.rule(r).elements)
        .fold(0, u32::saturating_add)
}

/// Percent of a program's elements: if the moves out of loops that only the
/// work they save can justify would cost no more than this, hoisting does
/// not simulate the program to decide them (see `optimize_passes`).
const STAKE_PERCENT: u64 = 1;

/// The passes of [`optimize_ir`] that follow the rewrites and the tables.
///
/// `size_outlines`: `--goal size` runs outlining (see [`outline`]). The
/// result is the program before it, if it ran and the analysis will.
/// `weigh`: see [`finish_passes`].
fn optimize_passes(
    prog: &mut overrust_workshop::Program,
    opts: &Options,
    pooled: Option<&temps::Pooled>,
    size_outlines: bool,
    weigh: bool,
) -> Option<overrust_workshop::Program> {
    let worlds = opts.scenarios.list();
    let rate = opts.goal.rate();
    // Hoisting reads only the counts of runs; outlining reads more, but
    // only to price the calls it adds, which at rate 0 are free.
    let lean = !(opts.experimental.outline && rate > 0.0);
    // The longer profile (`late`) is read for its counts, which is all
    // either pass prices from.
    let run = |p: &overrust_workshop::Program, ticks: u32| {
        // A shared expression is evaluated at each of its uses, as the game
        // would: a program far too large takes time to its text.
        if program_elements(p, &p.rules) > FAR_TOO_LARGE {
            return Vec::new();
        }
        profile_scenarios(p, &worlds, true, None, lean || ticks > PROFILE_TICKS, ticks)
    };
    let short = |p: &overrust_workshop::Program| run(p, PROFILE_TICKS);
    let work = |ps: (&overrust_workshop::Program, &overrust_workshop::Program), ticks: u32| {
        measure_work(ps, &worlds, ticks)
    };
    let mut profiles: Option<Vec<Profile>> = None;
    // Same behaviour and the same actions: the profiles stay valid.
    // O2 orders by a static estimate and needs no profile.
    if opts.experimental.operand_order {
        serverload::operands::run(prog);
    }
    serverload::predicates::run_in(prog, opts); // after operand-order
    demorgan::run_in(prog, opts); // before condition-order
    if opts.experimental.condition_order {
        condorder::run(prog, &worlds);
    }
    // `speed` always needs a profile. `balanced` needs one only for a move
    // out of a loop that costs elements: hoist by elements first, and again
    // from the start with a profile if such a move came up.
    if opts.goal == goal::Goal::Speed && opts.passes.hoist() && profiles.is_none() {
        profiles = Some(short(prog));
    }
    // The user asked for `--goal size`, not the fallback of a program over
    // the element limit (`optimize_within_limit`).
    let size_forms = size_outlines && opts.goal == goal::Goal::Size;
    let outlines = opts.experimental.outline || size_forms;
    // `--goal size`: the program before hoisting, finished without it too
    // if hoisting moved anything (see `fewest_hoisted`).
    let mut unhoisted = (size_forms && weigh && opts.passes.hoist()).then(|| prog.clone());
    if opts.passes.hoist() {
        // Profiles that are there but empty (every run stopped) would come
        // out the same again: the simulation is deterministic.
        let before = (profiles.is_none() && opts.goal != goal::Goal::Size)
            .then(|| (prog.rules.clone(), prog.global_names.clone()));
        let mut done = if let Some(ps) = profiles.take() {
            let (done, ps, l) = late::hoist(prog, ps, opts.goal, (&run, &work));
            // The merged profile is not for outlining: it prices from
            // what it measures itself.
            profiles = (!l).then_some(ps);
            done
        } else {
            hoist::hoist(prog, None, opts.goal)
        };
        // A program too large to profile is left as the first pass made it.
        let profilable = |rules: &[_]| program_elements(prog, rules) <= FAR_TOO_LARGE;
        let ask = before.filter(|(rules, _)| done.wants_profile && profilable(rules));
        if let Some(before) = ask {
            // A move out of a loop that costs elements pays only in the
            // work it saves. When all of them together cost few elements,
            // the program is left as the first pass made it: simulating it
            // would cost far more time than the profile could save
            // elements. At most `STAKE_PERCENT` of the program's size is
            // at stake, which the work saved by a few moves does not
            // outweigh at the default goal's rate. A higher rate asks for
            // the profile.
            let first = (
                std::mem::take(&mut prog.rules),
                std::mem::take(&mut prog.global_names),
            );
            let total = program_elements(prog, &first.0);
            (prog.rules, prog.global_names) = before.clone();
            let stake = hoist::at_stake(prog, opts.goal);
            if opts.goal.rate() <= goal::BALANCED_RATE
                && !stake.hot
                && u64::from(stake.elements) * 100 <= u64::from(total) * STAKE_PERCENT
            {
                (prog.rules, prog.global_names) = first;
            } else {
                (prog.rules, prog.global_names) = before;
                let ps = short(prog);
                let (d, ps, l) = late::hoist(prog, ps, opts.goal, (&run, &work));
                (done, profiles) = (d, (!l).then_some(ps));
            }
        }
        if done.moved > 0 {
            // The profiles describe the program before hoisting.
            profiles = None;
        } else {
            unhoisted = None;
        }
    }
    // Before outlining, whose budget of subroutines it frees. Not in a
    // test's build, whose own rules (set aside here) may call the mode's
    // subroutines: the mode is compiled on its own for it (`onto_mode`).
    if size_forms && prog.mode_rules.is_none() && outline::inline::inline_single_calls(prog) > 0 {
        // The profiles describe the program before.
        profiles = None;
    }
    let whole = (outlines && opts.analysis != analysis::Level::Off).then(|| prog.clone());
    if outlines {
        if rate > 0.0 {
            let ps = profiles.unwrap_or_else(|| short(prog));
            late::outline(prog, ps, rate, (&run, &work));
        } else {
            // Calls are free: elements alone decide, no simulation.
            outline::outline(prog, None, 0.0);
        }
    }
    shorter_forms(prog, opts);
    match unhoisted {
        Some(plain) => fewest_hoisted(prog, whole, plain, opts, pooled),
        None => whole,
    }
}

/// Last in [`optimize_passes`]: the shorter forms are not numbers any pass
/// above can fold. (The step of a `For` comes later still, in
/// [`finish_tail`].)
fn shorter_forms(prog: &mut overrust_workshop::Program, opts: &Options) {
    // Only the flag: whether the game's profanity masking changes the value
    // of a split piece is not read (Q-P1), so `--goal size` does not pack.
    if opts.experimental.pack_strings {
        packstrings::run(prog, false);
    }
    // `short-numbers`: the `slot` context alone, in the slots and with the
    // values read in game (`read_slots::READ`, `num.bool-argument`). The
    // flag keeps the contexts it always had, in every slot.
    if opts.experimental.const_forms {
        constforms::run(prog, constforms::contexts());
    } else if opts.passes.short_numbers() {
        constforms::run_read(prog);
    }
}

/// `--goal size`: hoisting prices a move by the elements of the rule it
/// is made in, but outlining, which runs after it, can lose more than
/// that. Copies of a sequence in several rules that hoisting rewrites
/// differently (a value hoisted in some of them only, read again after the
/// sequence there) no longer match, and are outlined in smaller pieces or
/// not at all; `Skip If` can lose a form too. `prog` is the program
/// hoisted and finished, `whole` its copy before outlining, and `plain`
/// the program before hoisting. `plain` is finished without hoisting, and
/// again with hoisting after outlining (which then sees the outlined
/// subroutines), and [`pick`] keeps one of the three by what they are once
/// finished as the output is ([`finished`]).
///
/// The result is `whole` whichever is kept: the static analysis reads the
/// program hoisted first, before outlining, as it did before the three
/// were weighed. It behaves as the output does, and each of its rules
/// keeps the source positions of its own code. (The output's code before
/// outlining is not that: an outlined subroutine has one copy, whose
/// statements carry the positions of the first occurrence, and written
/// back in place every rule would carry them, so a finding in each rule
/// would be said once, at the first, and `#[allow]` read there.)
fn fewest_hoisted(
    prog: &mut overrust_workshop::Program,
    whole: Option<overrust_workshop::Program>,
    mut plain: overrust_workshop::Program,
    opts: &Options,
    pooled: Option<&temps::Pooled>,
) -> Option<overrust_workshop::Program> {
    // As `optimize_passes` finishes a program at size, without hoisting.
    if plain.mode_rules.is_none() {
        outline::inline::inline_single_calls(&mut plain);
    }
    outline::outline(&mut plain, None, 0.0);
    let mut after = plain.clone();
    let late_moves = hoist::hoist(&mut after, None, opts.goal).moved;
    shorter_forms(&mut plain, opts);
    shorter_forms(&mut after, opts);
    let first = finished(prog, opts, pooled);
    let later = (late_moves > 0).then(|| finished(&after, opts, pooled));
    let none = finished(&plain, opts, pooled);
    match pick(first, later, none) {
        Variant::First => {}
        Variant::Later => *prog = after,
        Variant::Unhoisted => *prog = plain,
    }
    whole
}

/// What [`fewest_hoisted`] weighs a program by, least first: whether it
/// fails, that is cannot be finished (no global variable left for a
/// temporary, say) or is over one of the Workshop's hard limits (elements,
/// E0501; variables; subroutines), its rules that come near the game's
/// size limit for a rule (W0503, which a variant must not raise to save
/// elements elsewhere; but a warning does not outweigh an error), then
/// its elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Finished {
    fails: bool,
    near_limit: usize,
    elements: u32,
}

/// Which program [`fewest_hoisted`] keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Variant {
    /// Hoisted first, as the other goals are.
    First,
    /// Hoisted after outlining.
    Later,
    /// Not hoisted.
    Unhoisted,
}

/// The least of the three (`later`: `None` when hoisting after outlining
/// moved nothing); on a tie the earlier, in the order hoisted first,
/// hoisted after outlining, not hoisted.
fn pick(first: Finished, later: Option<Finished>, none: Finished) -> Variant {
    let mut kept = (Variant::First, first);
    for (k, f) in [(Variant::Later, later), (Variant::Unhoisted, Some(none))] {
        if let Some(f) = f.filter(|f| *f < kept.1) {
            kept = (k, f);
        }
    }
    kept.0
}

/// `prog` finished as [`finish_passes`] finishes the output
/// ([`finish_tail`]), its long numbers split as the output's are after the
/// analysis, and weighed as [`fewest_hoisted`] weighs it: whether it
/// fails, its rules near the size limit as `check_rule_sizes` finds them
/// (with no `#[allow(W0503)]` read), and its elements.
fn finished(
    prog: &overrust_workshop::Program,
    opts: &Options,
    pooled: Option<&temps::Pooled>,
) -> Finished {
    use overrust_workshop::rule_size::{Shape, may_exceed_limit};
    let mut p = prog.clone();
    let mut d = Diagnostics::new();
    let pooled = pooled.map(temps::Pooled::weighed);
    finish_tail(&mut p, opts, None, &mut d, pooled.as_ref());
    overrust_workshop::numbers::split_long_numbers(&mut p);
    let near_limit = p
        .rules
        .iter()
        .filter(|r| may_exceed_limit(&Shape::of(&p, r)))
        .count();
    let elements = count(&p).elements;
    let over = over_element_limit(elements)
        || p.global_names.len() > lower::MAX_VARS
        || p.player_names.len() > lower::MAX_VARS
        || p.subroutine_names.len() > lower::MAX_SUBROUTINES;
    Finished {
        fails: d.has_errors() || over,
        near_limit,
        elements,
    }
}

/// More elements than this, and the program is neither profiled to optimise
/// it nor written once refused: what is done for each element it would have
/// in the game could take exponentially longer than what is done for each
/// expression it has in memory (see `overrust_workshop::graph`). Below it, a
/// refused program is still written, for `overrust stats` to say which
/// functions its elements are of.
const FAR_TOO_LARGE: u32 = 32 * ELEMENT_LIMIT;

/// Emits the program; in another text language, what the language table
/// cannot write is an error (E0520): the game would refuse the paste.
///
/// A refused program over [`FAR_TOO_LARGE`] is not written: nothing reads
/// its text.
fn emit_in_language(
    prog: &overrust_workshop::ir::Program,
    elements: u32,
    opts: EmitOptions,
    diags: &mut Diagnostics,
) -> (String, Vec<(u32, Src)>) {
    if diags.has_errors() && elements > FAR_TOO_LARGE {
        return (String::new(), Vec::new());
    }
    let (output, lines, problems) = emit_checked(prog, opts);
    if let Some(lang) = opts.lang {
        for p in problems {
            diags.push(Diagnostic::error(
                "E0520",
                format!("cannot write this program in {}: {p}", lang.code),
                Span::DUMMY,
            ));
        }
    }
    (output, lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `fewest_hoisted` weighs, for `pick`.
    fn weighed(fails: bool, near_limit: usize, elements: u32) -> Finished {
        Finished {
            fails,
            near_limit,
            elements,
        }
    }

    #[test]
    fn the_fewest_elements_are_kept_and_the_earlier_on_a_tie() {
        let w = |n| weighed(false, 0, n);
        assert_eq!(pick(w(10), Some(w(9)), w(11)), Variant::Later);
        assert_eq!(pick(w(10), Some(w(11)), w(9)), Variant::Unhoisted);
        assert_eq!(pick(w(9), Some(w(10)), w(11)), Variant::First);
        // Ties: hoisted first, then hoisted after outlining, then not.
        assert_eq!(pick(w(9), Some(w(9)), w(9)), Variant::First);
        assert_eq!(pick(w(10), Some(w(9)), w(9)), Variant::Later);
        assert_eq!(pick(w(9), None, w(9)), Variant::First);
        assert_eq!(pick(w(10), None, w(9)), Variant::Unhoisted);
    }

    #[test]
    fn a_program_that_cannot_be_finished_is_not_kept() {
        let ok = |n| weighed(false, 0, n);
        let bad = |n| weighed(true, 0, n);
        assert_eq!(pick(bad(5), Some(ok(9)), ok(10)), Variant::Later);
        assert_eq!(pick(bad(5), Some(bad(4)), ok(10)), Variant::Unhoisted);
        assert_eq!(pick(ok(10), Some(bad(4)), bad(3)), Variant::First);
        // If none can, the fewest elements: each fails as the output would.
        assert_eq!(pick(bad(10), Some(bad(4)), bad(3)), Variant::Unhoisted);
    }

    #[test]
    fn a_rule_near_the_size_limit_is_counted_where_programs_are_weighed() {
        let program = |actions: usize| {
            let body = "\t\tGlobal.a = Global.a + 1;\n".repeat(actions);
            let text = format!(
                "variables\n{{\n\tglobal:\n\t\t0: a\n}}\n\nrule(\"r\")\n{{\n\tevent\n\t{{\n\t\t\
                 Ongoing - Global;\n\t}}\n\n\tactions\n\t{{\n{body}\t}}\n}}\n"
            );
            let mut d = Diagnostics::new();
            let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
            assert!(!d.has_errors(), "{:?}", d.list);
            p
        };
        let opts = Options {
            goal: goal::Goal::Size,
            ..Options::default()
        };
        assert_eq!(finished(&program(10), &opts, None).near_limit, 0);
        let big = finished(&program(2000), &opts, None);
        assert_eq!((big.fails, big.near_limit), (false, 1), "{big:?}");
        // Over the element limit (E0501) it fails, which outranks W0503: a
        // variant that only warns is kept over one that would be refused.
        let over = finished(&program(8000), &opts, None);
        assert!(over_element_limit(over.elements) && over.fails, "{over:?}");
        let warned = weighed(false, 1, ELEMENT_LIMIT);
        assert_eq!(pick(warned, Some(over), warned), Variant::First);
        assert_eq!(pick(over, Some(warned), over), Variant::Later);
    }

    #[test]
    fn a_rule_brought_near_the_size_limit_outweighs_elements() {
        // Fewer elements in all, but one rule more near the limit (W0503).
        assert_eq!(
            pick(
                weighed(false, 0, 100),
                Some(weighed(false, 1, 90)),
                weighed(false, 1, 80)
            ),
            Variant::First
        );
        assert_eq!(
            pick(
                weighed(false, 2, 80),
                Some(weighed(false, 1, 90)),
                weighed(false, 1, 95)
            ),
            Variant::Later
        );
    }

    /// A program of one rule, with `n` global variables declared (`v0`..)
    /// and `actions` as its body.
    fn workshop(n: usize, actions: &str) -> overrust_workshop::Program {
        let names: String = (0..n)
            .map(|i| {
                format!(
                    "		{i}: v{i}
"
                )
            })
            .collect();
        let text = format!(
            "variables
{{
	global:
{names}}}

rule(\"r\")
{{
	event
	{{
		Ongoing - Global;
	}}

	actions
	{{
{actions}	}}
}}
"
        );
        let mut d = Diagnostics::new();
        let p = overrust_workshop::parse_workshop(&text, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        p
    }

    const NEST: &str = "		Global.v2 = Count Of(Filtered Array(Global.v0, Count Of(Filtered Array(Global.v1, Current Array Element > 2)) > 0));
";

    /// The variant with tables is kept only when it is smaller.
    #[test]
    fn tables_are_kept_only_when_smaller() {
        let small = workshop(
            4,
            "		Global.v0 = 1;
",
        );
        let big = workshop(
            4,
            "		Global.v0 = 1;
		Global.v1 = 2;
",
        );
        assert!(sized(&small, true) < sized(&big, true));
        assert!(keep_tables(&small, &big, true), "smaller keeps");
        assert!(!keep_tables(&big, &small, true), "larger drops");
        // A tie goes to the plain program.
        let same = workshop(
            4,
            "		Global.v1 = 1;
",
        );
        assert_eq!(sized(&small, true), sized(&same, true));
        assert!(!keep_tables(&same, &small, true), "a tie drops");
    }

    /// A variant whose nesting pass fails (no global slot left, E0500)
    /// keeps its nest and counts smaller; it must not win.
    #[test]
    fn a_variant_that_cannot_be_finished_is_not_kept() {
        let full = workshop(128, NEST);
        let (n_full, bad_full) = sized_checked(&full, true);
        assert!(bad_full, "128 globals leave no slot for the nest");
        let roomy = workshop(100, NEST);
        let (n_roomy, bad_roomy) = sized_checked(&roomy, true);
        assert!(!bad_roomy);
        assert!(
            n_full < n_roomy,
            "the failed nest counts smaller: {n_full} {n_roomy}"
        );
        assert!(
            !keep_tables(&full, &roomy, true),
            "an error makes it ineligible"
        );
        // Where the plain program is the one that fails, the variant is kept.
        assert!(keep_tables(&roomy, &full, true));
    }

    /// The element limit is judged on the program with the temporaries
    /// the nesting pass adds (`sized`), not without them.
    #[test]
    fn the_limit_is_judged_with_the_temporaries() {
        let text = "variables
{
	global:
		0: a
		1: b
		2: result
}

rule(\"r\")
{
	event
	{
		Ongoing - Global;
	}

	actions
	{
		Global.result = Count Of(Filtered Array(Global.a, Count Of(Filtered Array(Global.b, Current Array Element > 2)) > 0));
	}
}
";
        let mut d = Diagnostics::new();
        let p = overrust_workshop::parse_workshop(text, 0, &mut d);
        assert!(!d.has_errors());
        assert!(sized(&p, true) > count(&p).elements);
        // Programs with nothing to move are sized as counted.
        let plain = "variables
{
	global:
		0: a
}

rule(\"r\")
{
	event
	{
		Ongoing - Global;
	}

	actions
	{
		Global.a = 1;
	}
}
";
        let q = overrust_workshop::parse_workshop(plain, 0, &mut d);
        assert_eq!(sized(&q, true), count(&q).elements);
    }

    /// Profiles taken without threads, as on WebAssembly, are the ones
    /// taken with them.
    #[test]
    fn profiles_without_threads_are_the_same() {
        let src = include_str!("../../../examples/streaks.ovr");
        let c = compile_str("streaks.ovr", src, Options::default()).0;
        let mut d = Diagnostics::new();
        let p = overrust_workshop::parse_workshop(&c.output.unwrap(), 0, &mut d);
        let worlds = ScenarioSet::default().list();
        let a = profile_all(&p, &worlds, true, None);
        let b = profile_all(&p, &worlds, false, None);
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
        assert!(a.iter().all(|x| !x.counts.is_empty()));
        // No world stops it, so each gives a profile.
        assert_eq!(a.len(), worlds.len());
    }

    /// A run the simulator stopped gives no profile: one overloaded tick,
    /// scaled to the others' duration, would decide alone. A program
    /// stopped in every world compiles as without a profile.
    #[test]
    fn a_stopped_run_gives_no_profile() {
        let src = "variables { global: 0: x 1: y }\nrule(\"spin\") { event { Ongoing - Global; } actions { While(True); Global.x += 1; End; } }\nrule(\"r\") { event { Ongoing - Global; } actions { For Global Variable(y, 0, 10, 1); Small Message(All Players(All Teams), Global.x * Global.x); End; } }\n";
        let mut d = Diagnostics::new();
        let p = overrust_workshop::parse_workshop(src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let worlds = ScenarioSet::default().list();
        assert!(profile_all(&p, &worlds, false, None).is_empty());
        assert!(profile_all(&p, &worlds, true, None).is_empty());
        for goal in [goal::Goal::Balanced, goal::Goal::Speed] {
            let opts = Options {
                goal,
                experimental: experimental::Experimental::only("outline"),
                ..Options::default()
            };
            let mut d = Diagnostics::new();
            let p = overrust_workshop::parse_workshop(src, 0, &mut d);
            let c = compile_program(p, opts);
            assert!(c.output.is_some(), "{goal:?}: {:?}", c.diags.list);
        }
    }

    #[test]
    fn workshop_text_with_a_test_value_is_refused() {
        // A `compile --test` build read back as a mode (review F3).
        let src = "variables { global: 0: x }\nrule(\"r\") { event { Ongoing - Global; } actions { Global.x = Test Shown Value(Null); Global.x = Test Shown Value(1); } }\n";
        let mut d = Diagnostics::new();
        let p = overrust_workshop::parse_workshop(src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let c = compile_program(p, Options::default());
        assert!(c.output.is_none());
        let e: Vec<_> = c.diags.list.iter().filter(|d| d.code == "E0474").collect();
        assert_eq!(e.len(), 1, "once per value: {:?}", c.diags.list);
        assert!(
            e[0].message.contains("Test Shown Value"),
            "{}",
            e[0].message
        );
    }

    /// The counts-only profile that hoisting takes is the full profile's
    /// counts, run for run: dropping the condition statistics must not
    /// change what the simulator does (a check of a condition that follows
    /// a false one is made quietly in the full profile only).
    #[test]
    fn a_lean_profile_has_the_counts_of_the_full_one() {
        let mut ran = 0;
        for (name, src) in [
            ("streaks.ovr", include_str!("../../../examples/streaks.ovr")),
            ("v09.ovr", include_str!("../../../verify/v09.ovr")),
            (
                "koth.ovr",
                include_str!("../../../bench/modes/koth/koth.ovr"),
            ),
        ] {
            let c = compile_str(name, src, Options::default()).0;
            let mut d = Diagnostics::new();
            let p = overrust_workshop::parse_workshop(&c.output.unwrap(), 0, &mut d);
            let worlds = ScenarioSet::default().list();
            let full = profile_scenarios(&p, &worlds, false, None, false, PROFILE_TICKS);
            let lean = profile_scenarios(&p, &worlds, false, None, true, PROFILE_TICKS);
            assert_eq!(full.len(), worlds.len(), "{name}");
            assert_eq!(full.len(), lean.len(), "{name}");
            for (a, b) in full.iter().zip(&lean) {
                assert_eq!(a.counts, b.counts, "{name}");
                assert_eq!(a.low, b.low, "{name}");
                assert_eq!(a.seconds, b.seconds, "{name}");
                assert!(b.values.is_empty() && b.conditions.is_empty(), "{name}");
            }
            ran += full
                .iter()
                .flat_map(|x| x.counts.iter().flatten())
                .filter(|&&n| n > 0)
                .count();
        }
        // The test would pass vacuously if nothing ran.
        assert!(ran > 0);
    }

    /// The same where it could differ: a later condition draws a random
    /// number. The full profile evaluates it quietly after an earlier one
    /// that is false and puts the generator back; the counts-only profile
    /// does not evaluate it, and must leave the generator as it was. And a
    /// run the simulator stops gives no profile in either.
    #[test]
    fn a_lean_profile_follows_random_conditions_and_stopped_runs() {
        let random = "variables { global: 0: x 1: n }
            rule(\"flip\") { event { Ongoing - Global; } actions { While(True); Global.x = Random Integer(0, 1); Wait(0.016, Ignore Condition); End; } }
            rule(\"draw\") { event { Ongoing - Global; } conditions { Global.x == 0; Random Integer(0, 9) > 4; } actions { Global.n += Random Integer(0, 9); Wait(0.016, Ignore Condition); Global.n += 1; } }
            rule(\"after\") { event { Ongoing - Global; } conditions { Global.n > 3; } actions { For Global Variable(x, 0, 3, 1); Global.n += Random Integer(0, 2); End; } }
";
        let spin = "variables { global: 0: x }
rule(\"spin\") { event { Ongoing - Global; } actions { While(True); Global.x += 1; End; } }
";
        let worlds = ScenarioSet::default().list();
        for (name, src, runs) in [("random", random, true), ("spin", spin, false)] {
            let mut d = Diagnostics::new();
            let p = overrust_workshop::parse_workshop(src, 0, &mut d);
            assert!(!d.has_errors(), "{name}: {:?}", d.list);
            let full = profile_scenarios(&p, &worlds, false, None, false, PROFILE_TICKS);
            let lean = profile_scenarios(&p, &worlds, false, None, true, PROFILE_TICKS);
            assert_eq!(full.len(), lean.len(), "{name}");
            assert_eq!(full.is_empty(), !runs, "{name}");
            for (a, b) in full.iter().zip(&lean) {
                assert_eq!(a.counts, b.counts, "{name}");
                assert_eq!(a.low, b.low, "{name}");
                assert_eq!(a.seconds, b.seconds, "{name}");
            }
            if runs {
                // The draws and the false checks happen.
                assert!(
                    lean.iter()
                        .flat_map(|x| x.counts.iter().flatten())
                        .any(|&n| n > 1)
                );
            }
        }
    }
}
