//! `overrust`: the OverRust command-line compiler.

mod accounting;
mod args;
#[cfg(not(target_arch = "wasm32"))]
mod clipboard;
mod clipping;
mod cost;
mod cost_fitted;
mod cost_load;
mod debugging;
mod explain;
mod explain_code;
mod fixwrite;
mod group;
mod help;
mod json;
mod mcp;
mod node;
mod pkgcmd;
mod project;
mod simulate;
mod simulate_json;
mod testing;
#[cfg(not(target_arch = "wasm32"))]
mod watch;
mod written;

use args::{Args, Command, Parsed, parse_args};
use overrust_compiler::experimental::{FLAGS, LIMITS};
use overrust_compiler::{Compilation, FsLoader, Options, compile};
use overrust_syntax::diag::{RenderOptions, render};
use overrust_syntax::{Severity, SourceMap};
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

fn main() -> ExitCode {
    // `overrust fmt - | head` closes standard output early: `print!` then
    // panics (the build unwinds, for the language server's sake). Stop
    // quietly instead, as an output error (exit code 2).
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let msg = info
            .payload()
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| info.payload().downcast_ref::<&str>().copied())
            .unwrap_or("");
        if msg.starts_with("failed printing to stdout") {
            std::process::exit(2);
        }
        default_hook(info);
    }));
    // Everything runs on a thread with a large stack: deeply nested input
    // must get a diagnostic, never a stack overflow (which cannot be caught).
    let worker = std::thread::Builder::new()
        .stack_size(overrust_compiler::STACK_SIZE)
        .spawn(real_main);
    match worker {
        Ok(h) => h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)),
        Err(_) => real_main(),
    }
}

/// Why the compiled program could not be read back for analysis: the
/// reader's first error. This happens only when the output is beyond what
/// the reader accepts, such as an expression nested deeper than 200 levels.
pub(crate) fn unreadable(d: &overrust_syntax::Diagnostics) -> String {
    let why = d
        .list
        .iter()
        .find(|x| x.severity == Severity::Error)
        .map_or_else(String::new, |x| format!(": {} ({})", x.message, x.code));
    format!("the compiled program could not be read back{why}")
}

/// Colour diagnostics when stderr is a terminal, unless `NO_COLOR` is set
/// to a non-empty value (no-color.org).
pub(crate) fn auto_color() -> bool {
    std::env::var_os("NO_COLOR").is_none_or(|v| v.is_empty()) && std::io::stderr().is_terminal()
}

