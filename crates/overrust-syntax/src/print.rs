//! Prints an AST as OverRust source text.
//!
//! One printer serves three uses:
//!
//! * **Formatting** ([`Printer::formatter`]): literals keep their source
//!   spelling, comments are placed back where they were and single blank
//!   lines are kept. A construct with a comment in a place the printer does
//!   not model (inside an expression, say) is written as it was, re-indented.
//! * **Generated code** ([`Printer::new`], used by the decompiler): no source
//!   but the `settings` text, literals spelled canonically, item docs
//!   written from [`Item::doc`].
//! * **Shape comparison** ([`canonical`]): a canonical spelling of the tree,
//!   so that two trees print the same exactly when they have the same shape.
//!   The formatter uses it to check its own output.
//!
//! Parentheses the source wrote are kept (they are [`ExprKind::Paren`]
//! nodes); parentheses a tree needs but lacks are added.

use crate::ast::*;
use crate::diag::Diagnostics;
use crate::doc::{Doc, concat, group, nest, render, text};
use crate::intern::Interner;
use crate::lexer::{self, Tok};
use crate::source::Span;

/// Line width the printer aims for.
pub const WIDTH: usize = 100;
const INDENT: usize = 4;

/// The text an AST was parsed from: `text` starts at global offset `base`.
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub text: &'a str,
    pub base: u32,
}

impl<'a> Source<'a> {
    fn slice(&self, sp: Span) -> &'a str {
        let lo = (sp.lo.saturating_sub(self.base) as usize).min(self.text.len());
        let hi = (sp.hi.saturating_sub(self.base) as usize).clamp(lo, self.text.len());
        &self.text[lo..hi]
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Format,
    Canonical,
}

/// A printed piece of a block or file: a statement, item, arm or comment.
struct Piece {
    doc: Doc,
    lo: u32,
    hi: u32,
    /// A comment on the same line as the piece before it.
    trailing: bool,
    /// A variable or constant declaration (kept together without source).
    decl: Option<u8>,
}

pub struct Printer<'a> {
    ast: &'a Ast,
    int: &'a Interner,
    src: Option<Source<'a>>,
    mode: Mode,
    /// Comments to place back; when set, item docs are among them.
    comments: Option<&'a [Span]>,
    next: usize,
}

/// Prints `items` canonically; equal output means equal shape.
pub fn canonical(ast: &Ast, int: &Interner, src: Option<Source<'_>>, items: &[Item]) -> String {
    let mut p = Printer::new(ast, int, src);
    p.mode = Mode::Canonical;
    p.file(items)
}

impl<'a> Printer<'a> {
    /// A printer for generated trees. `src` is only read for `settings`.
    pub fn new(ast: &'a Ast, int: &'a Interner, src: Option<Source<'a>>) -> Self {
        Printer {
            ast,
            int,
            src,
            mode: Mode::Format,
            comments: None,
            next: 0,
        }
    }

    /// A printer for a parsed file: `comments` are the lexer's comment spans.
    pub fn formatter(
        ast: &'a Ast,
        int: &'a Interner,
        src: Source<'a>,
        comments: &'a [Span],
    ) -> Self {
        Printer {
            comments: Some(comments),
            ..Printer::new(ast, int, Some(src))
        }
    }

    /// Prints a whole file; the result ends with a newline unless empty.
    pub fn file(&mut self, items: &[Item]) -> String {
        let mut pieces = Vec::new();
        let mut prev = self.src.map_or(0, |s| s.base);
        for it in items {
            let lo = item_lo(it);
            self.comments_before(lo, &mut prev, &mut pieces);
            let doc = self.item_piece(it, lo);
            let decl = match it.kind {
                ItemKind::Global(_) => Some(0),
                ItemKind::Player(_) => Some(1),
                ItemKind::Const { .. } => Some(2),
                ItemKind::Mod { .. } => Some(3),
                ItemKind::Use(_) => Some(4),
                _ => None,
            };
            pieces.push(Piece {
                doc,
                lo,
                hi: it.span.hi,
                trailing: false,
                decl: decl.filter(|_| it.doc.is_none() && inline_attrs(it)),
            });
            prev = it.span.hi;
        }
        self.comments_before(u32::MAX, &mut prev, &mut pieces);
        let mut out = render(&self.join(pieces, true), WIDTH, INDENT);
        if !out.is_empty() {
            out.push('\n');
        }
        out
    }

    // ------------------------------------------------------------ comments

    fn trivia(&self) -> bool {
        self.comments.is_some()
    }

