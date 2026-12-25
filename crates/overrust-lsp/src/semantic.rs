//! Semantic tokens: what each name is, from the compiler's index, to colour
//! over the grammar's guess. A function, a variable, a parameter and an enum
//! variant read differently, and a name from the game's own catalogue
//! (`heal`, `Team::Team1`) differs from one the program declares.

use crate::server::{Server, name_of_uri};
use crate::text::LineIndex;
use crate::walk::all_items;
use overrust_compiler::index::RefKind;
use overrust_json::{Json, obj};
use overrust_syntax::ast::ItemKind;
use std::io::Write;

/// The token types, in the order of the legend.
pub const TYPES: [&str; 8] = [
    "function",
    "variable",
    "parameter",
    "enum",
    "enumMember",
    "struct",
    "event",
    "property",
];
const FUNCTION: u32 = 0;
const VARIABLE: u32 = 1;
const PARAMETER: u32 = 2;
const ENUM: u32 = 3;
const ENUM_MEMBER: u32 = 4;
const STRUCT: u32 = 5;
const EVENT: u32 = 6;
const PROPERTY: u32 = 7;

/// The token modifiers, as bits in the order of the legend.
pub const MODIFIERS: [&str; 3] = ["declaration", "readonly", "defaultLibrary"];
const DECLARATION: u32 = 1;
const READONLY: u32 = 2;
const LIBRARY: u32 = 4;

/// The `semanticTokensProvider` capability.
pub fn provider() -> Json {
    let names = |l: &[&str]| Json::Arr(l.iter().map(|n| (*n).into()).collect());
    obj([
        (
            "legend",
            obj([
                ("tokenTypes", names(&TYPES)),
                ("tokenModifiers", names(&MODIFIERS)),
            ]),
        ),
        ("full", true.into()),
        ("range", false.into()),
    ])
}

/// `textDocument/semanticTokens/full`.
pub fn tokens<W: Write>(s: &Server<W>, p: &Json) -> Json {
    let empty = || obj([("data", Json::Arr(Vec::new()))]);
    let name = name_of_uri(p.at(&["textDocument", "uri"]).as_str().unwrap_or(""));
    let Some(pr) = s.project(&name) else {
        return empty();
    };
    let Some(file) = pr.file(&name) else {
        return empty();
    };
    let f = pr.sm.file(file);
    let (base, end) = (f.base, f.end());
    // (start, end, type, modifiers) in the file's own bytes.
    let mut toks: Vec<(usize, usize, u32, u32)> = Vec::new();
    let mut add = |lo: u32, hi: u32, ty: u32, mods: u32| {
        if lo >= base && hi <= end && lo < hi {
            toks.push(((lo - base) as usize, (hi - base) as usize, ty, mods));
        }
    };
    for r in &pr.analysis.index.refs {
        let (ty, mut mods) = match r.kind {
            RefKind::Action | RefKind::Value => (FUNCTION, LIBRARY),
            RefKind::Function | RefKind::Subroutine => (FUNCTION, 0),
            RefKind::Global => (VARIABLE, 0),
            RefKind::Player => (PROPERTY, 0),
            RefKind::Const => (VARIABLE, READONLY),
            RefKind::Enum => (ENUM, 0),
            RefKind::Variant => (ENUM_MEMBER, if r.decl.is_none() { LIBRARY } else { 0 }),
            RefKind::Struct | RefKind::Trait => (STRUCT, 0),
            RefKind::Local => (VARIABLE, 0),
            RefKind::Param => (PARAMETER, 0),
            RefKind::Event => (EVENT, LIBRARY),
        };
        if r.decl == Some(r.span) {
            mods |= DECLARATION;
        }
        add(r.span.lo, r.span.hi, ty, mods);
    }
    // Declarations the index only reaches through their uses.
    for it in all_items(&pr.analysis.ast) {
        match &it.kind {
            ItemKind::Fn(d) => add(d.name.span.lo, d.name.span.hi, FUNCTION, DECLARATION),
            ItemKind::Struct { name, fields, .. } => {
                add(name.span.lo, name.span.hi, STRUCT, DECLARATION);
                for fl in fields {
                    add(fl.name.span.lo, fl.name.span.hi, PROPERTY, DECLARATION);
                }
            }
            ItemKind::Enum { name, variants } => {
                add(name.span.lo, name.span.hi, ENUM, DECLARATION);
                for v in variants {
                    add(v.name.span.lo, v.name.span.hi, ENUM_MEMBER, DECLARATION);
                }
            }
            ItemKind::Const { name, .. } => {
                add(name.span.lo, name.span.hi, VARIABLE, DECLARATION | READONLY);
            }
            ItemKind::Global(v) => add(v.name.span.lo, v.name.span.hi, VARIABLE, DECLARATION),
            ItemKind::Player(v) => add(v.name.span.lo, v.name.span.hi, PROPERTY, DECLARATION),
            _ => {}
        }
    }
    // In order, one token per place: the index's reading comes first.
    let order: Vec<usize> = {
        let mut o: Vec<usize> = (0..toks.len()).collect();
        o.sort_by_key(|&i| (toks[i].0, std::cmp::Reverse(toks[i].1), i));
        o
    };
    let lines = LineIndex::new(&f.text, s.enc);
    let mut data: Vec<Json> = Vec::new();
    let (mut prev_line, mut prev_col, mut prev_end) = (0u32, 0u32, 0usize);
    let mut first = true;
    for i in order {
        let (lo, hi, ty, mods) = toks[i];
        if !first && lo < prev_end {
            continue;
        }
        let ((l0, c0), (l1, c1)) = (lines.position(lo), lines.position(hi));
        // A token spans one line.
        if l0 != l1 {
            continue;
        }
        let (dl, dc) = if first {
            (l0, c0)
        } else if l0 == prev_line {
            (0, c0 - prev_col)
        } else {
            (l0 - prev_line, c0)
        };
        for v in [dl, dc, c1 - c0, ty, mods] {
            data.push(v.into());
        }
        (prev_line, prev_col, prev_end, first) = (l0, c0, hi, false);
    }
    obj([("data", Json::Arr(data))])
}