fn real_main() -> ExitCode {
    match parse_args(std::env::args().skip(1)) {
        Ok(Parsed::Run(a)) => run(&a),
        Ok(Parsed::Fmt { files, check }) => fmt(&files, check),
        Ok(Parsed::Decompile {
            input,
            output,
            languages,
        }) => decompile(&input, output.as_deref(), &languages),
        Ok(Parsed::Migrate {
            input,
            output,
            scripts,
        }) => migrate(&input, output.as_deref(), scripts),
        Ok(Parsed::Compare {
            a,
            b,
            seconds,
            scenarios,
            no_opt,
        }) => compare(&a, &b, seconds, scenarios, no_opt),
        Ok(Parsed::Debug { run, commands }) => debugging::debug(&run, commands.as_deref()),
        Ok(Parsed::Dap) => debugging::dap(),
        Ok(Parsed::Trace(t)) => debugging::trace(&t),
        Ok(Parsed::Mcp) => mcp::serve(),
        Ok(Parsed::Pkg(cmd, flags)) => pkgcmd::run(&cmd, flags),
        Ok(Parsed::Lsp) => {
            match overrust_lsp::run_stdio(std::io::stdout(), Some(project::editor_packages())) {
                // The protocol's exit code: 0 only after `shutdown`.
                Ok(true) => ExitCode::SUCCESS,
                Ok(false) => ExitCode::FAILURE,
                Err(e) => {
                    eprintln!("overrust lsp: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Ok(Parsed::Help(text)) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Ok(Parsed::ExperimentalHelp) => {
            println!("Experimental optimisations (off by default):\n");
            for ((name, check, what), (_, limit)) in FLAGS.iter().zip(LIMITS) {
                println!("    {name:<15} {what} [verification check {check}]");
                println!(
                    "{:>20}{}\n",
                    "",
                    wrap(limit, 60).join(&format!("\n{:>20}", ""))
                );
            }
            println!("Enable with e.g. `--experimental <name>,<name>` or `--experimental all`.");
            println!("Each flag becomes a default once its check passes in the verification mode.");
            ExitCode::SUCCESS
        }
        Ok(Parsed::Version) => {
            println!("overrust {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::from(2)
        }
    }
}

/// Compiles a file in whichever language it is written in. A folder is
/// the project in it (`overrust check .`); an OverRust file inside a
/// project uses that project's dependencies.
fn compile_file(
    path: &std::path::Path,
    opts: Options,
    flags: project::Flags,
) -> Result<(Compilation, SourceMap), String> {
    compile_input(path, None, opts, flags)
}

/// [`compile_file`] for a file whose text is already read (standard input
/// can be read once).
fn compile_input(
    path: &std::path::Path,
    preread: Option<String>,
    opts: Options,
    flags: project::Flags,
) -> Result<(Compilation, SourceMap), String> {
    let stdin = path.as_os_str() == "-";
    let proj = if stdin {
        None
    } else if path.is_dir() {
        // The project the folder is in (`.` from any of its folders).
        let Some(dir) = project::find(path) else {
            return Err(format!(
                "`{}` has no {}: give a file, or create a project with `overrust new NAME`",
                path.display(),
                project::MANIFEST
            ));
        };
        Some(project::open_once(&dir, flags)?)
    } else if Language::of(path) == Language::OverRust {
        match project::find(path) {
            Some(dir) => Some(project::open_once(&dir, flags)?),
            None => None,
        }
    } else {
        None
    };
    let entry;
    let path = match &proj {
        Some(p) if path.is_dir() => {
            entry = p.entry.clone();
            entry.as_path()
        }
        _ => path,
    };
    let src = match preread {
        Some(s) => s,
        None => read_text(path)?,
    };
    let lang = Language::detect(path, &src);
    let mut sm = SourceMap::new();
    let name = if stdin {
        "<stdin>".to_string()
    } else {
        path.to_string_lossy().into_owned()
    };
    let root = sm.add(name, src);
    let c = match lang {
        Language::OverRust => match &proj {
            Some(p) => compile(&mut sm, root, &p.loader, opts),
            None => compile(&mut sm, root, &FsLoader, opts),
        },
        Language::Workshop => {
            let f = sm.file(root);
            let mut diags = overrust_syntax::Diagnostics::new();
            let prog = overrust_workshop::parse_workshop(&f.text, f.base, &mut diags);
            from_ir(prog, diags, opts)
        }
        Language::OverPy => compile_overpy(&mut sm, root, path, opts),
    };
    Ok((c, sm))
}

/// The text of `path` (or of standard input, for `-`).
fn read_text(path: &std::path::Path) -> Result<String, String> {
    if path.as_os_str() == "-" {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut s)
            .map(|_| s)
            .map_err(|e| format!("cannot read standard input: {e}"))
    } else {
        source_text(path).map_err(|e| format!("cannot read `{}`: {e}", path.display()))
    }
}

/// The text of a source file. Where it is not UTF-8 the error names the line.
pub(crate) fn source_text(path: &std::path::Path) -> std::io::Result<String> {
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

/// How many times `--fix` compiles again after writing fixes: a fix can
/// uncover the next problem (a missing `;` hides what follows it).
const FIX_ROUNDS: usize = 4;

/// `--fix`: compiles, writes the fixes the diagnostics carry to the files
/// of the program's own folder, and compiles again until nothing more is
/// fixed. Returns the last compilation, whose diagnostics are what is left.
fn fix_and_compile(args: &Args, opts: Options) -> Result<(Compilation, SourceMap), String> {
    if args.input.as_os_str() == "-" {
        return Err("`--fix` needs a file, not standard input".into());
    }
    for _ in 0..FIX_ROUNDS {
        let (c, sm) = compile_file(&args.input, opts, args.flags)?;
        let fixed = overrust_syntax::fix::apply(&sm, &c.diags.list, args.fix_guesses);
        let home = std::fs::canonicalize(&args.input).ok().map(|p| {
            if p.is_dir() {
                p
            } else {
                p.parent().map(std::path::Path::to_path_buf).unwrap_or(p)
            }
        });
        // Every file's fixed text is known; only now is anything written.
        let own: Vec<_> = fixed
            .iter()
            .filter(|f| {
                // Dependencies and the standard library are not this
                // program's to change.
                std::fs::canonicalize(&f.file)
                    .ok()
                    .zip(home.as_ref())
                    .is_some_and(|(p, h)| p.starts_with(h))
            })
            .collect();
        let list: Vec<_> = own
            .iter()
            .map(|f| fixwrite::Replacement {
                path: std::path::Path::new(&f.file),
                text: &f.text,
            })
            .collect();
        fixwrite::write_all(&list)?;
        let mut wrote = 0;
        for f in &own {
            eprintln!("fixed {} problem{} in {}", f.edits, plural(f.edits), f.file);
            wrote += f.edits;
        }
        if wrote == 0 {
            return Ok((c, sm));
        }
    }
    compile_file(&args.input, opts, args.flags)
}

/// Compiles an OverPy program, running its scripts and its post-compile
/// hook as `--allow-scripts` and `--allow-hooks` allow.
fn compile_overpy(
    sm: &mut SourceMap,
    root: overrust_syntax::FileId,
    path: &std::path::Path,
    opts: Options,
) -> Compilation {
    use overrust_compiler::overpy::{Scripting, Scripts};
    let mut diags = overrust_syntax::Diagnostics::new();
    let mut load = overrust_compiler::overpy::disk_loader();
    let mut node = node::Node::new();
    let scripting = Scripting {
        scripts: opts.allow_scripts.then_some(&mut node as &mut dyn Scripts),
        hooks: opts.allow_hooks,
    };
    let r = overrust_compiler::overpy::compile_with(
        sm,
        root,
        path,
        &mut load,
        match opts.per_player {
            Some(pp) => overrust_compiler::viewer::Tables::PerPlayer(pp),
            None => opts.translation.into(),
        },
        scripting,
        &mut diags,
    );
    let mut c = from_ir(r.program, diags, opts);
    if let (Some((hook, span)), Some(out)) = (r.post_compile_hook, &c.output) {
        let ran = std::fs::read_to_string(&hook)
            .map_err(|e| format!("cannot read it: {e}"))
            .and_then(|code| node.hook(&hook, &code, out));
        match ran {
            Ok(text) => c.output = Some(text),
            Err(e) => {
                c.diags.push(overrust_syntax::Diagnostic::error(
                    "E0983",
                    format!("the post-compile hook `{}` failed: {e}", hook.display()),
                    span,
                ));
                c.output = None;
            }
        }
    }
    c
}

/// The OverRust name of a value only tests have (`catalog/testing.def`)
/// that Workshop text `out` calls, if it calls one.
fn test_only_value(out: &str) -> Option<&'static str> {
    overrust_catalog::catalog()
        .values
        .iter()
        .filter(|f| f.tags.has(overrust_catalog::Tags::TEST))
        .find(|f| out.contains(&format!("{}(", f.wname)))
        .map(|f| f.ident)
}

/// The index of the test named `name` among the program's tests, found by
/// compiling it without tests.
fn test_index(args: &Args, name: &str) -> Result<usize, String> {
    let (c, _) = compile_file(&args.input, args.opts, args.flags)?;
    c.tests.iter().position(|t| t.name == name).ok_or_else(|| {
        let names: Vec<&str> = c.tests.iter().map(|t| t.name.as_str()).collect();
        match names.as_slice() {
            [] => format!("the program has no test `{name}` (it has no tests)"),
            n => format!(
                "the program has no test `{name}` (its tests: {})",
                n.join(", ")
            ),
        }
    })
}

/// Reads a prices file (`cost --prices`); kept for the whole run.
fn load_prices(
    path: &std::path::Path,
) -> Result<&'static overrust_workshop::sim::prices::Prices, String> {
    // A prices file is a few hundred bytes; refuse anything that cannot be
    // one before reading it.
    const MAX_PRICES_BYTES: u64 = 1 << 20;
    let len = std::fs::metadata(path)
        .map_err(|e| format!("cannot read `{}`: {e}", path.display()))?
        .len();
    if len > MAX_PRICES_BYTES {
        return Err(format!(
            "`{}` is {len} bytes: a prices file (written by verify/load/decode.py) is a few hundred",
            path.display()
        ));
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read `{}`: {e}", path.display()))?;
    let p = overrust_workshop::sim::prices::Prices::parse(&text)
        .map_err(|e| format!("{}:{e}", path.display()))?;
    Ok(Box::leak(Box::new(p)))
}

fn run(args: &Args) -> ExitCode {
    if args.cmd == Command::Watch {
        #[cfg(not(target_arch = "wasm32"))]
        return watch::run(args);
        #[cfg(target_arch = "wasm32")]
        return ExitCode::from(2);
    }
    let start = Instant::now();
    let mut opts = args.opts;
    if let Some(path) = &args.prices {
        match load_prices(path) {
            Ok(p) => opts.prices = Some(p),
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::from(2);
            }
        }
    }
    if let Some(name) = &args.test {
        match test_index(args, name) {
            Ok(i) => opts.test = Some(i),
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::from(2);
            }
        }
    }
    // `stats` and `cost` measure Workshop text as it is written, unless
    // `--optimise` asks for the optimiser's. (`simulate` reports behaviour,
    // and runs the optimised text as `compile` writes it.)
    let mut preread = None;
    let mut mode = written::COMPILED;
    // OverPy source: `stats` counts the text it compiles to, as written.
    let mut overpy = false;
    if written::measures(args) {
        match written::read(&args.input) {
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::from(2);
            }
            Ok(written::Input::Workshop(_)) if args.by_function || args.variables => {
                eprintln!(
                    "error: `--by-function` and `--variables` need OverRust source: Workshop text has no functions or locals to attribute"
                );
                return ExitCode::from(2);
            }
            Ok(written::Input::Workshop(text)) if !args.optimise => {
                return written::run(args, &opts, text, start);
            }
            Ok(written::Input::Workshop(text)) => {
                mode = written::workshop_mode(args);
                preread = Some(text);
            }
            Ok(written::Input::Source(text)) => {
                if args.optimise {
                    eprintln!(
                        "warning: `--optimise` changes nothing for source: it is always compiled"
                    );
                }
                overpy = text
                    .as_deref()
                    .is_some_and(|t| Language::detect(&args.input, t) == Language::OverPy);
                if overpy && (args.by_function || args.variables) {
                    eprintln!(
                        "error: `--by-function` and `--variables` need OverRust source: OverPy is compiled without the functions and allocator they report on (`stats` alone counts its variables and subroutines)"
                    );
                    return ExitCode::from(2);
                }
                preread = text;
            }
        }
    }
    let compiled = if args.fix {
        fix_and_compile(args, opts)
    } else {
        compile_input(&args.input, preread, opts, args.flags)
    };
    let (c, sm) = match compiled {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    report(&c, &sm, args);

    let Some(out) = &c.output else {
        // Still useful when the only problem is the element limit.
        if args.cmd == Command::Stats && c.counts.elements > 0 {
            if mode == written::OPTIMISED && !args.cost_json {
                written::print_unwritten(&c, start.elapsed());
            } else {
                print_stats_for(args, &c, &sm, mode, start.elapsed());
            }
        }
        return ExitCode::FAILURE;
    };
    match args.cmd {
        // `watch` returned above.
        Command::Check | Command::Watch => {}
        Command::Compile => {
            if args.test.is_some()
                && let Some(q) = test_only_value(out)
            {
                eprintln!(
                    "warning: this test reads `{q}`, which only the simulator answers (`overrust test`): the game refuses this text"
                );
            }
            // With `--copy`, the output goes to the clipboard instead of
            // the terminal, unless `-o -` asks for both.
            let res = match &args.output {
                Some(p) => std::fs::write(p, out),
                None if args.copy && !args.stdout => Ok(()),
                None => std::io::stdout().lock().write_all(out.as_bytes()),
            };
            if let Err(e) = res {
                eprintln!("error: cannot write output: {e}");
                return ExitCode::from(2);
            }
            if args.copy {
                #[cfg(not(target_arch = "wasm32"))]
                match clipboard::copy(out) {
                    Ok(tool) => eprintln!(
                        "copied {} elements ({} bytes) to the clipboard with {tool}",
                        c.counts.elements,
                        out.len()
                    ),
                    Err(e) => {
                        eprintln!("error: --copy: {e}");
                        return ExitCode::from(2);
                    }
                }
            }
            if let Some(p) = &args.source_map {
                let file = args
                    .output
                    .as_ref()
                    .map_or("-".into(), |o| o.to_string_lossy().into_owned());
                let map = json::source_map(&c.lines, &c.origins, &sm, &file);
                if let Err(e) = std::fs::write(p, map) {
                    eprintln!("error: cannot write `{}`: {e}", p.display());
                    return ExitCode::from(2);
                }
            }
        }
        Command::Stats => {
            // Workshop text after the optimiser is counted in the same
            // terms as text as written.
            // OverPy source, like Workshop text after the optimiser, is
            // counted from its output: its compilation tracks no variables
            // or subroutines of its own.
            let from_output = mode == written::OPTIMISED || overpy;
            if !from_output {
                print_stats_for(args, &c, &sm, mode, start.elapsed());
            } else if !written::print_output(&c, mode, start.elapsed(), args.cost_json) {
                if args.cost_json {
                    print!(
                        "{}",
                        accounting::json_compiled(&c, None, mode, start.elapsed())
                    );
                } else {
                    written::print_unwritten(&c, start.elapsed());
                }
            }
        }
        Command::Analyze => {
            print!(
                "{}",
                analysis_summary(&c, &sm, args.opts.tick_budget, args.opts.simulate.is_some())
            );
            if let Some(level) = args.deny
                && denied(&c, level)
            {
                return ExitCode::FAILURE;
            }
        }
        Command::Cost => match cost::report(
            out,
            &rule_sources(&c, &sm),
            &overrust_compiler::srcmap::SourceLines::new(&c, &sm),
            &cost::Settings {
                seconds: args.seconds,
                goal: &args.opts.goal.name(),
                set: args.opts.scenarios,
                conditions: args.conditions,
                prices: opts.prices,
                fitted: args.fitted,
                json: args.cost_json,
                mode,
            },
        ) {
            Ok(r) => print!("{r}"),
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        },
        Command::Explain => {
            if args.input.as_os_str() == "-" {
                // The program is compiled once per pass: it must be a file.
                eprintln!("error: `explain` needs a file, not standard input");
                return ExitCode::from(2);
            }
            // Baselines to compare with, never given out.
            let plain = Options {
                optimize: false,
                unshipped: true,
                ..args.opts
            };
            let r = compile_file(&args.input, plain, args.flags).and_then(|(p, psm)| {
                let off = explain_without(&args.input, args.opts)?;
                let without: Vec<explain::Without<'_>> = off
                    .iter()
                    .map(|(pass, what, (c, sm))| explain::Without {
                        pass,
                        what,
                        build: (c, sm),
                    })
                    .collect();
                explain::report((&p, &psm), (&c, &sm), &without, &args.opts.goal.name())
            });
            match r {
                Ok(r) => print!("{r}"),
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
        Command::Test => {
            if args.input.as_os_str() == "-" {
                // Each test compiles the program again: it must be a file.
                eprintln!("error: `test` needs a file, not standard input");
                return ExitCode::from(2);
            }
            let o = testing::RunOptions {
                filter: args.filter.as_deref(),
                exact: args.exact,
                seconds: args.seconds,
                seed: args.seed,
                ignored: args.ignored,
                strict: args.strict,
            };
            let ran = testing::run_all(&c, &o, args.opts, &|o| {
                compile_file(&args.input, o, args.flags)
            });
            if let Some(f) = o.filter.filter(|_| ran.is_empty()) {
                // A misspelt filter must not pass a CI job.
                if o.exact {
                    eprintln!("error: no test is named `{f}`");
                } else {
                    eprintln!("error: no test name contains `{f}`");
                }
                return ExitCode::from(2);
            }
            if args.json {
                print!("{}", testing::json_lines(&ran, c.tests.len()));
            } else {
                print!("{}", testing::human(&ran, c.tests.len(), o.strict));
            }
            if let Some(path) = &args.junit {
                let suite = args.input.display().to_string();
                if let Err(e) = std::fs::write(path, testing::junit(&ran, &suite)) {
                    eprintln!("error: cannot write {}: {e}", path.display());
                    return ExitCode::from(2);
                }
            }
            if !testing::all_passed(&ran) {
                return ExitCode::FAILURE;
            }
        }
        Command::Simulate => match simulate_world(args).and_then(|scenario| {
            simulate::run(
                out,
                &overrust_compiler::srcmap::SourceLines::new(&c, &sm),
                &simulate::Opts {
                    seconds: args.seconds,
                    scenario,
                    json: args.cost_json,
                    limit: args.limit,
                },
            )
        }) {
            Ok(r) => {
                print!("{}", r.text);
                if let Some(note) = r.note {
                    eprintln!("note: {note}");
                }
            }
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        },
    }
    ExitCode::SUCCESS
}

/// The world `simulate` runs in: the default one, or the one scenario
/// `--scenario` names.
fn simulate_world(
    args: &Args,
) -> Result<Option<&'static overrust_workshop::sim::scenario::Scenario>, String> {
    if args.opts.scenarios.is_default() {
        return Ok(None);
    }
    match args.opts.scenarios.list().as_slice() {
        [one] => Ok(Some(one)),
        more => Err(format!(
            "`simulate` runs one world: `--scenario` names {} (use a single name)",
            more.len()
        )),
    }
}

/// `overrust compare`: runs two programs in the simulator's worlds and
/// reports the first difference in what they do.
fn compare(
    a: &std::path::Path,
    b: &std::path::Path,
    seconds: f64,
    scenarios: overrust_workshop::sim::scenario::ScenarioSet,
    no_opt: bool,
) -> ExitCode {
    type Declared = Option<Vec<(overrust_workshop::VarScope, String)>>;
    let read = |p: &std::path::Path| -> Result<(overrust_workshop::Program, Declared), String> {
        // Workshop text is run as it is: optimising it first would hide
        // the optimiser's own mistakes from the comparison. Source files
        // run as they would ship (optimised) unless `--no-opt`. OverRust
        // source says which variables it declares: only those are state
        // (a parameter or pooled slot ends as whatever the build left).
        let text = read_text(p)?;
        let lang = Language::detect(p, &text);
        let opts = Options {
            optimize: !no_opt && lang != Language::Workshop,
            unshipped: no_opt,
            debug_info: lang == Language::OverRust,
            ..Options::default()
        };
        let (c, sm) = compile_input(p, Some(text), opts, project::Flags::default())?;
        let Some(out) = c.output else {
            for d in &c.diags.list {
                if d.severity == Severity::Error {
                    eprintln!("{}", render(d, &sm, RenderOptions { color: false }));
                }
            }
            return Err(format!("`{}` does not compile", p.display()));
        };
        // A warning in an unoptimised build only: what it does is wrong.
        for d in c.diags.list.iter().filter(|d| d.code == "E0504") {
            eprintln!("{}", render(d, &sm, RenderOptions { color: false }));
        }
        let mut d = overrust_syntax::Diagnostics::new();
        let declared = c
            .debug
            .filter(|_| lang == Language::OverRust)
            .map(|i| i.state);
        Ok((overrust_workshop::parse_workshop(&out, 0, &mut d), declared))
    };
    let ((pa, da), (pb, db)) = match (read(a), read(b)) {
        (Ok(x), Ok(y)) => (x, y),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    let ticks = (seconds / overrust_workshop::sim::TICK)
        .round()
        .clamp(1.0, 1e7) as u32;
    let worlds = scenarios.list();
    let declared = [da.as_deref(), db.as_deref()];
    let c = overrust_workshop::sim::compare::compare_declared(&pa, &pb, declared, &worlds, ticks);
    let code = match &c.difference {
        None => {
            let names: Vec<&str> = worlds.iter().map(|w| w.name).collect();
            println!("same behaviour in {} ({seconds} s each)", names.join(", "));
            ExitCode::SUCCESS
        }
        Some((world, why)) => {
            println!("different in `{world}`: {why}");
            ExitCode::FAILURE
        }
    };
    // A run a cap cut short: the comparison covers the ticks before the cut
    // when both runs were cut alike, else everything up to the first stop.
    // The `clipping:` line is always there, for scripts to require.
    if c.clips.is_empty() {
        println!("clipping: none");
    } else {
        let worlds: Vec<&str> = c.clips.iter().map(|w| w.world).collect();
        println!("clipping: clipped in {}", worlds.join(", "));
    }
    for w in &c.clips {
        for (path, clip) in [a, b].iter().zip(&w.clips) {
            let Some(k) = clip else { continue };
            let covered = match w.cut {
                Some(t) => format!("compared only before tick {t}"),
                None => format!("compared through tick {}", w.through),
            };
            println!(
                "`{}` was clipped in the {} world by {} at tick {} of {ticks}: {covered}",
                path.display(),
                w.world,
                k.cap.id(),
                k.tick
            );
        }
    }
    // A verdict is only as sure as what the simulator relied on.
    for (path, r) in [a, b].iter().zip(&c.reliance) {
        if let Some(line) = r.line(4) {
            println!("`{}` {line}", path.display());
        }
    }
    // On standard error: the report above is the same with or without.
    for (path, rules) in [a, b].iter().zip(&c.never_ran) {
        if let Some(note) = overrust_workshop::sim::never_ran::note(rules, simulate::NOTE_RULES) {
            eprintln!("note: `{}`: {note}", path.display());
        }
    }
    code
}

/// What a source file is written in, by its extension.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Language {
    OverRust,
    /// Workshop text, as the game copies it (`.ow`, `.txt`, `.workshop`).
    Workshop,
    /// OverPy source (`.opy`), compiled by OverRust's own OverPy front end.
    OverPy,
}

impl Language {
    fn of(path: &std::path::Path) -> Language {
        match path.extension().and_then(|e| e.to_str()) {
            Some(e) if ["ow", "txt", "workshop"].contains(&e.to_ascii_lowercase().as_str()) => {
                Language::Workshop
            }
            Some(e) if e.eq_ignore_ascii_case("opy") => Language::OverPy,
            _ => Language::OverRust,
        }
    }

    /// The language of text read from stdin: Workshop text when it is
    /// ([`overrust_debug::prepare::is_workshop`]); OverRust otherwise (an
    /// OverPy project needs its files on disk).
    fn sniff(text: &str) -> Language {
        if overrust_debug::prepare::is_workshop("-", text) {
            Language::Workshop
        } else {
            Language::OverRust
        }
    }

    /// The language of a file with this text: by its extension, and for a
    /// file that is not `.ovr` and whose extension does not tell (none, or
    /// `.bak`) by what the text is, as for standard input.
    fn detect(path: &std::path::Path, text: &str) -> Language {
        match Language::of(path) {
            Language::OverRust
                if !path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("ovr"))
                    && Language::sniff(text) == Language::Workshop =>
            {
                Language::Workshop
            }
            lang => lang,
        }
    }
}

/// Compiles a program already read into Workshop IR, keeping the reading's
/// diagnostics; nothing is compiled after an error.
fn from_ir(
    prog: overrust_workshop::Program,
    diags: overrust_syntax::Diagnostics,
    opts: Options,
) -> Compilation {
    if diags.has_errors() {
        return nothing_compiled(diags);
    }
    let mut c = overrust_compiler::compile_program(prog, opts);
    let mut all = diags;
    all.extend(std::mem::take(&mut c.diags));
    c.diags = all;
    c
}

/// A compilation of nothing: no output, and the diagnostics only.
fn nothing_compiled(diags: overrust_syntax::Diagnostics) -> Compilation {
    Compilation {
        output: None,
        diags,
        counts: Default::default(),
        alloc: Default::default(),
        timings: Default::default(),
        heaviest: Vec::new(),
        rule_sizes: Vec::new(),
        experimental: Vec::new(),
        rules: Vec::new(),
        lines: Vec::new(),
        origins: Vec::new(),
        tests: Vec::new(),
        analysis: Default::default(),
        debug: None,
        packages: Vec::new(),
        account: None,
    }
}

/// `overrust migrate`: an OverPy project to OverRust source, through the
/// Workshop IR (what the program does is kept; OverPy macros and defines
/// are expanded in the result).
fn migrate(input: &std::path::Path, output: Option<&std::path::Path>, scripts: bool) -> ExitCode {
    let text = match source_text(input) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: cannot read `{}`: {e}", input.display());
            return ExitCode::from(2);
        }
    };
    let mut sm = SourceMap::new();
    let root = sm.add(input.to_string_lossy().into_owned(), text);
    let mut diags = overrust_syntax::Diagnostics::new();
    let mut load = overrust_compiler::overpy::disk_loader();
    let mut node = node::Node::new();
    // The result of each macro script is written into the migrated
    // program. A post-compile hook is refused: it edits Workshop text.
    let scripting = overrust_compiler::overpy::Scripting {
        scripts: scripts.then_some(&mut node as &mut dyn overrust_compiler::overpy::Scripts),
        hooks: false,
    };
    let prog = overrust_compiler::overpy::compile_with(
        &mut sm,
        root,
        input,
        &mut load,
        overrust_compiler::viewer::Tables::None,
        scripting,
        &mut diags,
    )
    .program;
    let color = auto_color();
    for x in &diags.list {
        eprintln!("{}", render(x, &sm, RenderOptions { color }));
    }
    if diags.has_errors() {
        eprintln!("error: `{}` could not be migrated", input.display());
        return ExitCode::FAILURE;
    }
    let d = overrust_compiler::decompile::decompile(&prog);
    for x in &d.diags.list {
        eprintln!("{}", render(x, &sm, RenderOptions { color }));
    }
    let res = match output {
        Some(p) => std::fs::write(p, &d.source),
        None => std::io::stdout().lock().write_all(d.source.as_bytes()),
    };
    if let Err(e) = res {
        eprintln!("error: cannot write output: {e}");
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}

