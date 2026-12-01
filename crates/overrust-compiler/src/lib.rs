//! The OverRust compiler.
//!
//! Pipeline: parse (all modules) → lower (resolve + type check + IR) →
//! optimise → allocate variables → count elements → emit Workshop text.

pub mod alloc;
pub mod analysis;
pub mod condorder;
pub mod debuginfo;
pub mod decompile;
pub mod defaults;
pub mod experimental;
pub mod goal;
mod hoist;
pub mod index;
pub mod lower;
pub mod opt;
mod outline;
pub mod overpy;
pub mod passes;
pub mod settings;
pub mod srcmap;
pub mod strmerge;
mod substitute;
pub mod types;

use overrust_syntax::ast::{Ast, ItemKind};
use overrust_syntax::{Diagnostic, Diagnostics, FileId, Interner, SourceMap, Span, parser};
use overrust_workshop::count::{Counter, Counts, ELEMENT_LIMIT, count};
use overrust_workshop::emit::emit_mapped;
use overrust_workshop::sim::scenario::ScenarioSet;
use overrust_workshop::sim::{Profile, envelope};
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
    /// The default passes that run when `optimize` is set (`--no-opt=NAME`
    /// turns one off).
    pub passes: passes::Passes,
    /// Which static-analysis findings to report.
    pub analysis: analysis::Level,
    /// The work a rule may do between two waits before W0602.
    pub tick_budget: f64,
    /// Also run the program in simulated games for the analysis
    /// (`analyze --simulate`: W0650-W0653).
    pub simulate: Option<overrust_workshop::analysis::Simulate>,
    /// Measure each rule's heaviest stretch of work between waits
    /// (`Compilation::analysis`), as `analyze` lists them.
    pub stretches: bool,
    /// Build [`Compilation::debug`] (the debugger's view of variables).
    pub debug_info: bool,
    /// Gives every local a Workshop variable of its own, with no sharing
    /// between locals or rules. A testing aid: a program must behave the
    /// same either way, which checks the live ranges slot sharing relies
    /// on. It can run out of variables where sharing would not.
    pub isolate_locals: bool,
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
            passes: passes::Passes::default(),
            analysis: analysis::Level::default(),
            tick_budget: overrust_workshop::analysis::DEFAULT_TICK_BUDGET,
            simulate: None,
            stretches: false,
            debug_info: false,
            isolate_locals: false,
        }
    }
}

/// Loads module files (`mod foo;` → `foo.ovr` next to the parent file).
pub trait FileLoader {
    fn load(&self, path: &Path) -> std::io::Result<String>;
}

/// The stack size for threads that compile or simulate. The parser, the
/// lowering and the simulator recurse over expressions, so a pathological
/// program (a chain of 10,000 `||`) needs far more than the 1 MiB main
/// thread of Windows. The memory is reserved, not used, until it is needed.
pub const STACK_SIZE: usize = 512 << 20;

pub struct FsLoader;

impl FileLoader for FsLoader {
    fn load(&self, path: &Path) -> std::io::Result<String> {
        std::fs::read_to_string(path)
    }
}

/// In-memory loader for tests and the language server.
#[derive(Default)]
pub struct MemLoader {
    pub files: Vec<(PathBuf, String)>,
}

impl FileLoader for MemLoader {
    fn load(&self, path: &Path) -> std::io::Result<String> {
        self.files
            .iter()
            .find(|(p, _)| p == path)
            .map(|(_, s)| s.clone())
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "not found"))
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
    /// [`Options::debug_info`].
    pub debug: Option<debuginfo::DebugInfo>,
}

const HEAVIEST: usize = 10;

