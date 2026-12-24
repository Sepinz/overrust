//! Packed structs (Phase II A5): `#[packed]` keeps every leaf of a struct
//! variable in one array variable. The behaviour is checked by running
//! every struct behaviour program packed (tests/simulate.rs,
//! `packed_structs_keep_behaviour_in_every_mode`); these tests pin the
//! shape: one variable, written whole before any field, fields by index,
//! whole copies in one action, `==` field by field, and the debug info.

use overrust_compiler::debuginfo::DebugValue;
use overrust_compiler::{Options, compile_str};
use overrust_workshop::VarScope;

fn compile(src: &str, opts: Options) -> overrust_compiler::Compilation {
    let (c, _) = compile_str("packed.ovr", src, opts);
    let errs: Vec<String> = (c.diags.list.iter())
        .filter(|d| d.code.starts_with('E'))
        .map(|d| format!("{d:?}"))
        .collect();
    assert!(errs.is_empty(), "{errs:?}");
    c
}

fn output(src: &str) -> String {
    compile(src, Options::default()).output.expect("output")
}

/// The actions of rule `name`, trimmed.
fn actions_of(out: &str, name: &str) -> Vec<String> {
    let from = out
        .find(&format!("rule(\"{name}\")"))
        .unwrap_or_else(|| panic!("no rule {name} in\n{out}"));
    let body = &out[from..];
    let start = body.find("actions").expect("actions");
    let end = body[start..].find("\n}").map_or(body.len(), |e| start + e);
    body[start..end]
        .lines()
        .skip(2)
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != "}")
        .map(String::from)
        .collect()
}

const ZONE: &str = r#"
#[packed]
struct Zone {
    x: Number,
    y: Number,
    r: Number,
}
global z: Zone = Zone { x: 1, y: 0, r: 3 };
global w: Zone;
player pz: Zone;
global out: Number = 0;
global same: Bool = false;
"#;

#[test]
fn a_packed_variable_is_one_variable_written_whole_first() {
    let out = output(&format!(
        "{ZONE}\nrule \"go\" {{ out = z.r + w.x; }}\nrule \"p\" on each_player(team: All, player: All) {{ out = pz.y; }}\n"
    ));
    let vars = &out[out.find("variables").unwrap()..out.find("rule(").unwrap()];
    assert!(vars.contains(": z\n") || vars.contains(": z\r\n"), "{vars}");
    assert!(!vars.contains("z_x"), "{vars}");
    // Zeros are written too, and a variable without an initialiser gets
    // zeros: every packed variable is an array of its length.
    let g = actions_of(&out, "OverRust: initialize globals");
    assert!(
        g.contains(&"Global.z = Array(1, 0, 3);".to_string()),
        "{g:?}"
    );
    assert!(
        g.contains(&"Global.w = Array(0, 0, 0);".to_string()),
        "{g:?}"
    );
    let p = actions_of(&out, "OverRust: initialize player variables");
    assert!(
        p.contains(&"Event Player.pz = Array(0, 0, 0);".to_string()),
        "{p:?}"
    );
}

#[test]
fn fields_are_elements_and_a_whole_copy_is_one_action() {
    let out = output(&format!(
        "{ZONE}\nrule \"go\" {{\n    z.r = z.y + 2;\n    w = z;\n    out = w.r;\n}}\n"
    ));
    let a = actions_of(&out, "go");
    assert_eq!(
        a,
        [
            "Global.z[2] = Global.z[True] + 2;",
            "Global.w = Global.z;",
            "Global.out = Global.w[2];",
        ],
        "{out}"
    );
}

#[test]
fn a_literal_assigned_whole_is_one_array() {
    let out = output(&format!(
        "{ZONE}\nrule \"go\" {{\n    w = Zone {{ x: out, y: 2, r: out + 1 }};\n}}\n"
    ));
    let a = actions_of(&out, "go");
    assert_eq!(
        a,
        ["Global.w = Array(Global.out, 2, Global.out + 1);"],
        "{out}"
    );
}

#[test]
fn equality_stays_field_by_field() {
    // Comparing two arrays is not measured in game (array.compare-arrays).
    let out = output(&format!("{ZONE}\nrule \"go\" {{ same = z == w; }}\n"));
    let a = actions_of(&out, "go").join("\n");
    assert!(!a.contains("Global.z == Global.w"), "{a}");
    assert!(a.contains("Global.z[2] == Global.w[2]"), "{a}");
}

