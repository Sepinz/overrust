//! `stats --by-function`, `stats --variables` and `stats --json`: where a
//! program's elements and variables go (Phase III P7). Report only: they
//! read a finished compilation.
//!
//! The text sections come after the usual report, which is unchanged; the
//! JSON is one object (see `stats` in the command line reference).

use overrust_compiler::Compilation;
use overrust_compiler::account::{Kind, Report};
use overrust_compiler::alloc::VarSplit;
use overrust_json::write_str as string;
use overrust_workshop::count::ELEMENT_LIMIT;
use overrust_workshop::written::Written;
use std::fmt::Write;
use std::time::Duration;

const VARIABLE_LIMIT: u32 = 128;
/// The version of the JSON `stats` writes; it changes when a key changes
/// meaning or goes, not when one is added.
const SCHEMA: u32 = 1;

/// What the optimiser added to the global variables, and what is left of
/// the count once every category is taken out (nothing, if the categories
/// are complete).
fn global_extra(c: &Compilation) -> (u32, u32) {
    let a = &c.alloc;
    let other = a
        .declared_global
        .saturating_sub(a.global.total() + a.hoisted_global);
    (a.hoisted_global, other)
}

/// `stats`' line for the variable pool (`--experimental var-pool`).
pub(crate) fn pool_line(p: &overrust_compiler::varpool::Report) -> String {
    format!(
        "var pool    {:>7} global and {} player variables merged into others ({} and {} shared slots, of {} and {} temporaries)",
        p.merged(0),
        p.merged(1),
        p.shared[0].len(),
        p.shared[1].len(),
        p.candidates[0],
        p.candidates[1]
    )
}

/// `stats --variables`: each slot of the pool and what it holds.
fn pool_text(s: &mut String, p: &overrust_compiler::varpool::Report) {
    let _ = writeln!(
        s,
        "variable pool: {} global and {} player variables share a slot with another",
        p.merged(0),
        p.merged(1)
    );
    for (scope, list) in ["global", "player"].into_iter().zip(&p.shared) {
        for sh in list {
            let names: Vec<String> = sh
                .members
                .iter()
                .map(|(v, n)| format!("{v} {}", n.as_deref().unwrap_or("_")))
                .collect();
            let _ = writeln!(s, "  {scope} {} {}: {}", sh.slot, sh.name, names.join(", "));
        }
    }
}

pub(crate) fn pool_json(out: &mut String, p: &overrust_compiler::varpool::Report) {
    out.push_str(",\"var_pool\":{");
    for (i, scope) in ["global", "player"].into_iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(
            out,
            "\"{scope}\":{{\"temporaries\":{},\"shared_slots\":{},\"merged\":{},\"slots\":[",
            p.candidates[i],
            p.shared[i].len(),
            p.merged(i)
        );
        for (j, sh) in p.shared[i].iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            let _ = write!(out, "{{\"slot\":{},\"name\":", sh.slot);
            string(out, &sh.name);
            out.push_str(",\"members\":[");
            for (k, (v, n)) in sh.members.iter().enumerate() {
                if k > 0 {
                    out.push(',');
                }
                let _ = write!(out, "{{\"slot\":{v},\"name\":");
                match n {
                    Some(n) => string(out, n),
                    None => out.push_str("null"),
                }
                out.push('}');
            }
            out.push_str("]}");
        }
        out.push(']');
        if let Some(st) = &p.study {
            let _ = write!(
                out,
                ",\"merged_temps_only\":{},\"merged_trusting_unread\":{},\"merged_trusting_loops\":{}",
                st.temps_only[i], st.trusting_unread[i], st.trusting_loops[i]
            );
            for (g, (name, _)) in overrust_compiler::varpool::STUDY_GROUPS.iter().enumerate() {
                let n = st.trusting_group.get(g).map_or(0, |x| x[i]);
                let _ = write!(out, ",\"merged_trusting_{name}\":{n}");
            }
        }
        out.push('}');
    }
    out.push('}');
}

