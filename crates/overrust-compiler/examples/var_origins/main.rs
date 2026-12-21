//! Research aid (roadmap F1): where the global and player variables of a
//! compiled OverPy program come from. Not part of the CLI, and no compile
//! path runs it.
//!
//! `cargo run --release -p overrust-compiler --features research --example var_origins -- SOURCE.opy|- OUT.ow`
//!
//! `OUT.ow` is what `overrust compile` wrote for `SOURCE.opy`. The OverPy
//! front end alone gives the slots the author declares (it adds none of
//! its own unless `#!setupTags` asks for one); every slot the output uses
//! beyond those was added by a later pass. Those are split by the name the
//! pass gives them (`_hoist`, `_table`, `_nest`; anything else is
//! `other`). Passes keep slot numbers, so a slot is the author's when the
//! front end declared it. Prints one JSON object of numbers only, so it can
//! run through the corpus runner.
//!
//! It also estimates, with the conservative static check in `scratch.rs`,
//! how many of the used variables are only ever temporaries (`g_scratch`,
//! `p_scratch`), the pool they would need, and the difference: what an
//! automatic sharing of them could save (`*_scratch_saving`).

mod scratch;

use overrust_compiler::overpy;
use overrust_syntax::{Diagnostics, SourceMap};
use overrust_workshop::written::{analyse, used_slots};
use std::collections::BTreeSet;
use std::path::Path;

fn declared(names: &[Option<String>]) -> BTreeSet<u16> {
    names
        .iter()
        .enumerate()
        .filter(|(_, n)| n.is_some())
        .map(|(i, _)| i as u16)
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [src, out] = &args[..] else {
        eprintln!("usage: var_origins SOURCE.opy OUT.ow");
        std::process::exit(2);
    };
    let mut d = Diagnostics::new();
    // `-`: no OverPy source (an OverRust program's output); every slot
    // then counts as new, and only the scratch figures mean anything.
    let front = if src == "-" {
        overrust_workshop::Program::default()
    } else {
        let text =
            std::fs::read_to_string(src).unwrap_or_else(|e| panic!("cannot read source: {e}"));
        let mut sm = SourceMap::new();
        let root = sm.add(src.clone(), text);
        let mut load = overpy::disk_loader();
        overpy::compile(&mut sm, root, Path::new(src), &mut load, &mut d)
    };
    let front_errors = d
        .list
        .iter()
        .filter(|x| x.severity == overrust_syntax::Severity::Error)
        .count();

    let written =
        std::fs::read_to_string(out).unwrap_or_else(|e| panic!("cannot read output: {e}"));
    let mut d2 = Diagnostics::new();
    let prog = overrust_workshop::parse_workshop(&written, 0, &mut d2);
    assert!(!d2.has_errors(), "the output does not parse");
    let w = analyse(&prog);
    let (gu, pu) = used_slots(&prog);
    let (gf, pf) = (declared(&front.global_names), declared(&front.player_names));

    let name = |i: u16| {
        prog.global_names
            .get(usize::from(i))
            .and_then(Option::as_deref)
            .unwrap_or("")
    };
    let (mut hoist, mut table, mut nest, mut other) = (0, 0, 0, 0);
    for &i in gu.difference(&gf) {
        let n = name(i);
        if n.starts_with("_hoist") {
            hoist += 1;
        } else if n.starts_with("_table") {
            table += 1;
        } else if n.starts_with("_nest") {
            nest += 1;
        } else {
            other += 1;
        }
    }
    let (sg, spl) = scratch::find(&prog);
    let is_hoist = |i: &u16| name(*i).starts_with("_hoist");
    let sg_used: BTreeSet<u16> = sg.scratch.intersection(&gu).copied().collect();
    let sp_used: BTreeSet<u16> = spl.scratch.intersection(&pu).copied().collect();
    let hoist_total = gu.iter().filter(|i| is_hoist(i)).count();
    let fields: [(&str, usize); 24] = [
        ("front_errors", front_errors),
        ("g_used", gu.len()),
        ("g_declared_out", w.globals.declared as usize),
        ("g_front", gf.len()),
        ("g_author_used", gu.intersection(&gf).count()),
        ("g_front_unused", gf.difference(&gu).count()),
        ("g_new", gu.difference(&gf).count()),
        ("g_new_hoist", hoist),
        ("g_new_table", table),
        ("g_new_nest", nest),
        ("g_new_other", other),
        ("p_used", pu.len()),
        ("p_front", pf.len()),
        ("p_new", pu.difference(&pf).count()),
        ("p_front_unused", pf.difference(&pu).count()),
        ("g_hoist_total", hoist_total),
        ("g_scratch", sg_used.len()),
        (
            "g_scratch_hoist",
            sg_used.iter().filter(|i| is_hoist(i)).count(),
        ),
        ("g_scratch_author", sg_used.intersection(&gf).count()),
        ("g_scratch_pool", sg.pool),
        ("g_scratch_saving", sg_used.len().saturating_sub(sg.pool)),
        ("p_scratch", sp_used.len()),
        ("p_scratch_pool", spl.pool),
        ("p_scratch_saving", sp_used.len().saturating_sub(spl.pool)),
    ];
    let body: Vec<String> = fields.iter().map(|(k, v)| format!("\"{k}\":{v}")).collect();
    println!("{{{}}}", body.join(","));
}
