//! `stats` and `cost` of Workshop text.
//!
//! Workshop text is measured as written: read, counted and run exactly as
//! it is, with nothing optimised, lowered again, renumbered or dropped.
//! `--optimise` measures what the optimiser makes of it instead. OverRust
//! and OverPy source has no text to measure as written: it is compiled, and
//! the compiled output measured.
//!
//! Every report says which it is, by the `mode` it names.

use crate::args::{Args, Command};
use crate::{Language, Options, SourceMap, nothing_compiled, read_text, report};
use overrust_syntax::Diagnostics;
use overrust_workshop::count::ELEMENT_LIMIT;
use overrust_workshop::written::{Slots, Written, analyse};
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// Workshop text, measured as written.
pub(crate) const AS_WRITTEN: &str = "as written";
/// Workshop text, measured after the optimiser.
pub(crate) const OPTIMISED: &str = "after optimisation";
/// OverRust or OverPy source, measured as compiled.
pub(crate) const COMPILED: &str = "compiled";

/// An input of a command that measures.
pub(crate) enum Input {
    /// Workshop text.
    Workshop(String),
    /// Anything else: source to compile (its text, if it was read).
    Source(Option<String>),
}

/// Reads the input of `stats` and `cost` far enough to know
/// whether it is Workshop text.
pub(crate) fn read(path: &std::path::Path) -> Result<Input, String> {
    if path.is_dir() {
        return Ok(Input::Source(None));
    }
    let text = read_text(path)?;
    Ok(if Language::detect(path, &text) == Language::Workshop {
        Input::Workshop(text)
    } else {
        Input::Source(Some(text))
    })
}

/// The measuring commands (`stats`, `cost`) that look at Workshop text as written unless
/// `--optimise` says otherwise.
pub(crate) fn measures(args: &Args) -> bool {
    matches!(args.cmd, Command::Stats | Command::Cost)
}

/// The mode of a measurement of Workshop text.
pub(crate) fn workshop_mode(args: &Args) -> &'static str {
    if args.optimise { OPTIMISED } else { AS_WRITTEN }
}

