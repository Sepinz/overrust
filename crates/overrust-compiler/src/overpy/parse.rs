//! The OverPy parser: preprocessed tokens to items.
//!
//! Precedence, loosest first: `lambda`, `x if c else y`, `or`, `and`,
//! `not`, comparisons (`in`, `not in`, `==`, `<`, ... grouped from the
//! left, without Python's chaining, as OverPy observably does), `|`, `^`,
//! `&`, `+ -`, `* / %`, unary `- +`, `**` (from the right), then calls,
//! members and indexing.
//!
//! Errors never stop the parser: the statement in error is skipped to the
//! end of its line, so the rest of the file is still read.

use super::ast::*;
use super::lex::{K, Tok};
use super::pre::Switch;
use overrust_syntax::{Diagnostic, Diagnostics, Span};

pub struct Parser<'a> {
    t: &'a [Tok],
    i: usize,
    diags: &'a mut Diagnostics,
    /// The span of the last error, to report one error per position.
    last_err: u32,
    /// Expressions being parsed inside one another (see `nested`).
    depth: u32,
    /// The directives not yet read (see [`Parser::switch`]).
    switches: &'a [Switch],
    /// The setting of a directive that stood at the column of a header,
    /// between a statement's lines: it is the enclosing block's, from the
    /// next block on (see [`Parser::block`]).
    carry: Option<bool>,
}

/// Expressions nested deeper than this are refused (E0104), as in
/// OverRust: the parser recurses, and pathological input such as 500,000
/// parentheses must not overflow the stack.
const MAX_DEPTH: u32 = 256;

type R<T> = Result<T, ()>;
/// A switch case: its value (`None` for `default`), body and span.
type Case = (Option<Expr>, Vec<Stmt>, Span);

pub fn parse(tokens: &[Tok], diags: &mut Diagnostics) -> Vec<Item> {
    parse_with(tokens, &[], diags)
}

/// [`parse`], with the `#!disableOptimizations` and `#!enableOptimizations`
/// that stand among the tokens.
pub fn parse_with(tokens: &[Tok], switches: &[Switch], diags: &mut Diagnostics) -> Vec<Item> {
    let mut p = Parser {
        t: tokens,
        i: 0,
        diags,
        last_err: u32::MAX,
        depth: 0,
        switches,
        carry: None,
    };
    p.items()
}

/// Parses a standalone expression (tests and the language server).
pub fn parse_expr(tokens: &[Tok], diags: &mut Diagnostics) -> Option<Expr> {
    let mut p = Parser {
        t: tokens,
        i: 0,
        diags,
        last_err: u32::MAX,
        depth: 0,
        switches: &[],
        carry: None,
    };
    p.expr().ok()
}

const STMT_KW: &[&str] = &[
    "if", "elif", "else", "while", "for", "do", "switch", "case", "default", "return", "break",
    "continue", "pass", "goto", "del",
];