    fn comment_list(&self) -> &'a [Span] {
        self.comments.unwrap_or(&[])
    }

    /// Moves the comments starting before `upto` into `out`.
    fn comments_before(&mut self, upto: u32, prev: &mut u32, out: &mut Vec<Piece>) {
        let list = self.comment_list();
        while self.next < list.len() && list[self.next].lo < upto {
            let c = list[self.next];
            self.next += 1;
            out.push(Piece {
                doc: self.verbatim(c),
                lo: c.lo,
                hi: c.hi,
                // A doc comment starts its own line, even where an earlier
                // formatter left one after an opening brace
                // (`impl R {/// Doc.`).
                trailing: self.same_line(*prev, c.lo) && !self.is_doc_comment(c),
                decl: None,
            });
            *prev = c.hi;
        }
    }

    /// Whether the comment `c` is a `///` doc comment.
    fn is_doc_comment(&self, c: Span) -> bool {
        self.between(c.lo, c.hi)
            .is_some_and(|t| t.starts_with("///"))
    }

    /// Skips the comments inside `sp` (it was written verbatim).
    fn skip_comments(&mut self, sp: Span) {
        let list = self.comment_list();
        while self.next < list.len() && list[self.next].lo < sp.hi {
            self.next += 1;
        }
    }

    /// Whether a comment inside `sp` lies outside every region in `handled`.
    fn has_orphans(&self, sp: Span, handled: &[Span]) -> bool {
        self.comment_list()[self.next..]
            .iter()
            .take_while(|c| c.lo < sp.hi)
            .any(|c| c.lo >= sp.lo && !handled.iter().any(|h| h.lo < c.lo && c.hi <= h.hi))
    }

    fn between(&self, a: u32, b: u32) -> Option<&'a str> {
        let s = self.src?;
        (a <= b).then(|| s.slice(Span::new(a, b)))
    }

    fn same_line(&self, a: u32, b: u32) -> bool {
        self.trivia() && self.between(a, b).is_some_and(|t| line_breaks(t) == 0)
    }

    fn blank_between(&self, a: u32, b: u32) -> bool {
        self.trivia() && self.between(a, b).is_some_and(|t| line_breaks(t) >= 2)
    }

    /// Joins pieces one per line. At the top level (`top`) a blank line
    /// separates items; elsewhere only the blank lines of the source stay.
    fn join(&self, pieces: Vec<Piece>, top: bool) -> Doc {
        self.join_items(pieces, top, !top)
    }

    /// [`join`](Self::join) for the items of an `impl` or `trait` block:
    /// spaced like a file's items, but after an opening brace, so the first
    /// starts on a line of its own (or, for a comment on the brace's line,
    /// stays there).
    fn join_block(&self, pieces: Vec<Piece>) -> Doc {
        self.join_items(pieces, true, true)
    }

    /// `lead`: the pieces follow an opening brace.
    fn join_items(&self, pieces: Vec<Piece>, top: bool, lead: bool) -> Doc {
        let mut v = Vec::with_capacity(pieces.len() * 2);
        let mut prev: Option<(u32, Option<u8>)> = None;
        for p in pieces {
            // A comment on the line of the opening brace stays there.
            if p.trailing && (prev.is_some() || lead) {
                v.push(text(" "));
            } else {
                if let Some((hi, decl)) = prev {
                    v.push(Doc::Hard);
                    let blank = if self.trivia() {
                        self.blank_between(hi, p.lo)
                    } else {
                        top && (decl.is_none() || decl != p.decl)
                    };
                    if blank {
                        v.push(Doc::Hard);
                    }
                } else if lead {
                    v.push(Doc::Hard);
                }
            }
            v.push(p.doc);
            prev = Some((p.hi, p.decl));
        }
        concat(v)
    }

    /// The source text of `sp`, re-indented to the current level: the
    /// indentation of its first line is removed from the lines after it.
    /// Line breaks inside string literals are kept as they are.
    fn verbatim(&self, sp: Span) -> Doc {
        let Some(src) = self.src else {
            return text("");
        };
        let t = src.slice(sp);
        if !t.contains('\n') {
            return text(t.trim_end());
        }
        let start = (sp.lo.saturating_sub(src.base) as usize).min(src.text.len());
        let line_start = src.text[..start].rfind(['\n', '\r']).map_or(0, |i| i + 1);
        let base = indent_width(&src.text[line_start..start]);
        let strings = string_spans(t);
        let mut parts = Vec::new();
        let mut cur = String::new();
        let mut off = 0usize;
        for (k, line) in t.split('\n').enumerate() {
            if k == 0 {
                cur.push_str(line);
            } else if strings.iter().any(|&(lo, hi)| lo < off && off < hi) {
                cur.push('\n');
                cur.push_str(line);
            } else {
                parts.push(text(cur.trim_end()));
                parts.push(Doc::Hard);
                cur = strip_indent(line, base).to_string();
            }
            off += line.len() + 1;
        }
        parts.push(text(cur.trim_end()));
        concat(parts)
    }

    // --------------------------------------------------------------- items

    fn item_piece(&mut self, it: &Item, lo: u32) -> Doc {
        if self.trivia() {
            let sp = Span::new(lo, it.span.hi);
            let handled: Vec<Span> = match &it.kind {
                ItemKind::Rule(r) => vec![r.body.span],
                ItemKind::Fn(f) => vec![f.body.span],
                ItemKind::Settings { raw } => vec![*raw],
                // `impl_doc` places the comments between its functions.
                ItemKind::Impl { ty, .. } => vec![Span::new(ty.span.hi, it.span.hi)],
                ItemKind::Trait { name, .. } => vec![Span::new(name.span.hi, it.span.hi)],
                _ => Vec::new(),
            };
            if self.has_orphans(sp, &handled) {
                self.skip_comments(sp);
                return self.verbatim(sp);
            }
        }
        self.item(it)
    }

    fn item(&mut self, it: &Item) -> Doc {
        let mut v = Vec::new();
        if !self.trivia()
            && let Some(doc) = &it.doc
        {
            for line in doc.split('\n') {
                v.push(text(if line.is_empty() {
                    "///".to_string()
                } else {
                    format!("/// {line}")
                }));
                v.push(Doc::Hard);
            }
        }
        // A variable's attributes go on its line: `#[index(3)] global x;`.
        let inline = inline_attrs(it);
        for a in &it.attrs {
            v.push(text(format!("#[{}", self.int.resolve(a.name.sym))));
            if !a.args.is_empty() {
                let args = self.attr_args(&a.args);
                v.push(args);
            }
            if !a.each.is_empty() {
                v.push(text("("));
                for (k, p) in a.each.iter().enumerate() {
                    v.push(text(format!(
                        "{}{}: ",
                        if k > 0 { ", " } else { "" },
                        self.name(p.name)
                    )));
                    for (j, alt) in p.alts.iter().enumerate() {
                        if j > 0 {
                            v.push(text(" | "));
                        }
                        v.push(self.expr(*alt));
                    }
                }
                v.push(text(")"));
            }
            v.push(text("]"));
            v.push(if inline { text(" ") } else { Doc::Hard });
        }
        if it.is_pub {
            v.push(text("pub "));
        }
        v.push(match &it.kind {
            ItemKind::Global(d) => concat(vec![text("global "), self.var_decl(d)]),
            ItemKind::Player(d) => concat(vec![text("player "), self.var_decl(d)]),
            ItemKind::Const { name, ty, value } => {
                let mut c = vec![text(format!("const {}", self.name(*name)))];
                if let Some(t) = ty {
                    c.push(text(format!(": {}", self.ty(t))));
                }
                c.push(text(" = "));
                c.push(self.expr(*value));
                c.push(text(";"));
                group(concat(c))
            }
            ItemKind::Enum { name, variants } => self.enum_doc(*name, variants),
            ItemKind::Fn(f) => self.fn_doc(f),
            ItemKind::Rule(r) => self.rule_doc(r),
            ItemKind::Settings { raw } => self.settings(*raw),
            ItemKind::Mod { name } => text(format!("mod {};", self.name(*name))),
            ItemKind::Use(u) => text(self.use_text(u)),
            ItemKind::Struct {
                name,
                generics,
                fields,
            } => self.struct_doc(*name, generics, fields),
            ItemKind::Impl {
                ty,
                generics,
                targs,
                trait_,
                items,
            } => {
                let mut head = format!("impl{} ", self.generics_text(generics));
                if let Some(t) = trait_ {
                    head.push_str(&format!("{} for ", self.name(*t)));
                }
                head.push_str(&self.name(*ty));
                head.push_str(&self.args_text(targs));
                self.block_items_doc(head, ty.span.hi, items, it.span)
            }
            ItemKind::Trait { name, items } => {
                let head = format!("trait {}", self.name(*name));
                self.block_items_doc(head, name.span.hi, items, it.span)
            }
        });
        concat(v)
    }

    /// `<T, U: Trait + Other>`, or nothing.
    fn generics_text(&self, g: &[GenericParam]) -> String {
        if g.is_empty() {
            return String::new();
        }
        let ps: Vec<String> = g
            .iter()
            .map(|p| {
                let b: Vec<_> = p.bounds.iter().map(|b| self.name(*b)).collect();
                if b.is_empty() {
                    self.name(p.name).to_string()
                } else {
                    format!("{}: {}", self.name(p.name), b.join(" + "))
                }
            })
            .collect();
        format!("<{}>", ps.join(", "))
    }

    /// `<Number, [Player]>`, or nothing.
    fn args_text(&self, a: &[Type]) -> String {
        if a.is_empty() {
            return String::new();
        }
        let ps: Vec<String> = a.iter().map(|t| self.ty(t)).collect();
        format!("<{}>", ps.join(", "))
    }

    fn struct_doc(
        &mut self,
        name: Ident,
        generics: &[GenericParam],
        fields: &[StructField],
    ) -> Doc {
        let head = format!(
            "struct {}{} {{",
            self.name(name),
            self.generics_text(generics)
        );
        if fields.is_empty() {
            return text(head + "}");
        }
        let mut inner = Vec::new();
        for f in fields {
            if !self.trivia()
                && let Some(doc) = &f.doc
            {
                for line in doc.split('\n') {
                    inner.push(Doc::Hard);
                    inner.push(text(if line.is_empty() {
                        "///".to_string()
                    } else {
                        format!("/// {line}")
                    }));
                }
            }
            inner.push(Doc::Hard);
            inner.push(text(format!("{}: {},", self.name(f.name), self.ty(&f.ty))));
        }
        concat(vec![text(head), nest(concat(inner)), Doc::Hard, text("}")])
    }

    /// `impl Name { ... }`: its functions like a file's items, comments
    /// between them kept.
    fn block_items_doc(&mut self, head: String, after: u32, items: &[Item], span: Span) -> Doc {
        let head = format!("{head} {{");
        let mut pieces = Vec::new();
        let mut prev = after;
        for it in items {
            let lo = item_lo(it);
            self.comments_before(lo, &mut prev, &mut pieces);
            let doc = self.item_piece(it, lo);
            pieces.push(Piece {
                doc,
                lo,
                hi: it.span.hi,
                trailing: false,
                decl: None,
            });
            prev = it.span.hi;
        }
        self.comments_before(span.hi, &mut prev, &mut pieces);
        if pieces.is_empty() {
            return text(head + "}");
        }
        concat(vec![
            text(head),
            nest(self.join_block(pieces)),
            Doc::Hard,
            text("}"),
        ])
    }

    fn var_decl(&mut self, d: &VarDecl) -> Doc {
        let mut c = vec![text(self.name(d.name).to_string())];
        if let Some(t) = &d.ty {
            c.push(text(format!(": {}", self.ty(t))));
        }
        if let Some(e) = d.init {
            c.push(text(" = "));
            c.push(self.expr(e));
        }
        c.push(text(";"));
        group(concat(c))
    }

    fn enum_doc(&mut self, name: Ident, variants: &[EnumVariant]) -> Doc {
        let head = format!("enum {} {{", self.name(name));
        if variants.is_empty() {
            return text(head + "}");
        }
        let mut inner = Vec::new();
        for v in variants {
            inner.push(Doc::Hard);
            inner.push(text(self.name(v.name).to_string()));
            match &v.fields {
                VariantFields::Unit => {}
                VariantFields::Tuple(tys) => {
                    let tys: Vec<String> = tys.iter().map(|t| self.ty(t)).collect();
                    inner.push(text(format!("({})", tys.join(", "))));
                }
                VariantFields::Named(fields) => {
                    let fs: Vec<String> = fields
                        .iter()
                        .map(|f| format!("{}: {}", self.name(f.name), self.ty(&f.ty)))
                        .collect();
                    inner.push(text(format!(" {{ {} }}", fs.join(", "))));
                }
            }
            if let Some(e) = v.value {
                inner.push(text(" = "));
                inner.push(self.expr(e));
            }
            inner.push(text(","));
        }
        concat(vec![text(head), nest(concat(inner)), Doc::Hard, text("}")])
    }

    fn fn_doc(&mut self, f: &FnDecl) -> Doc {
        let mut params = Vec::new();
        for p in &f.params {
            if let Some(r) = p.receiver {
                params.push(text(match r {
                    Receiver::Value => "self",
                    Receiver::Ref => "&self",
                    Receiver::RefMut => "&mut self",
                }));
                continue;
            }
            let mut c = vec![text(self.name(p.name).to_string())];
            if let Some(t) = &p.ty {
                c.push(text(format!(": {}", self.ty(t))));
            }
            if let Some(e) = p.default {
                c.push(text(" = "));
                c.push(self.expr(e));
            }
            params.push(concat(c));
        }
        let mut head = vec![
            text(format!(
                "fn {}{}",
                self.name(f.name),
                self.generics_text(&f.generics)
            )),
            list("(", params, ")"),
        ];
        if let Some(t) = &f.ret {
            head.push(text(format!(" -> {}", self.ty(t))));
        }
        if f.required {
            head.push(text(";"));
            return group(concat(head));
        }
        head.push(text(" "));
        let body = self.block(&f.body);
        concat(vec![group(concat(head)), body])
    }

    fn rule_doc(&mut self, r: &RuleDecl) -> Doc {
        let mut head = vec![text("rule")];
        if let Some((name, sp)) = &r.name {
            let s = match (self.mode, self.src) {
                (Mode::Format, Some(src)) if self.trivia() => src.slice(*sp).to_string(),
                _ => quote(name),
            };
            head.push(text(format!(" {s}")));
        }
        if let Some(ev) = &r.event {
            head.push(text(format!(" on {}", self.name(ev.name))));
            if !ev.args.is_empty() {
                let args = self.args(&ev.args);
                head.push(args);
            }
        }
        if let Some(c) = r.cond {
            let cond = self.expr(c);
            head.push(nest(concat(vec![Doc::Line, text("when "), cond])));
        }
        head.push(text(" "));
        let body = self.block(&r.body);
        concat(vec![group(concat(head)), body])
    }

    fn settings(&mut self, raw: Span) -> Doc {
        let Some(src) = self.src else {
            return text("settings {}");
        };
        if self.mode == Mode::Canonical {
            let lines: Vec<&str> = src.slice(raw).lines().map(str::trim).collect();
            return text(format!("settings {}", lines.join("\n")));
        }
        concat(vec![text("settings "), self.verbatim(raw)])
    }

    /// A name or path, with the type arguments written after a segment.
    fn path_text(&self, e: ExprId, segs: &[Ident]) -> String {
        let tf = self.ast.turbofish.get(&e);
        let mut out = String::new();
        for (i, id) in segs.iter().enumerate() {
            if i > 0 {
                out.push_str("::");
            }
            out.push_str(&self.name(*id));
            if let Some(tf) = tf
                && tf.seg == i
            {
                let a: Vec<String> = tf.args.iter().map(|t| self.ty(t)).collect();
                out.push_str(&format!("::<{}>", a.join(", ")));
            }
        }
        out
    }

    fn ty(&self, t: &Type) -> String {
        // Keep the source spelling (`[T]` or `Array<T>`).
        if self.trivia()
            && !matches!(t.kind, TypeKind::Fn { .. })
            && let Some(src) = self.src
        {
            return src.slice(t.span).split_whitespace().collect();
        }
        match &t.kind {
            TypeKind::Named(id) => self.name(*id).to_string(),
            TypeKind::Array(inner) => format!("[{}]", self.ty(inner)),
            TypeKind::Option(inner) => format!("Option<{}>", self.ty(inner)),
            TypeKind::Generic { name, args } => {
                let a: Vec<String> = args.iter().map(|t| self.ty(t)).collect();
                format!("{}<{}>", self.name(*name), a.join(", "))
            }
            TypeKind::Fn { params, ret } => {
                let ps: Vec<String> = params.iter().map(|p| self.ty(p)).collect();
                match ret {
                    Some(r) => format!("fn({}) -> {}", ps.join(", "), self.ty(r)),
                    None => format!("fn({})", ps.join(", ")),
                }
            }
        }
    }

    // ---------------------------------------------------------- statements

    fn block(&mut self, b: &Block) -> Doc {
        let mut pieces = Vec::new();
        let mut prev = b.span.lo.saturating_add(1);
        for s in &b.stmts {
            self.comments_before(s.span.lo, &mut prev, &mut pieces);
            let doc = self.stmt_piece(s);
            pieces.push(Piece {
                doc,
                lo: s.span.lo,
                hi: s.span.hi,
                trailing: false,
                decl: None,
            });
            prev = s.span.hi;
        }
        self.comments_before(b.span.hi, &mut prev, &mut pieces);
        if pieces.is_empty() {
            return text("{}");
        }
        concat(vec![
            text("{"),
            nest(self.join(pieces, false)),
            Doc::Hard,
            text("}"),
        ])
    }

    fn stmt_piece(&mut self, s: &Stmt) -> Doc {
        if self.trivia() {
            let mut handled = Vec::new();
            self.regions(s, &mut handled);
            if self.has_orphans(s.span, &handled) {
                self.skip_comments(s.span);
                return self.verbatim(s.span);
            }
        }
        self.stmt(s)
    }

    /// The parts of `s` whose comments its printer places itself.
    fn regions(&self, s: &Stmt, out: &mut Vec<Span>) {
        match &s.kind {
            StmtKind::If { then, els, .. } => {
                out.push(then.span);
                match els {
                    Some(Else::Block(b)) => out.push(b.span),
                    Some(Else::If(s2)) => self.regions(s2, out),
                    None => {}
                }
            }
            StmtKind::While { body, .. }
            | StmtKind::For { body, .. }
            | StmtKind::Loop { body }
            | StmtKind::LetElse { els: body, .. }
            | StmtKind::Block(body) => out.push(body.span),
            StmtKind::Match { scrutinee, .. } => {
                out.push(Span::new(self.ast.expr(*scrutinee).span.hi, s.span.hi));
            }
            _ => {}
        }
    }

    fn stmt(&mut self, s: &Stmt) -> Doc {
        let mut v = Vec::new();
        if !self.trivia()
            && let Some(doc) = &s.doc
        {
            for line in doc.split('\n') {
                v.push(text(if line.is_empty() {
                    "///".to_string()
                } else {
                    format!("/// {line}")
                }));
                v.push(Doc::Hard);
            }
        }
        if s.disabled {
            v.push(text("#[disabled]"));
            v.push(Doc::Hard);
        }
        if v.is_empty() {
            return self.stmt_kind(s);
        }
        v.push(self.stmt_kind(s));
        concat(v)
    }

    fn stmt_kind(&mut self, s: &Stmt) -> Doc {
        match &s.kind {
            StmtKind::Let {
                name,
                mutable,
                ty,
                init,
            } => {
                let kw = if *mutable { "let mut " } else { "let " };
                let mut c = vec![text(format!("{kw}{}", self.name(*name)))];
                if let Some(t) = ty {
                    c.push(text(format!(": {}", self.ty(t))));
                }
                if let Some(e) = init {
                    c.push(text(" = "));
                    c.push(self.expr(*e));
                }
                c.push(text(";"));
                group(concat(c))
            }
            StmtKind::LetElse { name, init, els } => {
                let head = text(format!("let Some({}) = ", self.name(*name)));
                let e = self.expr(*init);
                let b = self.block(els);
                concat(vec![head, e, text(" else "), b, text(";")])
            }
            StmtKind::Assign { op, target, value } => {
                concat(vec![self.assign(*op, *target, *value), text(";")])
            }
            StmtKind::Expr(e) => {
                // A block's last expression may go without `;` (a function's
                // value, say); keep it that way.
                let bare = self.trivia()
                    && self
                        .src
                        .is_some_and(|src| !src.slice(s.span).ends_with(';'));
                let d = self.stmt_expr(*e);
                if bare { d } else { concat(vec![d, text(";")]) }
            }
            StmtKind::If { .. } => self.if_doc(s),
            StmtKind::While { cond, body } => {
                let c = self.expr(*cond);
                let b = self.block(body);
                concat(vec![text("while "), c, text(" "), b])
            }
            StmtKind::For {
                var,
                bind,
                iter,
                step,
                body,
            } => {
                let mut c = vec![text("for ")];
                match bind {
                    ForBind::Local => {}
                    ForBind::Global => c.push(text("global ")),
                    ForBind::Player(p) => {
                        c.push(self.expr_at(*p, POSTFIX));
                        c.push(text("."));
                    }
                }
                c.push(text(format!("{} in ", self.name(*var))));
                c.push(self.expr(*iter));
                if let Some(st) = step {
                    c.push(text(" step "));
                    c.push(self.expr(*st));
                }
                c.push(text(" "));
                let b = self.block(body);
                c.push(b);
                concat(c)
            }
            StmtKind::Loop { body } => concat(vec![text("loop "), self.block(body)]),
            StmtKind::Match { scrutinee, arms } => self.match_doc(s, *scrutinee, arms),
            StmtKind::Break => text("break;"),
            StmtKind::Continue => text("continue;"),
            StmtKind::Return(None) => text("return;"),
            StmtKind::Return(Some(e)) => concat(vec![text("return "), self.expr(*e), text(";")]),
            StmtKind::Block(b) => self.block(b),
        }
    }

    fn assign(&mut self, op: AssignOp, target: ExprId, value: ExprId) -> Doc {
        let op = match op {
            AssignOp::Set => "=",
            AssignOp::Add => "+=",
            AssignOp::Sub => "-=",
            AssignOp::Mul => "*=",
            AssignOp::Div => "/=",
            AssignOp::Mod => "%=",
            AssignOp::Pow => "**=",
        };
        let t = self.stmt_expr(target);
        let v = self.expr(value);
        group(concat(vec![t, text(format!(" {op} ")), v]))
    }

    /// An expression at the start of a statement, where a leading `if`
    /// would be read as an `if` statement.
    fn stmt_expr(&mut self, e: ExprId) -> Doc {
        if self.starts_with_if(e) {
            concat(vec![text("("), self.expr(e), text(")")])
        } else {
            self.expr(e)
        }
    }

    fn starts_with_if(&self, e: ExprId) -> bool {
        match &self.ast.expr(e).kind {
            ExprKind::If { .. } | ExprKind::Match { .. } => true,
            ExprKind::Call { callee: x, .. }
            | ExprKind::MethodCall { recv: x, .. }
            | ExprKind::Field { base: x, .. }
            | ExprKind::Index { base: x, .. }
            | ExprKind::Range { lo: x, .. }
            | ExprKind::Try(x) => self.starts_with_if(*x),
            ExprKind::Cast { expr, .. } => self.prec(*expr) >= UNARY && self.starts_with_if(*expr),
            ExprKind::Binary { lhs, op, .. } => {
                // A left operand that gets parentheses does not lead; one
                // of the same chain (`a + b - c`) is written bare.
                let chained = chains(*op)
                    && matches!(self.ast.expr(*lhs).kind,
                        ExprKind::Binary { op: l, .. } if bin_prec(l) == bin_prec(*op));
                (chained || self.prec(*lhs) >= left_min(*op)) && self.starts_with_if(*lhs)
            }
            _ => false,
        }
    }

    fn if_doc(&mut self, s: &Stmt) -> Doc {
        let StmtKind::If {
            cond,
            then,
            els,
            bind,
            pat,
        } = &s.kind
        else {
            return self.stmt(s);
        };
        let mut v = vec![text("if ")];
        if let Some(b) = bind {
            v.push(text(format!("let Some({}) = ", self.name(*b))));
        }
        if let Some(p) = pat {
            v.push(text("let "));
            v.push(self.expr(*p));
            v.push(text(" = "));
        }
        v.push(self.expr(*cond));
        v.push(text(" "));
        v.push(self.block(then));
        match els {
            Some(Else::Block(b)) => {
                v.push(text(" else "));
                v.push(self.block(b));
            }
            Some(Else::If(s2)) => {
                v.push(text(" else "));
                v.push(self.if_doc(s2));
            }
            None => {}
        }
        concat(v)
    }

    fn match_doc(&mut self, s: &Stmt, scrutinee: ExprId, arms: &[MatchArm]) -> Doc {
        let head = concat(vec![text("match "), self.expr(scrutinee), text(" {")]);
        let mut pieces = Vec::new();
        let mut prev = self.ast.expr(scrutinee).span.hi;
        for arm in arms {
            self.comments_before(arm.span.lo, &mut prev, &mut pieces);
            let doc = self.arm_piece(arm);
            pieces.push(Piece {
                doc,
                lo: arm.span.lo,
                hi: arm.span.hi,
                trailing: false,
                decl: None,
            });
            prev = arm.span.hi;
        }
        self.comments_before(s.span.hi, &mut prev, &mut pieces);
        if pieces.is_empty() {
            return concat(vec![head, text("}")]);
        }
        concat(vec![
            head,
            nest(self.join(pieces, false)),
            Doc::Hard,
            text("}"),
        ])
    }

    fn arm_piece(&mut self, arm: &MatchArm) -> Doc {
        let bare = is_bare_arm(arm);
        if self.trivia() {
            let handled = if bare {
                Vec::new()
            } else {
                vec![arm.body.span]
            };
            if self.has_orphans(arm.span, &handled) {
                self.skip_comments(arm.span);
                let d = self.verbatim(arm.span);
                let ends_comma = self
                    .src
                    .is_some_and(|s| s.slice(arm.span).trim_end().ends_with(','));
                return if bare && !ends_comma {
                    concat(vec![d, text(",")])
                } else {
                    d
                };
            }
        }
        let mut pats: Vec<Doc> = Vec::new();
        for &p in &arm.patterns {
            pats.push(self.expr_at(p, PATTERN));
        }
        if arm.wildcard {
            pats.push(text("_"));
        }
        let mut v = Vec::new();
        for (i, p) in pats.into_iter().enumerate() {
            if i > 0 {
                v.push(text(" | "));
            }
            v.push(p);
        }
        v.push(text(" => "));
        if bare {
            let st = &arm.body.stmts[0];
            let body = match &st.kind {
                StmtKind::Assign { op, target, value } => self.assign(*op, *target, *value),
                StmtKind::Expr(e) => self.expr(*e),
                _ => unreachable!("is_bare_arm checks the statement kind"),
            };
            v.push(body);
            v.push(text(","));
        } else {
            v.push(self.block(&arm.body));
        }
        concat(v)
    }

    // --------------------------------------------------------- expressions

    fn use_text(&self, u: &UseDecl) -> String {
        let path: Vec<String> = u.path.iter().map(|i| self.name(*i).into_owned()).collect();
        let path = path.join("::");
        let one = |(n, a): &(Ident, Option<Ident>)| match a {
            Some(a) => format!("{} as {}", self.name(*n), self.name(*a)),
            None => self.name(*n).into_owned(),
        };
        match &u.kind {
            UseKind::Single { alias: None } => format!("use {path};"),
            UseKind::Single { alias: Some(a) } => format!("use {path} as {};", self.name(*a)),
            UseKind::Glob => format!("use {path}::*;"),
            UseKind::Group(names) => {
                let names: Vec<String> = names.iter().map(one).collect();
                format!("use {path}::{{{}}};", names.join(", "))
            }
        }
    }

    fn name(&self, id: Ident) -> std::borrow::Cow<'a, str> {
        let n = self.int.resolve(id.sym);
        if crate::lexer::is_keyword(n) && n != "self" {
            format!("r#{n}").into()
        } else {
            n.into()
        }
    }

    fn prec(&self, e: ExprId) -> u8 {
        match &self.ast.expr(e).kind {
            ExprKind::Binary { op, .. } => bin_prec(*op),
            ExprKind::Unary { .. } => UNARY,
            ExprKind::Cast { .. } => CAST,
            ExprKind::Num(n) if n.is_sign_negative() => UNARY,
            ExprKind::Range { .. } | ExprKind::Lambda { .. } => LOWEST,
            _ => POSTFIX,
        }
    }

    /// `e`, parenthesised if it binds more loosely than `min`.
    fn expr_at(&mut self, e: ExprId, min: u8) -> Doc {
        if self.prec(e) < min {
            concat(vec![text("("), self.expr(e), text(")")])
        } else {
            self.expr(e)
        }
    }

    fn expr(&mut self, e: ExprId) -> Doc {
        let ex = self.ast.expr(e);
        match &ex.kind {
            ExprKind::Num(n) => text(self.num(*n, ex.span)),
            ExprKind::Str(s) => text(self.str_lit(*s, ex.span)),
            ExprKind::Bool(b) => text(if *b { "true" } else { "false" }),
            ExprKind::Null => text("null"),
            ExprKind::Name(id) => text(self.path_text(e, std::slice::from_ref(id))),
            ExprKind::Path(segs) => text(self.path_text(e, segs)),
            ExprKind::Call { callee, args } => {
                let c = self.expr_at(*callee, POSTFIX);
                concat(vec![c, self.args(args)])
            }
            ExprKind::MethodCall { recv, method, args } => {
                let r = self.expr_at(*recv, POSTFIX);
                concat(vec![
                    r,
                    text(format!(".{}", self.name(*method))),
                    self.args(args),
                ])
            }
            ExprKind::Field { base, field } => {
                let b = self.expr_at(*base, POSTFIX);
                concat(vec![b, text(format!(".{}", self.name(*field)))])
            }
            ExprKind::Index { base, index } => {
                let b = self.expr_at(*base, POSTFIX);
                let i = self.expr(*index);
                concat(vec![b, text("["), i, text("]")])
            }
            ExprKind::Unary { op, expr } => self.unary(*op, *expr),
            ExprKind::Binary { .. } => self.binary(e),
            ExprKind::Array(elems) => {
                let docs = elems.iter().map(|&x| self.expr(x)).collect();
                list("[", docs, "]")
            }
            ExprKind::If {
                cond,
                then,
                els,
                bind,
                pat,
            } => {
                let c = self.expr(*cond);
                let c = match (bind, pat) {
                    (Some(b), _) => {
                        concat(vec![text(format!("let Some({}) = ", self.name(*b))), c])
                    }
                    (None, Some(p)) => concat(vec![text("let "), self.expr(*p), text(" = "), c]),
                    (None, None) => c,
                };
                let t = self.expr(*then);
                let el = if matches!(self.ast.expr(*els).kind, ExprKind::If { .. }) {
                    self.expr(*els)
                } else {
                    concat(vec![text("{ "), self.expr(*els), text(" }")])
                };
                group(concat(vec![
                    text("if "),
                    c,
                    text(" { "),
                    t,
                    text(" } else "),
                    el,
                ]))
            }
            ExprKind::Match { scrutinee, arms } => {
                if self.trivia() && self.has_orphans(ex.span, &[]) {
                    self.skip_comments(ex.span);
                    return self.verbatim(ex.span);
                }
                let mut v = vec![text("match "), self.expr(*scrutinee), text(" {")];
                let mut body = Vec::new();
                for arm in arms {
                    let mut pats: Vec<Doc> = arm.patterns.iter().map(|&p| self.expr(p)).collect();
                    if arm.wildcard {
                        pats.push(text("_"));
                    }
                    let mut line = Vec::new();
                    for (i, p) in pats.into_iter().enumerate() {
                        if i > 0 {
                            line.push(text(" | "));
                        }
                        line.push(p);
                    }
                    line.push(text(" => "));
                    line.push(self.expr(arm.value));
                    line.push(text(","));
                    body.push(Doc::Hard);
                    body.push(concat(line));
                }
                v.push(nest(concat(body)));
                v.push(Doc::Hard);
                v.push(text("}"));
                concat(v)
            }
            ExprKind::Lambda { params, body } => {
                let ps: Vec<_> = params.iter().map(|id| self.name(*id)).collect();
                let head = if ps.is_empty() {
                    "|| ".to_string()
                } else {
                    format!("|{}| ", ps.join(", "))
                };
                concat(vec![text(head), self.expr(*body)])
            }
            ExprKind::Macro { name, args } => concat(vec![
                text(format!("{}!", self.name(*name))),
                self.args(args),
            ]),
            ExprKind::Range { lo, hi, inclusive } => {
                let l = self.expr_at(*lo, OR);
                let h = self.expr_at(*hi, OR);
                concat(vec![l, text(if *inclusive { "..=" } else { ".." }), h])
            }
            ExprKind::Paren(inner) => concat(vec![text("("), self.expr(*inner), text(")")]),
            ExprKind::Try(inner) => concat(vec![self.expr_at(*inner, POSTFIX), text("?")]),
            ExprKind::Cast { expr, ty } => {
                let e = self.expr_at(*expr, UNARY);
                concat(vec![e, text(format!(" as {}", self.ty(ty)))])
            }
            ExprKind::Struct {
                name,
                owner,
                fields,
                base,
                rest,
            } => self.struct_lit(*name, *owner, fields, *base, *rest),
            ExprKind::Error => text("<error>"),
        }
    }

    fn struct_lit(
        &mut self,
        name: Ident,
        owner: Option<Ident>,
        fields: &[FieldInit],
        base: Option<ExprId>,
        rest: bool,
    ) -> Doc {
        let mut items: Vec<Doc> = Vec::new();
        for f in fields {
            if f.shorthand {
                items.push(text(self.name(f.name).to_string()));
            } else {
                let v = self.expr(f.value);
                items.push(concat(vec![text(format!("{}: ", self.name(f.name))), v]));
            }
        }
        if let Some(b) = base {
            let v = self.expr(b);
            items.push(concat(vec![text(".."), v]));
        }
        if rest {
            items.push(text(".."));
        }
        let head = match owner {
            Some(o) => format!("{}::{} {{", self.name(o), self.name(name)),
            None => format!("{} {{", self.name(name)),
        };
        if items.is_empty() {
            return text(head + "}");
        }
        let has_base = base.is_some() || rest;
        let mut inner = vec![Doc::Line];
        let n = items.len();
        for (i, d) in items.into_iter().enumerate() {
            if i > 0 {
                inner.push(text(","));
                inner.push(Doc::Line);
            }
            inner.push(d);
            // No comma may follow `..base`.
            if i + 1 == n && !has_base {
                inner.push(Doc::IfBreak(","));
            }
        }
        group(concat(vec![
            text(head),
            nest(concat(inner)),
            Doc::Line,
            text("}"),
        ]))
    }

    fn unary(&mut self, op: UnOp, operand: ExprId) -> Doc {
        let o = self.expr_at(operand, UNARY);
        let sym = match op {
            UnOp::Not => "!",
            // `- -x`: `--` is not a token, but the space reads better.
            UnOp::Neg if self.prec(operand) == UNARY && self.leads_with_minus(operand) => "- ",
            UnOp::Neg => "-",
        };
        concat(vec![text(sym), o])
    }

    fn leads_with_minus(&self, e: ExprId) -> bool {
        match &self.ast.expr(e).kind {
            ExprKind::Num(n) => n.is_sign_negative(),
            ExprKind::Unary { op, .. } => *op == UnOp::Neg,
            _ => false,
        }
    }

    /// A chain of operators of one precedence, broken before the operators
    /// when it does not fit.
    fn binary(&mut self, e: ExprId) -> Doc {
        let ExprKind::Binary { op, lhs, rhs } = self.ast.expr(e).kind else {
            return self.expr(e);
        };
        let p = bin_prec(op);
        let mut ops = vec![(op, rhs)];
        let mut first = lhs;
        if chains(op) {
            while let ExprKind::Binary { op, lhs, rhs } = self.ast.expr(first).kind {
                if bin_prec(op) != p {
                    break;
                }
                ops.push((op, rhs));
                first = lhs;
            }
        }
        // `x as T < y` would read as a generic type: such a left operand
        // of `<` is written in parentheses.
        let left = |me: &mut Self, e: ExprId, min: u8, next: Option<BinOp>| {
            if next == Some(BinOp::Lt) && me.ends_in_cast(e) {
                concat(vec![text("("), me.expr(e), text(")")])
            } else {
                me.expr_at(e, min)
            }
        };
        let rev: Vec<_> = ops.iter().rev().copied().collect();
        let mut v = vec![left(self, first, left_min(op), rev.first().map(|o| o.0))];
        for (k, &(op, rhs)) in rev.iter().enumerate() {
            let r = left(self, rhs, right_min(op), rev.get(k + 1).map(|o| o.0));
            v.push(nest(concat(vec![
                Doc::Line,
                text(format!("{} ", op.as_str())),
                r,
            ])));
        }
        group(concat(v))
    }

    /// Whether `e` is written ending in `as T`.
    fn ends_in_cast(&self, e: ExprId) -> bool {
        match self.ast.expr(e).kind {
            ExprKind::Cast { .. } => true,
            ExprKind::Binary { rhs, .. } => self.ends_in_cast(rhs),
            ExprKind::Unary { expr, .. } => self.ends_in_cast(expr),
            _ => false,
        }
    }

    fn args(&mut self, args: &[Arg]) -> Doc {
        self.args_of(args, false)
    }

    /// An attribute's arguments: a bare word is a name even when it is a
    /// keyword (`#[subroutine(global)]`), so it is written without `r#`.
    fn attr_args(&mut self, args: &[Arg]) -> Doc {
        self.args_of(args, true)
    }

    fn args_of(&mut self, args: &[Arg], attr: bool) -> Doc {
        let docs = args
            .iter()
            .map(|a| {
                let word = match &self.ast.expr(a.value).kind {
                    ExprKind::Name(id) if attr && a.name.is_none() => {
                        Some(self.int.resolve(id.sym).to_string())
                    }
                    _ => None,
                };
                let v = match word {
                    Some(w) => text(w),
                    None => self.expr(a.value),
                };
                match a.name {
                    Some(n) => concat(vec![text(format!("{}: ", self.int.resolve(n.sym))), v]),
                    None => v,
                }
            })
            .collect();
        list("(", docs, ")")
    }

    fn num(&self, n: f64, sp: Span) -> String {
        if self.mode == Mode::Format
            && self.trivia()
            && let Some(src) = self.src
        {
            let t = src.slice(sp);
            if !t.is_empty() && !t.contains(char::is_whitespace) {
                return t.to_string();
            }
        }
        format!("{n}")
    }

    fn str_lit(&self, s: crate::intern::Sym, sp: Span) -> String {
        if self.mode == Mode::Format
            && self.trivia()
            && let Some(src) = self.src
        {
            return src.slice(sp).to_string();
        }
        quote(self.int.resolve(s))
    }
}

