//! Command-line arguments.

use crate::help::{self, USAGE};
use overrust_compiler::Options;
use overrust_workshop::sim::prices::fitted;
use overrust_workshop::sim::prices::table::Table;
use std::path::PathBuf;

/// How often `overrust watch` looks at its files, unless `--poll` says.
/// Here, not in `watch`, which the wasm build leaves out.
pub(crate) const WATCH_POLL_MS: u64 = 250;

/// How long `analyze --simulate` runs each scenario without `--seconds`.
pub(crate) const ANALYZE_SECONDS: f64 = 60.0;

/// How long `cost` runs each scenario without `--seconds`: past a warmup
/// (the flagship's is 15 s; 10 s, the default until rc.5, ended inside it
/// and measured setup alone).
pub(crate) const COST_SECONDS: f64 = 60.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Command {
    Compile,
    Check,
    Stats,
    Simulate,
    Cost,
    Explain,
    Test,
    Analyze,
    Watch,
}

impl Command {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Command::Compile => "compile",
            Command::Check => "check",
            Command::Stats => "stats",
            Command::Simulate => "simulate",
            Command::Cost => "cost",
            Command::Explain => "explain",
            Command::Test => "test",
            Command::Analyze => "analyze",
            Command::Watch => "watch",
        }
    }
}

#[derive(Debug)]
pub(crate) struct Args {
    pub(crate) cmd: Command,
    pub(crate) input: PathBuf,
    pub(crate) output: Option<PathBuf>,
    /// `--source-map FILE`.
    pub(crate) source_map: Option<PathBuf>,
    pub(crate) opts: Options,
    pub(crate) color: Option<bool>,
    pub(crate) quiet: bool,
    /// `--all-diagnostics`: print every diagnostic, not the first few of
    /// each code.
    pub(crate) all_diagnostics: bool,
    /// `--copy`: put the output on the clipboard.
    pub(crate) copy: bool,
    /// `-o -`: the output goes to standard output even with `--copy`.
    pub(crate) stdout: bool,
    /// `watch --poll MS`: how often the files are looked at.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) poll_ms: u64,
    pub(crate) seconds: f64,
    /// `simulate --json --limit N`: at most this many effects are written.
    pub(crate) limit: Option<usize>,
    /// `--message-format json`.
    pub(crate) json: bool,
    /// `cost --conditions MODEL`: the condition model of the rankings.
    pub(crate) conditions: overrust_workshop::sim::ConditionModel,
    /// `cost --prices FILE`: prices measured in game.
    pub(crate) prices: Option<PathBuf>,
    /// `cost --prices fitted-2026-12-13`: a fitted price table, in load
    /// units, in place of a prices file.
    pub(crate) fitted: Option<Table>,
    /// `cost --json`, `simulate --json`: the report as JSON.
    pub(crate) cost_json: bool,
    /// `stats --by-function`: where the elements go, by source function.
    pub(crate) by_function: bool,
    /// `stats --variables`: where the variables go.
    pub(crate) variables: bool,
    /// `stats --top N`: rows of `--by-function` (0: every one).
    pub(crate) top: usize,
    /// `--filter TEXT`: run the tests whose names contain it.
    pub(crate) filter: Option<String>,
    /// `--exact`: the filter is a whole test name.
    pub(crate) exact: bool,
    /// `--test NAME`: build with that test compiled in.
    pub(crate) test: Option<String>,
    /// `--seed N`: the random seed of every test.
    pub(crate) seed: Option<u64>,
    /// `--ignored`: run the `#[ignore]` tests too.
    pub(crate) ignored: bool,
    /// `--fidelity strict`: fail a test that relies on behaviour the
    /// simulator does not know.
    pub(crate) strict: bool,
    /// `--junit FILE`: also write a JUnit XML report.
    pub(crate) junit: Option<PathBuf>,
    /// `--deny LEVEL`: `analyze` fails on a finding this sure or surer.
    pub(crate) deny: Option<overrust_workshop::analysis::Confidence>,
    /// `--fix`: write the fixes diagnostics carry back to the source.
    pub(crate) fix: bool,
    /// `--fix-guesses`: `--fix`, with the fixes that are guesses too.
    pub(crate) fix_guesses: bool,
    /// `--optimise`: measure Workshop text after the optimiser has been at
    /// it, not as it is written.
    pub(crate) optimise: bool,
    /// `--locked` and `--offline`, for a program in a project.
    pub(crate) flags: crate::project::Flags,
}