/// `overrust decompile`: Workshop text to OverRust source.
fn decompile(
    input: &std::path::Path,
    output: Option<&std::path::Path>,
    languages: &[&'static overrust_catalog::locale::Lang],
) -> ExitCode {
    let stdin = input.as_os_str() == "-";
    let text = if stdin {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).map(|_| s)
    } else {
        source_text(input)
    };
    let text = match text {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read `{}`: {e}", input.display());
            return ExitCode::from(2);
        }
    };
    // English is always read; a table of English adds nothing. With no
    // language named, every built-in language is read.
    let builtins: Vec<&'static overrust_catalog::locale::Lang>;
    let languages = if languages.is_empty() {
        builtins = overrust_catalog::locale::Lang::builtins().iter().collect();
        &builtins
    } else {
        languages
    };
    let refs: Vec<&overrust_workshop::Reader> = languages
        .iter()
        .filter(|l| !l.is_english())
        .map(|l| overrust_workshop::Reader::of(l))
        .collect();
    let d = overrust_compiler::decompile::decompile_workshop_in(&text, &refs);
    let mut sm = SourceMap::new();
    sm.add(input.to_string_lossy().into_owned(), text);
    let color = auto_color();
    for x in &d.diags.list {
        eprintln!("{}", render(x, &sm, RenderOptions { color }));
    }
    if d.diags.has_errors() {
        eprintln!(
            "error: `{}` could not be read as Workshop text",
            input.display()
        );
        return ExitCode::FAILURE;
    }
    let res = match output {
        Some(p) => std::fs::write(p, &d.source),
        None => std::io::stdout().lock().write_all(d.source.as_bytes()),
    };
    if let Err(e) = res {
        eprintln!("error: cannot write output: {e}");
        return ExitCode::from(2);
    }
    ExitCode::SUCCESS
}