/// `stats --variables`.
pub(crate) fn variables_text(c: &Compilation) -> String {
    let a = &c.alloc;
    let (g, p) = (&a.global, &a.player);
    let (hoisted, other) = global_extra(c);
    let mut s = String::new();
    let _ = writeln!(s, "variables                     global   player");
    let row = |s: &mut String, what: &str, x: u32, y: u32| {
        let _ = writeln!(s, "  {what:<26} {x:>7} {y:>8}");
    };
    row(&mut s, "declared", g.declared, p.declared);
    row(&mut s, "struct fields", g.struct_fields, p.struct_fields);
    row(&mut s, "packed struct variables", g.packed, p.packed);
    row(&mut s, "pooled locals (shared)", g.pooled, p.pooled);
    row(
        &mut s,
        "rule locals (own slots)",
        g.rule_locals,
        p.rule_locals,
    );
    row(&mut s, "subroutine slots", g.subroutine, p.subroutine);
    let _ = writeln!(s, "  {:<26} {hoisted:>7} {:>8}", "hoist temporaries", 0);
    if other > 0 {
        let _ = writeln!(s, "  {:<26} {other:>7} {:>8}", "other", 0);
    }
    let (gt, pt) = (g.total() + hoisted + other, p.total());
    let _ = writeln!(
        s,
        "  {:<26} {gt:>7} {pt:>8}   of {VARIABLE_LIMIT} each",
        "total"
    );
    let locals = |v: &VarSplit| v.locals_pooled + v.locals_exclusive + v.locals_removed;
    let _ = writeln!(
        s,
        "locals: {} pooled into {} slots, {} with slots of their own, {} that needed no slot",
        g.locals_pooled + p.locals_pooled,
        g.pooled + p.pooled,
        g.locals_exclusive + p.locals_exclusive,
        g.locals_removed + p.locals_removed,
    );
    let _ = writeln!(
        s,
        "locals by scope: {} global, {} player; struct variables: {} global, {} player",
        locals(g),
        locals(p),
        g.struct_vars,
        p.struct_vars
    );
    if let Some(d) = &c.account {
        let _ = writeln!(s, "subroutines {:>3} / 128", d.subroutines);
    }
    // The table above is before the pool, which works on the output.
    if let Some(p) = &c.pool {
        pool_text(&mut s, p);
    }
    s
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// `stats --by-function`: the heaviest `top` rows (all if 0), then glue.
pub(crate) fn by_function_text(r: &Report, top: usize) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "elements by function (own: its statements, every inlined copy; total: with what it calls)"
    );
    let _ = writeln!(s, "      own    total  calls  function");
    let shown = if top == 0 { r.rows.len() } else { top };
    for row in r.rows.iter().take(shown) {
        let calls = if row.kind == Kind::Initialiser {
            String::new()
        } else if row.kind == Kind::Rule {
            if row.calls > 1 {
                format!("x{}", row.calls)
            } else {
                String::new()
            }
        } else {
            row.calls.to_string()
        };
        let name = match row.kind {
            Kind::Subroutine => format!("subroutine {}", row.name),
            Kind::Function => format!("fn {}", row.name),
            Kind::Outlined => {
                let from: Vec<String> = row
                    .callers
                    .iter()
                    .map(|(n, k)| {
                        if *k > 1 {
                            format!("{n} x{k}")
                        } else {
                            n.clone()
                        }
                    })
                    .collect();
                format!("outlined {}: called from {}", row.name, from.join(", "))
            }
            Kind::Rule | Kind::Initialiser => row.name.clone(),
        };
        let _ = writeln!(
            s,
            "  {:>7}  {:>7}  {calls:>5}  {name}{at}",
            row.own,
            row.total,
            at = if row.at.is_empty() {
                String::new()
            } else {
                format!("  ({})", row.at)
            }
        );
    }
    let rest = &r.rows[shown.min(r.rows.len())..];
    if !rest.is_empty() {
        let n: u32 = rest.iter().map(|x| x.own).sum();
        let _ = writeln!(
            s,
            "  {n:>7}                 {} more row{} (--top 0 lists them)",
            rest.len(),
            plural(rest.len())
        );
    }
    let g = &r.glue;
    let _ = writeln!(
        s,
        "  {:>7}                 glue / unattributed: {} generated, {} in other items, {} unreconciled",
        g.total(),
        g.generated,
        g.other_items,
        g.unreconciled
    );
    let _ = writeln!(
        s,
        "  {:>7}  = program ({} of {ELEMENT_LIMIT})",
        r.total, r.total
    );
    let _ = writeln!(
        s,
        "a function whose body is one expression is inlined into its caller's statement: \
         its elements are in the caller's `own` (docs/std-costs.md prices a call of each std function)"
    );
    s
}