/// Simulated ticks (5 seconds) profiled to price outlining.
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
    parse_all(sm, root, loader, &mut ast, &mut interner, &mut diags);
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
    let mut diags = Diagnostics::new();
    let mut timings = Timings::default();
    let mut int = Interner::new();
    let mut ast = Ast::default();

    let t = Instant::now();
    parse_all(sm, root, loader, &mut ast, &mut int, &mut diags);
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
            experimental: opts.experimental.enabled(),
            rules: Vec::new(),
            lines: Vec::new(),
            origins: Vec::new(),
            tests: Vec::new(),
            analysis: analysis::Summary::default(),
            debug: None,
        }
    };
    if diags.has_errors() {
        return fail(diags, timings);
    }

    let t = Instant::now();
    let tests = lower::tests(&ast, &mut int);
    let mut lowered =
        lower::lower_with_test(&ast, &mut int, sm, &mut diags, opts.test, opts.debug_info);
    timings.lower = t.elapsed();
    if diags.has_errors() {
        return fail(diags, timings);
    }

    let t = Instant::now();
    if opts.optimize && opts.passes.fold() {
        opt::optimize(&mut lowered.b, &mut lowered.rules, opts.experimental);
    }
    if opts.optimize && opts.passes.inline_locals() {
        substitute::substitute_single_use(&mut lowered);
    }
    timings.optimize = t.elapsed();

    check_event_values(&lowered, &mut diags);
    if diags.has_errors() {
        return fail(diags, timings);
    }

    let t = Instant::now();
    let alloc = alloc::allocate(&mut lowered, &int, opts.isolate_locals, &mut diags);
    timings.alloc = t.elapsed();
    if diags.has_errors() {
        return fail(diags, timings);
    }

    let t = Instant::now();
    let mut prog = std::mem::take(&mut lowered.b.prog);
    prog.rules = std::mem::take(&mut lowered.rules);
    prog.subroutine_names = lowered.subroutine_names.clone();
    prog.settings = settings_text(&ast, sm, &mut diags);
    if opts.optimize {
        optimize_within_limit(&mut prog, &opts, &mut diags);
    }
    // Verified in game (check A7): blocks that close a rule need no `End`.
    prog.omit_trailing_end = !opts.portable;
    let declared = |list: &[lower::VarInfo]| {
        let mut v = vec![false; lower::MAX_VARS];
        for g in list {
            if let Some(x) = v.get_mut(usize::from(g.idx.0)) {
                *x = true;
            }
        }
        v
    };
    let summary = analysis::run(
        &prog,
        analysis::Input {
            level: opts.analysis,
            tick_budget: opts.tick_budget,
            simulate: opts.simulate,
            user_globals: Some(declared(&lowered.globals)),
            user_players: Some(declared(&lowered.players)),
            allows: &lowered.allows,
            stretches: opts.stretches,
        },
        &mut diags,
    );
    let counts = count(&prog);
    fill_element_count(&mut prog, counts.elements);
    if counts.elements > ELEMENT_LIMIT {
        diags.push(
            Diagnostic::error(
                "E0501",
                format!(
                    "the program uses {} elements, over the Workshop limit of {ELEMENT_LIMIT}",
                    counts.elements
                ),
                Span::DUMMY,
            )
            .with_help("run `overrust stats` to see which rules are heaviest"),
        );
    }
    let debug = opts
        .debug_info
        .then(|| debuginfo::build(&lowered, &ast, &int, prog.origins.len()));
    let (output, lines) = emit_mapped(&prog, opts.emit);
    timings.emit = t.elapsed();
    let output = (!diags.has_errors()).then_some(output);
    let heaviest = heaviest_rules(&prog);
    let rules = prog
        .rules
        .iter()
        .map(|r| (r.name.clone(), r.origin))
        .collect();
    diags.dedup();
    Compilation {
        output,
        diags,
        counts,
        alloc,
        timings,
        heaviest,
        experimental: opts.experimental.enabled(),
        rules,
        lines,
        origins: std::mem::take(&mut prog.origins),
        tests,
        analysis: summary,
        debug,
    }
}

