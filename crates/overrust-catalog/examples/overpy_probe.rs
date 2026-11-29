//! Writes the Workshop text that `bench/overpy_names.py` feeds to OverPy's
//! decompiler to observe how OverPy spells each catalog element.
//!
//!   cargo run -p overrust-catalog --example overpy_probe > probe.ow
//!
//! One rule per element, named `<kind>:<index>[:<variant>]`:
//!
//! * `a:<i>`: action `i`, every argument a distinct variable (`Global.p0`,
//!   `Global.p1`, ...) or, where a bare constant is required, the first
//!   constant of its enum;
//! * `v:<i>`: value `i` the same way, as `Set Global Variable(out, ...)`;
//! * `e:<i>:<k>`: constant `k` of enum `i`, inside the first element that
//!   takes it (a typed-value enum such as Hero inside its own value);
//! * `ev:<i>`: event `i`.
//!
//! Distinct variables show where each argument lands in OverPy's spelling
//! (as the receiver of a member call, as a keyword argument, reordered).

use overrust_catalog::{BaseTy, Func, catalog};
use std::fmt::Write;

const VARS: usize = 20;

fn args(f: &Func, lit: Option<(usize, &str)>) -> String {
    let c = catalog();
    let mut s = Vec::new();
    for (k, p) in f.params.iter().enumerate() {
        s.push(match p.ty.base {
            BaseTy::Literal(e) if p.ty.depth == 0 => match lit {
                Some((at, w)) if at == k => w.to_string(),
                _ => c.enum_(e).variants[0].wname.to_string(),
            },
            BaseTy::Var => format!("p{k}"),
            _ => format!("Global.p{k}"),
        });
    }
    s.join(", ")
}

fn call(f: &Func, lit: Option<(usize, &str)>) -> String {
    if f.params.is_empty() {
        f.wname.to_string()
    } else {
        format!("{}({})", f.wname, args(f, lit))
    }
}

fn rule(out: &mut String, name: &str, action: &str) {
    let _ = writeln!(
        out,
        "rule (\"{name}\") {{\n\tevent {{\n\t\tOngoing - Global;\n\t}}\n\tactions {{\n\t\t{action};\n\t}}\n}}\n"
    );
}

/// JSON string literal.
fn js(s: &str) -> String {
    let mut o = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

/// The catalog as JSON (`--dump`), for the script that reads the results.
fn dump() -> String {
    let c = catalog();
    let funcs = |fs: &[Func]| -> String {
        let items: Vec<String> = fs
            .iter()
            .map(|f| {
                let ps: Vec<String> = f
                    .params
                    .iter()
                    .map(|p| {
                        let lit = matches!(p.ty.base, BaseTy::Literal(_)) && p.ty.depth == 0;
                        format!("{{\"name\":{},\"literal\":{lit}}}", js(p.name))
                    })
                    .collect();
                format!(
                    "{{\"ident\":{},\"wname\":{},\"params\":[{}]}}",
                    js(f.ident),
                    js(f.wname),
                    ps.join(",")
                )
            })
            .collect();
        format!("[{}]", items.join(",\n"))
    };
    let enums: Vec<String> = c
        .enums
        .iter()
        .map(|e| {
            let vs: Vec<String> = e.variants.iter().map(|v| js(v.ident)).collect();
            let ws: Vec<String> = e.variants.iter().map(|v| js(v.wname)).collect();
            format!(
                "{{\"name\":{},\"variants\":[{}],\"wnames\":[{}]}}",
                js(e.name),
                vs.join(","),
                ws.join(",")
            )
        })
        .collect();
    let events: Vec<String> = c
        .events
        .iter()
        .map(|e| format!("{{\"ident\":{}}}", js(e.ident)))
        .collect();
    format!(
        "{{\"actions\":{},\"values\":{},\"enums\":[{}],\"events\":[{}]}}",
        funcs(&c.actions),
        funcs(&c.values),
        enums.join(",\n"),
        events.join(",")
    )
}

fn main() {
    if std::env::args().any(|a| a == "--dump") {
        print!("{}", dump());
        return;
    }
    let c = catalog();
    let mut out = String::from("variables {\n\tglobal:\n");
    for k in 0..VARS {
        let _ = writeln!(out, "\t\t{k}: p{k}");
    }
    let _ = writeln!(out, "\t\t{VARS}: out\n\tplayer:\n");
    for k in 0..VARS {
        let _ = writeln!(out, "\t\t{k}: p{k}");
    }
    let _ = writeln!(out, "}}\nsubroutines {{\n\t0: p0\n}}\n");
    for (i, f) in c.actions.iter().enumerate() {
        rule(&mut out, &format!("a:{i}"), &call(f, None));
    }
    for (i, f) in c.values.iter().enumerate() {
        rule(
            &mut out,
            &format!("v:{i}"),
            &format!("Set Global Variable(out, {})", call(f, None)),
        );
    }
    // Each enum constant, in the first element that takes the enum.
    for (i, e) in c.enums.iter().enumerate() {
        let id = overrust_catalog::EnumId(i as u16);
        let host = c
            .values
            .iter()
            .map(|f| (f, true))
            .chain(c.actions.iter().map(|f| (f, false)))
            .find_map(|(f, is_value)| {
                f.params
                    .iter()
                    .position(|p| p.ty.base == BaseTy::Literal(id) && p.ty.depth == 0)
                    .map(|k| (f, is_value, k))
            });
        let Some((f, is_value, k)) = host else {
            continue;
        };
        for (j, v) in e.variants.iter().enumerate() {
            let x = call(f, Some((k, v.wname)));
            let a = if is_value {
                format!("Set Global Variable(out, {x})")
            } else {
                x
            };
            rule(&mut out, &format!("e:{i}:{j}"), &a);
        }
    }
    for (i, e) in c.events.iter().enumerate() {
        let header = if e.player {
            format!("{};\n\t\tAll;\n\t\tAll;", e.wname)
        } else {
            format!("{};", e.wname)
        };
        let _ = writeln!(
            out,
            "rule (\"ev:{i}\") {{\n\tevent {{\n\t\t{header}\n\t}}\n\tactions {{\n\t\tWait(1, Ignore Condition);\n\t}}\n}}\n"
        );
    }
    print!("{out}");
}
