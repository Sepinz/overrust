//! `overrust`: the OverRust command-line compiler.

mod cost;
mod simulate;

use overrust_compiler::experimental::FLAGS;
use overrust_compiler::{Compilation, FsLoader, Options, compile};
use overrust_syntax::diag::{RenderOptions, render};
use overrust_syntax::{Severity, SourceMap};
use std::io::{IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

const USAGE: &str = "\
overrust - a Rust-inspired language for the Overwatch Workshop

USAGE:
    overrust <COMMAND> <FILE> [OPTIONS]
    overrust fmt [--check] <FILE>...
    overrust decompile <FILE> [-o FILE]
    overrust lsp

COMMANDS:
    compile   Compile to Workshop text (stdout, or -o FILE)
    check     Report diagnostics only
    stats     Compile and print element counts, variable use and timings
    simulate  Compile and run in the simulator: prints every action on the
              game (messages, HUDs, ...), the final variables and the work
              done per tick (`--seconds N`, default 10)
    cost      Profile: elements, simulated work in each scenario and server
              load kept apart; the costliest rules, conditions and
              actions; suggested changes (`--seconds N`, `--scenario`)
    fmt       Format source files in place (`--check`: only report the
              files that are not formatted; `-`: stdin to stdout)
    decompile Turn Workshop text (as copied from the game) into OverRust
              source (stdout, or -o FILE; `-` reads stdin)
    lsp       Run the language server on stdin and stdout (editors start
              this; see editors/vscode)

OPTIONS:
    -o, --output <FILE>   Write Workshop text to FILE
    --seconds <N>         How long `simulate` runs (default 10)
    --no-opt              Disable optimisations
    --goal <GOAL>         What optimisations may trade elements for:
                          size (fewest elements), balanced (default),
                          speed (least work), or a number: elements one
                          simulated action per second is worth
    --scenario <LIST>     Simulated games profile-guided decisions and
                          `cost` use: duel, skirmish, full, brawl or all
                          (comma-separated; default skirmish,full,brawl)
    --verbose-syntax      Emit function-call syntax instead of infix
    --portable            Output other Workshop tools also read (every
                          `End` written, no `^=`); a few more elements
    --experimental <LIST> Enable optimisations that rely on game behaviour
                          not yet verified in game (comma-separated, or
                          `all`; see `overrust --experimental help`)
    --color <WHEN>        auto | always | never (default: auto)
    -q, --quiet           Suppress warnings
    -h, --help            Show this help
    -V, --version         Show the version
";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Command {
    Compile,
    Check,
    Stats,
    Simulate,
    Cost,
}

#[derive(Debug)]
struct Args {
    cmd: Command,
    input: PathBuf,
    output: Option<PathBuf>,
    opts: Options,
    color: Option<bool>,
    quiet: bool,
    seconds: f64,
}

#[derive(Debug)]
enum Parsed {
    Lsp,
    Run(Args),
    Help,
    Version,
    ExperimentalHelp,
    Fmt {
        files: Vec<PathBuf>,
        check: bool,
    },
    Decompile {
        input: PathBuf,
        output: Option<PathBuf>,
    },
}

fn parse_decompile(argv: impl Iterator<Item = String>) -> Result<Parsed, String> {
    let mut input = None;
    let mut output = None;
    let mut it = argv;
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => return Ok(Parsed::Help),
            "-o" | "--output" => {
                let o = it.next().ok_or("`-o` needs a file name")?;
                output = Some(PathBuf::from(o));
            }
            s if s.starts_with('-') && s.len() > 1 => {
                return Err(format!("unknown `decompile` option `{s}`"));
            }
            s if input.is_none() => input = Some(PathBuf::from(s)),
            s => return Err(format!("unexpected argument `{s}`")),
        }
    }
    let input = input.ok_or("`decompile` needs a file (or `-` for stdin)")?;
    Ok(Parsed::Decompile { input, output })
}

fn parse_fmt(argv: impl Iterator<Item = String>) -> Result<Parsed, String> {
    let mut files = Vec::new();
    let mut check = false;
    for a in argv {
        match a.as_str() {
            "-h" | "--help" => return Ok(Parsed::Help),
            "--check" => check = true,
            s if s.starts_with('-') && s.len() > 1 => {
                return Err(format!("unknown `fmt` option `{s}`"));
            }
            s => files.push(PathBuf::from(s)),
        }
    }
    if files.is_empty() {
        return Err("`fmt` needs at least one file (or `-` for stdin)".into());
    }
    Ok(Parsed::Fmt { files, check })
}