/// E0504: a value of a player event (`Event Player`, `Victim`, ...) in an
/// `Ongoing - Global` rule. The game refuses to paste such a mode.
/// Lowering reports these where the value is written; this backstop on the
/// final IR catches any that reach a global rule another way.
fn check_event_values(lowered: &lower::Lowered, diags: &mut Diagnostics) {
    use overrust_workshop::check::event_values_in_global_rule;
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

fn parse_all(
    sm: &mut SourceMap,
    root: FileId,
    loader: &dyn FileLoader,
    ast: &mut Ast,
    int: &mut Interner,
    diags: &mut Diagnostics,
) {
    let mut queue = vec![root];
    let mut loaded: Vec<PathBuf> = vec![PathBuf::from(&sm.file(root).name)];
    while let Some(fid) = queue.pop() {
        let (text, base, name) = {
            let f = sm.file(fid);
            (f.text.clone(), f.base, f.name.clone())
        };
        let before = ast.items.len();
        parser::parse_file(&text, base, ast, int, diags);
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
            match loader.load(&path) {
                Ok(src) => {
                    loaded.push(path.clone());
                    let id = sm.add(path.to_string_lossy().into_owned(), src);
                    queue.push(id);
                }
                Err(e) => diags.push(
                    Diagnostic::error("E0503", format!("cannot load module `{m}`: {e}"), span)
                        .with_note(format!("looked for `{}`", path.display())),
                ),
            }
        }
    }
}

/// Compiles a program that is already Workshop IR (read from Workshop text
/// or from another language): its variables and subroutines keep their
/// names and slots, and it goes through the same optimisations, counting
/// and emission as OverRust source.
pub fn compile_program(prog: overrust_workshop::Program, opts: Options) -> Compilation {
    let mut diags = Diagnostics::new();
    let mut timings = Timings::default();
    let t = Instant::now();
    let mut prog = prog;
    if opts.optimize && opts.passes.fold() {
        let mut rules = std::mem::take(&mut prog.rules);
        let mut b = overrust_workshop::build::Builder::from_program(prog);
        opt::optimize(&mut b, &mut rules, opts.experimental);
        prog = b.prog;
        prog.rules = rules;
    }
    timings.optimize = t.elapsed();
    let t = Instant::now();
    if opts.optimize {
        optimize_within_limit(&mut prog, &opts, &mut diags);
    }
    prog.omit_trailing_end = !opts.portable;
    let summary = analysis::run(
        &prog,
        analysis::Input {
            level: opts.analysis,
            tick_budget: opts.tick_budget,
            simulate: opts.simulate,
            user_globals: None,
            user_players: None,
            allows: &[],
            stretches: opts.stretches,
        },
        &mut diags,
    );
    let counts = count(&prog);
    if counts.elements > ELEMENT_LIMIT {
        diags.push(Diagnostic::error(
            "E0501",
            format!(
                "the program uses {} elements, over the Workshop limit of {ELEMENT_LIMIT}",
                counts.elements
            ),
            Span::DUMMY,
        ));
    }
    let (output, lines) = emit_mapped(&prog, opts.emit);
    timings.emit = t.elapsed();
    let output = (!diags.has_errors()).then_some(output);
    let heaviest = heaviest_rules(&prog);
    let rules = prog
        .rules
        .iter()
        .map(|r| (r.name.clone(), r.origin))
        .collect();
    Compilation {
        output,
        diags,
        counts,
        alloc: Default::default(),
        timings,
        heaviest,
        experimental: opts.experimental.enabled(),
        rules,
        lines,
        origins: std::mem::take(&mut prog.origins),
        tests: Vec::new(),
        analysis: summary,
        debug: None,
    }
}

/// Convenience: compile a single in-memory source string.
pub fn compile_str(name: &str, src: &str, opts: Options) -> (Compilation, SourceMap) {
    let mut sm = SourceMap::new();
    let root = sm.add(name, src);
    let c = compile(&mut sm, root, &MemLoader::default(), opts);
    (c, sm)
}