// Binding strengths, as in the parser: higher binds tighter.
const LOWEST: u8 = 0;
const OR: u8 = 1;
/// Match patterns are parsed above `&&` and `||`.
const PATTERN: u8 = 4;
/// `as`: between `*` and unary operators.
const CAST: u8 = 10;
const UNARY: u8 = 11;
const POW: u8 = 13;
const POSTFIX: u8 = 15;

fn bin_prec(op: BinOp) -> u8 {
    use BinOp::*;
    match op {
        Or => OR,
        And => 3,
        Eq | Ne | Lt | Le | Gt | Ge => 5,
        Add | Sub => 7,
        Mul | Div | Mod => 9,
        Pow => POW,
    }
}

/// Whether `a op b op c` is read as `(a op b) op c` without parentheses.
fn chains(op: BinOp) -> bool {
    !op.is_comparison() && op != BinOp::Pow
}

/// The loosest left operand of `op` that needs no parentheses.
fn left_min(op: BinOp) -> u8 {
    match op {
        // The left of `**` is read by the unary level: `-2 ** 2` is `-(2 ** 2)`.
        BinOp::Pow => POW + 1,
        _ if op.is_comparison() => bin_prec(op) + 1,
        _ => bin_prec(op) + 1,
    }
}

fn right_min(op: BinOp) -> u8 {
    match op {
        BinOp::Pow => UNARY,
        _ => bin_prec(op) + 1,
    }
}

