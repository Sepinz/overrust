//! What the generated-program tests share: the compile modes every
//! program must behave the same in.

use overrust_compiler::Options;
use overrust_compiler::experimental::Experimental;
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
            "--experimental outline",
            Options {
                experimental: Experimental {
                    outline: true,
                    ..Experimental::default()
                },
                ..Options::default()
            },
        ),
        (
            "--experimental condition-order",
            Options {
                experimental: Experimental {
                    condition_order: true,
                    ..Experimental::default()
                },
                ..Options::default()
            },
        ),
        (
            "--experimental long-strings",
            Options {
                experimental: Experimental {
                    long_strings: true,
                    ..Experimental::default()
                },
                ..Options::default()
            },
        ),
        (
            "--experimental f32-fold",
            Options {
                experimental: Experimental {
                    f32_fold: true,
                    ..Experimental::default()
                },
                ..Options::default()
            },
        ),
    ];
    let mut out: Vec<(String, Options)> =
        modes.drain(..).map(|(l, o)| (l.to_string(), o)).collect();
    // Every other combination of the default passes: a pass may rely on
    // another having run (or not run) first, and each subset is a program
    // a user can ask for with `--no-opt`.
    for mask in 1..(1u32 << PASSES.len()) {
        let mut passes = Passes::default();
        let mut off = Vec::new();
        for (i, pass) in PASSES.iter().enumerate() {
            if mask & (1 << i) != 0 {
                passes.disable(pass.name);
                off.push(pass.name);
            }
        }
        out.push((
            format!("--no-opt={}", off.join(",")),
            Options {
                passes,
                ..Options::default()
            },
        ));
    }
    out
}