/// Profile-guided passes on the final IR. A profile is taken only when a
/// decision depends on one, and covers every scenario: costs are charged
/// at the most any scenario shows and savings credited at the least.
/// Runs [`optimize_ir`]; if a goal that spends elements for speed takes
/// the program over the element limit, optimises for size instead (with a
/// warning). The copy this needs is kept only for programs large enough
/// to be at risk.
fn optimize_within_limit(
    prog: &mut overrust_workshop::Program,
    opts: &Options,
    diags: &mut Diagnostics,
) {
    let at_risk = opts.goal != goal::Goal::Size && count(prog).elements > ELEMENT_LIMIT / 4;
    let before = at_risk.then(|| prog.clone());
    optimize_ir(prog, opts);
    let Some(before) = before else { return };
    let n = count(prog).elements;
    if n <= ELEMENT_LIMIT {
        return;
    }
    *prog = before;
    optimize_ir(
        prog,
        &Options {
            goal: goal::Goal::Size,
            ..*opts
        },
    );
    diags.push(Diagnostic::warning(
        "W0502",
        format!(
            "optimising for the chosen goal gave {n} elements, over the Workshop limit of {ELEMENT_LIMIT}: optimised for size (`--goal size`) instead"
        ),
        Span::DUMMY,
    ));
}

/// Profiles `p` in each scenario. The scenarios are independent: with
/// `threads`, each runs on a thread of its own, and one that cannot get a
/// thread (WebAssembly has none) runs here instead. The simulator is
/// deterministic, so the profiles are the same either way.
fn profile_all(
    p: &overrust_workshop::Program,
    worlds: &[&'static overrust_workshop::sim::scenario::Scenario],
    threads: bool,
) -> Vec<Profile> {
    let one = |s: &overrust_workshop::sim::scenario::Scenario| {
        overrust_workshop::sim::profile(p, &s.config(PROFILE_TICKS)).1
    };
    if !threads {
        return worlds.iter().map(|s| one(s)).collect();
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
            .map(|h| match h {
                Ok(h) => h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
                Err(s) => one(s),
            })
            .collect()
    })
}

fn optimize_ir(prog: &mut overrust_workshop::Program, opts: &Options) {
    let worlds = opts.scenarios.list();
    let run = |p: &overrust_workshop::Program| profile_all(p, &worlds, true);
    let mut profiles: Option<Vec<Profile>> = None;
    // Same behaviour and the same actions: the profiles stay valid.
    if opts.experimental.condition_order {
        let ps = run(prog);
        condorder::order_conditions(prog, &ps);
        profiles = Some(ps);
    }
    // `speed` always needs a profile. `balanced` needs one only for a move
    // out of a loop that costs elements: hoist by elements first, and again
    // from the start with a profile if such a move came up.
    if opts.goal == goal::Goal::Speed && opts.passes.hoist() && profiles.is_none() {
        profiles = Some(run(prog));
    }
    if opts.passes.hoist() {
        let env = profiles.as_deref().map(envelope);
        let before = (env.is_none() && opts.goal != goal::Goal::Size)
            .then(|| (prog.rules.clone(), prog.global_names.clone()));
        let mut done = hoist::hoist(prog, env.as_ref(), opts.goal);
        if let Some(before) = before.filter(|_| done.wants_profile) {
            (prog.rules, prog.global_names) = before;
            let ps = run(prog);
            done = hoist::hoist(prog, Some(&envelope(&ps)), opts.goal);
            profiles = Some(ps);
        }
        if done.moved > 0 {
            // The profiles describe the program before hoisting.
            profiles = None;
        }
    }
    if opts.experimental.outline {
        let ps = profiles.unwrap_or_else(|| run(prog));
        outline::outline(prog, Some(&envelope(&ps)), opts.goal.rate());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Profiles taken without threads, as on WebAssembly, are the ones
    /// taken with them.
    #[test]
    fn profiles_without_threads_are_the_same() {
        let src = include_str!("../../../examples/streaks.ovr");
        let c = compile_str("streaks.ovr", src, Options::default()).0;
        let mut d = Diagnostics::new();
        let p = overrust_workshop::parse_workshop(&c.output.unwrap(), 0, &mut d);
        let worlds = ScenarioSet::default().list();
        let a = profile_all(&p, &worlds, true);
        let b = profile_all(&p, &worlds, false);
        assert_eq!(format!("{a:?}"), format!("{b:?}"));
        assert!(a.iter().all(|x| !x.counts.is_empty()));
    }
}