#[derive(Debug)]
pub(crate) enum Parsed {
    Lsp,
    Run(Box<Args>),
    /// Help text to print.
    Help(String),
    Version,
    ExperimentalHelp,
    Fmt {
        files: Vec<PathBuf>,
        check: bool,
    },
    Decompile {
        input: PathBuf,
        output: Option<PathBuf>,
        /// Text languages the input may be written in besides English.
        languages: Vec<&'static overrust_catalog::locale::Lang>,
    },
    Migrate {
        input: PathBuf,
        output: Option<PathBuf>,
        /// `--allow-scripts`: `__script__` macros run (with Node.js).
        scripts: bool,
    },
    Compare {
        a: PathBuf,
        b: PathBuf,
        seconds: f64,
        scenarios: overrust_workshop::sim::scenario::ScenarioSet,
        /// Compile source inputs without optimising them too.
        no_opt: bool,
    },
    /// `overrust debug`: the command-line debugger.
    Debug {
        run: crate::debugging::RunTarget,
        commands: Option<PathBuf>,
    },
    /// `overrust dap`: the debugger for editors.
    Dap,
    /// `overrust trace`.
    Trace(Box<crate::debugging::TraceArgs>),
    /// `overrust mcp`: tools for AI agents.
    Mcp,
    /// `new`, `add`, `remove`, `update`, `fetch` or `tree`.
    Pkg(crate::pkgcmd::PkgCmd, crate::project::Flags),
}

/// The help of a command the parser knows.
fn cmd_help(cmd: &str) -> Parsed {
    Parsed::Help(help::command(cmd).unwrap_or_else(|| USAGE.to_string()))
}

fn parse_decompile(argv: impl Iterator<Item = String>, migrate: bool) -> Result<Parsed, String> {
    let cmd = if migrate { "migrate" } else { "decompile" };
    let mut input = None;
    let mut output = None;
    let mut languages = Vec::new();
    let mut scripts = false;
    let mut it = argv;
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => return Ok(cmd_help(cmd)),
            "-o" | "--output" => {
                let o = it.next().ok_or("`-o` needs a file name")?;
                // `-o -` is standard output, as without `-o`.
                output = (o != "-").then(|| PathBuf::from(o));
            }
            "--workshop-language" if !migrate => {
                let v = it
                    .next()
                    .ok_or("`--workshop-language` needs a language code or a table file")?;
                languages.push(workshop_language(&v)?);
            }
            "--allow-scripts" if migrate => scripts = true,
            s if s.starts_with('-') && s.len() > 1 => {
                return Err(format!("unknown `{cmd}` option `{s}`"));
            }
            s if input.is_none() => input = Some(PathBuf::from(s)),
            s => return Err(format!("unexpected argument `{s}`")),
        }
    }
    if migrate {
        let input = input.ok_or("`migrate` needs an OverPy file")?;
        return Ok(Parsed::Migrate {
            input,
            output,
            scripts,
        });
    }
    let input = input.ok_or("`decompile` needs a file (or `-` for stdin)")?;
    Ok(Parsed::Decompile {
        input,
        output,
        languages,
    })
}

fn parse_compare(argv: impl Iterator<Item = String>) -> Result<Parsed, String> {
    let mut files = Vec::new();
    let mut seconds = 10.0;
    let mut scenarios = overrust_workshop::sim::scenario::ScenarioSet::parse("all")?;
    let mut no_opt = false;
    let mut it = argv;
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => return Ok(cmd_help("compare")),
            "--seconds" => {
                let s = it.next().ok_or("`--seconds` needs a number")?;
                seconds = seconds_arg(&s)?;
            }
            "--scenario" => {
                let s = it.next().ok_or("`--scenario` needs a list of names")?;
                scenarios = overrust_workshop::sim::scenario::ScenarioSet::parse(&s)?;
            }
            "--no-opt" => no_opt = true,
            s if s.starts_with('-') && s.len() > 1 => {
                return Err(format!("unknown `compare` option `{s}`"));
            }
            s => files.push(PathBuf::from(s)),
        }
    }
    let [a, b]: [PathBuf; 2] = files
        .try_into()
        .map_err(|_| "`compare` needs exactly two files")?;
    Ok(Parsed::Compare {
        a,
        b,
        seconds,
        scenarios,
        no_opt,
    })
}

