//! `overrust debug`, `overrust dap` and `overrust trace`: the debugger
//! (crates/overrust-debug) on the command line.

use crate::args::Parsed;
use crate::help;
use overrust_debug::prepare::{Prepared, Target, prepare};
use overrust_debug::repl::Repl;
use overrust_debug::session::Session;
use overrust_debug::trace::{DEFAULT_LIMIT, TraceOptions, record};
use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::process::ExitCode;

/// What `debug` and `trace` share: the program and its run.
#[derive(Debug, Default)]
pub(crate) struct RunTarget {
    pub(crate) input: PathBuf,
    pub(crate) target: Target,
}

#[derive(Debug)]
pub(crate) struct TraceArgs {
    pub(crate) run: RunTarget,
    pub(crate) opts: TraceOptions,
    pub(crate) summary: bool,
    pub(crate) json: bool,
    pub(crate) top: usize,
}

fn number<T: std::str::FromStr>(
    it: &mut impl Iterator<Item = String>,
    flag: &str,
) -> Result<T, String> {
    let v = it
        .next()
        .ok_or_else(|| format!("`{flag}` needs a number"))?;
    v.parse()
        .map_err(|_| format!("`{flag}` needs a number, not `{v}`"))
}

/// Options `debug` and `trace` share; false when `a` is not one.
fn common(
    a: &str,
    it: &mut impl Iterator<Item = String>,
    run: &mut RunTarget,
) -> Result<bool, String> {
    match a {
        "--test" => run.target.test = Some(it.next().ok_or("`--test` needs a test name")?),
        "--seconds" => {
            let s: f64 = number(it, "--seconds")?;
            if !(s > 0.0 && s.is_finite()) {
                return Err("`--seconds` needs a positive number".into());
            }
            run.target.seconds = Some(s);
        }
        "--seed" => run.target.seed = Some(number(it, "--seed")?),
        "--no-opt" => run.target.optimize = false,
        "--goal" => run.target.goal = crate::args::goal_arg(it.next())?,
        "--experimental" => {
            if !crate::args::experimental_arg(it.next(), &mut run.target.experimental)? {
                return Err(
                    "`--experimental help` is a command of its own: `overrust --experimental help`"
                        .into(),
                );
            }
        }
        _ => return Ok(false),
    }
    Ok(true)
}

fn input(s: &str, run: &mut RunTarget, cmd: &str) -> Result<(), String> {
    if s.starts_with('-') && s.len() > 1 {
        return Err(format!("unknown `{cmd}` option `{s}`"));
    }
    if !run.input.as_os_str().is_empty() {
        return Err(format!("unexpected argument `{s}`"));
    }
    run.input = PathBuf::from(s);
    Ok(())
}

pub(crate) fn parse_debug(argv: impl Iterator<Item = String>) -> Result<Parsed, String> {
    let mut run = RunTarget {
        target: Target {
            optimize: true,
            ..Target::default()
        },
        ..RunTarget::default()
    };
    let mut commands = None;
    let mut it = argv;
    while let Some(a) = it.next() {
        if common(&a, &mut it, &mut run)? {
            continue;
        }
        match a.as_str() {
            "-h" | "--help" => return Ok(Parsed::Help(help::command("debug").unwrap_or_default())),
            "--commands" => {
                commands = Some(PathBuf::from(it.next().ok_or("`--commands` needs a file")?));
            }
            "--stop-on-entry" => run.target.stop_on_entry = true,
            s => input(s, &mut run, "debug")?,
        }
    }
    if run.input.as_os_str().is_empty() {
        return Err("`debug` needs a file".into());
    }
    Ok(Parsed::Debug { run, commands })
}

pub(crate) fn parse_trace(argv: impl Iterator<Item = String>) -> Result<Parsed, String> {
    let mut run = RunTarget {
        target: Target {
            optimize: true,
            ..Target::default()
        },
        ..RunTarget::default()
    };
    let mut opts = TraceOptions::default();
    let mut summary = false;
    let mut json = false;
    let mut top = 20;
    let mut it = argv;
    while let Some(a) = it.next() {
        if common(&a, &mut it, &mut run)? {
            continue;
        }
        match a.as_str() {
            "-h" | "--help" => return Ok(Parsed::Help(help::command("trace").unwrap_or_default())),
            "--rule" => opts.rules.push(it.next().ok_or("`--rule` needs a name")?),
            "--line" => {
                let v = it.next().ok_or("`--line` needs FILE:LINE or LINE")?;
                let (f, l) = v.rsplit_once(':').unwrap_or(("", v.as_str()));
                let l = l
                    .parse()
                    .map_err(|_| format!("`--line` needs FILE:LINE or LINE, not `{v}`"))?;
                opts.lines.push((f.to_string(), l));
            }
            "--var" => opts
                .vars
                .push(it.next().ok_or("`--var` needs a variable name, or *")?),
            "--values" => opts.values = true,
            "--no-actions" => opts.actions = false,
            "--from" => {
                let s: f64 = number(&mut it, "--from")?;
                opts.from_tick = (s / overrust_workshop::sim::TICK).max(0.0) as u32;
            }
            "--limit" => opts.limit = number(&mut it, "--limit")?,
            "--summary" => summary = true,
            "--top" => top = number(&mut it, "--top")?,
            "--message-format" => {
                json = match it.next().as_deref() {
                    Some("human") => false,
                    Some("json") => true,
                    _ => return Err("`--message-format` takes human or json".into()),
                }
            }
            s => input(s, &mut run, "trace")?,
        }
    }
    if run.input.as_os_str().is_empty() {
        return Err("`trace` needs a file".into());
    }
    Ok(Parsed::Trace(Box::new(TraceArgs {
        run,
        opts,
        summary,
        json,
        top,
    })))
}

