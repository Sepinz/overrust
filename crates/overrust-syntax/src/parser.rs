//! Recursive-descent parser with Pratt expression parsing and error recovery.
//!
//! Grammar overview (see `docs/language.md` for the full reference):
//!
//! ```text
//! item  := attr* 'pub'? ( global | player | const | enum | struct | impl | fn | rule | settings | mod )
//! rule  := 'rule' STRING? ('on' IDENT ('(' args ')')?)? ('when' expr)? block
//! fn    := 'fn' IDENT '(' params ')' ('->' type)? block
//! ```

use crate::ast::*;
use crate::diag::{Diagnostic, Diagnostics};
use crate::intern::{Interner, Sym};
use crate::lexer::{self, Tok, Token};
use crate::source::Span;

/// Maximum nesting depth before the parser bails out (protects the stack
/// against adversarial input such as 100k nested parentheses).
const MAX_DEPTH: u32 = 256;
/// Syntax errors reported per file before the rest are suppressed.
const MAX_ERRORS: u32 = 50;
/// Input limits (E0118). Each is far past what a mode can use, since the
/// Workshop holds 32,768 elements; they keep pathological input from taking
/// minutes or gigabytes. What is over a limit is dropped after the error.
const MAX_STRING_CHARS: usize = 65_536;
/// Elements of one array literal, and arguments of one call.
const MAX_LIST: usize = 10_000;
/// Bytes of one name.
const MAX_NAME: u32 = 1_024;

pub struct Parser<'a> {
    src: &'a str,
    base: u32,
    toks: Vec<Token>,
    docs: Vec<lexer::DocComment>,
    doc_cursor: usize,
    pos: usize,
    depth: u32,
    ast: &'a mut Ast,
    interner: &'a mut Interner,
    diags: &'a mut Diagnostics,
    /// Set after an error until the parser resynchronises, to avoid cascades.
    panicking: bool,
    /// Inside a `when`, `if` or `while` condition, where `=` is read as a
    /// mistyped `==`.
    in_cond: bool,
    /// In the head of an `if`, `while`, `match`, `for` or `when`, before
    /// its block: `Name {` starts the block there, not a struct literal
    /// (as in Rust). Parentheses, brackets and arguments lift it.
    no_struct: bool,
    /// Syntax errors reported so far in this file.
    errors: u32,
}

/// Parses one file, appending its items to `ast`. Returns the number of items added.
pub fn parse_file(
    src: &str,
    base: u32,
    ast: &mut Ast,
    interner: &mut Interner,
    diags: &mut Diagnostics,
) -> usize {
    let errors = |d: &Diagnostics| {
        d.list
            .iter()
            .filter(|d| d.severity == crate::diag::Severity::Error)
            .count()
    };
    let errors_before = errors(diags);
    let lexed = lexer::lex(src, base, diags);
    let suspects = lexed.suspects;
    let before = ast.items.len();
    let mut p = Parser {
        src,
        base,
        toks: lexed.tokens,
        docs: lexed.docs,
        doc_cursor: 0,
        pos: 0,
        depth: 0,
        ast,
        interner,
        diags,
        panicking: false,
        in_cond: false,
        no_struct: false,
        errors: 0,
    };
    p.parse_items();
    p.ast.placeholders.extend(lexed.placeholders);
    if errors(p.diags) > errors_before {
        for sp in suspects {
            p.diags.push(
                Diagnostic::error(
                    "E0343",
                    "a `{name}` placeholder outside an `#[each]` item",
                    sp,
                )
                .with_label("only read inside an item with `#[each]`")
                .with_help(
                    "put `#[each(name: a | b)]` on the item; to write a struct literal on a name ending in `_`, put a space before `{`",
                ),
            );
        }
    }
    p.ast.items.len() - before
}

impl<'a> Parser<'a> {
    // ---------------------------------------------------------------- helpers

    #[inline]
    fn peek(&self) -> Tok {
        self.toks[self.pos].kind
    }
    #[inline]
    fn peek_at(&self, k: usize) -> Tok {
        self.toks
            .get(self.pos + k)
            .map(|t| t.kind)
            .unwrap_or(Tok::Eof)
    }
    #[inline]
    fn span(&self) -> Span {
        self.toks[self.pos].span
    }
    #[inline]
    fn prev_span(&self) -> Span {
        if self.pos == 0 {
            self.toks[0].span
        } else {
            self.toks[self.pos - 1].span
        }
    }
    #[inline]
    fn bump(&mut self) -> Token {
        let t = self.toks[self.pos];
        if t.kind != Tok::Eof {
            self.pos += 1;
        }
        if t.kind == Tok::Ident && t.span.hi - t.span.lo > MAX_NAME {
            let n = t.span.hi - t.span.lo;
            self.diags.push(Diagnostic::error(
                "E0118",
                format!("this name is {n} bytes long, over the limit of {MAX_NAME}"),
                t.span,
            ));
        }
        t
    }