fn parse_fmt(argv: impl Iterator<Item = String>) -> Result<Parsed, String> {
    let mut files = Vec::new();
    let mut check = false;
    for a in argv {
        match a.as_str() {
            "-h" | "--help" => return Ok(cmd_help("fmt")),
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

pub(crate) fn parse_args(argv: impl IntoIterator<Item = String>) -> Result<Parsed, String> {
    let mut it = argv.into_iter().peekable();
    if it.peek().is_some_and(|a| a == "help") {
        it.next();
        return match it.next() {
            None => Ok(Parsed::Help(USAGE.to_string())),
            Some(c) => help::command(&c)
                .map(Parsed::Help)
                .ok_or_else(|| format!("unknown command `{c}` (try `overrust --help`)")),
        };
    }
    if it.peek().is_some_and(|a| a == "--explain") {
        it.next();
        let code = it
            .next()
            .ok_or("`--explain` needs a diagnostic code, such as `E0464`")?;
        if code == "-h" || code == "--help" {
            return Ok(Parsed::Help(
                "overrust --explain <CODE>\n\nPrints what a diagnostic code (`E0464`, `W0601`) \
                 means, from docs/diagnostics.md.\n"
                    .to_string(),
            ));
        }
        if let Some(extra) = it.next() {
            return Err(format!(
                "unexpected argument `{extra}` after `--explain {code}`"
            ));
        }
        return crate::explain_code::explain(&code)
            .map(Parsed::Help)
            .ok_or_else(|| {
                format!("no diagnostic `{code}` (every code is listed in docs/diagnostics.md)")
            });
    }
    if it.peek().is_some_and(|a| a == "fmt") {
        it.next();
        return parse_fmt(it);
    }
    if it.peek().is_some_and(|a| a == "lsp") {
        it.next();
        return match it.next().as_deref() {
            None => Ok(Parsed::Lsp),
            Some("-h" | "--help") => Ok(cmd_help("lsp")),
            // Editors may pass `--stdio`.
            Some("--stdio") => Ok(Parsed::Lsp),
            Some(s) => Err(format!("unexpected `lsp` argument `{s}`")),
        };
    }
    if it
        .peek()
        .is_some_and(|a| a == "decompile" || a == "migrate")
    {
        let migrate = it.next().is_some_and(|a| a == "migrate");
        return parse_decompile(it, migrate);
    }
    if let Some(c) = it
        .peek()
        .filter(|a| {
            matches!(
                a.as_str(),
                "new" | "add" | "remove" | "update" | "fetch" | "tree"
            )
        })
        .cloned()
    {
        it.next();
        if it.peek().is_some_and(|a| a == "-h" || a == "--help") {
            return Ok(cmd_help(&c));
        }
        let (cmd, flags) = crate::pkgcmd::parse(&c, it)?;
        return Ok(Parsed::Pkg(cmd, flags));
    }
    if it.peek().is_some_and(|a| a == "compare") {
        it.next();
        return parse_compare(it);
    }
    if it.peek().is_some_and(|a| a == "debug") {
        it.next();
        return crate::debugging::parse_debug(it);
    }
    if it.peek().is_some_and(|a| a == "trace") {
        it.next();
        return crate::debugging::parse_trace(it);
    }
    if it.peek().is_some_and(|a| a == "dap" || a == "mcp") {
        let mcp = it.next().is_some_and(|a| a == "mcp");
        return match it.next().as_deref() {
            None | Some("--stdio") => Ok(if mcp { Parsed::Mcp } else { Parsed::Dap }),
            Some("-h" | "--help") => Ok(cmd_help(if mcp { "mcp" } else { "dap" })),
            Some(s) => Err(format!("unexpected argument `{s}`")),
        };
    }
    let mut cmd = None;
    let mut input = None;
    let mut output = None;
    let mut source_map = None;
    let mut opts = Options::default();
    let mut color = None;
    let mut quiet = false;
    let mut all_diagnostics = false;
    let mut copy = false;
    let mut stdout = false;
    let mut poll_ms = WATCH_POLL_MS;
    let mut seconds = 10.0;
    let mut json = false;
    let mut conditions = overrust_workshop::sim::ConditionModel::default();
    let mut prices = None;
    let mut fitted = None;
    let mut cost_json = false;
    let (mut by_function, mut variables, mut top) = (false, false, STATS_TOP);
    let mut top_set = false;
    let mut filter = None;
    let mut exact = false;
    let mut test = None;
    let mut seed = None;
    let mut ignored = false;
    let mut strict = false;
    let mut junit = None;
    let mut deny = None;
    let mut flags = crate::project::Flags::default();
    let (mut fix, mut fix_guesses) = (false, false);
    let mut simulate = false;
    let mut optimise = false;
    let mut limit = None;
    let mut seconds_set = false;
    let mut help = false;
    let mut tables: Vec<&'static overrust_compiler::po::Translation> = Vec::new();
    let mut per_player = false;
    // Options only some commands take, kept to report on the others.
    let mut only: Vec<(&str, &[Command])> = Vec::new();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => help = true,
            "-V" | "--version" => return Ok(Parsed::Version),
            "--locked" => flags.locked = true,
            "--offline" => flags.offline = true,
            "-o" | "--output" => {
                let o = it.next().ok_or("`-o` needs a file name")?;
                // `-o -` is standard output, as without `-o`.
                stdout = o == "-";
                output = (o != "-").then(|| PathBuf::from(o));
                only.push(("-o", &[Command::Compile, Command::Watch]));
            }
            "--source-map" => {
                let o = it.next().ok_or("`--source-map` needs a file name")?;
                source_map = Some(PathBuf::from(o));
                only.push(("--source-map", &[Command::Compile]));
            }
            "--copy" => {
                if cfg!(target_arch = "wasm32") {
                    return Err("`--copy` is not available in the wasm build".into());
                }
                copy = true;
                only.push(("--copy", &[Command::Compile, Command::Watch]));
            }
            "--poll" => {
                let v = it.next().ok_or("`--poll` needs a number of milliseconds")?;
                poll_ms = v
                    .parse::<u64>()
                    .ok()
                    .filter(|n| (10..=60_000).contains(n))
                    .ok_or_else(|| {
                        format!("`--poll` needs milliseconds from 10 to 60000, not `{v}`")
                    })?;
                only.push(("--poll", &[Command::Watch]));
            }
            "--all-diagnostics" => all_diagnostics = true,
            "--message-format" => {
                json = match it.next().as_deref() {
                    Some("human") => false,
                    Some("json") => true,
                    _ => return Err("`--message-format` takes human or json".into()),
                }
            }
            "--no-opt" => opts.optimize = false,
            "--optimise" | "--optimize" => {
                optimise = true;
                only.push(("--optimise", &[Command::Stats, Command::Cost]));
            }
            s if s.starts_with("--no-opt=") => {
                let list = &s["--no-opt=".len()..];
                if list == "help" {
                    return Ok(Parsed::Help(passes_help()));
                }
                for name in list.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                    if !opts.passes.disable(name) {
                        return Err(format!(
                            "unknown optimisation pass `{name}` (try `--no-opt=help`)"
                        ));
                    }
                }
            }
            "--goal" => opts.goal = goal_arg(it.next())?,
            "--scenario" => {
                let v = it
                    .next()
                    .ok_or("`--scenario` needs a comma-separated list of scenarios")?;
                // Every build takes it: profile-guided decisions use the list.
                opts.scenarios = overrust_workshop::sim::scenario::ScenarioSet::parse(&v)?;
            }
            "--limit" => {
                let v = it.next().ok_or("`--limit` needs a number")?;
                limit = Some(
                    v.parse::<usize>()
                        .map_err(|_| format!("`--limit` needs a whole number, not `{v}`"))?,
                );
                only.push(("--limit", &[Command::Simulate]));
            }
            "--seconds" => {
                let v = it.next().ok_or("`--seconds` needs a number")?;
                seconds = seconds_arg(&v)?;
                seconds_set = true;
                only.push((
                    "--seconds",
                    &[
                        Command::Simulate,
                        Command::Cost,
                        Command::Test,
                        Command::Analyze,
                    ],
                ));
            }
            "--test" => {
                test = Some(it.next().ok_or("`--test` needs a test name")?);
                only.push((
                    "--test",
                    &[
                        Command::Compile,
                        Command::Check,
                        Command::Stats,
                        Command::Simulate,
                        Command::Cost,
                        Command::Explain,
                    ],
                ));
            }
            "--conditions" => {
                let v = it
                    .next()
                    .ok_or("`--conditions` needs every-tick, on-change or on-change-strict")?;
                conditions = overrust_workshop::sim::ConditionModel::parse(&v).ok_or_else(|| {
                    format!(
                        "`--conditions` takes every-tick, on-change or on-change-strict, not `{v}`"
                    )
                })?;
                only.push(("--conditions", &[Command::Cost]));
            }
            "--prices" => {
                let v = it.next().ok_or("`--prices` needs a prices file")?;
                (prices, fitted) = price_table(&v)?;
                only.push(("--prices", &[Command::Cost]));
            }
            "--json" => {
                cost_json = true;
                only.push((
                    "--json",
                    &[Command::Cost, Command::Simulate, Command::Stats],
                ));
            }
            "--by-function" => {
                by_function = true;
                only.push(("--by-function", &[Command::Stats]));
            }
            "--variables" => {
                variables = true;
                only.push(("--variables", &[Command::Stats]));
            }
            "--top" => {
                let v = it.next().ok_or("`--top` needs a number")?;
                top = v
                    .parse()
                    .map_err(|_| format!("`--top` needs a whole number, not `{v}`"))?;
                top_set = true;
                only.push(("--top", &[Command::Stats]));
            }
            "--fix" => {
                fix = true;
                only.push(("--fix", &[Command::Check, Command::Compile]));
            }
            "--fix-guesses" => {
                fix = true;
                fix_guesses = true;
                only.push(("--fix-guesses", &[Command::Check, Command::Compile]));
            }
            "--filter" => {
                filter = Some(it.next().ok_or("`--filter` needs a test name")?);
                only.push(("--filter", &[Command::Test]));
            }
            "--exact" => {
                exact = true;
                only.push(("--exact", &[Command::Test]));
            }
            "--seed" => {
                let v = it.next().ok_or("`--seed` needs a whole number")?;
                seed = Some(v.parse::<u64>().map_err(|_| {
                    format!("`--seed` needs a whole number of 0 or more, not `{v}`")
                })?);
                only.push(("--seed", &[Command::Test]));
            }
            "--ignored" => {
                ignored = true;
                only.push(("--ignored", &[Command::Test]));
            }
            "--fidelity" => {
                let v = it.next().ok_or("`--fidelity` needs `strict` or `report`")?;
                strict = match v.as_str() {
                    "strict" => true,
                    "report" => false,
                    _ => {
                        return Err(format!(
                            "`--fidelity` takes `strict` or `report`, not `{v}`"
                        ));
                    }
                };
                only.push(("--fidelity", &[Command::Test]));
            }
            "--junit" => {
                let o = it.next().ok_or("`--junit` needs a file name")?;
                junit = Some(PathBuf::from(o));
                only.push(("--junit", &[Command::Test]));
            }
            "--simulate" => {
                simulate = true;
                only.push(("--simulate", &[Command::Analyze]));
            }
            "--no-analysis" => {
                opts.analysis = overrust_compiler::analysis::Level::Off;
                // `analyze` is the analysis: only it refuses the option.
                only.push((
                    "--no-analysis",
                    &[
                        Command::Compile,
                        Command::Check,
                        Command::Stats,
                        Command::Simulate,
                        Command::Cost,
                        Command::Explain,
                        Command::Test,
                        Command::Watch,
                    ],
                ));
            }
            "--all" => {
                opts.analysis = overrust_compiler::analysis::Level::All;
                only.push(("--all", &[Command::Analyze]));
            }
            "--deny" => {
                let v = it
                    .next()
                    .ok_or("`--deny` needs proven, possible or heuristic")?;
                deny = Some(
                    overrust_workshop::analysis::Confidence::parse(&v).ok_or_else(|| {
                        format!("`--deny` takes proven, possible or heuristic, not `{v}`")
                    })?,
                );
                only.push(("--deny", &[Command::Analyze]));
            }
            "--tick-budget" => {
                let v = it.next().ok_or("`--tick-budget` needs a number")?;
                opts.tick_budget = v
                    .parse::<f64>()
                    .ok()
                    .filter(|s| *s > 0.0 && s.is_finite())
                    .ok_or_else(|| format!("`--tick-budget` needs a positive number, not `{v}`"))?;
                only.push(("--tick-budget", &[Command::Analyze, Command::Check]));
            }
            "--experimental" => {
                if !experimental_arg(it.next(), &mut opts.experimental)? {
                    return Ok(Parsed::ExperimentalHelp);
                }
            }
            "--verbose-syntax" => opts.emit.infix = false,
            "--workshop-language" => {
                let v = it
                    .next()
                    .ok_or("`--workshop-language` needs a language code or a table file")?;
                opts.emit.lang = Some(workshop_language(&v)?);
                only.push(("--workshop-language", &[Command::Compile, Command::Watch]));
            }
            "--translation" => {
                let v = it
                    .next()
                    .ok_or("`--translation` needs a gettext file (.po)")?;
                tables.push(translation(&v)?);
            }
            "--per-player-language" => per_player = true,
            "--portable" => {
                opts.portable = true;
                opts.emit.portable = true;
            }
            "--allow-scripts" => opts.allow_scripts = true,
            "--allow-hooks" => opts.allow_hooks = true,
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
                    "explain" => Command::Explain,
                    "test" => Command::Test,
                    "analyze" | "analyse" => Command::Analyze,
                    "watch" if cfg!(target_arch = "wasm32") => {
                        return Err("`watch` is not available in the wasm build".into());
                    }
                    "watch" => Command::Watch,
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
        return Ok(Parsed::Help(USAGE.to_string()));
    };
    if help {
        return Ok(cmd_help(cmd.name()));
    }
    translations(&mut opts, tables, per_player)?;
    if let Some((opt, _)) = only.iter().find(|(_, cmds)| !cmds.contains(&cmd)) {
        return Err(format!(
            "`{}` does not take `{opt}` (see `overrust help {}`)",
            cmd.name(),
            cmd.name()
        ));
    }
    if optimise && !opts.optimize {
        return Err("`--optimise` and `--no-opt` contradict each other".into());
    }
    if exact && filter.is_none() {
        return Err("`--exact` needs `--filter`".into());
    }
    // Without a file: the project around the current folder.
    let input = input.unwrap_or_else(|| PathBuf::from("."));
    if cmd == Command::Cost && !seconds_set {
        seconds = COST_SECONDS;
    }
    if cmd == Command::Analyze {
        opts.stretches = true;
        if !seconds_set {
            // Leaks need time to show.
            seconds = ANALYZE_SECONDS;
        }
        if simulate {
            opts.simulate = Some(overrust_workshop::analysis::Simulate {
                ticks: (seconds / overrust_workshop::sim::TICK).ceil() as u32,
                scenarios: opts.scenarios,
            });
        }
    }
    if top_set && !by_function {
        eprintln!("warning: `--top` limits the rows of `--by-function`, which was not given");
    }
    if cmd == Command::Stats && (by_function || variables || cost_json) {
        opts.account = true;
    }
    // A build with passes off is only looked at here, never given out.
    if matches!(cmd, Command::Simulate | Command::Explain)
        && !(opts.optimize && opts.passes.off().is_empty())
    {
        opts.unshipped = true;
    }
    Ok(Parsed::Run(Box::new(Args {
        cmd,
        input,
        output,
        source_map,
        opts,
        color,
        quiet,
        all_diagnostics,
        copy,
        stdout,
        poll_ms,
        seconds,
        limit,
        json,
        conditions,
        prices,
        fitted,
        cost_json,
        by_function,
        variables,
        top,
        filter,
        exact,
        test,
        seed,
        ignored,
        strict,
        junit,
        deny,
        fix,
        fix_guesses,
        optimise,
        flags,
    })))
}

/// `--no-opt=help`: the passes `--no-opt=NAME` turns off.
fn passes_help() -> String {
    let mut s = String::from("Optimisation passes (on unless `--no-opt` or `--no-opt=NAME`):\n\n");
    for p in overrust_compiler::passes::PASSES {
        s.push_str(&format!("    {:<16} {}\n", p.name, p.what));
    }
    s.push_str(
        "\nTurn passes off with e.g. `--no-opt=hoist` or `--no-opt=fold,hoist`; \
         `overrust explain` shows what each one saves.\n\
         \nliving-players (O9) and loop-builtins (O6) became defaults in v0.9 after an \
         in-game audit. Their saving is measured on synthetic workloads only; \
         what they save in a real mode is not measured. The default loop-builtins \
         leaves loops over a global known to be an array only from its \
         initialiser; `--experimental loop-builtins` also takes those.\n",
    );
    s
}

/// Rows `stats --by-function` prints unless `--top` says otherwise.
pub(crate) const STATS_TOP: usize = 20;

/// The value of `--goal`.
pub(crate) fn goal_arg(v: Option<String>) -> Result<overrust_compiler::goal::Goal, String> {
    let v = v.ok_or("`--goal` needs size, balanced, speed or a number")?;
    overrust_compiler::goal::Goal::parse(&v)
        .ok_or_else(|| format!("`--goal` takes size, balanced, speed or a number, not `{v}`"))
}

/// Turns on the flags `--experimental` lists in `e`; false for
/// `--experimental help`, which asks for the list instead.
pub(crate) fn experimental_arg(
    list: Option<String>,
    e: &mut overrust_compiler::experimental::Experimental,
) -> Result<bool, String> {
    let list = list.ok_or("`--experimental` needs a flag list (try `help`)")?;
    if list == "help" {
        return Ok(false);
    }
    for name in list.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        if let Some(w) = overrust_compiler::experimental::deprecation(name) {
            eprintln!("warning: {w}");
        }
        if !e.enable(name) {
            return Err(format!(
                "unknown experimental flag `{name}` (try `--experimental help`)"
            ));
        }
    }
    Ok(true)
}