fn parse_args(argv: impl IntoIterator<Item = String>) -> Result<Parsed, String> {
    let mut it = argv.into_iter().peekable();
    if it.peek().is_some_and(|a| a == "fmt") {
        it.next();
        return parse_fmt(it);
    }
    if it.peek().is_some_and(|a| a == "lsp") {
        return Ok(Parsed::Lsp);
    }
    if it.peek().is_some_and(|a| a == "decompile") {
        it.next();
        return parse_decompile(it);
    }
    let mut cmd = None;
    let mut input = None;
    let mut output = None;
    let mut opts = Options::default();
    let mut color = None;
    let mut quiet = false;
    let mut seconds = 10.0;
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => return Ok(Parsed::Help),
            "-V" | "--version" => return Ok(Parsed::Version),
            "-o" | "--output" => {
                output = Some(PathBuf::from(it.next().ok_or("`-o` needs a file name")?));
            }
            "--no-opt" => opts.optimize = false,
            "--goal" => {
                let v = it
                    .next()
                    .ok_or("`--goal` needs size, balanced, speed or a number")?;
                opts.goal = overrust_compiler::goal::Goal::parse(&v).ok_or_else(|| {
                    format!("`--goal` takes size, balanced, speed or a number, not `{v}`")
                })?;
            }
            "--scenario" => {
                let v = it
                    .next()
                    .ok_or("`--scenario` needs a comma-separated list of scenarios")?;
                opts.scenarios = overrust_workshop::sim::scenario::ScenarioSet::parse(&v)?;
            }
            "--seconds" => {
                let v = it.next().ok_or("`--seconds` needs a number")?;
                seconds = v
                    .parse::<f64>()
                    .ok()
                    .filter(|s| *s > 0.0 && s.is_finite())
                    .ok_or_else(|| format!("`--seconds` needs a positive number, not `{v}`"))?;
            }
            "--experimental" => {
                let list = it
                    .next()
                    .ok_or("`--experimental` needs a flag list (try `help`)")?;
                if list == "help" {
                    return Ok(Parsed::ExperimentalHelp);
                }
                for name in list.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                    if !opts.experimental.enable(name) {
                        return Err(format!(
                            "unknown experimental flag `{name}` (try `--experimental help`)"
                        ));
                    }
                }
            }
            "--verbose-syntax" => opts.emit.infix = false,
            "--portable" => {
                opts.portable = true;
                opts.emit.portable = true;
            }
            "-q" | "--quiet" => quiet = true,
            "--color" => {
                color = match it.next().as_deref() {
                    Some("auto") => None,
                    Some("always") => Some(true),
                    Some("never") => Some(false),
                    _ => return Err("`--color` takes auto, always or never".into()),
                }
            }
            s if s.starts_with('-') && s.len() > 1 => return Err(format!("unknown option `{s}`")),
            s if cmd.is_none() => {
                cmd = Some(match s {
                    "compile" | "c" => Command::Compile,
                    "check" => Command::Check,
                    "stats" => Command::Stats,
                    "simulate" | "sim" => Command::Simulate,
                    "cost" => Command::Cost,
                    other => {
                        return Err(format!("unknown command `{other}` (try `overrust --help`)"));
                    }
                })
            }
            s if input.is_none() => input = Some(PathBuf::from(s)),
            s => return Err(format!("unexpected argument `{s}`")),
        }
    }
    let Some(cmd) = cmd else {
        return Ok(Parsed::Help);
    };
    let input = input.ok_or("missing input file")?;
    Ok(Parsed::Run(Args {
        cmd,
        input,
        output,
        opts,
        color,
        quiet,
        seconds,
    }))
}