    /// E0118 at `span`: `what` is over an input limit.
    fn too_large(&mut self, what: String, span: Span) {
        self.diags
            .push(Diagnostic::error("E0118", what, span).with_note(
                "the Workshop holds at most 32768 elements, so no mode needs this much",
            ));
    }
    #[inline]
    fn eat(&mut self, k: Tok) -> bool {
        if self.peek() == k {
            self.bump();
            true
        } else {
            false
        }
    }
    fn text(&self, sp: Span) -> &'a str {
        &self.src[(sp.lo - self.base) as usize..(sp.hi - self.base) as usize]
    }

    /// An identifier's name: `r#loop` is `loop`.
    fn ident_text(&self, sp: Span) -> &'a str {
        let t = self.text(sp);
        t.strip_prefix("r#").unwrap_or(t)
    }

    fn error(&mut self, d: Diagnostic) {
        if !self.panicking {
            self.errors += 1;
            if self.errors <= MAX_ERRORS {
                self.diags.push(d);
            } else if self.errors == MAX_ERRORS + 1 {
                self.diags.push(Diagnostic::error(
                    "E0110",
                    format!("too many syntax errors; stopped reporting after {MAX_ERRORS}"),
                    d.span,
                ));
            }
        }
        self.panicking = true;
    }

    fn expect(&mut self, k: Tok) -> bool {
        if self.eat(k) {
            return true;
        }
        let found = self.peek();
        let sp = if found == Tok::Eof || matches!(k, Tok::Semi | Tok::RParen | Tok::RBracket) {
            // Point just after the previous token: that is where it is missing.
            let p = self.prev_span();
            Span::new(p.hi, p.hi)
        } else {
            self.span()
        };
        let mut d = Diagnostic::error(
            "E0100",
            format!("expected {}, found {}", k.describe(), found.describe()),
            sp,
        )
        .with_label(format!("expected {}", k.describe()));
        if k == Tok::Semi {
            // Certain only when what follows plainly begins something new: a
            // statement keyword, `}` or the end, or on a line of its own a
            // name or a literal. `let a = 1 2;` is missing an operator as
            // likely as a `;`, and a line that starts with `else`, `,` or
            // `=>` continues the statement before it.
            let next = self.span();
            let new_line = self
                .src
                .get((sp.hi - self.base) as usize..(next.lo - self.base) as usize)
                .is_some_and(|gap| gap.contains(['\n', '\r']));
            let starts = matches!(
                found,
                Tok::Eof
                    | Tok::RBrace
                    | Tok::KwLet
                    | Tok::KwIf
                    | Tok::KwWhile
                    | Tok::KwFor
                    | Tok::KwLoop
                    | Tok::KwBreak
                    | Tok::KwContinue
                    | Tok::KwReturn
                    | Tok::KwMatch
            );
            let operand = matches!(
                found,
                Tok::Ident | Tok::Num | Tok::Str | Tok::KwTrue | Tok::KwFalse | Tok::KwNull
            );
            d = d.with_fix("Add `;`", sp, ";", starts || (new_line && operand));
        }
        self.error(d);
        false
    }

    fn ident(&mut self) -> Option<Ident> {
        if self.peek() == Tok::Ident {
            let t = self.bump();
            let sym = self.interner.intern(self.ident_text(t.span));
            Some(Ident { sym, span: t.span })
        } else {
            let sp = self.span();
            let found = self.peek().describe();
            self.error(
                Diagnostic::error("E0101", format!("expected identifier, found {found}"), sp)
                    .with_label("expected identifier"),
            );
            None
        }
    }

    fn intern(&mut self, s: &str) -> Sym {
        self.interner.intern(s)
    }

    fn alloc(&mut self, kind: ExprKind, span: Span) -> ExprId {
        self.ast.alloc(kind, span)
    }

    fn err_expr(&mut self, span: Span) -> ExprId {
        self.alloc(ExprKind::Error, span)
    }

    fn take_doc(&mut self) -> Option<String> {
        let mut out: Option<String> = None;
        while self.doc_cursor < self.docs.len()
            && (self.docs[self.doc_cursor].token as usize) <= self.pos
        {
            let d = &self.docs[self.doc_cursor];
            if d.token as usize == self.pos {
                let line = self
                    .text(d.span)
                    .strip_prefix(' ')
                    .unwrap_or(self.text(d.span));
                let s = out.get_or_insert_with(String::new);
                if !s.is_empty() {
                    s.push('\n');
                }
                s.push_str(line.trim_end());
            }
            self.doc_cursor += 1;
        }
        out
    }

    /// Skips tokens until a plausible item start (top-level recovery).
    fn recover_item(&mut self) {
        let mut depth = 0i32;
        loop {
            match self.peek() {
                Tok::Eof => break,
                Tok::LBrace => depth += 1,
                Tok::RBrace => {
                    depth -= 1;
                    if depth <= 0 {
                        self.bump();
                        if depth == 0 {
                            break;
                        }
                        depth = 0;
                        continue;
                    }
                }
                Tok::KwRule
                | Tok::KwFn
                | Tok::KwGlobal
                | Tok::KwPlayer
                | Tok::KwConst
                | Tok::KwEnum
                | Tok::KwStruct
                | Tok::KwImpl
                | Tok::KwSettings
                | Tok::KwMod
                | Tok::Hash
                | Tok::KwPub
                    if depth == 0 =>
                {
                    break;
                }
                _ => {}
            }
            self.bump();
        }
        self.panicking = false;
    }

    /// Skips to the end of the current statement (statement-level recovery).
    fn recover_stmt(&mut self) {
        let mut depth = 0i32;
        loop {
            match self.peek() {
                Tok::Eof => break,
                Tok::Semi if depth == 0 => {
                    self.bump();
                    break;
                }
                Tok::LBrace | Tok::LParen | Tok::LBracket => depth += 1,
                Tok::RBrace if depth == 0 => break,
                Tok::RBrace | Tok::RParen | Tok::RBracket => {
                    depth -= 1;
                    if depth < 0 {
                        break;
                    }
                }
                _ => {}
            }
            self.bump();
        }
        self.panicking = false;
    }

    // ------------------------------------------------------------------ items

    fn parse_items(&mut self) {
        while self.peek() != Tok::Eof {
            let start = self.pos;
            match self.parse_item() {
                Some(item) => self.ast.items.push(item),
                None => self.recover_item(),
            }
            if self.pos == start {
                // Guarantee progress.
                self.bump();
                self.panicking = false;
            }
        }
    }

    fn parse_attrs(&mut self) -> Vec<Attr> {
        let mut attrs = Vec::new();
        while self.peek() == Tok::Hash {
            let start = self.bump().span;
            if !self.expect(Tok::LBracket) {
                break;
            }
            let Some(name) = self.ident() else { break };
            let is_each = self.interner.resolve(name.sym) == "each";
            let (mut args, mut each) = (Vec::new(), Vec::new());
            if self.peek() == Tok::LParen {
                if is_each {
                    each = self.parse_each_params();
                } else {
                    args = self.parse_attr_args();
                }
            }
            self.expect(Tok::RBracket);
            attrs.push(Attr {
                name,
                args,
                span: start.to(self.prev_span()),
                each,
            });
        }
        attrs
    }

    /// The parameters of `#[each(team: Team1 | Team2, slot: 0 | 1)]`.
    fn parse_each_params(&mut self) -> Vec<EachParam> {
        let mut params = Vec::new();
        self.bump(); // `(`
        while !matches!(self.peek(), Tok::RParen | Tok::Eof) {
            let Some(name) = self.ident() else { break };
            if !self.expect(Tok::Colon) {
                break;
            }
            let mut alts = Vec::new();
            while !matches!(self.peek(), Tok::Comma | Tok::RParen | Tok::Eof) {
                alts.push(self.parse_expr());
                if !self.eat(Tok::Pipe) {
                    break;
                }
            }
            params.push(EachParam { name, alts });
            if !self.eat(Tok::Comma) {
                break;
            }
        }
        self.expect(Tok::RParen);
        params
    }

    /// Attribute arguments: like call arguments, except a bare word (even a
    /// keyword, as in `#[subroutine(player)]`) is a name.
    fn parse_attr_args(&mut self) -> Vec<Arg> {
        let mut args = Vec::new();
        self.bump(); // `(`
        while !matches!(self.peek(), Tok::RParen | Tok::Eof) {
            let is_word = self.is_word();
            // `name: value`, as in `#[test(seed: 7)]`.
            if is_word && self.peek_at(1) == Tok::Colon {
                let t = self.bump();
                let sym = self.intern(self.ident_text(t.span));
                self.bump(); // `:`
                let value = self.parse_expr();
                args.push(Arg {
                    name: Some(Ident { sym, span: t.span }),
                    value,
                });
                if !self.eat(Tok::Comma) {
                    break;
                }
                continue;
            }
            let value = if is_word && matches!(self.peek_at(1), Tok::Comma | Tok::RParen) {
                let t = self.bump();
                let sym = self.intern(self.ident_text(t.span));
                self.alloc(ExprKind::Name(Ident { sym, span: t.span }), t.span)
            } else {
                self.parse_expr()
            };
            args.push(Arg { name: None, value });
            if !self.eat(Tok::Comma) {
                break;
            }
        }
        self.expect(Tok::RParen);
        args
    }

    /// True if the current token is an identifier or keyword.
    fn is_word(&self) -> bool {
        let t = self.text(self.span());
        t.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    }

    fn parse_item(&mut self) -> Option<Item> {
        let doc = self.take_doc();
        let attrs = self.parse_attrs();
        let start = self.span();
        let is_pub = self.eat(Tok::KwPub);
        let kind = match self.peek() {
            Tok::KwGlobal => {
                self.bump();
                ItemKind::Global(self.parse_var_decl()?)
            }
            Tok::KwPlayer => {
                self.bump();
                ItemKind::Player(self.parse_var_decl()?)
            }
            Tok::KwConst => {
                self.bump();
                let name = self.ident()?;
                let ty = if self.eat(Tok::Colon) {
                    Some(self.parse_type()?)
                } else {
                    None
                };
                self.expect(Tok::Eq);
                let value = self.parse_expr();
                self.expect(Tok::Semi);
                ItemKind::Const { name, ty, value }
            }
            Tok::KwEnum => {
                self.bump();
                self.parse_enum()?
            }
            Tok::KwStruct => {
                self.bump();
                self.parse_struct()?
            }
            Tok::KwImpl => {
                self.bump();
                self.parse_impl()?
            }
            Tok::KwFn => {
                self.bump();
                ItemKind::Fn(self.parse_fn()?)
            }
            Tok::Ident if self.text(self.span()) == "trait" && self.peek_at(1) == Tok::Ident => {
                self.bump();
                self.parse_trait()?
            }
            Tok::KwRule => {
                self.bump();
                ItemKind::Rule(self.parse_rule()?)
            }
            Tok::KwSettings => {
                self.bump();
                self.parse_settings()?
            }
            Tok::KwMod => {
                self.bump();
                let name = self.ident()?;
                self.expect(Tok::Semi);
                ItemKind::Mod { name }
            }
            Tok::KwUse => {
                self.bump();
                self.parse_use()?
            }
            other => {
                let sp = self.span();
                self.error(
                    Diagnostic::error("E0102", format!("expected an item, found {}", other.describe()), sp)
                        .with_label("expected `rule`, `fn`, `global`, `player`, `const`, `enum`, `struct`, `impl`, `settings`, `mod` or `use`"),
                );
                return None;
            }
        };
        Some(Item {
            kind,
            attrs,
            doc,
            is_pub,
            span: start.to(self.prev_span()),
        })
    }

    /// After `use`: `a::b;`, `a::b as c;`, `a::{b, c as d};`, `a::*;`, `a;`.
    fn parse_use(&mut self) -> Option<ItemKind> {
        let mut path = vec![self.ident()?];
        let kind = loop {
            if !self.eat(Tok::ColonColon) {
                let alias = if self.eat(Tok::KwAs) {
                    Some(self.ident()?)
                } else {
                    None
                };
                break UseKind::Single { alias };
            }
            match self.peek() {
                Tok::Star => {
                    self.bump();
                    break UseKind::Glob;
                }
                Tok::LBrace => {
                    self.bump();
                    let mut names = Vec::new();
                    while self.peek() != Tok::RBrace && self.peek() != Tok::Eof {
                        let n = self.ident()?;
                        let alias = if self.eat(Tok::KwAs) {
                            Some(self.ident()?)
                        } else {
                            None
                        };
                        names.push((n, alias));
                        if !self.eat(Tok::Comma) {
                            break;
                        }
                    }
                    self.expect(Tok::RBrace);
                    break UseKind::Group(names);
                }
                _ => path.push(self.ident()?),
            }
        };
        self.expect(Tok::Semi);
        Some(ItemKind::Use(UseDecl { path, kind }))
    }

    fn parse_var_decl(&mut self) -> Option<VarDecl> {
        let name = self.ident()?;
        let ty = if self.eat(Tok::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        let init = if self.eat(Tok::Eq) {
            Some(self.parse_expr())
        } else {
            None
        };
        self.expect(Tok::Semi);
        Some(VarDecl { name, ty, init })
    }

    fn parse_enum(&mut self) -> Option<ItemKind> {
        let name = self.ident()?;
        self.expect(Tok::LBrace);
        let mut variants = Vec::new();
        while !matches!(self.peek(), Tok::RBrace | Tok::Eof) {
            let vname = self.ident()?;
            let fields = self.parse_variant_fields()?;
            let value = if self.eat(Tok::Eq) {
                Some(self.parse_expr())
            } else {
                None
            };
            variants.push(EnumVariant {
                name: vname,
                value,
                fields,
            });
            if !self.eat(Tok::Comma) {
                break;
            }
        }
        self.expect(Tok::RBrace);
        Some(ItemKind::Enum { name, variants })
    }

    /// What follows a variant's name: `(Type, ..)`, `{ name: Type, .. }`
    /// or nothing.
    fn parse_variant_fields(&mut self) -> Option<VariantFields> {
        match self.peek() {
            Tok::LParen => {
                self.bump();
                let mut tys = Vec::new();
                while !matches!(self.peek(), Tok::RParen | Tok::Eof) {
                    tys.push(self.parse_type()?);
                    if !self.eat(Tok::Comma) {
                        break;
                    }
                }
                self.expect(Tok::RParen);
                Some(VariantFields::Tuple(tys))
            }
            Tok::LBrace => {
                self.bump();
                let mut fields = Vec::new();
                while !matches!(self.peek(), Tok::RBrace | Tok::Eof) {
                    let fname = self.ident()?;
                    self.expect(Tok::Colon);
                    let ty = self.parse_type()?;
                    fields.push(StructField {
                        name: fname,
                        ty,
                        doc: None,
                    });
                    if !self.eat(Tok::Comma) {
                        break;
                    }
                }
                self.expect(Tok::RBrace);
                Some(VariantFields::Named(fields))
            }
            _ => Some(VariantFields::Unit),
        }
    }

    /// `struct Name { field: Type, ... }`; the keyword is eaten.
    fn parse_struct(&mut self) -> Option<ItemKind> {
        let name = self.ident()?;
        let generics = self.parse_generics()?;
        self.expect(Tok::LBrace);
        let mut fields = Vec::new();
        while !matches!(self.peek(), Tok::RBrace | Tok::Eof) {
            let doc = self.take_doc();
            let fname = self.ident()?;
            self.expect(Tok::Colon);
            let ty = self.parse_type()?;
            fields.push(StructField {
                name: fname,
                ty,
                doc,
            });
            if !self.eat(Tok::Comma) {
                break;
            }
        }
        self.expect(Tok::RBrace);
        Some(ItemKind::Struct {
            name,
            generics,
            fields,
        })
    }

    /// `impl Name { fn ... }`; the keyword is eaten. Only functions (with
    /// their attributes) go inside.
    fn parse_impl(&mut self) -> Option<ItemKind> {
        let generics = self.parse_generics()?;
        let first = self.ident()?;
        let first_args = self.parse_type_args()?;
        // `impl Trait for Type`
        let (trait_, ty, targs) = if self.eat(Tok::KwFor) {
            let ty = self.ident()?;
            let targs = self.parse_type_args()?;
            (Some(first), ty, targs)
        } else {
            (None, first, first_args)
        };
        self.expect(Tok::LBrace);
        let items = self.parse_fn_items(
            false,
            "an `impl` block holds the functions of its type only",
        )?;
        self.expect(Tok::RBrace);
        Some(ItemKind::Impl {
            ty,
            generics,
            targs,
            trait_,
            items,
        })
    }

    /// `trait Name { fn required(self) -> T; fn provided(self) { .. } }`;
    /// the name `trait` is read.
    fn parse_trait(&mut self) -> Option<ItemKind> {
        let name = self.ident()?;
        self.expect(Tok::LBrace);
        let items = self.parse_fn_items(true, "a `trait` holds functions only")?;
        self.expect(Tok::RBrace);
        Some(ItemKind::Trait { name, items })
    }

    /// The `fn` items of an `impl` or `trait` block, up to its `}`.
    fn parse_fn_items(&mut self, in_trait: bool, help: &str) -> Option<Vec<Item>> {
        let mut items = Vec::new();
        while !matches!(self.peek(), Tok::RBrace | Tok::Eof) {
            let start = self.pos;
            let doc = self.take_doc();
            let attrs = self.parse_attrs();
            let item_start = self.span();
            let is_pub = self.eat(Tok::KwPub);
            if self.peek() != Tok::KwFn {
                let sp = self.span();
                let found = self.peek().describe();
                let what = if in_trait { "trait" } else { "impl" };
                self.error(
                    Diagnostic::error(
                        "E0115",
                        format!("expected `fn` in `{what}`, found {found}"),
                        sp,
                    )
                    .with_help(help.to_string()),
                );
                return None;
            }
            self.bump();
            let f = self.parse_fn_in(in_trait)?;
            items.push(Item {
                kind: ItemKind::Fn(f),
                attrs,
                doc,
                is_pub,
                span: item_start.to(self.prev_span()),
            });
            if self.pos == start {
                self.bump();
            }
        }
        Some(items)
    }

    /// `<T, U: Trait + Other>`, or nothing when no `<` follows.
    fn parse_generics(&mut self) -> Option<Vec<GenericParam>> {
        let mut out = Vec::new();
        if !self.eat(Tok::Lt) {
            return Some(out);
        }
        while !matches!(self.peek(), Tok::Gt | Tok::Eof) {
            let name = self.ident()?;
            let mut bounds = Vec::new();
            if self.eat(Tok::Colon) {
                loop {
                    bounds.push(self.ident()?);
                    if !self.eat(Tok::Plus) {
                        break;
                    }
                }
            }
            out.push(GenericParam { name, bounds });
            if !self.eat(Tok::Comma) {
                break;
            }
        }
        self.expect(Tok::Gt);
        Some(out)
    }

    /// `<Number, [Player]>` after a type's name, or nothing when no `<`
    /// follows.
    fn parse_type_args(&mut self) -> Option<Vec<Type>> {
        let mut out = Vec::new();
        if !self.eat(Tok::Lt) {
            return Some(out);
        }
        while !matches!(self.peek(), Tok::Gt | Tok::Eof) {
            out.push(self.parse_type()?);
            if !self.eat(Tok::Comma) {
                break;
            }
        }
        self.expect(Tok::Gt);
        Some(out)
    }

    /// `self`, `&self` or `&mut self` as a parameter.
    fn parse_receiver(&mut self) -> Option<(Ident, Receiver)> {
        let receiver = match (self.peek(), self.peek_at(1), self.peek_at(2)) {
            (Tok::KwSelf, _, _) => Receiver::Value,
            (Tok::Amp, Tok::KwSelf, _) => {
                self.bump();
                Receiver::Ref
            }
            (Tok::Amp, Tok::KwMut, Tok::KwSelf) => {
                self.bump();
                self.bump();
                Receiver::RefMut
            }
            _ => return None,
        };
        let t = self.bump();
        let sym = self.intern("self");
        Some((Ident { sym, span: t.span }, receiver))
    }

    fn parse_fn(&mut self) -> Option<FnDecl> {
        self.parse_fn_in(false)
    }

    /// A function; in a `trait`, `;` instead of a body marks a required
    /// method.
    fn parse_fn_in(&mut self, in_trait: bool) -> Option<FnDecl> {
        let name = self.ident()?;
        let generics = self.parse_generics()?;
        self.expect(Tok::LParen);
        let mut params = Vec::new();
        while !matches!(self.peek(), Tok::RParen | Tok::Eof) {
            if let Some((pname, receiver)) = self.parse_receiver() {
                params.push(Param {
                    name: pname,
                    ty: None,
                    default: None,
                    receiver: Some(receiver),
                });
                if !self.eat(Tok::Comma) {
                    break;
                }
                continue;
            }
            let pname = self.ident()?;
            let ty = if self.eat(Tok::Colon) {
                Some(self.parse_type()?)
            } else {
                None
            };
            let default = if self.eat(Tok::Eq) {
                Some(self.parse_expr())
            } else {
                None
            };
            params.push(Param {
                name: pname,
                ty,
                default,
                receiver: None,
            });
            if !self.eat(Tok::Comma) {
                break;
            }
        }
        self.expect(Tok::RParen);
        let ret = if self.eat(Tok::Arrow) {
            Some(self.parse_type()?)
        } else {
            None
        };
        if in_trait && self.peek() == Tok::Semi {
            let at = self.bump().span;
            return Some(FnDecl {
                name,
                generics,
                params,
                ret,
                body: Block {
                    stmts: Vec::new(),
                    span: at,
                },
                required: true,
            });
        }
        let body = self.parse_block()?;
        Some(FnDecl {
            name,
            generics,
            params,
            ret,
            body,
            required: false,
        })
    }

    fn parse_rule(&mut self) -> Option<RuleDecl> {
        let name = if self.peek() == Tok::Str {
            let t = self.bump();
            let (s, _) = lexer::unescape(self.text(t.span));
            Some((s, t.span))
        } else {
            None
        };
        let event = if self.peek() == Tok::KwOn {
            let on = self.bump().span;
            let ename = self.ident()?;
            let args = if self.peek() == Tok::LParen {
                self.parse_args(Tok::LParen, Tok::RParen)
            } else {
                Vec::new()
            };
            Some(EventSpec {
                name: ename,
                args,
                span: on.to(self.prev_span()),
            })
        } else {
            None
        };
        let cond = if self.eat(Tok::KwWhen) {
            Some(self.parse_cond())
        } else {
            None
        };
        let body = self.parse_block()?;
        Some(RuleDecl {
            name,
            event,
            cond,
            body,
        })
    }

    fn parse_settings(&mut self) -> Option<ItemKind> {
        let open = self.span();
        if !self.expect(Tok::LBrace) {
            return None;
        }
        let mut depth = 1u32;
        loop {
            match self.peek() {
                Tok::Eof => {
                    self.error(
                        Diagnostic::error("E0103", "unclosed `settings` block", open)
                            .with_label("opened here"),
                    );
                    return None;
                }
                Tok::LBrace => depth += 1,
                Tok::RBrace => {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
                _ => {}
            }
            self.bump();
        }
        let close = self.bump().span;
        Some(ItemKind::Settings {
            raw: Span::new(open.lo, close.hi),
        })
    }

    fn parse_type(&mut self) -> Option<Type> {
        let start = self.span();
        if self.eat(Tok::LBracket) {
            let inner = self.parse_type()?;
            self.expect(Tok::RBracket);
            return Some(Type {
                kind: TypeKind::Array(Box::new(inner)),
                span: start.to(self.prev_span()),
            });
        }
        if self.eat(Tok::KwFn) {
            // `fn(A, B) -> R`: the type of a closure parameter.
            self.expect(Tok::LParen);
            let mut params = Vec::new();
            while !matches!(self.peek(), Tok::RParen | Tok::Eof) {
                params.push(self.parse_type()?);
                if !self.eat(Tok::Comma) {
                    break;
                }
            }
            self.expect(Tok::RParen);
            let ret = if self.eat(Tok::Arrow) {
                Some(Box::new(self.parse_type()?))
            } else {
                None
            };
            return Some(Type {
                kind: TypeKind::Fn { params, ret },
                span: start.to(self.prev_span()),
            });
        }
        if self.peek() == Tok::KwImpl {
            // `x: impl Trait`
            let sp = self.bump().span;
            let tr = self.ident()?;
            self.diags.push(
                Diagnostic::error("E0546", "`impl Trait` is not a type here", sp.to(tr.span))
                    .with_help("name a type parameter instead: `fn f<T: Trait>(x: T)`"),
            );
            return Some(Type {
                kind: TypeKind::Named(tr),
                span: sp.to(tr.span),
            });
        }
        if self.peek() == Tok::Ident
            && self.text(self.span()) == "dyn"
            && self.peek_at(1) == Tok::Ident
        {
            let sp = self.bump().span;
            let tr = self.ident()?;
            self.diags.push(
                Diagnostic::error("E0545", "`dyn` is not supported", sp.to(tr.span))
                    .with_note(
                        "a trait is resolved at compile time and a value is never stored with its type, so there is no run-time dispatch",
                    )
                    .with_help("name a type parameter instead: `fn f<T: Trait>(x: T)`"),
            );
            return Some(Type {
                kind: TypeKind::Named(tr),
                span: sp.to(tr.span),
            });
        }
        let name = self.ident()?;
        // `Array<T>` spelling is also accepted; `Option<T>` is an option;
        // any other name takes type arguments (a generic struct).
        if self.peek() == Tok::Lt {
            let word = self.text(name.span);
            let (option, array) = (word == "Option", word == "Array");
            if option || array {
                self.bump();
                let inner = self.parse_type()?;
                self.expect(Tok::Gt);
                let inner = Box::new(inner);
                return Some(Type {
                    kind: if option {
                        TypeKind::Option(inner)
                    } else {
                        TypeKind::Array(inner)
                    },
                    span: start.to(self.prev_span()),
                });
            }
            let args = self.parse_type_args()?;
            return Some(Type {
                kind: TypeKind::Generic { name, args },
                span: start.to(self.prev_span()),
            });
        }
        Some(Type {
            kind: TypeKind::Named(name),
            span: name.span,
        })
    }

    // ------------------------------------------------------------- statements

    fn parse_block(&mut self) -> Option<Block> {
        // Statements inside a condition's closure or arm assign as usual.
        let outer = std::mem::replace(&mut self.in_cond, false);
        let b = self.nested(|p| p.parse_block_inner());
        self.in_cond = outer;
        b
    }

    fn parse_block_inner(&mut self) -> Option<Block> {
        let start = self.span();
        if !self.expect(Tok::LBrace) {
            return None;
        }
        let mut stmts = Vec::new();
        while !matches!(self.peek(), Tok::RBrace | Tok::Eof) {
            let before = self.pos;
            match self.parse_stmt() {
                Some(s) => stmts.push(s),
                None => self.recover_stmt(),
            }
            if self.pos == before {
                self.bump();
                self.panicking = false;
            }
        }
        if !self.expect(Tok::RBrace)
            && let Some(d) = self.diags.list.last_mut()
        {
            d.secondary.push(crate::diag::Label {
                span: start,
                message: "block opened here".into(),
            })
        }
        Some(Block {
            stmts,
            span: start.to(self.prev_span()),
        })
    }

    fn enter(&mut self) -> bool {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            let sp = self.span();
            self.error(
                Diagnostic::error("E0104", "nesting too deep", sp)
                    .with_note(format!("the limit is {MAX_DEPTH}")),
            );
            return false;
        }
        true
    }

    fn parse_stmt(&mut self) -> Option<Stmt> {
        if !self.enter() {
            self.depth -= 1;
            return None;
        }
        let doc = self.take_doc();
        let start = self.span();
        let attrs = self.parse_attrs();
        let mut disabled = false;
        for a in &attrs {
            if self.interner.resolve(a.name.sym) == "disabled" && a.args.is_empty() {
                disabled = true;
            } else {
                let name = self.interner.resolve(a.name.sym).to_string();
                self.error(
                    Diagnostic::error(
                        "E0112",
                        format!("`#[{name}]` cannot be put on a statement"),
                        a.span,
                    )
                    .with_help("a statement takes only `#[disabled]`"),
                );
            }
        }
        let r = self.parse_stmt_inner().map(|mut s| {
            s.doc = doc;
            s.disabled = disabled;
            if !attrs.is_empty() {
                s.span = start.to(s.span);
            }
            s
        });
        self.depth -= 1;
        r
    }

    fn parse_stmt_inner(&mut self) -> Option<Stmt> {
        let start = self.span();
        let kind = match self.peek() {
            Tok::KwLet if self.at_some_pattern(1) => {
                self.bump();
                let name = self.some_pattern()?;
                self.expect(Tok::Eq);
                let init = self.parse_head();
                self.expect(Tok::KwElse);
                let els = self.parse_block()?;
                self.expect(Tok::Semi);
                StmtKind::LetElse { name, init, els }
            }
            Tok::KwLet => {
                self.bump();
                let mutable = self.eat(Tok::KwMut);
                let name = self.ident()?;
                let ty = if self.eat(Tok::Colon) {
                    Some(self.parse_type()?)
                } else {
                    None
                };
                let init = if self.eat(Tok::Eq) {
                    Some(self.parse_expr())
                } else {
                    None
                };
                self.expect(Tok::Semi);
                StmtKind::Let {
                    name,
                    mutable,
                    ty,
                    init,
                }
            }
            Tok::KwIf => return self.parse_if_stmt(),
            Tok::KwWhile => {
                self.bump();
                let cond = self.parse_cond();
                let body = self.parse_block()?;
                StmtKind::While { cond, body }
            }
            Tok::KwLoop => {
                self.bump();
                StmtKind::Loop {
                    body: self.parse_block()?,
                }
            }
            Tok::KwFor => {
                self.bump();
                let (bind, var) = if self.eat(Tok::KwGlobal) {
                    (ForBind::Global, self.ident()?)
                } else if self.peek() == Tok::Ident && self.peek_at(1) == Tok::KwIn {
                    (ForBind::Local, self.ident()?)
                } else {
                    // `for p.i in`: a player variable.
                    let target = self.parse_postfix();
                    match self.ast.expr(target).kind.clone() {
                        ExprKind::Field { base, field } => (ForBind::Player(base), field),
                        ExprKind::Name(id) => (ForBind::Local, id),
                        _ => {
                            let sp = self.ast.expr(target).span;
                            self.error(Diagnostic::error(
                                "E0111",
                                "expected a loop variable: `i`, `global i` or `player.i`",
                                sp,
                            ));
                            return None;
                        }
                    }
                };
                self.expect(Tok::KwIn);
                let iter = self.parse_head();
                // The step is followed by the body too: `step n {}` is not
                // a struct literal.
                let step = if self.eat(Tok::KwStep) {
                    Some(self.parse_head())
                } else {
                    None
                };
                let body = self.parse_block()?;
                StmtKind::For {
                    var,
                    bind,
                    iter,
                    step,
                    body,
                }
            }
            Tok::KwMatch => {
                self.bump();
                return self.parse_match(start);
            }
            Tok::KwBreak => {
                self.bump();
                self.expect(Tok::Semi);
                StmtKind::Break
            }
            Tok::KwContinue => {
                self.bump();
                self.expect(Tok::Semi);
                StmtKind::Continue
            }
            Tok::KwReturn => {
                self.bump();
                let v = if matches!(self.peek(), Tok::Semi | Tok::RBrace) {
                    None
                } else {
                    Some(self.parse_expr())
                };
                self.expect(Tok::Semi);
                StmtKind::Return(v)
            }
            Tok::LBrace => StmtKind::Block(self.parse_block()?),
            _ => {
                let e = self.parse_expr();
                let op = match self.peek() {
                    Tok::Eq => Some(AssignOp::Set),
                    Tok::PlusEq => Some(AssignOp::Add),
                    Tok::MinusEq => Some(AssignOp::Sub),
                    Tok::StarEq => Some(AssignOp::Mul),
                    Tok::SlashEq => Some(AssignOp::Div),
                    Tok::PercentEq => Some(AssignOp::Mod),
                    Tok::StarStarEq => Some(AssignOp::Pow),
                    _ => None,
                };
                if let Some(op) = op {
                    self.bump();
                    let value = self.parse_expr();
                    self.expect(Tok::Semi);
                    StmtKind::Assign {
                        op,
                        target: e,
                        value,
                    }
                } else {
                    if self.peek() == Tok::Semi {
                        self.bump();
                    } else if self.peek() != Tok::RBrace {
                        self.expect(Tok::Semi);
                    }
                    StmtKind::Expr(e)
                }
            }
        };
        Some(Stmt {
            kind,
            span: start.to(self.prev_span()),
            doc: None,
            disabled: false,
        })
    }

    fn parse_if_stmt(&mut self) -> Option<Stmt> {
        let start = self.bump().span; // `if`
        let (bind, pat) = if self.peek() == Tok::KwLet {
            self.parse_if_let()?
        } else {
            (None, None)
        };
        let cond = self.parse_cond();
        let then = self.parse_block()?;
        let els = if self.eat(Tok::KwElse) {
            if self.peek() == Tok::KwIf {
                Some(Else::If(Box::new(self.parse_if_stmt()?)))
            } else {
                Some(Else::Block(self.parse_block()?))
            }
        } else {
            None
        };
        Some(Stmt {
            kind: StmtKind::If {
                cond,
                then,
                els,
                bind,
                pat,
            },
            span: start.to(self.prev_span()),
            doc: None,
            disabled: false,
        })
    }

    /// After `if`: `let Some(name) =` or `let <enum pattern> =`. The
    /// result is the name or the pattern.
    fn parse_if_let(&mut self) -> Option<(Option<Ident>, Option<ExprId>)> {
        self.bump(); // `let`
        if self.at_some_pattern(0) {
            let name = self.some_pattern()?;
            self.expect(Tok::Eq);
            return Some((Some(name), None));
        }
        let outer = (
            std::mem::replace(&mut self.no_struct, false),
            std::mem::replace(&mut self.in_cond, false),
        );
        let pat = self.parse_expr_bp(4);
        (self.no_struct, self.in_cond) = outer;
        self.expect(Tok::Eq);
        Some((None, Some(pat)))
    }

    /// `Some(` at `k` tokens ahead.
    fn at_some_pattern(&self, k: usize) -> bool {
        self.peek_at(k) == Tok::Ident
            && self.peek_at(k + 1) == Tok::LParen
            && self
                .toks
                .get(self.pos + k)
                .is_some_and(|t| self.text(t.span) == "Some")
    }

    /// `Some(name)`: the name it binds.
    fn some_pattern(&mut self) -> Option<Ident> {
        let some = self.ident()?;
        if self.text(some.span) != "Some" {
            self.error(Diagnostic::error(
                "E0111",
                "expected a pattern `Some(name)`",
                some.span,
            ));
            return None;
        }
        self.expect(Tok::LParen);
        let name = self.ident()?;
        self.expect(Tok::RParen);
        Some(name)
    }

    fn parse_match(&mut self, start: Span) -> Option<Stmt> {
        let scrutinee = self.parse_head();
        self.expect(Tok::LBrace);
        let mut arms = Vec::new();
        while !matches!(self.peek(), Tok::RBrace | Tok::Eof) {
            let before = self.pos;
            let arm_start = self.span();
            let mut patterns = Vec::new();
            let mut wildcard = false;
            loop {
                if self.peek() == Tok::Ident && self.text(self.span()) == "_" {
                    self.bump();
                    wildcard = true;
                } else {
                    patterns.push(self.parse_expr_bp(4)); // above `||`/`|` level
                }
                if !self.eat(Tok::Pipe) {
                    break;
                }
            }
            self.expect(Tok::FatArrow);
            let body = if self.peek() == Tok::LBrace {
                self.parse_block()?
            } else {
                let s = self.parse_arm_stmt();
                let sp = s.span;
                Block {
                    stmts: vec![s],
                    span: sp,
                }
            };
            self.eat(Tok::Comma);
            arms.push(MatchArm {
                patterns,
                wildcard,
                body,
                span: arm_start.to(self.prev_span()),
            });
            // Guarantee progress on malformed input.
            if self.pos == before {
                self.bump();
            }
        }
        self.expect(Tok::RBrace);
        Some(Stmt {
            kind: StmtKind::Match { scrutinee, arms },
            span: start.to(self.prev_span()),
            doc: None,
            disabled: false,
        })
    }

    /// A single-statement match arm body: `expr` or `place op= expr`, no `;`.
    fn parse_arm_stmt(&mut self) -> Stmt {
        let start = self.span();
        let e = self.parse_expr();
        let op = match self.peek() {
            Tok::Eq => Some(AssignOp::Set),
            Tok::PlusEq => Some(AssignOp::Add),
            Tok::MinusEq => Some(AssignOp::Sub),
            Tok::StarEq => Some(AssignOp::Mul),
            Tok::SlashEq => Some(AssignOp::Div),
            Tok::PercentEq => Some(AssignOp::Mod),
            Tok::StarStarEq => Some(AssignOp::Pow),
            _ => None,
        };
        let kind = match op {
            Some(op) => {
                self.bump();
                let value = self.parse_expr();
                StmtKind::Assign {
                    op,
                    target: e,
                    value,
                }
            }
            None => StmtKind::Expr(e),
        };
        Stmt {
            kind,
            span: start.to(self.prev_span()),
            doc: None,
            disabled: false,
        }
    }

    // ------------------------------------------------------------ expressions

    pub fn parse_expr(&mut self) -> ExprId {
        self.parse_expr_bp(0)
    }

    /// The condition of `when`, `if` or `while`. `a = 1` there is a
    /// mistyped comparison: reported at each `=`, and read as `a == 1`
    /// (with `==`'s precedence) so the rest of the file still parses.
    fn parse_cond(&mut self) -> ExprId {
        let outer = std::mem::replace(&mut self.in_cond, true);
        let e = self.parse_head();
        self.in_cond = outer;
        e
    }

    /// An expression followed by a block (`match x {`, `for i in a {`):
    /// no struct literal at its top level.
    fn parse_head(&mut self) -> ExprId {
        let outer = std::mem::replace(&mut self.no_struct, true);
        let e = self.parse_expr();
        self.no_struct = outer;
        e
    }

    /// Parses with struct literals allowed again (inside delimiters).
    fn nested<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::replace(&mut self.no_struct, false);
        let r = f(self);
        self.no_struct = outer;
        r
    }

    fn binop(&self) -> Option<(BinOp, u8, u8)> {
        // (op, left bp, right bp); higher binds tighter.
        Some(match self.peek() {
            Tok::OrOr => (BinOp::Or, 1, 2),
            Tok::AndAnd => (BinOp::And, 3, 4),
            Tok::EqEq => (BinOp::Eq, 5, 6),
            Tok::Eq if self.in_cond => (BinOp::Eq, 5, 6),
            Tok::Ne => (BinOp::Ne, 5, 6),
            Tok::Lt => (BinOp::Lt, 5, 6),
            Tok::Le => (BinOp::Le, 5, 6),
            Tok::Gt => (BinOp::Gt, 5, 6),
            Tok::Ge => (BinOp::Ge, 5, 6),
            Tok::Plus => (BinOp::Add, 7, 8),
            Tok::Minus => (BinOp::Sub, 7, 8),
            Tok::Star => (BinOp::Mul, 9, 10),
            Tok::Slash => (BinOp::Div, 9, 10),
            Tok::Percent => (BinOp::Mod, 9, 10),
            Tok::StarStar => (BinOp::Pow, 14, 13), // right assoc, tighter than unary
            _ => return None,
        })
    }

    fn parse_expr_bp(&mut self, min_bp: u8) -> ExprId {
        const CAST_BP: u8 = 10;
        if !self.enter() {
            self.depth -= 1;
            let sp = self.span();
            return self.err_expr(sp);
        }
        let mut lhs = self.parse_unary();
        // Every operator in a left-associative chain deepens the tree by one,
        // so chains count against the nesting limit too.
        let mut chain = 0;
        loop {
            // Ranges have the lowest precedence and are non-associative.
            if min_bp == 0 && matches!(self.peek(), Tok::DotDot | Tok::DotDotEq) {
                let inclusive = self.bump().kind == Tok::DotDotEq;
                let hi = self.parse_expr_bp(1);
                let span = self.ast.expr(lhs).span.to(self.ast.expr(hi).span);
                lhs = self.alloc(
                    ExprKind::Range {
                        lo: lhs,
                        hi,
                        inclusive,
                    },
                    span,
                );
                break;
            }
            // `e as T` binds tighter than `*` and looser than unary `-`.
            if self.peek() == Tok::KwAs && CAST_BP >= min_bp {
                self.bump();
                let Some(ty) = self.parse_type() else {
                    break;
                };
                let span = self.ast.expr(lhs).span.to(ty.span);
                lhs = self.alloc(ExprKind::Cast { expr: lhs, ty }, span);
                continue;
            }
            let Some((op, lbp, rbp)) = self.binop() else {
                break;
            };
            if lbp < min_bp {
                break;
            }
            chain += 1;
            if !self.enter() {
                break;
            }
            let op_tok = self.bump();
            let op_span = op_tok.span;
            if op_tok.kind == Tok::Eq {
                // Recovered on the spot, so not a panic: later errors show.
                self.errors += 1;
                self.diags.push(
                    Diagnostic::error("E0100", "`=` in a condition", op_span)
                        .with_label("`=` assigns")
                        .with_help("to compare, write `==`")
                        .with_fix("Compare with `==`", op_span, "==", true),
                );
            }
            let rhs = self.parse_expr_bp(rbp);
            if op.is_comparison()
                && let ExprKind::Binary { op: prev, .. } = self.ast.expr(lhs).kind
                && prev.is_comparison()
                && !matches!(self.ast.expr(lhs).kind, ExprKind::Paren(_))
            {
                self.diags.push(
                    Diagnostic::error("E0105", "comparison operators cannot be chained", op_span)
                        .with_help("use `&&` to combine comparisons, e.g. `a < b && b < c`"),
                );
            }
            let span = self.ast.expr(lhs).span.to(self.ast.expr(rhs).span);
            lhs = self.alloc(ExprKind::Binary { op, lhs, rhs }, span);
        }
        self.depth -= 1 + chain;
        lhs
    }

    fn parse_unary(&mut self) -> ExprId {
        let start = self.span();
        let op = match self.peek() {
            Tok::Minus => UnOp::Neg,
            Tok::Bang => UnOp::Not,
            _ => return self.parse_postfix(),
        };
        self.bump();
        if !self.enter() {
            self.depth -= 1;
            return self.err_expr(start);
        }
        // Unary binds looser than `**`: `-2 ** 2 == -(2 ** 2)`.
        let operand = self.parse_expr_bp(11);
        self.depth -= 1;
        let span = start.to(self.ast.expr(operand).span);
        // Fold negative numeric literals immediately.
        if op == UnOp::Neg
            && let ExprKind::Num(n) = self.ast.expr(operand).kind
        {
            return self.alloc(ExprKind::Num(-n), span);
        }
        self.alloc(ExprKind::Unary { op, expr: operand }, span)
    }

    fn parse_postfix(&mut self) -> ExprId {
        let mut e = self.parse_primary();
        let mut chain = 0;
        loop {
            if matches!(
                self.peek(),
                Tok::LParen | Tok::LBracket | Tok::Dot | Tok::Question
            ) {
                chain += 1;
                if !self.enter() {
                    break;
                }
            }
            match self.peek() {
                Tok::LParen => {
                    let args = self.parse_args(Tok::LParen, Tok::RParen);
                    let span = self.ast.expr(e).span.to(self.prev_span());
                    e = self.alloc(ExprKind::Call { callee: e, args }, span);
                }
                Tok::LBracket => {
                    self.bump();
                    let index = self.parse_expr();
                    self.expect(Tok::RBracket);
                    let span = self.ast.expr(e).span.to(self.prev_span());
                    e = self.alloc(ExprKind::Index { base: e, index }, span);
                }
                Tok::Question => {
                    self.bump();
                    let span = self.ast.expr(e).span.to(self.prev_span());
                    e = self.alloc(ExprKind::Try(e), span);
                }
                Tok::Dot => {
                    self.bump();
                    let Some(name) = self.ident() else {
                        self.depth -= chain;
                        let sp = self.span();
                        return self.err_expr(sp);
                    };
                    if self.peek() == Tok::ColonColon && self.peek_at(1) == Tok::Lt {
                        // `x.f::<T>()`: read the arguments so the rest parses.
                        let at = self.bump().span;
                        let _ = self.parse_type_args();
                        self.diags.push(
                            Diagnostic::error(
                                "E0547",
                                "type arguments on a method call are not supported",
                                at.to(self.prev_span()),
                            )
                            .with_help("the types are inferred from the arguments; call it as a function (`f::<T>(x)`) to write them"),
                        );
                    }
                    if self.peek() == Tok::LParen {
                        let args = self.parse_args(Tok::LParen, Tok::RParen);
                        let span = self.ast.expr(e).span.to(self.prev_span());
                        e = self.alloc(
                            ExprKind::MethodCall {
                                recv: e,
                                method: name,
                                args,
                            },
                            span,
                        );
                    } else {
                        let span = self.ast.expr(e).span.to(name.span);
                        e = self.alloc(
                            ExprKind::Field {
                                base: e,
                                field: name,
                            },
                            span,
                        );
                    }
                }
                _ => break,
            }
        }
        self.depth -= chain;
        e
    }

    fn parse_args(&mut self, open: Tok, close: Tok) -> Vec<Arg> {
        let mut args = Vec::new();
        if !self.expect(open) {
            return args;
        }
        while !matches!(self.peek(), t if t == close || t == Tok::Eof) {
            // Keywords are allowed as argument labels (`player: All`).
            let is_word = self.is_word();
            let name = if is_word && self.peek_at(1) == Tok::Colon {
                let t = self.bump();
                self.bump();
                Some(Ident {
                    sym: self.intern(self.ident_text(t.span)),
                    span: t.span,
                })
            } else {
                None
            };
            let at = self.span();
            let value = self.nested(|p| p.parse_expr());
            if args.len() == MAX_LIST {
                self.too_large(format!("this call has more than {MAX_LIST} arguments"), at);
            }
            if args.len() <= MAX_LIST {
                args.push(Arg { name, value });
            }
            if !self.eat(Tok::Comma) {
                break;
            }
        }
        self.expect(close);
        args
    }

    fn parse_primary(&mut self) -> ExprId {
        let t = self.toks[self.pos];
        match t.kind {
            Tok::Num => {
                self.bump();
                match lexer::parse_number(self.text(t.span)) {
                    Some(n) if n.is_finite() => self.alloc(ExprKind::Num(n), t.span),
                    _ => {
                        self.diags.error("E0106", "invalid number literal", t.span);
                        self.err_expr(t.span)
                    }
                }
            }
            Tok::Str => {
                self.bump();
                let (s, bad) = lexer::unescape(self.text(t.span));
                if let Some(off) = bad {
                    let lo = t.span.lo + off as u32;
                    self.diags.push(
                        Diagnostic::error(
                            "E0107",
                            "unknown escape sequence",
                            Span::new(lo - 1, lo + 1),
                        )
                        .with_help("valid escapes are \\n \\t \\r \\\\ \\\" \\0 \\u{XXXX}"),
                    );
                }
                let n = s.chars().count();
                let sym = if n > MAX_STRING_CHARS {
                    self.too_large(
                        format!(
                            "this string has {n} characters, over the limit of {MAX_STRING_CHARS}"
                        ),
                        t.span,
                    );
                    self.intern("")
                } else {
                    self.intern(&s)
                };
                self.alloc(ExprKind::Str(sym), t.span)
            }
            Tok::KwTrue | Tok::KwFalse => {
                self.bump();
                self.alloc(ExprKind::Bool(t.kind == Tok::KwTrue), t.span)
            }
            Tok::KwNull => {
                self.bump();
                self.alloc(ExprKind::Null, t.span)
            }
            Tok::Ident | Tok::KwSelf => {
                self.bump();
                let first = Ident {
                    sym: self.intern(self.ident_text(t.span)),
                    span: t.span,
                };
                if self.peek() == Tok::Bang && self.peek_at(1) == Tok::LParen {
                    self.bump();
                    let args = self.parse_args(Tok::LParen, Tok::RParen);
                    let span = t.span.to(self.prev_span());
                    return self.alloc(ExprKind::Macro { name: first, args }, span);
                }
                if self.peek() == Tok::ColonColon {
                    let mut segs = vec![first];
                    // `f::<T>` and `Pool::<T>::new`: type arguments after a
                    // segment.
                    let mut turbofish: Option<Turbofish> = None;
                    while self.eat(Tok::ColonColon) {
                        if self.peek() == Tok::Lt {
                            let seg = segs.len() - 1;
                            let Some(args) = self.parse_type_args() else {
                                break;
                            };
                            if turbofish.is_some() {
                                let sp = self.prev_span();
                                self.diags.push(
                                    Diagnostic::error(
                                        "E0547",
                                        "type arguments are written once in a path",
                                        sp,
                                    )
                                    .with_help("`Pool::<Number>::new()` or `make::<Number>()`"),
                                );
                            } else {
                                turbofish = Some(Turbofish { seg, args });
                            }
                            continue;
                        }
                        match self.ident() {
                            Some(id) => segs.push(id),
                            None => break,
                        }
                    }
                    if segs.len() == 2
                        && turbofish.is_none()
                        && t.kind == Tok::Ident
                        && self.struct_literal_ahead()
                    {
                        return self.parse_struct_literal(segs[1], Some(segs[0]));
                    }
                    let span = t.span.to(self.prev_span());
                    let e = if segs.len() == 1 {
                        self.alloc(ExprKind::Name(first), span)
                    } else {
                        self.alloc(ExprKind::Path(segs), span)
                    };
                    if let Some(tf) = turbofish {
                        self.ast.turbofish.insert(e, tf);
                    }
                    return e;
                }
                if t.kind == Tok::Ident && self.struct_literal_ahead() {
                    return self.parse_struct_literal(first, None);
                }
                self.alloc(ExprKind::Name(first), t.span)
            }
            Tok::LParen => {
                self.bump();
                let inner = self.nested(|p| p.parse_expr());
                self.expect(Tok::RParen);
                let span = t.span.to(self.prev_span());
                self.alloc(ExprKind::Paren(inner), span)
            }
            Tok::LBracket => {
                self.bump();
                let mut elems = Vec::new();
                while !matches!(self.peek(), Tok::RBracket | Tok::Eof) {
                    let at = self.span();
                    let e = self.nested(|p| p.parse_expr());
                    if elems.len() < MAX_LIST {
                        elems.push(e);
                    } else if elems.len() == MAX_LIST {
                        self.too_large(format!("this array has more than {MAX_LIST} elements"), at);
                        elems.push(e);
                    }
                    if !self.eat(Tok::Comma) {
                        break;
                    }
                }
                self.expect(Tok::RBracket);
                let span = t.span.to(self.prev_span());
                self.alloc(ExprKind::Array(elems), span)
            }
            Tok::KwIf => {
                self.bump();
                let (bind, pat) = if self.peek() == Tok::KwLet {
                    let Some(p) = self.parse_if_let() else {
                        return self.err_expr(t.span.to(self.prev_span()));
                    };
                    p
                } else {
                    (None, None)
                };
                let cond = self.parse_cond();
                let then = self.parse_block_expr();
                let els = if self.eat(Tok::KwElse) {
                    if self.peek() == Tok::KwIf {
                        self.parse_primary()
                    } else {
                        self.parse_block_expr()
                    }
                } else {
                    let sp = self.span();
                    self.error(
                        Diagnostic::error("E0108", "`if` expression requires an `else` branch", sp)
                            .with_help("add `else { ... }`, or use `if` as a statement"),
                    );
                    self.err_expr(sp)
                };
                let span = t.span.to(self.prev_span());
                self.alloc(
                    ExprKind::If {
                        cond,
                        then,
                        els,
                        bind,
                        pat,
                    },
                    span,
                )
            }
            Tok::KwMatch => {
                self.bump();
                self.parse_match_expr(t.span)
            }
            Tok::Pipe | Tok::OrOr => {
                self.bump();
                let mut params = Vec::new();
                if t.kind == Tok::Pipe {
                    while !matches!(self.peek(), Tok::Pipe | Tok::Eof) {
                        match self.ident() {
                            Some(id) => params.push(id),
                            None => break,
                        }
                        if !self.eat(Tok::Comma) {
                            break;
                        }
                    }
                    self.expect(Tok::Pipe);
                }
                // `|x| { expr }` is the same closure as `|x| expr`.
                let body = if self.peek() == Tok::LBrace {
                    let b = self.parse_block_expr();
                    // The block is the whole body: an operator after it
                    // would continue the expression, which Rust reads as
                    // `{ x } + 1`; here it is refused, not read otherwise.
                    if matches!(
                        self.peek(),
                        Tok::Plus
                            | Tok::Minus
                            | Tok::Star
                            | Tok::Slash
                            | Tok::Percent
                            | Tok::StarStar
                            | Tok::EqEq
                            | Tok::Ne
                            | Tok::Lt
                            | Tok::Le
                            | Tok::Gt
                            | Tok::Ge
                            | Tok::AndAnd
                            | Tok::OrOr
                            | Tok::Dot
                            | Tok::DotDot
                            | Tok::DotDotEq
                            | Tok::LBracket
                            | Tok::Question
                            | Tok::KwAs
                    ) {
                        let sp = self.span();
                        self.error(
                            Diagnostic::error(
                                "E0109",
                                "a closure body in braces is the whole body",
                                sp,
                            )
                            .with_help("write the body without braces (`|x| x + 1`) or put the operator inside them (`|x| { x + 1 }`)"),
                        );
                    }
                    b
                } else {
                    self.parse_expr()
                };
                let span = t.span.to(self.prev_span());
                self.alloc(ExprKind::Lambda { params, body }, span)
            }
            other => {
                self.error(
                    Diagnostic::error(
                        "E0109",
                        format!("expected expression, found {}", other.describe()),
                        t.span,
                    )
                    .with_label("expected expression"),
                );
                self.err_expr(t.span)
            }
        }
    }

    /// `{ expr }` used by `if` expressions.
    /// `match x { a | b => v, _ => w }` as a value; the `match` is eaten.
    /// After a name: `{` opens a struct literal, unless a block may follow
    /// here, and it reads like one: `{}`, `{ a: `, `{ a, `, `{ a }` or
    /// `{ ..`.
    fn struct_literal_ahead(&self) -> bool {
        if self.no_struct || self.peek() != Tok::LBrace {
            return false;
        }
        matches!(
            (self.peek_at(1), self.peek_at(2)),
            (Tok::RBrace | Tok::DotDot, _) | (Tok::Ident, Tok::Colon | Tok::Comma | Tok::RBrace)
        )
    }

    /// `Name { field: value, shorthand, ..base }`; the name is parsed.
    fn parse_struct_literal(&mut self, name: Ident, owner: Option<Ident>) -> ExprId {
        self.bump(); // `{`
        let outer = std::mem::replace(&mut self.no_struct, false);
        let mut fields = Vec::new();
        let mut base = None;
        let mut rest = false;
        while !matches!(self.peek(), Tok::RBrace | Tok::Eof) {
            if self.eat(Tok::DotDot) {
                if self.peek() == Tok::RBrace {
                    rest = true;
                } else {
                    base = Some(self.parse_expr());
                }
                break;
            }
            let Some(fname) = self.ident() else { break };
            let (value, shorthand) = if self.eat(Tok::Colon) {
                (self.parse_expr(), false)
            } else {
                (self.alloc(ExprKind::Name(fname), fname.span), true)
            };
            fields.push(FieldInit {
                name: fname,
                value,
                shorthand,
            });
            if !self.eat(Tok::Comma) {
                break;
            }
        }
        self.no_struct = outer;
        self.expect(Tok::RBrace);
        let span = owner.unwrap_or(name).span.to(self.prev_span());
        self.alloc(
            ExprKind::Struct {
                name,
                owner,
                fields,
                base,
                rest,
            },
            span,
        )
    }

    fn parse_match_expr(&mut self, start: Span) -> ExprId {
        let scrutinee = self.parse_head();
        self.expect(Tok::LBrace);
        let mut arms = Vec::new();
        while !matches!(self.peek(), Tok::RBrace | Tok::Eof) {
            let before = self.pos;
            let arm_start = self.span();
            let mut patterns = Vec::new();
            let mut wildcard = false;
            loop {
                if self.peek() == Tok::Ident && self.text(self.span()) == "_" {
                    self.bump();
                    wildcard = true;
                } else {
                    patterns.push(self.parse_expr_bp(4));
                }
                if !self.eat(Tok::Pipe) {
                    break;
                }
            }
            self.expect(Tok::FatArrow);
            let value = if self.peek() == Tok::LBrace {
                self.parse_block_expr()
            } else {
                self.parse_expr()
            };
            arms.push(MatchExprArm {
                patterns,
                wildcard,
                value,
                span: arm_start.to(self.prev_span()),
            });
            if !self.eat(Tok::Comma) && self.peek() != Tok::RBrace {
                let sp = self.span();
                self.error(Diagnostic::error(
                    "E0101",
                    "expected `,` or `}` after a match arm",
                    sp,
                ));
            }
            if self.pos == before {
                self.bump();
            }
        }
        self.expect(Tok::RBrace);
        let span = start.to(self.prev_span());
        self.alloc(ExprKind::Match { scrutinee, arms }, span)
    }

    fn parse_block_expr(&mut self) -> ExprId {
        if !self.expect(Tok::LBrace) {
            let sp = self.span();
            return self.err_expr(sp);
        }
        let e = self.nested(|p| p.parse_expr());
        self.expect(Tok::RBrace);
        e
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceMap;

    fn parse(src: &str) -> (Ast, Interner, Diagnostics) {
        let mut sm = SourceMap::new();
        let f = sm.add("t.ovr", src);
        let mut ast = Ast::default();
        let mut i = Interner::new();
        let mut d = Diagnostics::new();
        parse_file(&sm.file(f).text, sm.file(f).base, &mut ast, &mut i, &mut d);
        (ast, i, d)
    }

    fn ok(src: &str) -> Ast {
        let (ast, _, d) = parse(src);
        assert!(!d.has_errors(), "unexpected errors: {:#?}", d.list);
        ast
    }

    #[test]
    fn items() {
        let ast = ok(r#"
            global score: Number = 0;
            player money: Number;
            const MAX = 10;
            enum Phase { Lobby, Playing = 5, End }
            fn add(a: Number, b: Number = 1) -> Number { a + b }
            rule "Init" on each_player(team: Team1) when event_player.is_alive() && score > 1 {
                money = 5;
                wait(1);
            }
            settings { main { Description: "hi" } }
            mod util;
        "#);
        assert_eq!(ast.items.len(), 8);
        assert!(matches!(ast.items[5].kind, ItemKind::Rule(_)));
        assert!(matches!(ast.items[6].kind, ItemKind::Settings { .. }));
    }

    #[test]
    fn precedence() {
        let ast = ok("const X = 1 + 2 * 3 ** 2 ** 2 - -4;");
        let ItemKind::Const { value, .. } = ast.items[0].kind else {
            panic!()
        };
        // (1 + (2 * (3 ** (2 ** 2)))) - (-4)
        let ExprKind::Binary {
            op: BinOp::Sub,
            lhs,
            rhs,
        } = ast.expr(value).kind
        else {
            panic!()
        };
        assert!(matches!(ast.expr(rhs).kind, ExprKind::Num(n) if n == -4.0));
        let ExprKind::Binary {
            op: BinOp::Add,
            rhs: mul,
            ..
        } = ast.expr(lhs).kind
        else {
            panic!()
        };
        let ExprKind::Binary {
            op: BinOp::Mul,
            rhs: pow,
            ..
        } = ast.expr(mul).kind
        else {
            panic!()
        };
        let ExprKind::Binary {
            op: BinOp::Pow,
            rhs: pow2,
            ..
        } = ast.expr(pow).kind
        else {
            panic!()
        };
        assert!(matches!(
            ast.expr(pow2).kind,
            ExprKind::Binary { op: BinOp::Pow, .. }
        ));
    }

    #[test]
    fn statements() {
        ok(r#"
            rule {
                let x = [1, 2, 3];
                x[0] += 1;
                for i in 0..10 step 2 { if i == 3 { continue; } else if i > 5 { break; } else { wait(); } }
                for p in all_players() { p.money = 0; }
                for i in 0..10 step n {}
                while true { loop { return; } }
                let y = if x[0] > 1 { 2 } else { 3 };
                let ps = all_players().filter(|p| p.is_alive());
                big_message(visible_to: all_players(), header: format!("Hi {}", y));
                match y { 1 | 2 => wait(1), _ => { wait(2); } }
                Hero::Ana;
            }
        "#);
    }

    #[test]
    fn recovers_and_reports() {
        let (ast, _, d) = parse("rule { let = 5; wait(1); }\nfn ok() { }\nglobal ;\nconst Y = 2;");
        assert!(d.error_count() >= 2, "{:#?}", d.list);
        // `fn ok` and `const Y` still parsed
        assert!(ast.items.iter().any(|i| matches!(i.kind, ItemKind::Fn(_))));
        assert!(
            ast.items
                .iter()
                .any(|i| matches!(i.kind, ItemKind::Const { .. }))
        );
    }

    #[test]
    fn chained_comparison_rejected() {
        let (_, _, d) = parse("const X = 1 < 2 < 3;");
        assert!(d.list.iter().any(|d| d.code == "E0105"));
    }

    #[test]
    fn deep_nesting_does_not_overflow() {
        let src = format!("const X = {}1{};", "(".repeat(100_000), ")".repeat(100_000));
        let (_, _, d) = parse(&src);
        assert!(d.list.iter().any(|d| d.code == "E0104"));
    }

    #[test]
    fn input_limits_are_errors_not_hangs() {
        let codes = |src: &str| -> Vec<&'static str> {
            let (_, _, d) = parse(src);
            d.list.iter().map(|x| x.code).collect()
        };
        let long = format!("const S = \"{}\";", "x".repeat(MAX_STRING_CHARS + 1));
        assert_eq!(codes(&long), ["E0118"]);
        let fits = format!("const S = \"{}\";", "x".repeat(MAX_STRING_CHARS));
        assert!(codes(&fits).is_empty());
        let arr = format!("const A = [{}];", vec!["1"; MAX_LIST + 5].join(", "));
        assert_eq!(codes(&arr), ["E0118"]);
        let call = format!("const A = f({});", vec!["1"; MAX_LIST + 5].join(", "));
        assert_eq!(codes(&call), ["E0118"]);
        let name = format!("const {} = 1;", "n".repeat(MAX_NAME as usize + 1));
        assert_eq!(codes(&name), ["E0118"]);
    }

    #[test]
    fn closure_types_parse() {
        let (ast, i, d) = parse(
            "fn f(a: fn(Number) -> Bool, b: fn(Number, [Player]) -> Number, c: fn(), d: fn(Player)) {}",
        );
        assert!(d.list.is_empty(), "{:?}", d.list);
        let ItemKind::Fn(f) = &ast.items[0].kind else {
            panic!("a function");
        };
        let shape = |k: usize| match &f.params[k].ty.as_ref().unwrap().kind {
            TypeKind::Fn { params, ret } => (params.len(), ret.is_some()),
            other => panic!("not a closure type: {other:?}"),
        };
        assert_eq!(shape(0), (1, true));
        assert_eq!(shape(1), (2, true));
        assert_eq!(shape(2), (0, false));
        assert_eq!(shape(3), (1, false));
        let _ = i;
    }

    #[test]
    fn a_closure_type_needs_its_parentheses() {
        let (_, _, d) = parse("fn f(a: fn Number) {}");
        assert!(!d.list.is_empty());
    }

    #[test]
    fn a_closure_body_may_be_braced() {
        let (ast, _, d) = parse("const X = f(|a| { a + 1 }, |b| b);");
        assert!(d.list.is_empty(), "{:?}", d.list);
        let lambdas = ast
            .exprs
            .iter()
            .filter(|e| matches!(e.kind, ExprKind::Lambda { .. }))
            .count();
        assert_eq!(lambdas, 2);
    }

    #[test]
    fn doc_comments_attach() {
        let (ast, _, _) = parse("/// Hello\n/// world\nrule \"x\" {}");
        assert_eq!(ast.items[0].doc.as_deref(), Some("Hello\nworld"));
    }

    /// The first fix of the first E0100 in `src`, and whether it is certain.
    fn semicolon_fix(src: &str) -> Option<bool> {
        let (_, _, d) = parse(src);
        let e = d.list.iter().find(|d| d.code == "E0100")?;
        Some(e.fixes.first()?.certain)
    }

    #[test]
    fn a_missing_semicolon_is_certain_only_where_something_new_begins() {
        let rule = |body: &str| format!("rule \"R\" {{\n{body}\n}}\n");
        // The next statement is on its own line.
        assert_eq!(
            semicolon_fix(&rule("    wait(1)\n    wait(2);")),
            Some(true)
        );
        // The next token is a statement keyword, on the same line.
        assert_eq!(semicolon_fix(&rule("    wait(1) let a = 1;")), Some(true));
        // Another operand: an operator is as likely missing as the `;`.
        assert_eq!(semicolon_fix(&rule("    let a = 1 2;")), Some(false));
        assert_eq!(semicolon_fix(&rule("    wait(1) wait(2);")), Some(false));
        // A line that continues the statement before it is not a new one.
        for rest in ["else { return; }", ", 2;", "=> 2;"] {
            let src = rule(&format!("    let a = 1\n    {rest}"));
            assert_eq!(semicolon_fix(&src), Some(false), "{src}");
        }
        // A name on its own line is.
        assert_eq!(
            semicolon_fix(&rule("    let a = 1\n    a = 2;")),
            Some(true)
        );
    }
}