/// The longest simulation `--seconds` asks for: ten million ticks.
pub(crate) const MAX_SECONDS: f64 = 160_000.0;

/// A `--seconds` value: a positive number of at most [`MAX_SECONDS`].
fn seconds_arg(v: &str) -> Result<f64, String> {
    let n = v
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && *n > 0.0)
        .ok_or_else(|| format!("`--seconds` needs a positive number, not `{v}`"))?;
    if n > MAX_SECONDS {
        return Err(format!(
            "`--seconds` may be at most {MAX_SECONDS}, not `{v}`"
        ));
    }
    Ok(n)
}

/// The tables of `--translation`: one writes the build in its language;
/// with `--per-player-language`, the tables are chosen among for each
/// player (`overrust_compiler::viewer`).
fn translations(
    opts: &mut Options,
    tables: Vec<&'static overrust_compiler::po::Translation>,
    per_player: bool,
) -> Result<(), String> {
    if per_player {
        if tables.is_empty() {
            return Err("`--per-player-language` chooses among the tables of \
                        `--translation FILE.po`, and none was given"
                .into());
        }
        let plan = overrust_compiler::viewer::PerPlayer::plan(&tables)
            .map_err(|e| format!("`--per-player-language`: {e}"))?;
        opts.per_player = Some(Box::leak(Box::new(plan)));
        return Ok(());
    }
    match tables.as_slice() {
        [] => {}
        [t] => opts.translation = Some(t),
        [a, b, ..] => {
            return Err(format!(
                "`--translation` was given {} times (`{}`, `{}`...): a build is in one \
                 language; add `--per-player-language` to choose among the tables for each \
                 player",
                tables.len(),
                a.language,
                b.language
            ));
        }
    }
    Ok(())
}