/// Compiles the program for debugging, reporting failures.
pub(crate) fn load(run: &RunTarget) -> Result<Prepared, String> {
    let path = run.input.to_string_lossy().into_owned();
    let text = overrust_compiler::source_text(&run.input)
        .map_err(|e| format!("error: cannot read `{path}`: {e}"))?;
    let mut target = run.target.clone();
    if target.seconds.is_none() && target.test.is_none() {
        target.seconds = Some(60.0);
    }
    let (packages, root_deps) = crate::project::packages_of(&run.input, Default::default())?;
    let loader = crate::project::ProjectLoader {
        packages,
        root_deps,
    };
    prepare(&path, text, &loader, &target)
}

/// The exit code where [`load`] fails: 2 for a file that cannot be read, as
/// in every command, 1 for a program with errors.
fn not_loaded(run: &RunTarget) -> ExitCode {
    if overrust_compiler::source_text(&run.input).is_err() {
        ExitCode::from(2)
    } else {
        ExitCode::FAILURE
    }
}

pub(crate) fn debug(run: &RunTarget, commands: Option<&std::path::Path>) -> ExitCode {
    let p = match load(run) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return not_loaded(run);
        }
    };
    for w in &p.warnings {
        eprintln!("{w}");
    }
    let map = std::sync::Arc::clone(&p.launch.map);
    let (tx, rx) = std::sync::mpsc::channel();
    let s = Session::start(p.launch, move |e| {
        let _ = tx.send(e);
    });
    let mut repl = Repl::new(s, rx, map);
    let lines: Box<dyn Iterator<Item = String>> = match commands {
        Some(f) if f.as_os_str() != "-" => match std::fs::read_to_string(f) {
            Ok(t) => Box::new(
                t.lines()
                    .map(str::to_string)
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            Err(e) => {
                eprintln!("error: cannot read `{}`: {e}", f.display());
                return ExitCode::from(2);
            }
        },
        _ => Box::new(std::io::stdin().lock().lines().map_while(Result::ok)),
    };
    let interactive = commands.is_none() && std::io::stdin().is_terminal();
    let echo = !interactive;
    let mut out = std::io::stdout();
    if interactive {
        let _ = writeln!(
            out,
            "overrust debugger: `break LINE`, then `run` (`help` lists the commands)"
        );
    }
    let prompt = |out: &mut std::io::Stdout| {
        if interactive {
            let _ = write!(out, "(ovr) ");
            let _ = out.flush();
        }
    };
    prompt(&mut out);
    for line in lines {
        if echo && !line.trim().is_empty() {
            let _ = writeln!(out, "(ovr) {line}");
        }
        match repl.command(&line) {
            Some(t) => {
                let _ = write!(out, "{t}");
            }
            None => break,
        }
        prompt(&mut out);
    }
    repl.close();
    ExitCode::SUCCESS
}

pub(crate) fn dap() -> ExitCode {
    let stdin = std::io::stdin();
    match overrust_debug::dap::serve_with(
        stdin.lock(),
        std::io::stdout(),
        Some(std::sync::Arc::new(|p: &std::path::Path| {
            crate::project::packages_of(p, Default::default())
        })),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("overrust dap: {e}");
            ExitCode::FAILURE
        }
    }
}

pub(crate) fn trace(a: &TraceArgs) -> ExitCode {
    let p = match load(&a.run) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("{e}");
            return not_loaded(&a.run);
        }
    };
    // The values it prints would be wrong for no reason given.
    for w in (p.warnings.iter()).filter(|w| w.starts_with("warning[E0504]")) {
        eprintln!("{w}");
    }
    let mut opts = a.opts.clone();
    if a.summary && opts.limit == DEFAULT_LIMIT {
        // Only the counts are printed.
        opts.limit = 0;
    }
    let t = record(&p.launch, &opts);
    let text = if a.json {
        t.json(&p.launch).to_string() + "\n"
    } else if a.summary {
        t.summary_text(&p.launch, a.top)
    } else {
        t.text(&p.launch)
    };
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes());
    ExitCode::SUCCESS
}
