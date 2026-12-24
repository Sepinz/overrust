//! What the generated-program tests share: the compile modes every
//! program must behave the same in.

use overrust_compiler::Options;
use overrust_compiler::experimental::{Experimental, FLAGS};
use overrust_compiler::goal::Goal;
use overrust_compiler::passes::{PASSES, Passes};

/// Every option set a program is compiled with: the default, each goal
/// and experimental flag, and every combination of the default passes.
pub fn modes() -> Vec<(String, Options)> {
    let mut modes: Vec<(&str, Options)> = vec![
        ("optimised", Options::default()),
        (
            "unoptimised",
            Options {
                optimize: false,
                ..Options::default()
            },
        ),
        (
            "isolated locals",
            Options {
                isolate_locals: true,
                ..Options::default()
            },
        ),
        (
            "--experimental all",
            Options {
                experimental: Experimental::all(),
                ..Options::default()
            },
        ),
        (
            "--goal size",
            Options {
                goal: Goal::Size,
                ..Options::default()
            },
        ),
        (
            "--goal speed",
            Options {
                goal: Goal::Speed,
                ..Options::default()
            },
        ),
        (
            "--goal size --experimental all",
            Options {
                goal: Goal::Size,
                experimental: Experimental::all(),
                ..Options::default()
            },
        ),
    ];
    let mut out: Vec<(String, Options)> =
        modes.drain(..).map(|(l, o)| (l.to_string(), o)).collect();
    // Each experimental flag on its own.
    for (name, _, _) in FLAGS {
        out.push((
            format!("--experimental {name}"),
            Options {
                experimental: Experimental::only(name),
                ..Options::default()
            },
        ));
    }
    // Every other combination of the default passes of every goal: a pass
    // may rely on another having run (or not run) first, and each subset
    // is a program a user can ask for with `--no-opt`.
    let every: Vec<&str> = (PASSES.iter().filter(|p| p.goal.is_none()))
        .map(|p| p.name)
        .filter(|n| !TEMPS.contains(n) && *n != FORMS)
        .collect();
    let mut sets: Vec<Vec<&str>> = subsets(&every);
    // The three passes on temporaries, in every combination: with all the
    // others on, with each of those they work with off, and alone. (Every
    // combination of all nine would be 511 builds of each program.)
    for off in subsets(TEMPS) {
        sets.push(off.clone());
        for other in ["fold", "inline-locals", "hoist"] {
            sets.push([&[other][..], &off].concat());
        }
        sets.push([&every[..], &off].concat());
    }
    // The short numbers come after every other pass: off alone, off with
    // the last that moves values, and off with all of them.
    sets.push(vec![FORMS]);
    sets.push(vec!["hoist", FORMS]);
    sets.push([&every[..], TEMPS, &[FORMS]].concat());
    for off in sets {
        let mut passes = Passes::default();
        for name in &off {
            assert!(passes.disable(name), "no pass `{name}`");
        }
        out.push((
            format!("--no-opt={}", off.join(",")),
            Options {
                passes,
                ..Options::default()
            },
        ));
    }
    // A pass of one goal, off in that goal (it changes nothing in another).
    for pass in PASSES {
        if let Some(goal) = pass.goal {
            out.push((
                format!("--goal {} --no-opt={}", goal.name(), pass.name),
                Options {
                    goal,
                    passes: Passes::default().without(pass.name),
                    ..Options::default()
                },
            ));
        }
    }
    out
}

/// The pass that writes a 0 or 1 short (`src/constforms.rs`).
const FORMS: &str = "short-numbers";

/// The default passes on temporaries (`src/temps/`).
const TEMPS: &[&str] = &["dead-temp", "copy-coalesce", "tmp-forward"];

/// Every subset of `names` but the empty one.
fn subsets<'a>(names: &[&'a str]) -> Vec<Vec<&'a str>> {
    (1..1u32 << names.len())
        .map(|mask| {
            (names.iter().enumerate())
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, n)| *n)
                .collect()
        })
        .collect()
}

/// Maps `f` over `items` on every available core and returns the results
/// in the order of `items`, so a test reports exactly what a serial loop
/// would. A panic is raised again for the first item (in order) that
/// panicked, as a serial loop would have stopped there, with its index.
/// `OVERRUST_TEST_THREADS` caps the threads; `1` runs serially.
pub fn par_map<I: Sync, T: Send>(items: &[I], f: impl Fn(&I) -> T + Sync) -> Vec<T> {
    use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let threads = std::env::var("OVERRUST_TEST_THREADS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()))
        .clamp(1, items.len().max(1));
    if threads == 1 {
        return items.iter().map(f).collect();
    }
    let next = AtomicUsize::new(0);
    let mut done: Vec<(usize, std::thread::Result<T>)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut out = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else { break };
                        out.push((i, catch_unwind(AssertUnwindSafe(|| f(item)))));
                    }
                    out
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().unwrap_or_else(|p| resume_unwind(p)))
            .collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter()
        .map(|(i, r)| {
            r.unwrap_or_else(|p| {
                let msg = p
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                panic!("item {i} (the first that panicked, in order): {msg}")
            })
        })
        .collect()
}