/// The table of `--translation FILE.po`, kept for the whole run. Its
/// language is the header's `Language:`, else the file's name.
fn translation(v: &str) -> Result<&'static overrust_compiler::po::Translation, String> {
    let text = overrust_compiler::source_text(v.as_ref()).map_err(|e| format!("{v}: {e}"))?;
    let stem = std::path::Path::new(v)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(v);
    let t =
        overrust_compiler::po::Translation::parse(&text, stem).map_err(|e| format!("{v}: {e}"))?;
    Ok(Box::leak(Box::new(t)))
}

/// A language for `--workshop-language`: a built-in code (`en-US`) or a
/// table file (`catalog/locales/<lang>.tsv`, from the `locale_align`
/// example). Loaded once per run, so it is kept for the whole run.
fn workshop_language(v: &str) -> Result<&'static overrust_catalog::locale::Lang, String> {
    use overrust_catalog::locale::Lang;
    let lang = match Lang::builtin(v) {
        Some(l) => l,
        None if v.ends_with(".tsv") => {
            let text =
                overrust_compiler::source_text(v.as_ref()).map_err(|e| format!("{v}: {e}"))?;
            let code = std::path::Path::new(v)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or(v);
            Lang::from_custom_table(code, &text).map_err(|problems| {
                let shown: Vec<_> = problems.iter().take(10).map(|p| format!("  {p}")).collect();
                let more = problems.len().saturating_sub(shown.len());
                format!(
                    "{v} is not a complete language table ({} problem{}):
{}{}",
                    problems.len(),
                    if problems.len() == 1 { "" } else { "s" },
                    shown.join(
                        "
"
                    ),
                    if more > 0 {
                        format!(
                            "
  ... and {more} more"
                        )
                    } else {
                        String::new()
                    }
                )
            })?
        }
        None => {
            return Err(format!(
                "`--workshop-language` takes a language code (en-US, de-DE, es-ES, es-MX, fr-FR, \
                 it-IT, ja-JP, ko-KR, pl-PL, pt-BR, ru-RU, th-TH, tr-TR, zh-CN, zh-TW) or a \
                 table file (.tsv), not `{v}`"
            ));
        }
    };
    Ok(Box::leak(Box::new(lang)))
}

