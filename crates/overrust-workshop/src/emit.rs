//! Workshop text emitter.
//!
//! Produces text in the format the game itself exports (tabs, `Global.x`
//! variable syntax and infix operators). The output is written into a single
//! pre-sized `String`; the emitter never allocates per node.

use crate::ir::*;
use crate::special::Special;
use overrust_catalog::{Catalog, catalog};

/// Emission options.
#[derive(Clone, Copy, Debug)]
pub struct EmitOptions {
    /// Use infix operators / `Global.x` syntax (as the game exports). When
    /// false, every element is written in function-call form.
    pub infix: bool,
    /// Avoid forms the game reads but other Workshop tools may not (such
    /// as `^=`): `Raise To Power` modifications use the function form.
    pub portable: bool,
}

impl Default for EmitOptions {
    fn default() -> Self {
        EmitOptions {
            infix: true,
            portable: false,
        }
    }
}

pub fn emit(p: &Program, opts: EmitOptions) -> String {
    emit_mapped(p, opts).0
}

/// Emits the program, and for each output line that holds an action with
/// a known source position, that line (0-based) and the position, in
/// output order. `If`, `Else If`, `Else` and `End` lines take the position
/// of the statement they belong to.
pub fn emit_mapped(p: &Program, opts: EmitOptions) -> (String, Vec<(u32, Src)>) {
    let mut e = Emitter {
        p,
        cat: catalog(),
        sp: Special::get(),
        out: String::with_capacity(p.exprs.len() * 16 + 4096),
        opts,
        marks: Vec::new(),
    };
    e.program();
    let Emitter { out, marks, .. } = e;
    // Byte offsets to line numbers, in one pass: marks are in order.
    let mut lines = Vec::with_capacity(marks.len());
    let (mut line, mut at) = (0u32, 0usize);
    for (offset, src) in marks {
        line += out.as_bytes()[at..offset]
            .iter()
            .filter(|&&b| b == b'\n')
            .count() as u32;
        at = offset;
        lines.push((line, src));
    }
    (out, lines)
}

/// Emits a single expression (used by tests, the decompiler and diagnostics).
pub fn emit_expr(p: &Program, id: ExprId, opts: EmitOptions) -> String {
    let mut e = Emitter {
        p,
        cat: catalog(),
        sp: Special::get(),
        out: String::new(),
        opts,
        marks: Vec::new(),
    };
    e.expr(id);
    e.out
}

struct Emitter<'a> {
    p: &'a Program,
    cat: &'static Catalog,
    sp: &'static Special,
    out: String,
    opts: EmitOptions,
    /// Output offsets where a line from a known source position starts.
    marks: Vec<(usize, Src)>,
}

/// Writes a number the way the Workshop accepts it.
pub fn write_num(out: &mut String, n: f64) {
    use std::fmt::Write;
    if n == 0.0 {
        out.push('0');
    } else if n.fract() == 0.0 && n.abs() < 1e15 {
        let _ = write!(out, "{}", n as i64);
    } else {
        let _ = write!(out, "{n}");
    }
}

/// Escapes text for a `Custom String` literal.
pub fn write_text(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            // A raw carriage return does not survive copy and paste: it is
            // written `\r`, as OverPy writes it.
            '\r' => out.push_str("\\r"),
            c => out.push(c),
        }
    }
    out.push('"');
}

impl<'a> Emitter<'a> {
    fn tabs(&mut self, n: usize) {
        for _ in 0..n {
            self.out.push('\t');
        }
    }

    fn name_of<'n>(names: &'n [Option<String>], i: u16, fallback: &'n str) -> &'n str {
        names
            .get(i as usize)
            .and_then(|n| n.as_deref())
            .unwrap_or(fallback)
    }