impl Parser<'_> {
    fn k(&self) -> &K {
        &self.t[self.i.min(self.t.len() - 1)].k
    }
    fn k_at(&self, n: usize) -> &K {
        &self.t[(self.i + n).min(self.t.len() - 1)].k
    }
    fn span(&self) -> Span {
        self.t[self.i.min(self.t.len() - 1)].span
    }
    fn prev_span(&self) -> Span {
        self.t[self.i.saturating_sub(1).min(self.t.len() - 1)].span
    }
    fn bump(&mut self) {
        if self.i < self.t.len() - 1 {
            self.i += 1;
        }
    }
    fn is_op(&self, op: &str) -> bool {
        matches!(self.k(), K::Op(o) if *o == op)
    }
    fn is_name(&self, n: &str) -> bool {
        matches!(self.k(), K::Name(x) if &**x == n)
    }
    fn eat_op(&mut self, op: &str) -> bool {
        let y = self.is_op(op);
        if y {
            self.bump();
        }
        y
    }
    fn eat_name(&mut self, n: &str) -> bool {
        let y = self.is_name(n);
        if y {
            self.bump();
        }
        y
    }
    /// The next directive standing before the current token.
    fn switch(&mut self) -> Option<Switch> {
        let (s, rest) = self.switches.split_first()?;
        (s.at <= self.i).then(|| {
            self.switches = rest;
            *s
        })
    }
    /// Directives before a further branch or case, at its header's column.
    fn carry_switches(&mut self) {
        while let Some(s) = self.switch() {
            self.carry = Some(s.on);
        }
    }
    fn optimizations(&self, on: bool) -> Stmt {
        Stmt {
            k: S::Optimizations(on),
            span: self.span(),
        }
    }
    fn at_eol(&self) -> bool {
        matches!(self.k(), K::Newline | K::Eof | K::Dedent | K::Indent)
    }

    fn describe(&self) -> String {
        match self.k() {
            K::Name(n) => format!("`{n}`"),
            K::Num(n) => format!("`{n}`"),
            K::Str { .. } => "a string".into(),
            K::Op(o) => format!("`{o}`"),
            K::Newline => "the end of the line".into(),
            K::Indent => "an indented line".into(),
            K::Dedent => "the end of the block".into(),
            K::Directive { name, .. } => format!("`#!{name}`"),
            K::Eof => "the end of the file".into(),
        }
    }

    fn error<T>(&mut self, msg: impl Into<String>) -> R<T> {
        let sp = self.span();
        if sp.lo != self.last_err {
            self.last_err = sp.lo;
            let mut d = Diagnostic::error("E0901", msg, sp);
            if self.juxtaposed() {
                d = d
                    .with_note(
                        "two values with no operator between them: OverPy 9.7 silently drops the first one (observed), so this is likely a missing operator",
                    )
                    .with_help("add the operator (`and`, `or`, `+`, ...) that was meant");
            }
            self.diags.push(d);
        }
        Err(())
    }

    /// The previous token ends a value and the current one starts one.
    fn juxtaposed(&self) -> bool {
        let Some(prev) = self.i.checked_sub(1).and_then(|i| self.t.get(i)) else {
            return false;
        };
        const KEYWORDS: &[&str] = &[
            "if", "else", "elif", "for", "in", "and", "or", "is", "while", "lambda", "return",
            "def", "rule", "switch", "case", "default", "do", "goto", "del", "pass", "break",
            "continue", "macro", "async",
        ];
        let ends = match &prev.k {
            K::Name(n) => !KEYWORDS.contains(&&**n),
            K::Num(_) | K::Str { .. } | K::Op(")" | "]") => true,
            _ => false,
        };
        let starts = match self.k() {
            K::Name(n) => !KEYWORDS.contains(&&**n),
            K::Num(_) | K::Str { .. } | K::Op("(" | "[") => true,
            _ => false,
        };
        ends && starts
    }

    fn expect_op(&mut self, op: &str) -> R<()> {
        if self.eat_op(op) {
            return Ok(());
        }
        let d = self.describe();
        self.error(format!("expected `{op}`, found {d}"))
    }

    fn ident(&mut self) -> R<Box<str>> {
        if let K::Name(n) = self.k() {
            let n = n.clone();
            self.bump();
            return Ok(n);
        }
        let d = self.describe();
        self.error(format!("expected a name, found {d}"))
    }

    /// Skips to the end of the current line (brackets are already joined
    /// by the lexer), and past an indented block that follows it.
    fn recover(&mut self) {
        while !matches!(self.k(), K::Newline | K::Eof | K::Dedent) {
            self.bump();
        }
        if matches!(self.k(), K::Newline) {
            self.bump();
        }
        if matches!(self.k(), K::Indent) {
            self.skip_block();
        }
    }

    fn skip_block(&mut self) {
        let mut depth = 0i32;
        loop {
            match self.k() {
                K::Indent => depth += 1,
                K::Dedent => {
                    depth -= 1;
                    if depth <= 0 {
                        self.bump();
                        return;
                    }
                }
                K::Eof => return,
                _ => {}
            }
            self.bump();
        }
    }

    fn end_line(&mut self) -> R<()> {
        if self.eat_op(";") && !self.at_eol() {
            return Ok(());
        }
        match self.k() {
            K::Newline => {
                self.bump();
                Ok(())
            }
            K::Eof | K::Dedent => Ok(()),
            _ => {
                let d = self.describe();
                self.error(format!("expected the end of the line, found {d}"))
            }
        }
    }

    // ----- items -----

    fn items(&mut self) -> Vec<Item> {
        let mut out = Vec::new();
        loop {
            if let Some(on) = self.carry.take() {
                out.push(Item::Optimizations(on));
            }
            while let Some(s) = self.switch() {
                out.push(Item::Optimizations(s.on));
            }
            match self.k() {
                K::Eof => break,
                K::Directive { name, rest, .. } if &**name == "rulePrefix" => {
                    let p = super::pre::string_arg(rest).filter(|p| !p.is_empty());
                    out.push(Item::RulePrefix(p.map(Into::into)));
                    self.bump();
                }
                K::Newline | K::Dedent | K::Directive { .. } => self.bump(),
                K::Indent => {
                    self.error::<()>("unexpected indentation").ok();
                    self.skip_block();
                }
                _ => match self.item() {
                    Ok(Some(it)) => out.push(it),
                    Ok(None) => {}
                    Err(()) => self.recover(),
                },
            }
        }
        out
    }

    fn item(&mut self) -> R<Option<Item>> {
        let lo = self.span();
        let K::Name(kw) = self.k().clone() else {
            let d = self.describe();
            return self.error(format!(
                "expected `rule`, `def` or a declaration, found {d}"
            ));
        };
        match &*kw {
            "rule" => {
                self.bump();
                let name = self.expr()?;
                self.expect_op(":")?;
                let (annotations, body) = self.rule_body()?;
                let span = lo.to(self.prev_span());
                Ok(Some(Item::Rule {
                    name,
                    annotations,
                    body,
                    span,
                }))
            }
            "def" => {
                self.bump();
                let name = self.ident()?;
                self.expect_op("(")?;
                self.expect_op(")")?;
                self.expect_op(":")?;
                let (annotations, body) = self.rule_body()?;
                let span = lo.to(self.prev_span());
                Ok(Some(Item::Def {
                    name,
                    annotations,
                    body,
                    span,
                }))
            }
            "globalvar" | "playervar" | "subroutine" => {
                self.bump();
                let name = self.ident()?;
                let index = match self.k() {
                    K::Num(n) => {
                        let n = *n;
                        self.bump();
                        Some(n as u32)
                    }
                    _ => None,
                };
                // Type annotations (`globalvar x: int`) are skipped; `= v`
                // is the initial value.
                while !self.at_eol() && !self.is_op("=") {
                    self.bump();
                }
                let init = if self.eat_op("=") {
                    Some(self.expr()?)
                } else {
                    None
                };
                self.end_line()?;
                let span = lo.to(self.prev_span());
                Ok(Some(if &*kw == "subroutine" {
                    Item::Subroutine { name, index, span }
                } else {
                    Item::Var {
                        player: &*kw == "playervar",
                        name,
                        index,
                        init,
                        span,
                    }
                }))
            }
            "enum" => {
                self.bump();
                let name = self.ident()?;
                self.expect_op(":")?;
                let members = self.enum_members()?;
                let span = lo.to(self.prev_span());
                Ok(Some(Item::Enum {
                    name,
                    members,
                    span,
                }))
            }
            "macro" => {
                self.bump();
                self.macro_item(lo).map(Some)
            }
            "settings" => {
                self.bump();
                let start = self.span();
                // `settings { ... }`, or `settings "file.json"`.
                let body = if let K::Str { text, .. } = self.k() {
                    let path = text.clone();
                    self.bump();
                    SettingsBody::File(path)
                } else if self.is_op("{") {
                    SettingsBody::Inline(self.expr()?)
                } else {
                    let d = self.describe();
                    return self.error(format!(
                        "expected `{{` or a file name after `settings`, found {d}"
                    ));
                };
                let span = start.to(self.prev_span());
                self.end_line().ok();
                Ok(Some(Item::Settings(body, span)))
            }
            _ => {
                let d = self.describe();
                self.error(format!(
                    "expected `rule`, `def` or a declaration, found {d}"
                ))
            }
        }
    }

    fn enum_members(&mut self) -> R<Vec<(Box<str>, Option<Expr>)>> {
        let mut out = Vec::new();
        if !matches!(self.k(), K::Newline) {
            return self.error("expected the enum members on the following lines");
        }
        self.bump();
        if !matches!(self.k(), K::Indent) {
            return self.error("expected the indented enum members");
        }
        self.bump();
        loop {
            match self.k() {
                K::Dedent => {
                    self.bump();
                    break;
                }
                K::Eof => break,
                K::Newline => self.bump(),
                _ => {
                    let name = self.ident()?;
                    let value = if self.eat_op("=") {
                        Some(self.expr()?)
                    } else {
                        None
                    };
                    out.push((name, value));
                    if !self.eat_op(",") {
                        self.end_line()?;
                    }
                }
            }
        }
        Ok(out)
    }

    fn macro_item(&mut self, lo: Span) -> R<Item> {
        let mut name = self.ident()?;
        let mut receiver = None;
        if self.eat_op(".") {
            receiver = Some(name);
            name = self.ident()?;
        }
        let mut defaults = Vec::new();
        let params = if self.eat_op("(") {
            let mut ps = Vec::new();
            while !self.is_op(")") {
                ps.push(self.ident()?);
                defaults.push(if self.eat_op("=") {
                    Some(self.expr()?)
                } else {
                    None
                });
                if !self.eat_op(",") {
                    break;
                }
            }
            self.expect_op(")")?;
            Some(ps)
        } else {
            None
        };
        let body = if self.eat_op("=") {
            let e = self.expr()?;
            self.end_line()?;
            MacroBody::Expr(e)
        } else {
            self.expect_op(":")?;
            if matches!(self.k(), K::Newline) {
                let b = self.block()?;
                match b.as_slice() {
                    [Stmt { k: S::Expr(e), .. }] => MacroBody::Expr(e.clone()),
                    _ => MacroBody::Block(b),
                }
            } else {
                let e = self.expr()?;
                self.end_line()?;
                MacroBody::Expr(e)
            }
        };
        Ok(Item::Macro {
            receiver,
            name,
            params,
            defaults,
            body,
            span: lo.to(self.prev_span()),
        })
    }

    /// A rule or def body: the leading annotations, then the statements.
    fn rule_body(&mut self) -> R<(Vec<Annotation>, Vec<Stmt>)> {
        let body = self.block()?;
        let mut ann = Vec::new();
        let mut rest = Vec::new();
        let mut first = true;
        for s in body {
            match s.k {
                S::Annotation(name, value) if first => ann.push(Annotation {
                    name,
                    value,
                    span: s.span,
                }),
                S::Comment(_) if first => {}
                _ => {
                    first &= s.is_directive();
                    rest.push(s);
                }
            }
        }
        Ok((ann, rest))
    }

    // ----- statements -----

    /// After a `:`: an indented block, or statements on the same line.
    ///
    /// A directive in the block is a statement of it, also where it is all
    /// there is. One at the column of the header is the enclosing block's
    /// (observed): it holds here, in the branches after this one and after
    /// the whole statement, so it is left in `carry` as well.
    fn block(&mut self) -> R<Vec<Stmt>> {
        self.nested(Self::block_inner)
    }

    fn block_inner(&mut self) -> R<Vec<Stmt>> {
        let mut carry = self.carry.take();
        let mut out: Vec<Stmt> = carry.map(|on| self.optimizations(on)).into_iter().collect();
        let r = self.block_lines(&mut out, &mut carry);
        self.carry = carry;
        r.map(|()| out)
    }

    fn block_lines(&mut self, out: &mut Vec<Stmt>, carry: &mut Option<bool>) -> R<()> {
        if !matches!(self.k(), K::Newline) {
            loop {
                out.push(self.simple_stmt()?);
                if !self.eat_op(";") || self.at_eol() {
                    break;
                }
            }
            self.end_line()?;
            return Ok(());
        }
        let colon = self.prev_span();
        self.bump();
        let empty = !matches!(self.k(), K::Indent);
        // With no line in it, the block has only the directives of its own.
        while self.switches.first().is_some_and(|s| s.inner || !empty)
            && let Some(s) = self.switch()
        {
            out.push(self.optimizations(s.on));
            if !s.inner {
                *carry = Some(s.on);
            }
        }
        if empty {
            // Observed: OverPy compiles a block with no lines indented
            // under it as empty.
            self.diags.push(Diagnostic::warning(
                "W0905",
                "this block is empty: no lines are indented under it",
                colon,
            ));
            return Ok(());
        }
        self.bump();
        loop {
            if let Some(on) = self.carry.take() {
                out.push(self.optimizations(on));
            }
            // One on the block's last line is still in it.
            while let Some(s) = self.switch() {
                out.push(self.optimizations(s.on));
            }
            match self.k() {
                K::Dedent => {
                    self.bump();
                    break;
                }
                K::Eof => break,
                K::Newline | K::Directive { .. } => self.bump(),
                K::Indent => {
                    self.error::<()>("unexpected indentation").ok();
                    self.skip_block();
                }
                _ => match self.stmt() {
                    Ok(s) => out.push(s),
                    Err(()) => self.recover(),
                },
            }
        }
        Ok(())
    }

    fn stmt(&mut self) -> R<Stmt> {
        let lo = self.span();
        let K::Name(kw) = self.k().clone() else {
            if self.is_op("@") {
                return self.annotation();
            }
            let s = self.simple_stmt()?;
            self.end_line()?;
            return Ok(s);
        };
        let k = match &*kw {
            "if" => {
                self.bump();
                let cond = self.expr()?;
                self.expect_op(":")?;
                let then = self.block()?;
                let mut elifs = Vec::new();
                let mut els = None;
                loop {
                    if self.is_name("elif") || self.is_name("else") {
                        self.carry_switches();
                    }
                    if self.eat_name("elif") {
                        let c = self.expr()?;
                        self.expect_op(":")?;
                        elifs.push((c, self.block()?));
                    } else if self.is_name("else") && matches!(self.k_at(1), K::Op(":")) {
                        self.bump();
                        self.bump();
                        els = Some(self.block()?);
                        break;
                    } else if self.is_name("else")
                        && matches!(self.k_at(1), K::Name(n) if &**n == "if")
                    {
                        // Observed: OverPy 9.7 compiles `else if c:` as a
                        // plain `else:`, dropping `c`. Kept for identical
                        // behaviour, with a warning.
                        let at = self.span();
                        self.bump();
                        self.bump();
                        let c = self.expr()?;
                        self.expect_op(":")?;
                        self.diags.push(Diagnostic::warning(
                            "W0904",
                            "OverPy ignores the condition of `else if` (this is `else:`); write `elif` for a condition",
                            at.to(c.span),
                        ));
                        els = Some(self.block()?);
                        break;
                    } else {
                        break;
                    }
                }
                S::If {
                    cond,
                    then,
                    elifs,
                    els,
                }
            }
            "while" => {
                self.bump();
                let cond = self.expr()?;
                self.expect_op(":")?;
                S::While(cond, self.block()?)
            }
            "do" if matches!(self.k_at(1), K::Op(":")) => {
                self.bump();
                self.bump();
                let body = self.block()?;
                if !self.eat_name("while") {
                    let d = self.describe();
                    return self.error(format!("expected `while` after a `do` block, found {d}"));
                }
                let cond = self.expr()?;
                self.end_line()?;
                S::DoWhile(body, cond)
            }
            "for" => {
                self.bump();
                let var = self.postfix()?;
                if !self.eat_name("in") {
                    let d = self.describe();
                    return self.error(format!("expected `in`, found {d}"));
                }
                let iter = self.expr()?;
                self.expect_op(":")?;
                S::For {
                    var,
                    iter,
                    body: self.block()?,
                }
            }
            "switch" => {
                self.bump();
                let value = self.expr()?;
                self.expect_op(":")?;
                S::Switch {
                    value,
                    cases: self.cases()?,
                }
            }
            "elif" | "else" => {
                // OverPy writes a stray `elif`/`else` (one after other
                // statements, or a second `else`) as a bare `Else If` /
                // `Else`. Reached in sequence, the Workshop jumps from it
                // to its `End`, so its block never runs: it is dropped.
                let at = self.span();
                self.bump();
                if &*kw == "elif" {
                    self.expr()?;
                }
                self.expect_op(":")?;
                self.block()?;
                self.diags.push(
                    Diagnostic::warning(
                        "W0908",
                        format!("`{kw}` without an `if` just before it: this block never runs"),
                        at,
                    )
                    .with_help(
                        "OverPy accepts this and writes a lone `Else`, which the game jumps over",
                    ),
                );
                S::Pass
            }
            _ if matches!(self.k_at(1), K::Op(":"))
                && matches!(self.k_at(2), K::Newline | K::Eof | K::Dedent)
                && !STMT_KW.contains(&&*kw) =>
            {
                self.bump();
                self.bump();
                self.end_line()?;
                S::Label(kw)
            }
            _ => {
                let s = self.simple_stmt()?;
                self.end_line()?;
                return Ok(s);
            }
        };
        Ok(Stmt {
            k,
            span: lo.to(self.prev_span()),
        })
    }

    fn cases(&mut self) -> R<Vec<Case>> {
        if !matches!(self.k(), K::Newline) {
            return self.error("expected `case` blocks on the following lines");
        }
        self.bump();
        if !matches!(self.k(), K::Indent) {
            return self.error("expected indented `case` blocks");
        }
        self.bump();
        let mut out = Vec::new();
        loop {
            match self.k() {
                K::Dedent => {
                    self.bump();
                    break;
                }
                K::Eof => break,
                K::Newline => self.bump(),
                _ => {
                    self.carry_switches();
                    let lo = self.span();
                    let value = if self.eat_name("case") {
                        Some(self.expr()?)
                    } else if self.eat_name("default") {
                        None
                    } else {
                        let d = self.describe();
                        return self.error(format!("expected `case` or `default`, found {d}"));
                    };
                    self.expect_op(":")?;
                    let body = self.block()?;
                    out.push((value, body, lo));
                }
            }
        }
        Ok(out)
    }

    fn annotation(&mut self) -> R<Stmt> {
        let lo = self.span();
        self.bump();
        let name = self.ident()?;
        let value = if self.at_eol() {
            None
        } else if &*name == "SuppressWarnings" {
            while !self.at_eol() {
                self.bump();
            }
            None
        } else {
            Some(self.expr()?)
        };
        self.end_line()?;
        Ok(Stmt {
            k: S::Annotation(name, value),
            span: lo.to(self.prev_span()),
        })
    }

    fn simple_stmt(&mut self) -> R<Stmt> {
        let lo = self.span();
        if let K::Name(kw) = self.k().clone() {
            let k = match &*kw {
                "return" => Some(S::Return),
                "break" => Some(S::Break),
                "continue" => Some(S::Continue),
                "pass" => Some(S::Pass),
                _ => None,
            };
            if let Some(k) = k {
                self.bump();
                return Ok(Stmt { k, span: lo });
            }
            if &*kw == "goto" {
                self.bump();
                let e = self.expr()?;
                return Ok(Stmt {
                    k: S::Goto(e),
                    span: lo.to(self.prev_span()),
                });
            }
            if &*kw == "del" {
                self.bump();
                let e = self.expr()?;
                return Ok(Stmt {
                    k: S::Del(e),
                    span: lo.to(self.prev_span()),
                });
            }
        }
        let e = self.expr()?;
        const ASSIGN: &[(&str, &str)] = &[
            ("=", ""),
            ("+=", "+"),
            ("-=", "-"),
            ("*=", "*"),
            ("/=", "/"),
            ("%=", "%"),
            ("**=", "**"),
        ];
        if let K::Op(o @ ("++" | "--")) = self.k() {
            let op = if *o == "++" { "+" } else { "-" };
            let one = Expr {
                k: E::Num(1.0),
                span: self.span(),
            };
            self.bump();
            return Ok(Stmt {
                k: S::Assign {
                    target: e,
                    op,
                    value: one,
                },
                span: lo.to(self.prev_span()),
            });
        }
        // `x min= y` and `x max= y` are a word and `=`.
        let minmax = match (self.k(), self.k_at(1)) {
            (K::Name(n), K::Op("=")) if &**n == "min" => Some("min"),
            (K::Name(n), K::Op("=")) if &**n == "max" => Some("max"),
            _ => None,
        };
        if let Some(op) = minmax {
            self.bump();
            self.bump();
            let value = self.expr()?;
            return Ok(Stmt {
                k: S::Assign {
                    target: e,
                    op,
                    value,
                },
                span: lo.to(self.prev_span()),
            });
        }
        if let K::Op(o) = self.k()
            && let Some(&(_, op)) = ASSIGN.iter().find(|(a, _)| a == o)
        {
            self.bump();
            let value = self.expr()?;
            return Ok(Stmt {
                k: S::Assign {
                    target: e,
                    op,
                    value,
                },
                span: lo.to(self.prev_span()),
            });
        }
        Ok(Stmt {
            span: e.span,
            k: S::Expr(e),
        })
    }

    // ----- expressions -----

    /// `f`, one level deeper, or E0104 past `MAX_DEPTH`.
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        if self.depth >= MAX_DEPTH {
            let sp = self.span();
            if sp.lo != self.last_err {
                self.last_err = sp.lo;
                self.diags.push(
                    Diagnostic::error("E0104", "nesting too deep", sp)
                        .with_note(format!("the limit is {MAX_DEPTH}")),
                );
            }
            return Err(());
        }
        self.depth += 1;
        let r = f(self);
        self.depth -= 1;
        r
    }

    fn expr(&mut self) -> R<Expr> {
        self.nested(Self::expr_inner)
    }

    fn expr_inner(&mut self) -> R<Expr> {
        if self.is_name("lambda") {
            let lo = self.span();
            self.bump();
            let mut params = Vec::new();
            while !self.is_op(":") {
                params.push(self.ident()?);
                if !self.eat_op(",") {
                    break;
                }
            }
            self.expect_op(":")?;
            let body = self.expr()?;
            let span = lo.to(body.span);
            return Ok(Expr {
                k: E::Lambda(params, Box::new(body)),
                span,
            });
        }
        let then = self.or()?;
        if self.is_name("if") {
            self.bump();
            let cond = self.or()?;
            if !self.eat_name("else") {
                let d = self.describe();
                return self.error(format!("expected `else`, found {d}"));
            }
            let els = self.expr()?;
            let span = then.span.to(els.span);
            return Ok(Expr {
                k: E::IfElse {
                    cond: Box::new(cond),
                    then: Box::new(then),
                    els: Box::new(els),
                },
                span,
            });
        }
        Ok(then)
    }

    fn bin(l: Expr, op: &'static str, r: Expr) -> Expr {
        let span = l.span.to(r.span);
        Expr {
            k: E::Binary(op, Box::new(l), Box::new(r)),
            span,
        }
    }

    fn or(&mut self) -> R<Expr> {
        let mut l = self.and()?;
        while self.eat_name("or") {
            let r = self.and()?;
            l = Self::bin(l, "or", r);
        }
        Ok(l)
    }

    fn and(&mut self) -> R<Expr> {
        let mut l = self.not()?;
        while self.eat_name("and") {
            let r = self.not()?;
            l = Self::bin(l, "and", r);
        }
        Ok(l)
    }

    fn not(&mut self) -> R<Expr> {
        if self.is_name("not") {
            let lo = self.span();
            self.bump();
            let e = self.nested(Self::not)?;
            let span = lo.to(e.span);
            return Ok(Expr {
                k: E::Unary("not", Box::new(e)),
                span,
            });
        }
        let e = self.comparison()?;
        // `a not b`, usually a missing `and`: OverPy drops `a` and reads
        // `not b` (observed), so a program that compiles with OverPy runs
        // the same; the warning says what was dropped.
        if self.is_name("not") && !matches!(self.k_at(1), K::Name(m) if &**m == "in") {
            self.diags.push(
                Diagnostic::warning(
                    "W0913",
                    "the value before `not` is ignored, as OverPy ignores it",
                    e.span,
                )
                .with_help("an operator is likely missing: `a and not b` or `a or not b`"),
            );
            return self.not();
        }
        Ok(e)
    }

    fn comparison(&mut self) -> R<Expr> {
        let mut l = self.bitor()?;
        loop {
            let op = match self.k() {
                K::Op(o @ ("==" | "!=" | "<" | "<=" | ">" | ">=")) => *o,
                K::Name(n) if &**n == "in" => "in",
                K::Name(n)
                    if &**n == "not" && matches!(self.k_at(1), K::Name(m) if &**m == "in") =>
                {
                    self.bump();
                    "not in"
                }
                _ => break,
            };
            self.bump();
            let r = self.bitor()?;
            l = Self::bin(l, op, r);
        }
        Ok(l)
    }

    fn bitor(&mut self) -> R<Expr> {
        let mut l = self.bitxor()?;
        while self.eat_op("|") {
            let r = self.bitxor()?;
            l = Self::bin(l, "|", r);
        }
        Ok(l)
    }

    fn bitxor(&mut self) -> R<Expr> {
        let mut l = self.bitand()?;
        while self.eat_op("^") {
            let r = self.bitand()?;
            l = Self::bin(l, "^", r);
        }
        Ok(l)
    }

    fn bitand(&mut self) -> R<Expr> {
        let mut l = self.sum()?;
        while self.eat_op("&") {
            let r = self.sum()?;
            l = Self::bin(l, "&", r);
        }
        Ok(l)
    }

    fn sum(&mut self) -> R<Expr> {
        let mut l = self.product()?;
        while let K::Op(o @ ("+" | "-")) = self.k() {
            let op = *o;
            self.bump();
            let r = self.product()?;
            l = Self::bin(l, op, r);
        }
        Ok(l)
    }

    fn product(&mut self) -> R<Expr> {
        let mut l = self.unary()?;
        while let K::Op(o @ ("*" | "/" | "%")) = self.k() {
            let op = *o;
            self.bump();
            let r = self.unary()?;
            l = Self::bin(l, op, r);
        }
        Ok(l)
    }

    fn unary(&mut self) -> R<Expr> {
        if let K::Op(o @ ("-" | "+" | "~")) = self.k() {
            let o = *o;
            let lo = self.span();
            self.bump();
            let e = self.nested(Self::unary)?;
            let span = lo.to(e.span);
            return Ok(Expr {
                k: E::Unary(o, Box::new(e)),
                span,
            });
        }
        self.power()
    }

    fn power(&mut self) -> R<Expr> {
        let l = self.postfix()?;
        if self.eat_op("**") {
            let r = self.nested(Self::unary)?;
            return Ok(Self::bin(l, "**", r));
        }
        Ok(l)
    }

    fn postfix(&mut self) -> R<Expr> {
        let mut e = self.atom()?;
        loop {
            if self.eat_op(".") {
                let name = match self.k() {
                    K::Name(n) => n.clone(),
                    // `Team.1`, `Team.2`
                    K::Num(n) => n.to_string().into(),
                    _ => {
                        let d = self.describe();
                        return self.error(format!("expected a member name after `.`, found {d}"));
                    }
                };
                self.bump();
                let span = e.span.to(self.prev_span());
                e = Expr {
                    k: E::Member(Box::new(e), name),
                    span,
                };
            } else if self.is_op("(") {
                self.bump();
                let args = if matches!(&e.k, E::Name(n) if &**n == "createWorkshopSetting") {
                    self.setting_args()?
                } else {
                    self.args()?
                };
                let span = e.span.to(self.prev_span());
                e = Expr {
                    k: E::Call(Box::new(e), args),
                    span,
                };
            } else if self.is_op("[") {
                self.bump();
                // `int[0:10]` and `enum["a", "b"]` (workshop setting types).
                if let E::Name(n) = &e.k
                    && matches!(&**n, "int" | "float" | "enum")
                {
                    let n = n.clone();
                    let mut parts = Vec::new();
                    while !self.is_op("]") {
                        parts.push(self.expr()?);
                        if !self.eat_op(",") && !self.eat_op(":") {
                            break;
                        }
                    }
                    self.expect_op("]")?;
                    let span = e.span.to(self.prev_span());
                    e = Expr {
                        k: E::SettingType(n, parts),
                        span,
                    };
                    continue;
                }
                let i = self.expr()?;
                self.expect_op("]")?;
                let span = e.span.to(self.prev_span());
                e = Expr {
                    k: E::Index(Box::new(e), Box::new(i)),
                    span,
                };
            } else {
                break;
            }
        }
        Ok(e)
    }

    /// The arguments of `createWorkshopSetting`: the first is a setting
    /// type, read by [`Self::setting_type`].
    fn setting_args(&mut self) -> R<Vec<Arg>> {
        if self.is_op(")") {
            return self.args();
        }
        let value = self.setting_type()?;
        let mut out = vec![Arg { name: None, value }];
        self.eat_op(",");
        out.extend(self.args()?);
        Ok(out)
    }

    /// A number setting type, with its bounds as OverPy 9.7 gives them
    /// (observed): `int` and `float` span ±999999999999, `unsigned` from
    /// 0, `signed` up to 0; `int<a:b>` or `int[a:b]` with an end left out
    /// is ±9999999999999 there. Other types are expressions
    /// (`enum["a", "b"]`, `bool`, `Hero`).
    fn setting_type(&mut self) -> R<Expr> {
        let start = self.span();
        let sign = match self.k() {
            K::Name(n) if &**n == "unsigned" || &**n == "signed" => {
                let n = n.clone();
                self.bump();
                Some(n)
            }
            _ => None,
        };
        let t = match self.k() {
            K::Name(n) if &**n == "int" || &**n == "float" => n.clone(),
            _ if sign.is_some() => {
                let d = self.describe();
                return self.error(format!("expected `int` or `float`, found {d}"));
            }
            _ => return self.expr(),
        };
        let num = |n: f64, span| Expr { k: E::Num(n), span };
        const WIDE: f64 = 999_999_999_999.0;
        const OPEN: f64 = 9_999_999_999_999.0;
        let (mut lo, mut hi) = match sign.as_deref() {
            Some("unsigned") => (0.0, WIDE),
            Some(_) => (-WIDE, 0.0),
            None => (-WIDE, WIDE),
        };
        self.bump();
        let close = if self.eat_op("<") {
            Some(">")
        } else if self.eat_op("[") {
            Some("]")
        } else {
            None
        };
        let span = start.to(self.prev_span());
        let (mut lo_e, mut hi_e) = (None, None);
        if let Some(close) = close {
            (lo, hi) = (-OPEN, OPEN);
            if !self.is_op(":") {
                lo_e = Some(self.unary()?);
            }
            self.expect_op(":")?;
            if !self.is_op(close) {
                hi_e = Some(self.unary()?);
            }
            self.expect_op(close)?;
        }
        let span = span.to(self.prev_span());
        let parts = vec![lo_e.unwrap_or(num(lo, span)), hi_e.unwrap_or(num(hi, span))];
        Ok(Expr {
            k: E::SettingType(t, parts),
            span,
        })
    }

    fn args(&mut self) -> R<Vec<Arg>> {
        let mut out = Vec::new();
        while !self.is_op(")") {
            let name = match (self.k(), self.k_at(1)) {
                (K::Name(n), K::Op("=")) => {
                    let n = n.clone();
                    self.bump();
                    self.bump();
                    Some(n)
                }
                _ => None,
            };
            let value = self.expr()?;
            out.push(Arg { name, value });
            if !self.eat_op(",") {
                break;
            }
        }
        self.expect_op(")")?;
        Ok(out)
    }

    fn atom(&mut self) -> R<Expr> {
        let lo = self.span();
        let k = match self.k().clone() {
            K::Num(n) => {
                self.bump();
                E::Num(n)
            }
            K::Str { .. } => return self.string(),
            K::Name(n) => {
                self.bump();
                E::Name(n)
            }
            K::Op("(") => {
                self.bump();
                let e = self.expr()?;
                self.expect_op(")")?;
                return Ok(Expr {
                    k: e.k,
                    span: lo.to(self.prev_span()),
                });
            }
            K::Op("[") => {
                self.bump();
                return self.list(lo);
            }
            K::Op("{") => {
                self.bump();
                return self.dict(lo);
            }
            _ => {
                let d = self.describe();
                return self.error(format!("expected a value, found {d}"));
            }
        };
        Ok(Expr { k, span: lo })
    }

    fn dict(&mut self, lo: Span) -> R<Expr> {
        let mut entries = Vec::new();
        while !self.is_op("}") {
            let key = if self.is_name("default") && matches!(self.k_at(1), K::Op(":")) {
                self.bump();
                None
            } else {
                Some(self.expr()?)
            };
            self.expect_op(":")?;
            let value = self.expr()?;
            entries.push((key, value));
            if !self.eat_op(",") {
                break;
            }
        }
        self.expect_op("}")?;
        Ok(Expr {
            k: E::Dict(entries),
            span: lo.to(self.prev_span()),
        })
    }

    fn list(&mut self, lo: Span) -> R<Expr> {
        let mut items = Vec::new();
        while !self.is_op("]") {
            let e = self.expr()?;
            if items.is_empty() && self.is_name("for") {
                self.bump();
                let var = self.ident()?;
                // `[e for e, i in xs]`: `i` is the element's index.
                let index = if self.eat_op(",") {
                    Some(self.ident()?)
                } else {
                    None
                };
                if !self.eat_name("in") {
                    let d = self.describe();
                    return self.error(format!("expected `in`, found {d}"));
                }
                let iter = self.or()?;
                let cond = if self.eat_name("if") {
                    Some(Box::new(self.or()?))
                } else {
                    None
                };
                self.expect_op("]")?;
                return Ok(Expr {
                    k: E::Comp {
                        elem: Box::new(e),
                        var,
                        index,
                        iter: Box::new(iter),
                        cond,
                    },
                    span: lo.to(self.prev_span()),
                });
            }
            items.push(e);
            if !self.eat_op(",") {
                break;
            }
        }
        self.expect_op("]")?;
        Ok(Expr {
            k: E::List(items),
            span: lo.to(self.prev_span()),
        })
    }

    /// One or more adjacent string literals, joined. If any is an
    /// f-string, `text` is a format template (`{}` holes, `{{` escapes)
    /// and the prefix gets an `f`; otherwise it is the plain text.
    fn string(&mut self) -> R<Expr> {
        let lo = self.span();
        let mut parts = Vec::new();
        while let K::Str {
            prefix,
            text,
            raw,
            raw_lo,
            fields,
        } = self.k().clone()
        {
            parts.push((prefix, text, raw, raw_lo, fields, self.span()));
            self.bump();
        }
        // The first string's prefixes apply to the whole joined string, and
        // OverPy refuses prefixes on the others (observed in 9.7).
        for (p, _, _, _, _, span) in &parts[1..] {
            if !p.is_empty() {
                self.diags.push(
                    Diagnostic::error(
                        "E0975",
                        format!("the prefix `{p}` must be on the first of the joined strings"),
                        *span,
                    )
                    .with_help(
                        "prefixes apply to the whole joined string: move it to the first one",
                    ),
                );
            }
        }
        let any_f = parts[0].0.contains(['f', 'F']);
        let mut prefix: String = parts[0].0.replace(['f', 'F'], "");
        let mut text = String::new();
        let mut fargs = Vec::new();
        for (_, t, raw, raw_lo, fields, span) in &parts {
            if any_f {
                self.fstring(
                    raw,
                    *raw_lo,
                    fields.as_deref(),
                    *span,
                    &mut text,
                    &mut fargs,
                );
            } else {
                text.push_str(t);
            }
        }
        if any_f {
            prefix.push('f');
        }
        Ok(Expr {
            k: E::Str {
                prefix: prefix.into(),
                text: text.into(),
                fargs,
            },
            span: lo.to(self.prev_span()),
        })
    }

    /// Appends an f-string to a template: each `{expr}` becomes `{}` and
    /// its expression is parsed from the preprocessor's tokens of it, or
    /// else from the raw text (spans are exact either way).
    fn fstring(
        &mut self,
        raw: &str,
        raw_lo: u32,
        fields: Option<&[Vec<Tok>]>,
        span: Span,
        text: &mut String,
        fargs: &mut Vec<Expr>,
    ) {
        let mut lit_start = 0;
        for (k, (start, end)) in super::lex::fstring_fields(raw).into_iter().enumerate() {
            push_literal(&raw[lit_start..start - 1], text);
            let lexed;
            let toks = match fields.and_then(|f| f.get(k)) {
                Some(t) => t,
                None => {
                    lexed = super::lex::lex(
                        &raw[start..end],
                        raw_lo + start as u32,
                        super::lex::Mode::Define,
                        self.diags,
                    );
                    &lexed
                }
            };
            let e = parse_expr(toks, self.diags).unwrap_or(Expr { k: E::Error, span });
            fargs.push(e);
            text.push_str("{}");
            lit_start = (end + 1).min(raw.len());
        }
        push_literal(&raw[lit_start.min(raw.len())..], text);
    }
}

