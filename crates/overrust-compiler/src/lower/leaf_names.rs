//! The Workshop names of struct variables' leaves: after the path, ASCII
//! (`crate::names`), numbered where two leaves' paths meet, and never a
//! name the user wrote (E0303).

use super::structs::MAX_VAR_NAME;
use super::*;

impl Lowerer<'_> {
    /// `zone_centre`: the Workshop name of a struct variable's leaf. A
    /// field's name keeps only what a Workshop name may hold (`größe`
    /// gives `gre`, `crate::names`); the variable's own is checked (E0302).
    pub(super) fn leaf_var_name(&mut self, var: Sym, path: &[Sym], k: usize) -> Sym {
        let mut s = self.name(var).to_string();
        for p in path {
            s.push('_');
            let field = self.name(*p);
            if field.is_ascii() {
                s.push_str(field);
            } else {
                s.push_str(&crate::names::ascii_name(field));
            }
        }
        if s.len() > MAX_VAR_NAME {
            let tail = format!("_{k}");
            crate::names::cut(&mut s, MAX_VAR_NAME - tail.len());
            s.push_str(&tail);
        }
        self.int.intern(&s)
    }

    /// E0303: the variable of `var`'s (of type `ty`) leaf at `path` would
    /// be named `name`, which the user gave `prev`, a variable (of the
    /// leaf's kind, `global`, or not) or other item. The
    /// message names only what the user wrote: of an enum with data, the
    /// path's rest is the compiler's (`tag`, `s0`), and the variable or
    /// field holding the enum is named instead.
    pub(super) fn leaf_meets_a_name(
        &mut self,
        var: Sym,
        ty: Type,
        path: &[Sym],
        name: Sym,
        (prev, global): (ItemRef, bool),
        span: Span,
    ) {
        let n = self.name(name).to_string();
        let v = self.name(var).to_string();
        let mut field = v.clone();
        let (mut t, mut held) = (ty, None);
        for p in path {
            let Some(s) = self.struct_of(t) else { break };
            if s.is_enum {
                held = Some(s.name);
                break;
            }
            let Some(f) = s.fields.iter().find(|f| f.name == *p) else {
                break;
            };
            t = f.ty;
            field.push('.');
            field.push_str(self.name(*p));
        }
        // Only a variable of the leaf's own kind would share its name in
        // the Workshop; any other item of the name is refused too.
        let message = match (prev, global) {
            (ItemRef::Global(_), true) | (ItemRef::Player(_), false) => {
                format!("`{field}` and `{n}` would share a Workshop variable's name")
            }
            _ => {
                let what = match prev {
                    ItemRef::Global(_) => "global variable",
                    ItemRef::Player(_) => "player variable",
                    ItemRef::Const(_) => "constant",
                    ItemRef::Enum(_) => "enum",
                    ItemRef::Fn(_) => "function",
                    ItemRef::Struct(i) if self.structs[i as usize].is_enum => "enum",
                    ItemRef::Struct(_) => "struct",
                    ItemRef::StructVar(_) => "variable",
                    ItemRef::Trait(_) => "trait",
                };
                format!(
                    "`{field}` would be stored in a Workshop variable named `{n}`, the name of your {what} `{n}`"
                )
            }
        };
        let (note, help) = match held {
            Some(e) => (
                format!(
                    "`{field}` holds a `{}`, an enum with data: its variant and data are stored in Workshop variables named after it, one of them `{n}`",
                    self.name(e)
                ),
                if field == v {
                    format!("rename `{n}` or `{v}`")
                } else {
                    format!("rename `{n}`, `{v}` or the field")
                },
            ),
            None => (
                format!(
                    "`{v}` stores each field in a Workshop variable named after its path: `{field}` in `{n}`"
                ),
                format!("rename `{n}`, `{v}` or the field"),
            ),
        };
        self.err("E0303", message, span)
            .with_note(note)
            .with_help(help);
    }

    /// `name`, or numbered (`_2`, `_3`, ..., cut to fit) where a variable
    /// of the same kind already has it: two leaves' paths can give one
    /// name (`v.a_b` and `v_a.b`; `größe` and `grße`, both `gre`), and
    /// the Workshop takes each name once. The leaf declared first keeps
    /// the name. A number never gives a name of the user's own (in
    /// `pkg`), which is never renamed ([`Self::leaf_meets_a_name`]).
    pub(super) fn unique_leaf_name(&mut self, name: Sym, global: bool, pkg: u16) -> Sym {
        let base = self.name(name).to_string();
        if !self.var_name_taken(&base, global) {
            return name;
        }
        let mut n = 2;
        loop {
            let tail = format!("_{n}");
            let mut s = base.clone();
            crate::names::cut(&mut s, MAX_VAR_NAME - tail.len());
            s.push_str(&tail);
            let sym = self.int.intern(&s);
            if !self.var_name_taken(&s, global) && !self.items.contains_key(&(pkg, sym)) {
                return sym;
            }
            n += 1;
        }
    }

    /// Whether a variable of the kind (`global` or player) is named `s`.
    fn var_name_taken(&self, s: &str, global: bool) -> bool {
        let list = if global { &self.globals } else { &self.players };
        list.iter().any(|v| self.name(v.name) == s)
    }
}