/// `open items close`, broken one item per line with a trailing comma when
/// it does not fit.
fn list(open: &str, items: Vec<Doc>, close: &str) -> Doc {
    if items.is_empty() {
        return text(format!("{open}{close}"));
    }
    let mut inner = vec![Doc::Soft];
    for (i, d) in items.into_iter().enumerate() {
        if i > 0 {
            inner.push(text(","));
            inner.push(Doc::Line);
        }
        inner.push(d);
    }
    inner.push(Doc::IfBreak(","));
    group(concat(vec![
        text(open),
        nest(concat(inner)),
        Doc::Soft,
        text(close),
    ]))
}

/// A match arm written without braces: `pattern => statement,`.
fn is_bare_arm(arm: &MatchArm) -> bool {
    matches!(
        arm.body.stmts.as_slice(),
        [s] if s.span == arm.body.span
            && matches!(s.kind, StmtKind::Expr(_) | StmtKind::Assign { .. })
    )
}

fn item_lo(it: &Item) -> u32 {
    it.attrs
        .first()
        .map_or(it.span.lo, |a| a.span.lo.min(it.span.lo))
}

/// A string literal for `s`.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '\0' => out.push_str("\\0"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn indent_width(s: &str) -> usize {
    s.chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .map(|c| if c == '\t' { INDENT } else { 1 })
        .sum()
}