/// Appends raw f-string literal text (escapes still written, `{{` kept)
/// to a template, decoding its escapes.
fn push_literal(raw: &str, text: &mut String) {
    let mut tmp = Diagnostics::new();
    let toks = super::lex::lex(&format!("\"{raw}\""), 0, super::lex::Mode::Define, &mut tmp);
    if let Some(K::Str { text: t, .. }) = toks.first().map(|t| &t.k) {
        text.push_str(t);
    }
}

#[cfg(test)]
mod tests {
    use super::super::lex::{Mode, lex};
    use super::*;

    fn items(src: &str) -> (Vec<Item>, Diagnostics) {
        let mut d = Diagnostics::new();
        let t = lex(src, 0, Mode::File, &mut d);
        let it = parse(&t, &mut d);
        (it, d)
    }

    #[test]
    fn rule_with_annotations_and_blocks() {
        let (it, d) = items(
            "rule \"r\":\n    @Event eachPlayer\n    @Condition x > 1\n    if a:\n        b = 1\n    elif c: d()\n    else:\n        pass\n    for i in range(3):\n        x += i\n",
        );
        assert!(!d.has_errors(), "{:?}", d.list);
        let Item::Rule {
            annotations, body, ..
        } = &it[0]
        else {
            panic!()
        };
        assert_eq!(annotations.len(), 2);
        assert_eq!(body.len(), 2);
        assert!(matches!(body[0].k, S::If { ref elifs, els: Some(_), .. } if elifs.len() == 1));
    }