fn kv(out: &mut String, key: &str, v: impl std::fmt::Display) {
    out.push('"');
    out.push_str(key);
    out.push_str("\":");
    let _ = write!(out, "{v}");
}

fn split_json(out: &mut String, v: &VarSplit, extra: Option<(u32, u32)>) {
    let (hoisted, other) = extra.unwrap_or((0, 0));
    out.push('{');
    kv(out, "limit", VARIABLE_LIMIT);
    out.push(',');
    kv(out, "total", v.total() + hoisted + other);
    for (k, n) in [
        ("declared", v.declared),
        ("struct_fields", v.struct_fields),
        ("packed_struct_variables", v.packed),
        ("pooled", v.pooled),
        ("rule_locals", v.rule_locals),
        ("subroutine", v.subroutine),
        ("hoisted", hoisted),
        ("other", other),
        ("struct_variables", v.struct_vars),
        ("locals_pooled", v.locals_pooled),
        ("locals_exclusive", v.locals_exclusive),
        ("locals_removed", v.locals_removed),
    ] {
        out.push(',');
        kv(out, k, n);
    }
    out.push('}');
}

/// How many rules the text of `stats` lists by size.
const LARGEST: usize = 10;

/// `stats`: the largest rules by estimated size, against the game's limit
/// per rule (flagship friction T6). Nothing for a program with no rules.
pub(crate) fn sizes_text(sizes: &[(String, f64)]) -> String {
    use overrust_workshop::rule_size::RULE_LIMIT_KB;
    let mut s = String::new();
    if sizes.is_empty() {
        return s;
    }
    let _ = writeln!(
        s,
        "largest rules, estimated KB (the game refuses a rule of {RULE_LIMIT_KB}; provisional, can be 15% low):"
    );
    for (name, kb) in sizes.iter().take(LARGEST) {
        let _ = writeln!(s, "    {kb:>7.1}  {name}");
    }
    s
}

/// `stats --json`: `rule_sizes`, every rule's estimated size, largest
/// first, with the game's limit.
fn sizes_json(o: &mut String, sizes: &[(String, f64)]) {
    use overrust_workshop::rule_size::RULE_LIMIT_KB;
    let _ = write!(
        o,
        ",\"rule_sizes\":{{\"limit_kb\":{RULE_LIMIT_KB},\"provisional\":true,\"rules\":["
    );
    for (i, (name, kb)) in sizes.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        o.push_str("{\"name\":");
        string(o, name);
        let _ = write!(o, ",\"kb\":{kb:.2}}}");
    }
    o.push_str("]}");
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