fn main() -> ExitCode {
    match parse_args(std::env::args().skip(1)) {
        Ok(Parsed::Run(a)) => run(&a),
        Ok(Parsed::Fmt { files, check }) => fmt(&files, check),
        Ok(Parsed::Decompile { input, output }) => decompile(&input, output.as_deref()),
        Ok(Parsed::Lsp) => {
            let stdin = std::io::stdin();
            match overrust_lsp::run(stdin.lock(), std::io::stdout()) {
                // The protocol's exit code: 0 only after `shutdown`.
                Ok(true) => ExitCode::SUCCESS,
                Ok(false) => ExitCode::FAILURE,
                Err(e) => {
                    eprintln!("overrust lsp: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        Ok(Parsed::Help) => {
            print!("{USAGE}");
            ExitCode::SUCCESS
        }
        Ok(Parsed::ExperimentalHelp) => {
            println!("Experimental optimisations (off by default):\n");
            for (name, check, what) in FLAGS {
                println!("    {name:<15} {what} [verification check {check}]");
            }
            println!("\nEnable with e.g. `--experimental <name>,<name>` or `--experimental all`.");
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

fn run(args: &Args) -> ExitCode {
    let start = Instant::now();
    let src = match std::fs::read_to_string(&args.input) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read `{}`: {e}", args.input.display());
            return ExitCode::from(2);
        }
    };
    let mut sm = SourceMap::new();
    let root = sm.add(args.input.to_string_lossy().into_owned(), src);
    let c = compile(&mut sm, root, &FsLoader, args.opts);
    report(&c, &sm, args);

    let Some(out) = &c.output else {
        // Still useful when the only problem is the element limit.
        if args.cmd == Command::Stats && c.counts.elements > 0 {
            print_stats(&c, start.elapsed());
        }
        return ExitCode::FAILURE;
    };
    match args.cmd {
        Command::Check => {}
        Command::Compile => {
            let res = match &args.output {
                Some(p) => std::fs::write(p, out),
                None => std::io::stdout().lock().write_all(out.as_bytes()),
            };
            if let Err(e) = res {
                eprintln!("error: cannot write output: {e}");
                return ExitCode::from(2);
            }
        }
        Command::Stats => print_stats(&c, start.elapsed()),
        Command::Cost => match cost::report(
            out,
            &rule_sources(&c, &sm),
            args.seconds,
            &args.opts.goal.name(),
            args.opts.scenarios,
        ) {
            Ok(r) => print!("{r}"),
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        },
        Command::Simulate => match simulate::report(out, args.seconds) {
            Ok(r) => print!("{r}"),
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        },
    }
    ExitCode::SUCCESS
}

/// `overrust decompile`: Workshop text to OverRust source.
fn decompile(input: &std::path::Path, output: Option<&std::path::Path>) -> ExitCode {
    let stdin = input.as_os_str() == "-";
    let text = if stdin {
        let mut s = String::new();
        std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).map(|_| s)
    } else {
        std::fs::read_to_string(input)
    };
    let text = match text {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: cannot read `{}`: {e}", input.display());
            return ExitCode::from(2);
        }
    };
    let d = overrust_compiler::decompile::decompile_workshop(&text);
    let mut sm = SourceMap::new();
    sm.add(input.to_string_lossy().into_owned(), text);
    let color = std::io::stderr().is_terminal();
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
fn fmt(files: &[PathBuf], check: bool) -> ExitCode {
    use overrust_syntax::format::{FormatError, format};
    let mut failed = false;
    let mut unformatted = 0usize;
    for path in files {
        let stdin = path.as_os_str() == "-";
        let src = if stdin {
            let mut s = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut s).map(|_| s)
        } else {
            std::fs::read_to_string(path)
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
                let color = std::io::stderr().is_terminal();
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

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn report(c: &Compilation, sm: &SourceMap, args: &Args) {
    let color = args
        .color
        .unwrap_or_else(|| std::io::stderr().is_terminal());
    let mut err = std::io::stderr().lock();
    let mut list: Vec<_> = c
        .diags
        .list
        .iter()
        .filter(|d| !args.quiet || d.severity == Severity::Error)
        .collect();
    list.sort_by_key(|d| (d.span.lo, d.span.hi));
    for d in &list {
        let _ = writeln!(err, "{}", render(d, sm, RenderOptions { color }));
    }
    let (e, w) = (c.diags.error_count(), c.diags.warning_count());
    if e > 0 {
        let _ = writeln!(err, "error: compilation failed with {e} error{}", plural(e));
    } else if w > 0 && !args.quiet {
        let _ = writeln!(err, "warning: {w} warning{} emitted", plural(w));
    }
}

fn print_stats(c: &Compilation, total: Duration) {
    use overrust_workshop::count::ELEMENT_LIMIT;
    let k = &c.counts;
    let pct = f64::from(k.elements) * 100.0 / ELEMENT_LIMIT as f64;
    println!(
        "elements    {:>7} / {ELEMENT_LIMIT} ({pct:.1}%)",
        k.elements
    );
    println!("rules       {:>7}", k.rules);
    println!("conditions  {:>7}", k.conditions);
    println!("actions     {:>7}", k.actions);
    let a = &c.alloc;
    println!(
        "global vars {:>7} / 128 ({} shared temporaries)",
        a.global_slots, a.shared_global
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
        assert!(args("compile").is_err());
        assert!(args("compile a.ovr --bogus").is_err());
        assert!(args("compile a.ovr --color sometimes").is_err());
        assert!(matches!(args(""), Ok(Parsed::Help)));
        assert!(args("compile a.ovr --experimental nope").is_err());
        assert!(args("compile a.ovr --experimental").is_err());
    }

    #[test]
    fn parses_fmt() {
        let Ok(Parsed::Fmt { files, check }) = args("fmt --check a.ovr b.ovr") else {
            panic!()
        };
        assert!(check);
        assert_eq!(files, vec![PathBuf::from("a.ovr"), PathBuf::from("b.ovr")]);
        assert!(args("fmt").is_err());
        let Ok(Parsed::Decompile { input, output }) = args("decompile a.ow -o b.ovr") else {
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
    fn simulate_reports_actions_and_work() {
        let src = "rule \"hi\" { small_message(all_players(), \"hello\"); }";
        let out = overrust_compiler::compile_str("a.ovr", src, Options::default())
            .0
            .output
            .unwrap();
        let r = simulate::report(&out, 1.0).unwrap();
        assert!(
            r.contains("Small Message({Player 0, Player 1, Player 2, Player 3}, hello)"),
            "{r}"
        );
        assert!(r.contains("work: "), "{r}");
    }

    #[test]
    fn parses_experimental_flags() {
        let Ok(Parsed::Run(a)) = args("compile a.ovr --experimental all") else {
            panic!()
        };
        assert_eq!(
            a.opts.experimental.enabled(),
            vec!["is-dead", "outline", "condition-order"]
        );
        // Flags promoted to defaults are no longer accepted.
        assert!(args("compile a.ovr --experimental shared-temps").is_err());
        assert!(matches!(
            args("--experimental help"),
            Ok(Parsed::ExperimentalHelp)
        ));
    }
}