/// What `cost --prices` names: a built-in table (`registered`, today's
/// units, which print no load; a fitted table) or a prices file.
fn price_table(v: &str) -> Result<(Option<PathBuf>, Option<Table>), String> {
    if v == fitted::REGISTERED {
        return Ok((None, None));
    }
    if let Some(t) = Table::parse(v) {
        return Ok((None, Some(t)));
    }
    if v.starts_with("fitted-") {
        return Err(format!(
            "no price table `{v}`: the tables are `{}`, `{}` and the superseded `{}` (or give a prices file)",
            fitted::REGISTERED,
            Table::Dec2026Refit.name(),
            Table::Dec2026.name()
        ));
    }
    Ok((Some(PathBuf::from(v)), None))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(a: &[&str]) -> Result<Parsed, String> {
        parse_args(a.iter().map(|s| s.to_string()))
    }

    #[test]
    fn seconds_must_be_positive_and_bounded() {
        assert_eq!(seconds_arg("2.5"), Ok(2.5));
        assert!(seconds_arg("0").is_err());
        assert!(seconds_arg("nan").is_err());
        assert!(seconds_arg("1e300").unwrap_err().contains("at most 160000"));
        const { assert!(MAX_SECONDS / overrust_workshop::sim::TICK <= 1e7 + 1.0) };
    }

    #[test]
    fn no_analysis_turns_the_analysis_off_for_compile_and_check() {
        for cmd in ["compile", "check"] {
            let Ok(Parsed::Run(a)) = run(&[cmd, "x.ovr", "--no-analysis"]) else {
                panic!("{cmd} --no-analysis");
            };
            assert!(a.opts.analysis == overrust_compiler::analysis::Level::Off);
        }
        let Ok(Parsed::Run(a)) = run(&["compile", "x.ovr"]) else {
            panic!("compile");
        };
        assert!(a.opts.analysis != overrust_compiler::analysis::Level::Off);
        assert!(run(&["analyze", "x.ovr", "--no-analysis"]).is_err());
    }

    #[test]
    fn copy_and_watch_options_belong_to_their_commands() {
        let Ok(Parsed::Run(a)) = run(&["compile", "x.ovr", "--copy"]) else {
            panic!("compile --copy");
        };
        assert!(a.copy && !a.stdout);
        let Ok(Parsed::Run(a)) = run(&["compile", "x.ovr", "--copy", "-o", "-"]) else {
            panic!("compile --copy -o -");
        };
        assert!(a.copy && a.stdout);
        assert!(run(&["check", "x.ovr", "--copy"]).is_err());
        let Ok(Parsed::Run(a)) = run(&["watch", "x.ovr", "--poll", "50", "-o", "out.txt"]) else {
            panic!("watch");
        };
        assert!(a.cmd == Command::Watch && a.poll_ms == 50 && a.output.is_some());
        assert!(run(&["compile", "x.ovr", "--poll", "50"]).is_err());
        assert!(run(&["watch", "x.ovr", "--poll", "1"]).is_err());
        let Ok(Parsed::Run(a)) = run(&["check", "x.ovr", "--all-diagnostics"]) else {
            panic!("check --all-diagnostics");
        };
        assert!(a.all_diagnostics);
    }

    #[test]
    fn price_tables_are_named_or_files() {
        use std::path::PathBuf;
        assert_eq!(price_table("registered"), Ok((None, None)));
        assert_eq!(
            price_table("fitted-2026-12"),
            Ok((None, Some(Table::Dec2026)))
        );
        assert_eq!(
            price_table("fitted-2026-12-13"),
            Ok((None, Some(Table::Dec2026Refit)))
        );
        assert_eq!(
            price_table("p.toml"),
            Ok((Some(PathBuf::from("p.toml")), None))
        );
        assert!(price_table("fitted-2027-01").is_err());
    }
}