/// `stats --json` of a compiled program: one object. `report` is the
/// elements by function, if the program compiled to text.
pub(crate) fn json_compiled(
    c: &Compilation,
    report: Option<&Report>,
    mode: &str,
    total: Duration,
) -> String {
    let k = &c.counts;
    let mut o = format!("{{\"schema\":{SCHEMA},\"mode\":");
    string(&mut o, mode);
    o.push_str(",\"elements\":{");
    kv(&mut o, "total", k.elements);
    o.push(',');
    kv(&mut o, "limit", ELEMENT_LIMIT);
    o.push_str("},");
    kv(&mut o, "rules", k.rules);
    o.push(',');
    kv(&mut o, "conditions", k.conditions);
    o.push(',');
    kv(&mut o, "actions", k.actions);
    o.push_str(",\"variables\":{\"global\":");
    split_json(&mut o, &c.alloc.global, Some(global_extra(c)));
    o.push_str(",\"player\":");
    split_json(&mut o, &c.alloc.player, None);
    o.push('}');
    if let Some(p) = &c.pool {
        pool_json(&mut o, p);
    }
    if let Some(d) = &c.account {
        o.push_str(",\"subroutines\":{");
        kv(&mut o, "declared", d.subroutines);
        o.push(',');
        kv(&mut o, "used", d.subroutines);
        o.push(',');
        kv(&mut o, "limit", 128);
        o.push('}');
    }
    o.push_str(",\"heaviest_rules\":[");
    for (i, (name, n)) in c.heaviest.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        o.push_str("{\"name\":");
        string(&mut o, name);
        o.push(',');
        kv(&mut o, "elements", n);
        o.push('}');
    }
    o.push(']');
    sizes_json(&mut o, &c.rule_sizes);
    if let Some(r) = report {
        o.push_str(",\"by_function\":{\"functions\":[");
        for (i, row) in r.rows.iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            o.push_str("{\"name\":");
            string(&mut o, &row.name);
            o.push_str(",\"kind\":");
            string(&mut o, row.kind.name());
            o.push_str(",\"package\":");
            string(&mut o, &row.package);
            o.push_str(",\"at\":");
            string(&mut o, &row.at);
            o.push(',');
            kv(&mut o, "calls", row.calls);
            o.push(',');
            kv(&mut o, "own", row.own);
            o.push(',');
            kv(&mut o, "total", row.total);
            o.push_str(",\"callers\":[");
            for (j, (n, k)) in row.callers.iter().enumerate() {
                if j > 0 {
                    o.push(',');
                }
                o.push_str("{\"name\":");
                string(&mut o, n);
                o.push(',');
                kv(&mut o, "calls", k);
                o.push('}');
            }
            o.push(']');
            o.push('}');
        }
        o.push_str("],\"glue\":{");
        kv(&mut o, "total", r.glue.total());
        o.push(',');
        kv(&mut o, "generated", r.glue.generated);
        o.push(',');
        kv(&mut o, "other_items", r.glue.other_items);
        o.push(',');
        kv(&mut o, "unreconciled", r.glue.unreconciled);
        o.push_str("},");
        kv(&mut o, "attributed", r.attributed());
        o.push(',');
        kv(&mut o, "program", r.total);
        o.push('}');
    }
    o.push(',');
    kv(&mut o, "time_ms", format!("{:.2}", ms(total)));
    o.push_str("}\n");
    o
}

/// `stats --json` of Workshop text: the figures `stats` has for it.
pub(crate) fn json_written(w: &Written, mode: &str, total: Duration) -> String {
    let k = &w.counts;
    let mut o = format!("{{\"schema\":{SCHEMA},\"mode\":");
    string(&mut o, mode);
    o.push_str(",\"elements\":{");
    kv(&mut o, "total", k.elements);
    o.push(',');
    kv(&mut o, "limit", ELEMENT_LIMIT);
    o.push_str("},");
    kv(&mut o, "rules", k.rules);
    o.push(',');
    kv(&mut o, "conditions", k.conditions);
    o.push(',');
    kv(&mut o, "actions", k.actions);
    o.push_str(",\"variables\":{");
    for (i, (name, s)) in [("global", &w.globals), ("player", &w.players)]
        .into_iter()
        .enumerate()
    {
        if i > 0 {
            o.push(',');
        }
        let _ = write!(
            o,
            "\"{name}\":{{\"limit\":{VARIABLE_LIMIT},\"total\":{},\"used\":{},\"unused\":{},\"undeclared\":{}}}",
            s.declared + s.undeclared,
            s.used,
            s.unused,
            s.undeclared
        );
    }
    o.push('}');
    let _ = write!(
        o,
        ",\"subroutines\":{{\"declared\":{},\"rules\":{},\"used\":{},\"limit\":128}}",
        w.subroutines_declared, w.subroutine_rules, w.subroutines_used
    );
    o.push(',');
    kv(&mut o, "strings", w.strings);
    o.push_str(",\"heaviest_rules\":[");
    for (i, (name, n)) in w.heaviest.iter().enumerate() {
        if i > 0 {
            o.push(',');
        }
        o.push_str("{\"name\":");
        string(&mut o, name);
        o.push(',');
        kv(&mut o, "elements", n);
        o.push('}');
    }
    o.push(']');
    sizes_json(&mut o, &w.sizes);
    o.push(',');
    kv(&mut o, "time_ms", format!("{:.2}", ms(total)));
    o.push_str("}\n");
    o
}