/// `overrust fmt`: formats each file in place, or with `check` lists the
/// files that are not formatted. Exit status 1 when a file needs formatting
/// (with `check`) or could not be formatted.
/// The files `fmt` works on: a folder means its `.ovr` files (and those of
/// its subfolders, except hidden ones and `target`), and a name with `*` or
/// `?` matches files in its folder. Windows shells pass `*.ovr` as it is.
fn fmt_files(args: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
        let mut entries: Vec<_> = std::fs::read_dir(dir)?
            .flatten()
            .map(|e| e.path())
            .collect();
        entries.sort();
        for p in entries {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if p.is_dir() {
                if !name.starts_with('.') && name != "target" && name != "node_modules" {
                    walk(&p, out)?;
                }
            } else if p.extension().is_some_and(|e| e == "ovr") {
                out.push(p);
            }
        }
        Ok(())
    }
    fn matches(pat: &[char], name: &[char]) -> bool {
        match (pat.first(), name.first()) {
            (None, None) => true,
            (Some('*'), _) => {
                matches(&pat[1..], name) || (!name.is_empty() && matches(pat, &name[1..]))
            }
            (Some('?'), Some(_)) => matches(&pat[1..], &name[1..]),
            (Some(a), Some(b)) => a == b && matches(&pat[1..], &name[1..]),
            _ => false,
        }
    }
    let mut out = Vec::new();
    for a in args {
        let text = a.to_string_lossy();
        if text == "-" {
            out.push(a.clone());
        } else if a.is_dir() {
            walk(a, &mut out).map_err(|e| format!("cannot read `{}`: {e}", a.display()))?;
        } else if let Some(pat) = a
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|n| n.contains(['*', '?']))
        {
            let dir = a
                .parent()
                .filter(|d| !d.as_os_str().is_empty())
                .unwrap_or(std::path::Path::new("."));
            let pat: Vec<char> = pat.chars().collect();
            let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
                .map_err(|e| format!("cannot read `{}`: {e}", dir.display()))?
                .flatten()
                .filter(|e| e.path().is_file())
                .filter(|e| {
                    e.file_name()
                        .to_str()
                        .is_some_and(|n| matches(&pat, &n.chars().collect::<Vec<_>>()))
                })
                .map(|e| dir.join(e.file_name()))
                .collect();
            if found.is_empty() {
                return Err(format!("no file matches `{text}`"));
            }
            found.sort();
            out.extend(found);
        } else {
            out.push(a.clone());
        }
    }
    Ok(out)
}