#[test]
fn a_packed_local_is_one_array_written_whole() {
    let out = output(&format!(
        "{ZONE}\nrule \"go\" {{\n    let p = Zone {{ x: out, y: 2, r: 3 }};\n    out = p.x + p.r;\n}}\n"
    ));
    let a = actions_of(&out, "go").join("\n");
    assert!(a.contains("Array(Global.out, 2, 3)"), "{a}");
    assert!(a.contains("[2]"), "{a}");
}

#[test]
fn without_the_attribute_nothing_changes() {
    let plain = ZONE.replace("#[packed]\n", "");
    let out = output(&format!("{plain}\nrule \"go\" {{ w = z; out = w.r; }}\n"));
    assert!(out.contains("z_x"), "{out}");
    assert!(!out.contains("Array(1, 0, 3)"), "{out}");
}

#[test]
fn packed_is_an_attribute_of_structs_only() {
    let (c, _) = compile_str(
        "t.ovr",
        "#[packed]\nglobal g: Number = 0;\nrule \"r\" { g = 1; }\n",
        Options::default(),
    );
    let codes: Vec<&str> = c.diags.list.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0114"), "{codes:?}");
}

#[test]
fn debug_info_gives_the_variable_and_each_field_index() {
    let c = compile(
        &format!(
            "{ZONE}\nrule \"go\" {{\n    let p = Zone {{ x: out, y: 2, r: 3 }};\n    out = p.x + p.r;\n}}\n"
        ),
        Options {
            debug_info: true,
            ..Options::default()
        },
    );
    let d = c.debug.as_ref().expect("debug info");
    let z = d.struct_vars.iter().find(|v| v.name == "z").expect("z");
    let var = z.packed.expect("packed");
    let fields: Vec<(&str, u16)> = z.fields.iter().map(|(n, _, k)| (n.as_str(), *k)).collect();
    assert_eq!(fields, [("x", 0), ("y", 1), ("r", 2)]);
    assert!(out_has_var(&c, var, "z"));
    // The local's fields are elements of its one variable.
    let p = d.bindings.iter().find(|b| b.name == "p").expect("p");
    let DebugValue::Struct(fs) = &p.value else {
        panic!("{:?}", p.value);
    };
    let ks: Vec<Option<u32>> = fs
        .iter()
        .map(|(_, _, v)| match v {
            DebugValue::Element(VarScope::Global, _, k)
            | DebugValue::LocalElement(VarScope::Global, _, k, ..) => Some(*k),
            _ => None,
        })
        .collect();
    assert_eq!(ks, [Some(0), Some(1), Some(2)], "{fs:?}");
}

fn out_has_var(c: &overrust_compiler::Compilation, idx: u16, name: &str) -> bool {
    let out = c.output.as_deref().unwrap_or("");
    out.lines().any(|l| l.trim() == format!("{idx}: {name}"))
}

#[test]
fn the_flag_packs_variables_but_not_locals() {
    let plain = ZONE.replace("#[packed]\n", "");
    let src = format!(
        "{plain}\nrule \"go\" {{\n    let p = Zone {{ x: out, y: 2, r: 3 }};\n    w = p;\n    out = w.r;\n}}\n"
    );
    let mut opts = Options::default();
    opts.experimental.enable("packed-structs");
    let out = compile(&src, opts).output.unwrap();
    assert!(!out.contains("z_x"), "{out}");
    let g = actions_of(&out, "OverRust: initialize globals");
    assert!(
        g.contains(&"Global.z = Array(1, 0, 3);".to_string()),
        "{g:?}"
    );
    // The local keeps a variable per field; the copy into `w` is one array.
    let a = actions_of(&out, "go").join("\n");
    assert!(a.contains("Global.w = Array("), "{a}");
}

#[test]
fn a_packed_local_across_a_recursive_call_is_e0464() {
    let src = r#"
#[packed]
struct P {
    x: Number,
    y: Number,
}
global out: Number = 0;
#[subroutine(global)]
fn walk(n: Number) -> Number {
    if n <= 0 {
        return 0;
    }
    let p = P { x: n, y: n * 2 };
    let r = walk(n - 1);
    r + p.x + p.y
}
rule "go" { out = walk(3); }
"#;
    let (c, _) = compile_str("t.ovr", src, Options::default());
    let codes: Vec<&str> = c.diags.list.iter().map(|d| d.code).collect();
    assert!(codes.contains(&"E0464"), "{codes:?}");
}
