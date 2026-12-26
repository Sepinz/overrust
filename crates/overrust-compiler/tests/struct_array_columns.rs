//! `any`, `all` and `map` over an array of structs whose closure reads the
//! first field only run over that field's own array, not over a mapped array
//! of indices (`lower/struct_arrays.rs`, `over_first_column`).

use overrust_compiler::{Options, compile_str};

const HEAD: &str = "struct Zone { size: Number, at: Vector, owner: Number }\n\
    struct Bag { items: Array<Number>, worth: Number }\n\
    struct Loose { what: Any, worth: Number }\n\
    global zones: Array<Zone>;\nglobal hit: Bool;\nglobal list: Array<Number>;\n\
    rule \"make\" { zones.push(Zone { size: 4, at: vector(1, 2, 3), owner: 5 }); }\n";

fn compiled(rule: &str) -> String {
    let src = format!("{HEAD}{rule}");
    let (c, _) = compile_str("t.ovr", &src, Options::default());
    c.output
        .unwrap_or_else(|| panic!("{rule}: {:?}", c.diags.list))
}

#[test]
fn a_closure_that_reads_the_first_field_runs_over_its_column() {
    for (rule, want) in [
        (
            "rule \"r\" when zones.any(|z| z.size <= 5) { hit = true; }",
            "Is True For Any(Global.zones_size, Current Array Element <= 5)",
        ),
        (
            "rule \"r\" when zones.all(|z| z.size > 2 && z.size < 9) { hit = true; }",
            "Is True For All(Global.zones_size, (Current Array Element > 2) && (Current Array Element < 9))",
        ),
        (
            "rule \"r\" when hit { list = zones.map(|z| z.size * 2); }",
            "Mapped Array(Global.zones_size, Current Array Element * 2)",
        ),
        // The index is the same over the column.
        (
            "rule \"r\" when zones.any(|z, i| z.size == i) { hit = true; }",
            "Is True For Any(Global.zones_size, Current Array Element == Current Array Index)",
        ),
    ] {
        let out = compiled(rule);
        assert!(out.contains(want), "no `{want}` in:\n{out}");
        assert!(!out.contains("[Current Array Element]"), "{out}");
    }
}

#[test]
fn other_closures_still_run_over_the_indices() {
    for rule in [
        // Another field: a write past the end can make its column longer.
        "rule \"r\" when zones.any(|z| z.owner == 5) { hit = true; }",
        // Two fields.
        "rule \"r\" when zones.any(|z| z.size > z.owner) { hit = true; }",
        // A filter gives elements, not values.
        "rule \"r\" when hit { zones = zones.filter(|z| z.size > 2); }",
    ] {
        let out = compiled(rule);
        assert!(
            out.contains("Mapped Array(Global.zones_size, Current Array Index)"),
            "{rule}:\n{out}"
        );
    }
    // A selection's indices are not all of the column's.
    let out = compiled(
        "rule \"r\" when zones.filter(|z| z.owner == 5).any(|z| z.size > 2) { hit = true; }",
    );
    assert!(
        out.contains("Global.zones_size[Current Array Element] > 2"),
        "{out}"
    );
}

/// Two fields given the same random expression are one expression to the
/// compiler, and each read draws for itself: `p.x != p.y` must not become
/// `Current Array Element != Current Array Element`.
#[test]
fn a_random_field_is_drawn_at_each_read() {
    let out = compiled(
        "rule \"r\" when [Zone { size: random_integer(1, 6), at: vector(0, 0, 0), owner: random_integer(1, 6) }].any(|z| z.size != z.owner) { hit = true; }",
    );
    assert!(
        !out.contains("Current Array Element != Current Array Element"),
        "{out}"
    );
    assert!(out.contains("Current Array Index"), "{out}");
}

/// How the game walks an array of arrays with a closure is not measured.
#[test]
fn a_first_field_that_may_hold_arrays_keeps_the_indices() {
    for rule in [
        "global bags: Array<Bag>;\nrule \"r\" when bags.any(|b| b.items.len() > 2) { hit = true; }",
        "global loose: Array<Loose>;\nrule \"r\" when loose.any(|b| b.what == 2) { hit = true; }",
    ] {
        let out = compiled(rule);
        assert!(out.contains("Current Array Index"), "{rule}:\n{out}");
    }
}