fn fmt(files: &[PathBuf], check: bool) -> ExitCode {
    use overrust_syntax::format::{FormatError, format};
    let files = match fmt_files(files) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    let mut failed = false;
    let mut unformatted = 0usize;
    for path in &files {
        let stdin = path.as_os_str() == "-";
        let src = if stdin {
            let mut s = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).map(|_| s)
        } else {
            source_text(path)
        };
        let src = match src {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: cannot read `{}`: {e}", path.display());
                failed = true;
                continue;
            }
        };
        let out = match format(&src) {
            Ok(s) => s,
            Err(FormatError::Syntax(d)) => {
                let mut sm = SourceMap::new();
                sm.add(path.to_string_lossy().into_owned(), src);
                let color = auto_color();
                for d in d.list.iter().filter(|d| d.severity == Severity::Error) {
                    eprintln!("{}", render(d, &sm, RenderOptions { color }));
                }
                eprintln!(
                    "error: `{}` has syntax errors; not formatted",
                    path.display()
                );
                failed = true;
                continue;
            }
            Err(FormatError::Unstable(why)) => {
                eprintln!(
                    "error: formatter bug on `{}`: {why}; the file was left unchanged (please report it)",
                    path.display()
                );
                failed = true;
                continue;
            }
        };
        if stdin {
            print!("{out}");
            continue;
        }
        // Line endings are not a formatting difference.
        if src.replace("\r\n", "\n") == out {
            continue;
        }
        unformatted += 1;
        if check {
            println!("{}", path.display());
        } else if let Err(e) = std::fs::write(path, &out) {
            eprintln!("error: cannot write `{}`: {e}", path.display());
            failed = true;
        }
    }
    if failed || (check && unformatted > 0) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Splits `text` into lines of at most `width` characters, at spaces.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.len() + 1 + word.len() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_string()),
        }
    }
    lines
}

/// Whether a finding is as sure as `level` or surer.
fn denied(c: &Compilation, level: overrust_workshop::analysis::Confidence) -> bool {
    use overrust_workshop::analysis::Confidence;
    c.diags.list.iter().any(|d| {
        d.confidence
            .and_then(Confidence::parse)
            .is_some_and(|k| k >= level)
    })
}