    fn global_name(&self, v: VarIdx) -> &'a str {
        Self::name_of(&self.p.global_names, v.0, "_")
    }
    fn player_name(&self, v: VarIdx) -> &'a str {
        Self::name_of(&self.p.player_names, v.0, "_")
    }
    fn sub_name(&self, s: SubIdx) -> &'a str {
        Self::name_of(&self.p.subroutine_names, s.0 as u16, "_")
    }

    fn program(&mut self) {
        if let Some(s) = &self.p.settings {
            self.out.push_str("settings\n");
            // The settings text is copied from the source: a file saved
            // with Windows line endings must not put CR in the output.
            self.out
                .push_str(&s.trim().replace("\r\n", "\n").replace('\r', "\n"));
            self.out.push_str("\n\n");
        }
        let has_g = self.p.global_names.iter().any(Option::is_some);
        let has_p = self.p.player_names.iter().any(Option::is_some);
        if has_g || has_p {
            self.out.push_str("variables\n{\n");
            if has_g {
                self.out.push_str("\tglobal:\n");
                self.var_list(true);
            }
            if has_p {
                if has_g {
                    self.out.push('\n');
                }
                self.out.push_str("\tplayer:\n");
                self.var_list(false);
            }
            self.out.push_str("}\n\n");
        }
        if self.p.subroutine_names.iter().any(Option::is_some) {
            self.out.push_str("subroutines\n{\n");
            for (i, n) in self.p.subroutine_names.iter().enumerate() {
                if let Some(n) = n {
                    self.out.push('\t');
                    write_num(&mut self.out, i as f64);
                    self.out.push_str(": ");
                    self.out.push_str(n);
                    self.out.push('\n');
                }
            }
            self.out.push_str("}\n\n");
        }
        for (i, r) in self.p.rules.iter().enumerate() {
            if i > 0 {
                self.out.push('\n');
            }
            self.rule(r);
        }
    }

    fn var_list(&mut self, global: bool) {
        let names = if global {
            &self.p.global_names
        } else {
            &self.p.player_names
        };
        for (i, n) in names.iter().enumerate() {
            if let Some(n) = n {
                self.out.push_str("\t\t");
                write_num(&mut self.out, i as f64);
                self.out.push_str(": ");
                self.out.push_str(n);
                self.out.push('\n');
            }
        }
    }

    fn rule(&mut self, r: &Rule) {
        if r.disabled {
            self.out.push_str("disabled ");
        }
        self.out.push_str("rule(");
        write_text(&mut self.out, &r.name);
        self.out.push_str(")\n{\n\tevent\n\t{\n");
        match &r.event {
            EventHeader::Global(ev) => {
                self.out.push_str("\t\t");
                self.out.push_str(self.cat.event(*ev).wname);
                self.out.push_str(";\n");
            }
            EventHeader::Player {
                event,
                team,
                player,
            } => {
                self.out.push_str("\t\t");
                self.out.push_str(self.cat.event(*event).wname);
                self.out.push_str(";\n\t\t");
                self.out.push_str(team);
                self.out.push_str(";\n\t\t");
                self.out.push_str(player);
                self.out.push_str(";\n");
            }
            EventHeader::Subroutine(s) => {
                self.out.push_str("\t\tSubroutine;\n\t\t");
                self.out.push_str(self.sub_name(*s));
                self.out.push_str(";\n");
            }
        }
        self.out.push_str("\t}\n");
        if !r.conditions.is_empty() {
            self.out.push_str("\n\tconditions\n\t{\n");
            for &c in &r.conditions {
                self.out.push_str("\t\t");
                self.condition(c);
                self.out.push_str(";\n");
            }
            self.out.push_str("\t}\n");
        }
        if !r.actions.is_empty() {
            self.out.push_str("\n\tactions\n\t{\n");
            self.block(&r.actions, 2, self.p.omit_trailing_end);
            self.out.push_str("\t}\n");
        }
        self.out.push_str("}\n");
    }

    /// Conditions are always comparisons in the Workshop; a non-comparison
    /// boolean is written as `x == True`.
    fn condition(&mut self, c: ExprId) {
        if let Expr::Value(v, _) = self.p.expr(c)
            && *v == self.sp.compare
        {
            self.expr(c);
            return;
        }
        if self.opts.infix {
            self.operand(c);
            self.out.push_str(" == True");
        } else {
            self.out.push_str("Compare(");
            self.expr(c);
            self.out.push_str(", ==, True)");
        }
    }

    /// `tail`: the block ends the rule, so a trailing `End` may be omitted.
    fn block(&mut self, stmts: &[Stmt], depth: usize, tail: bool) {
        for (k, s) in stmts.iter().enumerate() {
            self.stmt(s, depth, tail && k + 1 == stmts.len());
        }
    }

    /// Notes that the line about to be written comes from `src`.
    fn mark(&mut self, src: Src) {
        if !src.is_none() {
            self.marks.push((self.out.len(), src));
        }
    }

    fn end(&mut self, depth: usize, tail: bool, src: Src) {
        if !tail {
            self.mark(src);
            self.tabs(depth);
            self.out.push_str("End;\n");
        }
    }

    fn simple_action(&mut self, name: &str, args: &[ExprId], depth: usize, src: Src) {
        self.mark(src);
        self.tabs(depth);
        self.out.push_str(name);
        self.out.push('(');
        self.args(args);
        self.out.push_str(");\n");
    }

    fn stmt(&mut self, s: &Stmt, depth: usize, tail: bool) {
        match s {
            Stmt::Action {
                id,
                args,
                disabled,
                comment,
                src,
            } => {
                if let Some(c) = comment {
                    self.tabs(depth);
                    write_text(&mut self.out, c);
                    self.out.push('\n');
                }
                self.mark(*src);
                self.tabs(depth);
                if *disabled {
                    self.out.push_str("disabled ");
                }
                if !(self.opts.infix && self.infix_action(*id, args)) {
                    let f = self.cat.action(*id);
                    self.out.push_str(f.wname);
                    if !f.params.is_empty() {
                        self.out.push('(');
                        self.args(args);
                        self.out.push(')');
                    }
                }
                self.out.push_str(";\n");
            }
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                src,
            } => {
                let (n, has_else) = (elifs.len(), els.is_some());
                self.simple_action("If", &[*cond], depth, *src);
                self.block(then, depth + 1, tail && n == 0 && !has_else);
                for (k, (c, b)) in elifs.iter().enumerate() {
                    self.simple_action("Else If", &[*c], depth, *src);
                    self.block(b, depth + 1, tail && k + 1 == n && !has_else);
                }
                if let Some(b) = els {
                    self.mark(*src);
                    self.tabs(depth);
                    self.out.push_str("Else;\n");
                    self.block(b, depth + 1, tail);
                }
                self.end(depth, tail, *src);
            }
            Stmt::While { cond, body, src } => {
                self.simple_action("While", &[*cond], depth, *src);
                // A loop body is never the rule's tail: its end loops back.
                self.block(body, depth + 1, false);
                // A loop's `End` jumps back to its start: never omitted
                // (check A7 verified only `If`/`Else`).
                self.end(depth, false, *src);
            }
            Stmt::For {
                player,
                var,
                start,
                stop,
                step,
                body,
                src,
            } => {
                self.mark(*src);
                self.tabs(depth);
                match player {
                    Some(p) => {
                        self.out.push_str("For Player Variable(");
                        self.expr(*p);
                        self.out.push_str(", ");
                        self.out.push_str(self.player_name(*var));
                    }
                    None => {
                        self.out.push_str("For Global Variable(");
                        self.out.push_str(self.global_name(*var));
                    }
                }
                for &a in [start, stop, step] {
                    self.out.push_str(", ");
                    self.expr(a);
                }
                self.out.push_str(");\n");
                self.block(body, depth + 1, false);
                // A loop's `End` jumps back to its start: never omitted
                // (check A7 verified only `If`/`Else`).
                self.end(depth, false, *src);
            }
        }
    }

    /// Writes assignment-style actions (`Global.x = 1`, `p.x += 2`). Returns
    /// false if the action has no infix form.
    fn infix_action(&mut self, id: overrust_catalog::ActionId, args: &[ExprId]) -> bool {
        let sp = self.sp;
        let (target_player, var, index, op, value) = if id == sp.set_global_var {
            (None, args[0], None, None, args[1])
        } else if id == sp.set_player_var {
            (Some(args[0]), args[1], None, None, args[2])
        } else if id == sp.set_global_var_at_index {
            (None, args[0], Some(args[1]), None, args[2])
        } else if id == sp.set_player_var_at_index {
            (Some(args[0]), args[1], Some(args[2]), None, args[3])
        } else if id == sp.modify_global_var {
            (None, args[0], None, Some(args[1]), args[2])
        } else if id == sp.modify_player_var {
            (Some(args[0]), args[1], None, Some(args[2]), args[3])
        } else if id == sp.modify_global_var_at_index {
            (None, args[0], Some(args[1]), Some(args[2]), args[3])
        } else if id == sp.modify_player_var_at_index {
            (
                Some(args[0]),
                args[1],
                Some(args[2]),
                Some(args[3]),
                args[4],
            )
        } else {
            return false;
        };
        let op_str = match op {
            None => "=",
            Some(o) => match self.p.expr(o) {
                Expr::Literal(_, v) => match sp.modify_infix(*v) {
                    Some("^=") if self.opts.portable => return false,
                    Some(s) => s,
                    None => return false,
                },
                _ => return false,
            },
        };
        match target_player {
            Some(p) => {
                self.operand(p);
                self.out.push('.');
            }
            None => self.out.push_str("Global."),
        }
        self.var_name(var);
        if let Some(i) = index {
            self.out.push('[');
            self.expr(i);
            self.out.push(']');
        }
        self.out.push(' ');
        self.out.push_str(op_str);
        self.out.push(' ');
        self.expr(value);
        true
    }

    fn var_name(&mut self, v: ExprId) {
        match self.p.expr(v) {
            Expr::VarRef(VarScope::Global, i) => self.out.push_str(self.global_name(*i)),
            Expr::VarRef(VarScope::Player, i) => self.out.push_str(self.player_name(*i)),
            _ => self.expr(v),
        }
    }

    fn args(&mut self, args: &[ExprId]) {
        for (i, &a) in args.iter().enumerate() {
            if i > 0 {
                self.out.push_str(", ");
            }
            self.expr(a);
        }
    }

    fn is_infix(&self, id: ExprId) -> bool {
        if !self.opts.infix {
            return false;
        }
        match self.p.expr(id) {
            Expr::Value(v, _) => {
                self.sp.binary_op(*v).is_some() || *v == self.sp.not || *v == self.sp.if_then_else
            }
            Expr::Num(n) => *n < 0.0,
            _ => false,
        }
    }

    /// An expression in operand position: parenthesised if it is infix.
    fn operand(&mut self, id: ExprId) {
        if self.is_infix(id) {
            self.out.push('(');
            self.expr(id);
            self.out.push(')');
        } else {
            self.expr(id);
        }
    }

    pub fn expr(&mut self, id: ExprId) {
        let p = self.p;
        match p.expr(id) {
            Expr::Num(n) => write_num(&mut self.out, *n),
            Expr::Text(t) => write_text(&mut self.out, t),
            // The game's strings are written quoted: `String("Hello")`.
            Expr::Literal(e, v) if *e == self.sp.localized_string => write_text(
                &mut self.out,
                self.cat.enum_(*e).variants[*v as usize].wname,
            ),
            Expr::Literal(e, v) => self
                .out
                .push_str(self.cat.enum_(*e).variants[*v as usize].wname),
            Expr::Global(v) => {
                if self.opts.infix {
                    self.out.push_str("Global.");
                    self.out.push_str(self.global_name(*v));
                } else {
                    self.out.push_str("Global Variable(");
                    self.out.push_str(self.global_name(*v));
                    self.out.push(')');
                }
            }
            Expr::Player(pl, v) => {
                if self.opts.infix {
                    self.operand(*pl);
                    self.out.push('.');
                    self.out.push_str(self.player_name(*v));
                } else {
                    self.out.push_str("Player Variable(");
                    self.expr(*pl);
                    self.out.push_str(", ");
                    self.out.push_str(self.player_name(*v));
                    self.out.push(')');
                }
            }
            Expr::VarRef(VarScope::Global, v) => self.out.push_str(self.global_name(*v)),
            Expr::VarRef(VarScope::Player, v) => self.out.push_str(self.player_name(*v)),
            Expr::SubRef(s) => self.out.push_str(self.sub_name(*s)),
            Expr::Value(v, args) => self.value(*v, args),
        }
    }

    fn value(&mut self, v: overrust_catalog::ValueId, args: &[ExprId]) {
        let sp = self.sp;
        if self.opts.infix {
            if let Some(op) = sp.binary_op(v) {
                let (l, r) = (args[0], args[args.len() - 1]);
                self.operand(l);
                self.out.push(' ');
                if v == sp.compare {
                    self.expr(args[1]);
                } else {
                    self.out.push_str(op);
                }
                self.out.push(' ');
                self.operand(r);
                return;
            }
            if v == sp.not {
                self.out.push('!');
                self.operand(args[0]);
                return;
            }
            if v == sp.if_then_else {
                self.operand(args[0]);
                self.out.push_str(" ? ");
                self.operand(args[1]);
                self.out.push_str(" : ");
                self.operand(args[2]);
                return;
            }
            if v == sp.value_in_array {
                self.operand(args[0]);
                self.out.push('[');
                self.expr(args[1]);
                self.out.push(']');
                return;
            }
        }
        let f = self.cat.value(v);
        // Team constants are written bare (`All Teams`, `Team 1`).
        if v == sp.team && args.len() == 1 {
            self.expr(args[0]);
            return;
        }
        self.out.push_str(f.wname);
        if f.params.is_empty() && !f.tags.has(overrust_catalog::Tags::VARIADIC) && args.is_empty() {
            return;
        }
        // Custom String / String: trailing `Null` format arguments are omitted.
        let mut n = args.len();
        if v == sp.custom_string || v == sp.string {
            while n > 1 && matches!(self.p.expr(args[n - 1]), Expr::Value(x, _) if *x == sp.null) {
                n -= 1;
            }
        }
        self.out.push('(');
        self.args(&args[..n]);
        self.out.push(')');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers() {
        let mut s = String::new();
        for n in [0.0, -0.0, 1.0, -5.0, 0.016, 1.5, 1e20, 123456.789] {
            write_num(&mut s, n);
            s.push(' ');
        }
        assert_eq!(s, "0 0 1 -5 0.016 1.5 100000000000000000000 123456.789 ");
    }

    #[test]
    fn text_escaping() {
        let mut s = String::new();
        write_text(&mut s, "a\"b\\c");
        assert_eq!(s, r#""a\"b\\c""#);
    }
}