/// `line` without up to `width` columns of leading indentation.
fn strip_indent(line: &str, width: usize) -> &str {
    let mut w = 0;
    for (i, c) in line.char_indices() {
        if w >= width || (c != ' ' && c != '\t') {
            return &line[i..];
        }
        w += if c == '\t' { INDENT } else { 1 };
    }
    ""
}

/// Byte ranges of the string literals in `t`.
fn string_spans(t: &str) -> Vec<(usize, usize)> {
    if !t.contains('"') {
        return Vec::new();
    }
    let mut d = Diagnostics::new();
    lexer::lex(t, 0, &mut d)
        .tokens
        .iter()
        .filter(|tok| tok.kind == Tok::Str)
        .map(|tok| (tok.span.lo as usize, tok.span.hi as usize))
        .collect()
}

/// Whether an item's attributes are written on its own line: variables
/// with only short attributes (`#[index(3)]`).
fn inline_attrs(it: &Item) -> bool {
    matches!(it.kind, ItemKind::Global(_) | ItemKind::Player(_))
        && it
            .attrs
            .iter()
            .all(|a| a.args.len() <= 1 && a.each.is_empty())
}

/// The line breaks in `t`, counted as the lexer counts them: `\n`,
/// `\r\n`, or a lone `\r` (classic Mac line ends) ends a line.
fn line_breaks(t: &str) -> usize {
    let b = t.as_bytes();
    b.iter()
        .enumerate()
        .filter(|&(i, &c)| c == b'\n' || (c == b'\r' && b.get(i + 1) != Some(&b'\n')))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_file;
    use crate::source::Span;

    struct Rng(u64);
    impl Rng {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % n
        }
    }

    const OPS: [BinOp; 14] = [
        BinOp::Add,
        BinOp::Sub,
        BinOp::Mul,
        BinOp::Div,
        BinOp::Mod,
        BinOp::Pow,
        BinOp::Eq,
        BinOp::Ne,
        BinOp::Lt,
        BinOp::Le,
        BinOp::Gt,
        BinOp::Ge,
        BinOp::And,
        BinOp::Or,
    ];

    fn ident(int: &mut Interner, s: &str) -> Ident {
        Ident {
            sym: int.intern(s),
            span: Span::new(0, 0),
        }
    }

    /// A random expression without parentheses, in the shapes the parser
    /// itself can produce (no `-` applied to a number literal).
    fn gen_expr(rng: &mut Rng, ast: &mut Ast, int: &mut Interner, depth: u32) -> ExprId {
        let sp = Span::new(0, 0);
        let leaf = depth == 0 || rng.below(4) == 0;
        let kind = if leaf {
            match rng.below(5) {
                0 => ExprKind::Num(
                    [0.0, 1.0, 2.5, -3.0, -0.5, 1e-7, 0.1 + 0.2][rng.below(7) as usize],
                ),
                1 => ExprKind::Bool(rng.below(2) == 0),
                2 => ExprKind::Str(int.intern("a\"b\\c\nd\t\0")),
                3 => ExprKind::Null,
                _ => ExprKind::Name(ident(int, ["a", "b", "self"][rng.below(3) as usize])),
            }
        } else {
            let d = depth - 1;
            match rng.below(12) {
                0..=3 => ExprKind::Binary {
                    op: OPS[rng.below(OPS.len() as u64) as usize],
                    lhs: gen_expr(rng, ast, int, d),
                    rhs: gen_expr(rng, ast, int, d),
                },
                4 => {
                    let mut x = gen_expr(rng, ast, int, d);
                    while matches!(ast.expr(x).kind, ExprKind::Num(_)) {
                        x = gen_expr(rng, ast, int, d);
                    }
                    let op = if rng.below(2) == 0 {
                        UnOp::Neg
                    } else {
                        UnOp::Not
                    };
                    ExprKind::Unary { op, expr: x }
                }
                5 => ExprKind::MethodCall {
                    recv: gen_expr(rng, ast, int, d),
                    method: ident(int, "m"),
                    args: vec![Arg {
                        name: None,
                        value: gen_expr(rng, ast, int, d),
                    }],
                },
                6 => ExprKind::Index {
                    base: gen_expr(rng, ast, int, d),
                    index: gen_expr(rng, ast, int, d),
                },
                7 => ExprKind::If {
                    cond: gen_expr(rng, ast, int, d),
                    then: gen_expr(rng, ast, int, d),
                    els: gen_expr(rng, ast, int, d),
                    bind: None,
                    pat: None,
                },
                8 => ExprKind::Lambda {
                    params: vec![ident(int, "p")],
                    body: gen_expr(rng, ast, int, d),
                },
                9 => ExprKind::Field {
                    base: gen_expr(rng, ast, int, d),
                    field: ident(int, "f"),
                },
                10 => ExprKind::Try(gen_expr(rng, ast, int, d)),
                _ => ExprKind::Cast {
                    expr: gen_expr(rng, ast, int, d),
                    ty: Type {
                        kind: TypeKind::Named(ident(int, "Any")),
                        span: sp,
                    },
                },
            }
        };
        ast.alloc(kind, sp)
    }

    fn stmt(kind: StmtKind) -> Stmt {
        Stmt {
            doc: None,
            disabled: false,
            kind,
            span: Span::new(0, 0),
        }
    }

    /// Generated trees print to text that parses back to the same tree:
    /// the printer adds exactly the parentheses the tree needs.
    #[test]
    fn generated_trees_round_trip() {
        let mut rng = Rng(0x2545_F491_4F6C_DD1D);
        for _ in 0..3000 {
            let mut ast = Ast::default();
            let mut int = Interner::new();
            let a = gen_expr(&mut rng, &mut ast, &mut int, 4);
            let b = gen_expr(&mut rng, &mut ast, &mut int, 4);
            let target = ast.alloc(ExprKind::Name(ident(&mut int, "x")), Span::new(0, 0));
            let body = Block {
                stmts: vec![
                    stmt(StmtKind::Assign {
                        op: AssignOp::Set,
                        target,
                        value: a,
                    }),
                    stmt(StmtKind::Expr(b)),
                ],
                span: Span::new(0, 0),
            };
            let item = Item {
                kind: ItemKind::Rule(RuleDecl {
                    name: Some(("r".into(), Span::new(0, 0))),
                    event: None,
                    cond: None,
                    body,
                }),
                attrs: Vec::new(),
                doc: Some("Doc.\n\nMore.".into()),
                is_pub: false,
                span: Span::new(0, 0),
            };
            let items = vec![item];
            let printed = Printer::new(&ast, &int, None).file(&items);
            let mut ast2 = Ast::default();
            let mut d = Diagnostics::new();
            parse_file(&printed, 0, &mut ast2, &mut int, &mut d);
            assert!(
                !d.has_errors(),
                "does not parse: {:?}\n{printed}",
                d.list[0]
            );
            let before = canonical(&ast, &int, None, &items);
            let after = canonical(&ast2, &int, None, &ast2.items);
            assert_eq!(before, after, "\nprinted:\n{printed}");
        }
    }
}