/// `analyze`'s summary: findings by confidence, the heaviest stretches.
/// `simulated`: whether `--simulate` ran (its count is shown even when 0).
fn analysis_summary(c: &Compilation, sm: &SourceMap, budget: f64, simulated: bool) -> String {
    use std::fmt::Write as _;
    let mut s = String::new();
    let count = |k: &str| {
        c.diags
            .list
            .iter()
            .filter(|d| d.confidence == Some(k))
            .count()
    };
    let (p, m, h) = (count("proven"), count("possible"), count("heuristic"));
    let sim = count("simulated");
    let simulated = if simulated || sim > 0 {
        format!(", {sim} simulated")
    } else {
        String::new()
    };
    let _ = writeln!(
        s,
        "analysed {} rule{}: {p} proven{simulated}, {m} possible, {h} heuristic finding{}",
        c.analysis.rules,
        plural(c.analysis.rules),
        plural(p + m + h + sim)
    );
    if c.analysis.stretches.is_empty() {
        return s;
    }
    let _ = writeln!(
        s,
        "
heaviest work between waits (units; W0602 above {budget}):"
    );
    for (rule, work, span) in c.analysis.stretches.iter().take(5) {
        let at = json::position(sm, span.lo)
            .map_or(String::new(), |(f, l, col)| format!("  {f}:{l}:{col}"));
        let w = if work.is_finite() {
            format!("{work:.0}")
        } else {
            "unbounded".to_string()
        };
        let _ = writeln!(s, "    {w:>9}  {rule}{at}");
    }
    s
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn report(c: &Compilation, sm: &SourceMap, args: &Args) {
    let color = args.color.unwrap_or_else(auto_color);
    let mut err = std::io::stderr().lock();
    let mut list: Vec<_> = c
        .diags
        .list
        .iter()
        .filter(|d| !args.quiet || d.severity == Severity::Error)
        .collect();
    list.sort_by_key(|d| (d.span.lo, d.span.hi));
    if args.json {
        for d in &list {
            let _ = writeln!(err, "{}", json::diagnostic(d, sm));
        }
        return;
    }
    let limit = if args.all_diagnostics {
        usize::MAX
    } else {
        group::PER_CODE
    };
    let _ = write!(err, "{}", group::render_list(&list, sm, color, limit));
    let (e, w) = (c.diags.error_count(), c.diags.warning_count());
    if e > 0 {
        let _ = writeln!(err, "error: compilation failed with {e} error{}", plural(e));
    } else if w > 0 && !args.quiet {
        let _ = writeln!(err, "warning: {w} warning{} emitted", plural(w));
    }
}

/// `stats` of a compiled program: the usual report, then what the flags ask
/// for; or the JSON.
fn print_stats_for(args: &Args, c: &Compilation, sm: &SourceMap, mode: &str, total: Duration) {
    let report = overrust_compiler::account::by_function(c, sm);
    if args.cost_json {
        print!(
            "{}",
            accounting::json_compiled(c, report.as_ref(), mode, total)
        );
        return;
    }
    print_stats(c, mode, total);
    if args.variables {
        println!();
        print!("{}", accounting::variables_text(c));
    }
    if args.by_function {
        println!();
        match &report {
            Some(r) => print!("{}", accounting::by_function_text(r, args.top)),
            None => println!("elements by function: none (the program produced no text)"),
        }
    }
}

fn print_stats(c: &Compilation, mode: &str, total: Duration) {
    use overrust_workshop::count::ELEMENT_LIMIT;
    let k = &c.counts;
    let pct = f64::from(k.elements) * 100.0 / ELEMENT_LIMIT as f64;
    println!("mode        {mode}");
    println!(
        "elements    {:>7} / {ELEMENT_LIMIT} ({pct:.1}%)",
        k.elements
    );
    println!("rules       {:>7}", k.rules);
    println!("conditions  {:>7}", k.conditions);
    println!("actions     {:>7}", k.actions);
    let a = &c.alloc;
    println!(
        "global vars {:>7} / 128 ({} shared temporaries, {} hoisted)",
        a.declared_global, a.shared_global, a.hoisted_global
    );
    println!(
        "player vars {:>7} / 128 ({} shared temporaries)",
        a.player_slots, a.shared_player
    );
    if !c.experimental.is_empty() {
        println!("experimental {}", c.experimental.join(", "));
    }
    if !c.heaviest.is_empty() {
        println!("heaviest rules:");
        for (name, n) in &c.heaviest {
            println!("    {n:>7}  {name}");
        }
    }
    print!("{}", accounting::sizes_text(&c.rule_sizes));
    let t = &c.timings;
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    println!(
        "time        {:>7.2} ms (parse {:.2}, lower {:.2}, optimise {:.2}, allocate {:.2}, emit {:.2})",
        ms(total),
        ms(t.parse),
        ms(t.lower),
        ms(t.optimize),
        ms(t.alloc),
        ms(t.emit)
    );
}

/// Each emitted rule's name and source position (`file:line`).
fn rule_sources(c: &overrust_compiler::Compilation, sm: &SourceMap) -> Vec<(String, String)> {
    c.rules
        .iter()
        .map(|(name, origin)| {
            let at = origin
                .and_then(|sp| {
                    let f = sm.file(sm.lookup(sp.lo)?);
                    let (line, _) = f.line_col(sp.lo - f.base);
                    let base = f.name.rsplit(['/', '\\']).next().unwrap_or(&f.name);
                    Some(format!("{base}:{}", line + 1))
                })
                .unwrap_or_default();
            (name.clone(), at)
        })
        .collect()
}

/// For `explain`: the program compiled with each pass that ran turned off
/// (of the passes of one goal, only the goal's), default passes first, then the experimental ones enabled. A default
/// pass that was a flag (`living-players`, `long-strings`) is turned off
/// with its flag too, which would otherwise turn it back on; the flag's
/// own line then shows what the flag adds to the pass.
#[allow(clippy::type_complexity)]
fn explain_without(
    input: &std::path::Path,
    opts: Options,
) -> Result<Vec<(&'static str, &'static str, (Compilation, SourceMap))>, String> {
    if !opts.optimize {
        return Ok(Vec::new());
    }
    // Baselines to compare with, never given out.
    let opts = Options {
        unshipped: true,
        ..opts
    };
    let mut out = Vec::new();
    for p in overrust_compiler::passes::PASSES {
        // A pass of another goal changes nothing here.
        if opts.passes.is_on(p.name) && p.goal.is_none_or(|g| g == opts.goal) {
            let mut x = opts.experimental;
            x.disable(p.name);
            let o = Options {
                passes: opts.passes.without(p.name),
                experimental: x,
                ..opts
            };
            out.push((
                p.name,
                p.what,
                compile_file(input, o, project::Flags::default())?,
            ));
        }
    }
    for (name, _, what) in overrust_compiler::experimental::FLAGS {
        if opts.experimental.enabled().contains(name) {
            let mut x = opts.experimental;
            x.disable(name);
            let o = Options {
                experimental: x,
                ..opts
            };
            out.push((
                *name,
                *what,
                compile_file(input, o, project::Flags::default())?,
            ));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Result<Parsed, String> {
        parse_args(s.split_whitespace().map(String::from))
    }

    #[test]
    fn parses_compile_with_output() {
        let Ok(Parsed::Run(a)) = args("compile main.ovr -o out.txt --no-opt") else {
            panic!()
        };
        assert_eq!(a.cmd, Command::Compile);
        assert_eq!(a.input, PathBuf::from("main.ovr"));
        assert_eq!(a.output, Some(PathBuf::from("out.txt")));
        assert!(!a.opts.optimize);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(args("frobnicate x.ovr").is_err());
        // Without a file: the project around the current folder.
        match args("compile --locked") {
            Ok(Parsed::Run(a)) => {
                assert_eq!(a.input, PathBuf::from("."));
                assert!(a.flags.locked && !a.flags.offline);
            }
            other => panic!("{other:?}"),
        }
        assert!(args("compile a.ovr --bogus").is_err());
        assert!(args("compile a.ovr --color sometimes").is_err());
        assert!(matches!(args(""), Ok(Parsed::Help(_))));
        assert!(matches!(args("--explain E0464"), Ok(Parsed::Help(t)) if t.starts_with("E0464")));
        assert!(args("--explain E9999").is_err());
        assert!(
            matches!(args("--explain --help"), Ok(Parsed::Help(t)) if t.starts_with("overrust --explain"))
        );
        assert!(matches!(args("--explain w0601"), Ok(Parsed::Help(t)) if t.starts_with("W0601")));
        assert!(args("--explain").is_err());
        assert!(args("--explain E0464 more").is_err());
        assert!(args("compile a.ovr --experimental nope").is_err());
        assert!(args("compile a.ovr --experimental").is_err());
        assert!(args("compile a.ovr --message-format xml").is_err());
        match args("test a.ovr --filter add --exact") {
            Ok(Parsed::Run(a)) => assert!(a.exact && a.filter.as_deref() == Some("add")),
            other => panic!("{other:?}"),
        }
        assert!(args("compile a.ovr --exact").is_err());
        match args("test a.ovr --exact") {
            Err(e) => assert_eq!(e, "`--exact` needs `--filter`"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn help_for_each_command() {
        let help = |s: &str| match args(s) {
            Ok(Parsed::Help(t)) => t,
            other => panic!("{s}: {other:?}"),
        };
        assert!(help("help").contains("COMMANDS:"));
        assert!(help("--help").contains("COMMANDS:"));
        assert!(help("help compile").starts_with("overrust compile"));
        assert!(help("compile --help").starts_with("overrust compile"));
        assert!(help("sim a.ovr -h").starts_with("overrust simulate"));
        assert!(help("fmt --help").starts_with("overrust fmt"));
        assert!(help("compare -h").starts_with("overrust compare"));
        assert!(help("decompile -h").starts_with("overrust decompile"));
        assert!(help("lsp --help").starts_with("overrust lsp"));
        assert!(args("help frobnicate").is_err());
    }

    #[test]
    fn options_other_commands_take_are_rejected() {
        let e = args("check a.ovr -o out.ow").unwrap_err();
        assert!(e.contains("`check` does not take `-o`"), "{e}");
        let e = args("compile a.ovr --seconds 3").unwrap_err();
        assert!(e.contains("`compile` does not take `--seconds`"), "{e}");
        assert!(args("cost a.ovr --seconds 3").is_ok());
        assert!(args("compile - -o -").is_ok());
        assert!(args("lsp --stdio").is_ok());
        assert!(args("lsp extra").is_err());
    }

    #[test]
    fn message_format_json() {
        let Ok(Parsed::Run(a)) = args("check a.ovr --message-format json") else {
            panic!()
        };
        assert!(a.json);
    }

    #[test]
    fn stdin_language_is_sniffed() {
        let w = "settings\n{\n\tmain\n\t{\n\t}\n}\n\nrule(\"x\")\n{\n}\n";
        assert_eq!(Language::sniff(w), Language::Workshop);
        assert_eq!(Language::sniff("rule(\"x\") { }"), Language::Workshop);
        assert_eq!(
            Language::sniff("\u{feff}variables\n{\n}"),
            Language::Workshop
        );
        assert_eq!(
            Language::sniff("disabled rule (\"x\") {}"),
            Language::Workshop
        );
        assert_eq!(
            Language::sniff("settings { main { } }\nrule \"x\" { }"),
            Language::OverRust
        );
        assert_eq!(
            Language::sniff("rule \"x\" on joined {}"),
            Language::OverRust
        );
        assert_eq!(Language::sniff(""), Language::OverRust);
    }

    #[test]
    fn parses_fmt() {
        let Ok(Parsed::Fmt { files, check }) = args("fmt --check a.ovr b.ovr") else {
            panic!()
        };
        assert!(check);
        assert_eq!(files, vec![PathBuf::from("a.ovr"), PathBuf::from("b.ovr")]);
        assert!(args("fmt").is_err());
        let Ok(Parsed::Decompile { input, output, .. }) = args("decompile a.ow -o b.ovr") else {
            panic!()
        };
        assert_eq!(input, PathBuf::from("a.ow"));
        assert_eq!(output, Some(PathBuf::from("b.ovr")));
        assert!(args("decompile").is_err());
        assert!(args("fmt --bogus a.ovr").is_err());
    }

    #[test]
    fn parses_simulate() {
        let Ok(Parsed::Run(a)) = args("simulate a.ovr --seconds 2.5 --experimental outline") else {
            panic!()
        };
        assert_eq!(a.cmd, Command::Simulate);
        assert_eq!(a.seconds, 2.5);
        assert!(a.opts.experimental.outline);
        assert!(args("sim a.ovr --seconds 0").is_err());
        assert!(args("sim a.ovr --seconds x").is_err());
    }

    #[test]
    fn parses_simulate_json_with_the_other_options() {
        let Ok(Parsed::Run(a)) = args(
            "simulate a.ovr --json --seconds 2 --scenario duel --no-opt --experimental outline",
        ) else {
            panic!()
        };
        assert!(a.cost_json && !a.opts.optimize);
        assert_eq!(a.seconds, 2.0);
        assert_eq!(simulate_world(&a).unwrap().map(|s| s.name), Some("duel"));
        let Ok(Parsed::Run(many)) = args("simulate a.ovr --scenario all") else {
            panic!()
        };
        assert!(simulate_world(&many).is_err());
        let Ok(Parsed::Run(plain)) = args("simulate a.ovr") else {
            panic!()
        };
        assert!(simulate_world(&plain).unwrap().is_none());
        assert!(args("compile a.ovr --json").is_err());
        // Options only some commands take are refused by the others.
        assert!(args("check a.ovr --limit 3").is_err());
        let Ok(Parsed::Run(l)) = args("simulate a.ovr --json --limit 3") else {
            panic!()
        };
        assert_eq!(l.limit, Some(3));
        assert!(args("simulate a.ovr --limit x").is_err());
        assert!(args("cost a.ovr --scenario duel").is_ok());
    }

    #[test]
    fn parses_cost() {
        use overrust_workshop::sim::ConditionModel;
        let Ok(Parsed::Run(a)) = args("cost a.ovr --conditions on-change --prices p.toml --json")
        else {
            panic!()
        };
        assert_eq!(a.cmd, Command::Cost);
        assert_eq!(a.conditions, ConditionModel::OnChange);
        assert_eq!(a.prices, Some(PathBuf::from("p.toml")));
        assert!(a.cost_json);
        let Ok(Parsed::Run(d)) = args("cost a.ovr") else {
            panic!()
        };
        assert_eq!(d.conditions, ConditionModel::OnChangeStrict);
        assert!(args("cost a.ovr --conditions sometimes").is_err());
        for other in [
            "compile a.ovr --json",
            "simulate a.ovr --prices p.toml",
            "check a.ovr --conditions on-change",
        ] {
            assert!(args(other).is_err(), "{other}");
        }
    }

    #[test]
    fn explain_turns_a_promoted_pass_off_with_its_flag() {
        // With `--experimental long-strings`, turning off only the pass
        // left the flag running it: the pass's line showed +0.
        let dir = std::env::temp_dir().join(format!("overrust-explain-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.ovr");
        let text = "x".repeat(127);
        std::fs::write(
            &path,
            format!("rule \"r\" {{ small_message(all_players(Team::AllTeams), \"{text}\"); }}"),
        )
        .unwrap();
        let mut opts = Options::default();
        opts.experimental.long_strings = true;
        let strings = |c: &Compilation| {
            c.output
                .as_deref()
                .expect("compiles")
                .matches("Custom String(")
                .count()
        };
        let full = compile_file(&path, opts, project::Flags::default()).unwrap();
        assert_eq!(strings(&full.0), 1);
        let without = explain_without(&path, opts).unwrap();
        let pass = without.iter().find(|w| w.0 == "long-strings").unwrap();
        assert_eq!(strings(&pass.2.0), 2, "the pass is off with its flag");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_malformed_prices_file_says_where() {
        let dir = std::env::temp_dir().join(format!("overrust-prices-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bad.toml");
        std::fs::write(&path, "version = 1\nnoise = x\n").unwrap();
        let e = load_prices(&path).unwrap_err();
        assert!(e.ends_with("bad.toml:2:9: expected a number"), "{e}");
        assert!(load_prices(&dir.join("missing.toml")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_analyze() {
        use overrust_workshop::analysis::Confidence;
        let Ok(Parsed::Run(a)) = args("analyze a.ovr --all --deny possible --tick-budget 500")
        else {
            panic!()
        };
        assert_eq!(a.cmd, Command::Analyze);
        assert_eq!(a.opts.analysis, overrust_compiler::analysis::Level::All);
        assert_eq!(a.deny, Some(Confidence::Possible));
        assert_eq!(a.opts.tick_budget, 500.0);
        assert!(args("analyze a.ovr --deny sure").is_err());
        assert!(args("analyze a.ovr --tick-budget -1").is_err());
        assert!(args("compile a.ovr --all").is_err());
        assert!(args("compile a.ovr --deny proven").is_err());
        assert!(args("check a.ovr --tick-budget 100").is_ok());
    }

    #[test]
    fn analyze_summarises_and_denies() {
        use overrust_workshop::analysis::Confidence;
        let src = "global n: Number = 0;
                   rule \"spin\" {
    loop { n += 1; }
}
                   rule \"heavy\" {
    for i in 0..3000 { n += i; }
}
";
        let opts = Options {
            analysis: overrust_compiler::analysis::Level::All,
            ..Options::default()
        };
        let mut sm = SourceMap::new();
        let root = sm.add("a.ovr", src);
        let c = compile(&mut sm, root, &FsLoader, opts);
        let s = analysis_summary(&c, &sm, 2000.0, false);
        assert!(
            s.starts_with("analysed 2 rules: 1 proven, 0 possible, 1 heuristic findings"),
            "{s}"
        );
        assert!(s.contains("unbounded  spin  a.ovr:3:5"), "{s}");
        assert!(s.contains("heavy  a.ovr:6:5"), "{s}");
        assert!(denied(&c, Confidence::Proven));
        let json = c
            .diags
            .list
            .iter()
            .map(|d| json::diagnostic(d, &sm))
            .collect::<Vec<_>>()
            .join(
                "
",
            );
        assert!(
            json.contains("\"severity\":\"note\",\"code\":\"W0602\""),
            "{json}"
        );
        assert!(json.contains("\"confidence\":\"proven\""), "{json}");
    }

    #[test]
    fn simulate_reports_actions_and_work() {
        let src = "rule \"hi\" { small_message(all_players(), \"hello\"); }";
        let out = overrust_compiler::compile_str("a.ovr", src, Options::default())
            .0
            .output
            .unwrap();
        let none = overrust_compiler::srcmap::SourceLines::default();
        let r = simulate::report(&out, &none, 1.0).unwrap();
        // The global rules' first pass runs before any player is present
        // (`s1-init-order`, 2026-12-07): the message reaches nobody.
        assert!(r.contains("0.000s  Small Message({}, hello)\n"), "{r}");
        assert!(r.contains("work: "), "{r}");
    }

    #[test]
    fn simulate_names_source_lines_and_where_it_stopped() {
        let src = "global n: Number = 0;\n\
                   rule \"hi\" {\n    small_message(all_players(), \"hello\");\n}\n\
                   rule \"spin\" {\n    while true {\n        n += 1;\n    }\n}\n";
        let (c, sm) = overrust_compiler::compile_str("a.ovr", src, Options::default());
        let out = c.output.clone().unwrap();
        let lines = overrust_compiler::srcmap::SourceLines::new(&c, &sm);
        let r = simulate::report(&out, &lines, 1.0).unwrap();
        assert!(r.contains("hello)   [a.ovr:3]"), "{r}");
        assert!(r.contains("stopped at 0.000s, in a.ovr:"), "{r}");
    }

    #[test]
    fn cost_names_the_source_line_of_each_action() {
        let src = "global n: Number = 0;\n\
                   fn bump() {\n    n += 1;\n}\n\
                   rule \"tick\" {\n    bump();\n    wait(0.016);\n    r#loop();\n}\n";
        let (c, sm) = overrust_compiler::compile_str("a.ovr", src, Options::default());
        let out = c.output.as_deref().unwrap();
        let lines = overrust_compiler::srcmap::SourceLines::new(&c, &sm);
        let r = cost::report(
            out,
            &rule_sources(&c, &sm),
            &lines,
            &cost::Settings {
                seconds: 1.0,
                goal: "balanced",
                set: Default::default(),
                conditions: Default::default(),
                prices: None,
                fitted: None,
                json: false,
                mode: "compiled",
            },
        )
        .unwrap();
        // The inlined body names its line and the call; the wait its own.
        assert!(r.contains("a.ovr:3 via a.ovr:6]"), "{r}");
        assert!(r.contains("a.ovr:7]"), "{r}");
    }

    #[test]
    fn cost_runs_past_a_warmup_and_says_when_it_did_not() {
        let Ok(Parsed::Run(d)) = args("cost a.ovr") else {
            panic!()
        };
        assert_eq!(d.seconds, args::COST_SECONDS);
        let Ok(Parsed::Run(s)) = args("simulate a.ovr") else {
            panic!()
        };
        assert_eq!(s.seconds, 10.0, "only cost's default is longer");
        // A 20 s warmup begun at the start, then a 300 s round.
        let src = "global n: Number = 0;\n\
                   rule \"warmup\" {\n    wait(20);\n    n = 1;\n    wait(300);\n}\n\
                   rule \"play\" when n == 1 {\n    small_message(all_players(), \"go\");\n}\n";
        let (c, sm) = overrust_compiler::compile_str("a.ovr", src, Options::default());
        let out = c.output.as_deref().unwrap();
        let lines = overrust_compiler::srcmap::SourceLines::new(&c, &sm);
        let run = |seconds: f64, json: bool| {
            cost::report(
                out,
                &rule_sources(&c, &sm),
                &lines,
                &cost::Settings {
                    seconds,
                    goal: "balanced",
                    set: Default::default(),
                    conditions: Default::default(),
                    prices: None,
                    fitted: None,
                    json,
                    mode: "compiled",
                },
            )
            .unwrap()
        };
        let short = run(10.0, false);
        assert!(
            short.contains(
                "note: the run ended at 10.0 s with rule \"warmup\" in a wait begun at the start \
                 that ends at 20.0 s"
            ) && short.contains("`--seconds 50` runs past it"),
            "{short}"
        );
        assert!(run(10.0, true).contains("\"waiting\":[{\"rule\":\"warmup\",\"until\":20"));
        // Past the warmup, the round's wait began in play: no note.
        let long = run(30.0, false);
        assert!(!long.contains("note: the run ended"), "{long}");
        assert!(run(30.0, true).contains("\"waiting\":[]"));
    }

    #[test]
    fn parses_experimental_flags() {
        let Ok(Parsed::Run(a)) = args("compile a.ovr --experimental all") else {
            panic!()
        };
        let every: Vec<_> = FLAGS.iter().map(|f| f.0).collect();
        assert_eq!(a.opts.experimental.enabled(), every);
        assert_eq!(
            &every[..4],
            ["outline", "condition-order", "long-strings", "f32-fold"]
        );
        let Ok(Parsed::Run(a)) = args("compile a.ovr --experimental living-players,no-churn")
        else {
            panic!()
        };
        assert_eq!(
            a.opts.experimental.enabled(),
            vec!["no-churn", "living-players"]
        );
        // Flags promoted to defaults are no longer accepted.
        assert!(args("compile a.ovr --experimental shared-temps").is_err());
        assert!(matches!(
            args("--experimental help"),
            Ok(Parsed::ExperimentalHelp)
        ));
    }
}