/// Runs the command on Workshop text as written.
pub(crate) fn run(args: &Args, opts: &Options, text: String, start: Instant) -> ExitCode {
    let name = if args.input.as_os_str() == "-" {
        "<stdin>".to_string()
    } else {
        args.input.to_string_lossy().into_owned()
    };
    let mut sm = SourceMap::new();
    let root = sm.add(name, text);
    let f = sm.file(root);
    let mut diags = Diagnostics::new();
    let prog = overrust_workshop::parse_workshop(&f.text, f.base, &mut diags);
    // A name the Workshop does not take is refused as compiling refuses it.
    overrust_compiler::check_names(&prog, &mut diags);
    // The reader drops a disabled condition and says so; the count has it.
    diags.list.retain(|d| d.code != "W0700");
    let failed = diags.has_errors();
    let c = nothing_compiled(diags);
    report(&c, &sm, args);
    if failed {
        return ExitCode::FAILURE;
    }
    match args.cmd {
        Command::Stats => {
            let w = analyse(&prog);
            print(&w, AS_WRITTEN, start.elapsed(), None, args.cost_json);
            // As a compilation does, fail a program over the game's limit.
            if w.counts.elements > ELEMENT_LIMIT {
                eprintln!(
                    "error[E0501]: the program uses {} elements, over the Workshop limit of {ELEMENT_LIMIT}",
                    w.counts.elements
                );
                return ExitCode::FAILURE;
            }
        }
        Command::Cost => {
            let text = sm.file(root).text.clone();
            let lines = overrust_compiler::srcmap::SourceLines::new(&c, &sm);
            let settings = crate::cost::Settings {
                seconds: args.seconds,
                goal: &args.opts.goal.name(),
                set: args.opts.scenarios,
                conditions: args.conditions,
                prices: opts.prices,
                fitted: args.fitted,
                json: args.cost_json,
                mode: AS_WRITTEN,
            };
            match crate::cost::report(&text, &[], &lines, &settings) {
                Ok(r) => print!("{r}"),
                Err(e) => {
                    eprintln!("error: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
        _ => unreachable!("only the measuring commands come here"),
    }
    ExitCode::SUCCESS
}

/// The report of `stats` on a program counted by [`analyse`]. `compiled`
/// has what only a compilation knows (see [`Compiled`]).
pub(crate) fn print(
    w: &Written,
    mode: &str,
    total: Duration,
    compiled: Option<&Compiled>,
    json: bool,
) {
    if json {
        print!("{}", crate::accounting::json_written(w, mode, total));
        return;
    }
    let k = &w.counts;
    let pct = f64::from(k.elements) * 100.0 / ELEMENT_LIMIT as f64;
    println!("mode        {mode}");
    println!(
        "elements    {:>7} / {ELEMENT_LIMIT} ({pct:.1}%)",
        k.elements
    );
    println!("rules       {:>7}", k.rules);
    println!("conditions  {:>7}", k.conditions);
    println!("actions     {:>7}", k.actions);
    println!(
        "disabled    {:>7} rules, {} conditions, {} actions (counted above)",
        w.disabled_rules, w.disabled_conditions, w.disabled_actions
    );
    println!(
        "global vars {:>7} / 128 {}",
        w.globals.declared,
        slots(&w.globals)
    );
    println!(
        "player vars {:>7} / 128 {}",
        w.players.declared,
        slots(&w.players)
    );
    println!(
        "subroutines {:>7} / 128 ({} rules, {} used)",
        w.subroutines_declared, w.subroutine_rules, w.subroutines_used
    );
    println!("strings     {:>7}", w.strings);
    if let Some(c) = compiled
        && !c.experimental.is_empty()
    {
        println!("experimental {}", c.experimental.join(", "));
    }
    if !w.heaviest.is_empty() {
        println!("heaviest rules:");
        for (name, n) in &w.heaviest {
            println!("    {n:>7}  {name}");
        }
    }
    print!("{}", crate::accounting::sizes_text(&w.sizes));
    let ms = |d: Duration| d.as_secs_f64() * 1000.0;
    match compiled {
        Some(c) => println!(
            "time        {:>7.2} ms (parse {:.2}, lower {:.2}, optimise {:.2}, allocate {:.2}, emit {:.2})",
            ms(total),
            ms(c.timings.parse),
            ms(c.timings.lower),
            ms(c.timings.optimize),
            ms(c.timings.alloc),
            ms(c.timings.emit)
        ),
        None => println!("time        {:>7.2} ms (read and count)", ms(total)),
    }
}

/// What only compiling tells.
pub(crate) struct Compiled<'a> {
    pub(crate) experimental: &'a [&'static str],
    pub(crate) timings: &'a overrust_compiler::Timings,
}

fn slots(s: &Slots) -> String {
    format!(
        "({} used, {} unused, {} undeclared)",
        s.used, s.unused, s.undeclared
    )
}

/// `stats` of Workshop text after the optimiser when no text came out (the
/// program is over the element limit): the report's layout, with the
/// figures only the compilation knows and `-` for those that need the text.
pub(crate) fn print_unwritten(c: &overrust_compiler::Compilation, total: Duration) {
    let k = &c.counts;
    let pct = f64::from(k.elements) * 100.0 / ELEMENT_LIMIT as f64;
    println!("mode        {OPTIMISED}");
    println!(
        "elements    {:>7} / {ELEMENT_LIMIT} ({pct:.1}%)",
        k.elements
    );
    println!("rules       {:>7}", k.rules);
    println!("conditions  {:>7}", k.conditions);
    println!("actions     {:>7}", k.actions);
    println!("disabled          -");
    println!("global vars {:>7} / 128", c.alloc.declared_global);
    println!("player vars       -");
    println!("subroutines       -");
    println!("strings           -");
    println!("time        {:>7.2} ms", total.as_secs_f64() * 1000.0);
}

/// `stats` of the compiled output, read back and counted as written, under
/// `mode`: Workshop text after the optimiser, or OverPy source as compiled
/// (whose compilation tracks no variables or subroutines of its own).
pub(crate) fn print_output(
    c: &overrust_compiler::Compilation,
    mode: &str,
    total: Duration,
    json: bool,
) -> bool {
    let Some(out) = &c.output else {
        return false;
    };
    let mut d = Diagnostics::new();
    let prog = overrust_workshop::parse_workshop(out, 0, &mut d);
    if d.has_errors() {
        return false;
    }
    let compiled = Compiled {
        experimental: &c.experimental,
        timings: &c.timings,
    };
    let w = analyse(&prog);
    match (&c.pool, json) {
        // What the variable pool did is known only from the compilation:
        // the text read back keeps no trace of it.
        (Some(p), true) => {
            let mut s = crate::accounting::json_written(&w, mode, total);
            let tail = s.len() - s.trim_end().len();
            let end = s.len() - tail;
            if s[..end].ends_with('}') {
                let rest = s.split_off(end - 1);
                crate::accounting::pool_json(&mut s, p);
                s.push_str(&rest);
            }
            print!("{s}");
        }
        _ => {
            print(&w, mode, total, Some(&compiled), json);
            if let Some(p) = &c.pool {
                println!("{}", crate::accounting::pool_line(p));
            }
        }
    }
    true
}