    #[test]
    fn precedence_matches_python() {
        let mut d = Diagnostics::new();
        let t = lex(
            "a or b and not c == d + e * -f ** 2",
            0,
            Mode::Define,
            &mut d,
        );
        let e = parse_expr(&t, &mut d).unwrap();
        let E::Binary("or", _, r) = e.k else { panic!() };
        let E::Binary("and", _, r) = r.k else {
            panic!()
        };
        let E::Unary("not", r) = r.k else { panic!() };
        let E::Binary("==", _, r) = r.k else { panic!() };
        let E::Binary("+", _, r) = r.k else { panic!() };
        let E::Binary("*", _, r) = r.k else { panic!() };
        let E::Unary("-", r) = r.k else { panic!() };
        assert!(matches!(r.k, E::Binary("**", ..)));
    }

    #[test]
    fn errors_skip_one_line_only() {
        let (it, d) = items("rule \"r\":\n    x = = 1\n    y = 2\nrule \"s\":\n    z = 3\n");
        assert_eq!(d.error_count(), 1);
        assert_eq!(it.len(), 2);
        let Item::Rule { body, .. } = &it[0] else {
            panic!()
        };
        assert_eq!(body.len(), 1);
    }

    #[test]
    fn fstrings_and_joined_literals() {
        let mut d = Diagnostics::new();
        let t = lex("f\"a{x + 1}b{{c}}\" \"{d}\"", 0, Mode::Define, &mut d);
        let e = parse_expr(&t, &mut d).unwrap();
        let E::Str { text, fargs, .. } = e.k else {
            panic!()
        };
        // The first string's `f` applies to the joined one (OverPy 9.7).
        assert_eq!(&*text, "a{}b{{c}}{}");
        assert_eq!(fargs.len(), 2);
    }

    #[test]
    fn switch_do_while_labels_macros() {
        let (it, d) = items(
            "macro Player.hp(p):\n    self.getHealth() * p\nmacro M = 3\nrule \"r\":\n    switch x:\n        case 1:\n            a = 1\n        default:\n            a = 2\n    do:\n        a += 1\n    while a < 3\n    goto lbl\n    lbl:\n    del a[0]\n",
        );
        assert!(!d.has_errors(), "{:?}", d.list);
        assert!(matches!(
            &it[0],
            Item::Macro {
                receiver: Some(_),
                body: MacroBody::Expr(_),
                ..
            }
        ));
        let Item::Rule { body, .. } = &it[2] else {
            panic!()
        };
        assert!(matches!(&body[0].k, S::Switch { cases, .. } if cases.len() == 2));
        assert!(matches!(body[1].k, S::DoWhile(..)));
        assert!(matches!(body[2].k, S::Goto(_)));
        assert!(matches!(body[3].k, S::Label(_)));
        assert!(matches!(body[4].k, S::Del(_)));
    }
}
