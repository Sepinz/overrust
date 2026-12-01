//! Parser for Workshop text: the format the game copies to the clipboard,
//! and the format [`crate::emit`] writes.
//!
//! The result is the same IR the compiler produces, so a parsed program can
//! be counted, re-emitted (round-trip tests), simulated and decompiled.
//!
//! Workshop names contain spaces and punctuation (`All Players`, `D.Va`,
//! `Soldier: 76`, `Create In-World Text`), so the lexer produces single words
//! and the parser joins neighbouring words while the result is still the
//! beginning of a name the catalog knows. Both infix (`Global.a + 1`) and
//! function-call (`Add(Global Variable(a), 1)`) forms are read.
//!
//! Operator precedence, loosest first: `? :`, `||`, `&&`, comparisons,
//! `+ -`, `* / %`, `^`, `!`, then `.var` and `[index]`. [`crate::emit`]
//! parenthesises every nested operator, so its output does not depend on
//! this order; text written by the game itself may (not yet checked).

use crate::build::Builder;
use crate::ir::*;
use overrust_catalog::{BaseTy, Catalog, Param, Tags, Ty, catalog};
use overrust_syntax::{Diagnostic, Diagnostics, FxHashMap, Span};
use std::collections::HashSet;
use std::sync::OnceLock;

/// Parses Workshop text whose first byte has global offset `base`.
/// Errors go to `diags`; the program returned holds whatever parsed.
pub fn parse_workshop(src: &str, base: u32, diags: &mut Diagnostics) -> Program {
    let src_trim = src.strip_prefix('\u{feff}').unwrap_or(src);
    let skip = (src.len() - src_trim.len()) as u32;
    let mut p = Parser {
        lx: Lexer::new(src_trim, base + skip),
        b: Builder::new(),
        cat: catalog(),
        diags,
        globals: Names::default(),
        players: Names::default(),
        subs: Names::default(),
        implicit_ends: false,
        errors: 0,
        nest: 0,
    };
    p.program();
    let mut prog = p.b.prog;
    prog.global_names = p.globals.into_slots();
    prog.player_names = p.players.into_slots();
    prog.subroutine_names = p.subs.into_slots();
    prog.omit_trailing_end = p.implicit_ends;
    prog
}

// ------------------------------------------------------------------- lexer

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum T {
    Word,
    Num,
    Str,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,
    Comma,
    Semi,
    Colon,
    Dot,
    Question,
    Not,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Caret,
    AndAnd,
    OrOr,
    Assign,
    EqEq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    CaretEq,
    Bad,
    Eof,
}

#[derive(Clone, Copy, Debug)]
struct Tok {
    t: T,
    lo: u32,
    hi: u32,
}

struct Lexer<'a> {
    src: &'a str,
    base: u32,
    toks: Vec<Tok>,
    pos: usize,
}

fn is_word_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '\''
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str, base: u32) -> Self {
        Lexer {
            src,
            base,
            toks: lex(src),
            pos: 0,
        }
    }
}

fn lex(src: &str) -> Vec<Tok> {
    let b = src.as_bytes();
    let n = b.len();
    let mut out = Vec::with_capacity(n / 4 + 1);
    let mut i = 0;
    while i < n {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Comments are not part of the format, but other tools write them.
        if c == b'/' && i + 1 < n && b[i + 1] == b'/' {
            // A lone `\r` ends the line too (classic Mac line ends).
            while i < n && b[i] != b'\n' && b[i] != b'\r' {
                i += 1;
            }
            continue;
        }
        if c == b'/' && i + 1 < n && b[i + 1] == b'*' {
            i += 2;
            while i + 1 < n && !(b[i] == b'*' && b[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(n);
            continue;
        }
        let start = i;
        let ch = src[i..].chars().next().unwrap_or(' ');
        let t = if is_word_start(ch) {
            for c in src[i..].chars() {
                if !is_word_char(c) {
                    break;
                }
                i += c.len_utf8();
            }
            T::Word
        } else if c.is_ascii_digit() || (c == b'.' && i + 1 < n && b[i + 1].is_ascii_digit()) {
            while i < n && b[i].is_ascii_digit() {
                i += 1;
            }
            if i + 1 < n && b[i] == b'.' && b[i + 1].is_ascii_digit() {
                i += 1;
                while i < n && b[i].is_ascii_digit() {
                    i += 1;
                }
            }
            if i < n && (b[i] == b'e' || b[i] == b'E') {
                let mut j = i + 1;
                if j < n && (b[j] == b'+' || b[j] == b'-') {
                    j += 1;
                }
                if j < n && b[j].is_ascii_digit() {
                    while j < n && b[j].is_ascii_digit() {
                        j += 1;
                    }
                    i = j;
                }
            }
            T::Num
        } else if c == b'"' {
            i += 1;
            while i < n && b[i] != b'"' {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i = (i + 1).min(n);
            T::Str
        } else {
            let two = if i + 1 < n { b[i + 1] } else { 0 };
            let (t, len) = match (c, two) {
                (b'(', _) => (T::LParen, 1),
                (b')', _) => (T::RParen, 1),
                (b'{', _) => (T::LBrace, 1),
                (b'}', _) => (T::RBrace, 1),
                (b'[', _) => (T::LBracket, 1),
                (b']', _) => (T::RBracket, 1),
                (b',', _) => (T::Comma, 1),
                (b';', _) => (T::Semi, 1),
                (b':', _) => (T::Colon, 1),
                (b'.', _) => (T::Dot, 1),
                (b'?', _) => (T::Question, 1),
                (b'!', b'=') => (T::Ne, 2),
                (b'!', _) => (T::Not, 1),
                (b'+', b'=') => (T::PlusEq, 2),
                (b'+', _) => (T::Plus, 1),
                (b'-', b'=') => (T::MinusEq, 2),
                (b'-', _) => (T::Minus, 1),
                (b'*', b'=') => (T::StarEq, 2),
                (b'*', _) => (T::Star, 1),
                (b'/', b'=') => (T::SlashEq, 2),
                (b'/', _) => (T::Slash, 1),
                (b'%', b'=') => (T::PercentEq, 2),
                (b'%', _) => (T::Percent, 1),
                (b'^', b'=') => (T::CaretEq, 2),
                (b'^', _) => (T::Caret, 1),
                (b'&', b'&') => (T::AndAnd, 2),
                (b'|', b'|') => (T::OrOr, 2),
                (b'=', b'=') => (T::EqEq, 2),
                (b'=', _) => (T::Assign, 1),
                (b'<', b'=') => (T::Le, 2),
                (b'<', _) => (T::Lt, 1),
                (b'>', b'=') => (T::Ge, 2),
                (b'>', _) => (T::Gt, 1),
                _ => (T::Bad, ch.len_utf8()),
            };
            i += len;
            t
        };
        out.push(Tok {
            t,
            lo: start as u32,
            hi: i as u32,
        });
    }
    out.push(Tok {
        t: T::Eof,
        lo: n as u32,
        hi: n as u32,
    });
    out
}

/// Every name the catalog knows, and every prefix of one that ends at a
/// word boundary, for joining words into names. Both are matched ignoring
/// case: other tools write `Visible To And String` for the game's
/// `Visible To and String`.
struct NameSet {
    full: HashSet<&'static str>,
    /// Lowercased name to the catalog's spelling.
    folded: FxHashMap<String, &'static str>,
    /// Lowercased prefixes.
    prefixes: HashSet<String>,
}

fn names() -> &'static NameSet {
    static N: OnceLock<NameSet> = OnceLock::new();
    N.get_or_init(|| {
        let c = catalog();
        let mut full = HashSet::new();
        let all = c
            .actions
            .iter()
            .chain(c.values.iter())
            .map(|f| f.wname)
            .chain(
                c.enums
                    .iter()
                    .flat_map(|e| e.variants.iter().map(|v| v.wname)),
            );
        for n in all {
            full.insert(n);
        }
        let mut prefixes = HashSet::new();
        let mut folded = FxHashMap::default();
        for &n in &full {
            let low = n.to_lowercase();
            for (i, ch) in low.char_indices() {
                if matches!(ch, ' ' | '-' | ':' | '.') && i > 0 {
                    prefixes.insert(low[..i].to_string());
                }
            }
            prefixes.insert(low.clone());
            folded.entry(low).or_insert(n);
        }
        NameSet {
            full,
            folded,
            prefixes,
        }
    })
}

impl NameSet {
    fn is_name(&self, s: &str) -> bool {
        self.full.contains(s) || self.folded.contains_key(&s.to_lowercase())
    }
}

// ------------------------------------------------------------------ parser

/// Variable or subroutine names by slot.
#[derive(Default)]
struct Names {
    by_name: FxHashMap<String, u16>,
    slots: Vec<Option<String>>,
}

impl Names {
    fn declare(&mut self, idx: u16, name: &str) {
        // An out-of-range slot (already reported).
        if idx >= 128 {
            return;
        }
        let i = idx as usize;
        if self.slots.len() <= i {
            self.slots.resize(i + 1, None);
        }
        self.slots[i] = Some(name.to_string());
        self.by_name.insert(name.to_string(), idx);
    }

    /// The slot of `name`, declaring it in the first free slot if unknown.
    fn get_or_add(&mut self, name: &str) -> (u16, bool) {
        if let Some(&i) = self.by_name.get(name) {
            return (i, false);
        }
        let i = self
            .slots
            .iter()
            .position(Option::is_none)
            .unwrap_or(self.slots.len()) as u16;
        self.declare(i, name);
        (i, true)
    }

    fn into_slots(self) -> Vec<Option<String>> {
        self.slots
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Global,
    Player,
    Sub,
}

/// An open `If`, `While` or `For` whose `End` has not been read.
enum Open {
    If {
        cond: ExprId,
        then: Option<Vec<Stmt>>,
        elifs: Vec<(ExprId, Vec<Stmt>)>,
        /// Condition of the `Else If` being read.
        elif: Option<ExprId>,
        in_else: bool,
    },
    While(ExprId),
    /// After an `Else` or `Else If` with no `If` open: the game is assumed
    /// to jump over it to its `End` (in-game check), so nothing up to that
    /// `End` runs and nothing is kept.
    Dead,
    For {
        player: Option<ExprId>,
        var: VarIdx,
        start: ExprId,
        stop: ExprId,
        step: ExprId,
    },
}

const MAX_ERRORS: u32 = 50;
const MAX_DEPTH: u32 = 200;

struct Parser<'a, 'd> {
    lx: Lexer<'a>,
    b: Builder,
    cat: &'static Catalog,
    diags: &'d mut Diagnostics,
    globals: Names,
    players: Names,
    subs: Names,
    /// A rule's blocks were closed by its end rather than by `End`.
    implicit_ends: bool,
    errors: u32,
    /// Calls being read inside one another (bounds recursion).
    nest: u32,
}

/// An error already reported; the caller skips to a recovery point.
struct Fail;

type R<T> = Result<T, Fail>;

impl<'a, 'd> Parser<'a, 'd> {
    // ------------------------------------------------------------ helpers

    fn tok(&self) -> Tok {
        self.lx.toks[self.lx.pos]
    }
    fn peek(&self) -> T {
        self.tok().t
    }
    fn peek_at(&self, k: usize) -> Tok {
        let i = (self.lx.pos + k).min(self.lx.toks.len() - 1);
        self.lx.toks[i]
    }
    fn bump(&mut self) -> Tok {
        let t = self.tok();
        if t.t != T::Eof {
            self.lx.pos += 1;
        }
        t
    }
    fn eat(&mut self, t: T) -> bool {
        if self.peek() == t {
            self.bump();
            true
        } else {
            false
        }
    }
    fn text(&self, t: Tok) -> &'a str {
        &self.lx.src[t.lo as usize..t.hi as usize]
    }
    fn span(&self, t: Tok) -> Span {
        Span::new(self.lx.base + t.lo, self.lx.base + t.hi)
    }
    fn gap(&self, a: Tok, b: Tok) -> &'a str {
        &self.lx.src[a.hi as usize..b.lo as usize]
    }

    fn error_at(&mut self, sp: Span, msg: impl Into<String>) -> Fail {
        self.errors += 1;
        if self.errors <= MAX_ERRORS {
            self.diags.push(Diagnostic::error("E0700", msg, sp));
        } else if self.errors == MAX_ERRORS + 1 {
            self.diags.push(Diagnostic::error(
                "E0700",
                "too many errors in Workshop text; stopped reporting",
                sp,
            ));
        }
        Fail
    }

    fn error(&mut self, msg: impl Into<String>) -> Fail {
        let sp = self.span(self.tok());
        self.error_at(sp, msg)
    }

    fn expect(&mut self, t: T, what: &str) -> R<Tok> {
        if self.peek() == t {
            Ok(self.bump())
        } else {
            let found = self.describe(self.tok());
            Err(self.error(format!("expected {what}, found {found}")))
        }
    }

    fn describe(&self, t: Tok) -> String {
        match t.t {
            T::Eof => "end of text".into(),
            _ => format!("`{}`", self.text(t)),
        }
    }

    /// Skips past the next `;` (or to a closing brace) at this depth.
    fn recover_stmt(&mut self) {
        let mut depth = 0i32;
        loop {
            match self.peek() {
                T::Eof => return,
                T::LParen | T::LBracket | T::LBrace => depth += 1,
                T::RParen | T::RBracket => depth -= 1,
                T::RBrace => {
                    if depth <= 0 {
                        return;
                    }
                    depth -= 1;
                }
                T::Semi if depth <= 0 => {
                    self.bump();
                    return;
                }
                _ => {}
            }
            self.bump();
        }
    }

    /// Skips a balanced `{ ... }` block (the current token is `{`).
    fn skip_block(&mut self) -> Option<Tok> {
        let mut depth = 0i32;
        loop {
            let t = self.bump();
            match t.t {
                T::LBrace => depth += 1,
                T::RBrace => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(t);
                    }
                }
                T::Eof => return None,
                _ => {}
            }
        }
    }

    /// Reads a name: words joined by single spaces, `-`, `.` or `: ` while
    /// the result is a known name or the start of one. A lone word (a
    /// variable name, say) is always accepted.
    fn name(&mut self) -> R<(String, Span)> {
        let first = self.expect(T::Word, "a name")?;
        let set = names();
        let mut text = self.text(first).to_string();
        let mut last = first;
        // The longest complete name seen, to fall back to.
        let mut best = (text.clone(), self.lx.pos, first);
        loop {
            let next = self.peek_at(0);
            let gap = self.gap(last, next);
            let (sep, piece_at) = match (gap, next.t) {
                (" ", T::Word | T::Num) => (" ", 0),
                ("", T::Minus | T::Dot) => (if next.t == T::Minus { "-" } else { "." }, 1),
                ("", T::Colon) => (": ", 1),
                _ => break,
            };
            let piece = self.peek_at(piece_at);
            if !matches!(piece.t, T::Word | T::Num) {
                break;
            }
            let ok_gap = if piece_at == 0 {
                true
            } else {
                let g = self.gap(next, piece);
                if sep == ": " { g == " " } else { g.is_empty() }
            };
            if !ok_gap {
                break;
            }
            let cand = format!("{text}{sep}{}", self.text(piece));
            if !set.prefixes.contains(&cand.to_lowercase()) {
                break;
            }
            self.lx.pos += piece_at + 1;
            text = cand;
            last = piece;
            if set.is_name(&text) {
                best = (text.clone(), self.lx.pos, piece);
            }
        }
        if !set.is_name(&text) && best.0.len() < text.len() {
            // Went past the end of the longest name: step back to it.
            self.lx.pos = best.1;
            text = best.0;
            last = best.2;
        }
        let sp = Span::new(self.span(first).lo, self.span(last).hi);
        if !set.full.contains(text.as_str())
            && let Some(&canon) = set.folded.get(&text.to_lowercase())
        {
            text = canon.to_string();
        }
        Ok((text, sp))
    }

    fn string_lit(&mut self) -> R<String> {
        let t = self.expect(T::Str, "a string")?;
        Ok(unescape(self.text(t)))
    }

    // ------------------------------------------------------------ program

    fn program(&mut self) {
        while self.peek() != T::Eof {
            let start = self.lx.pos;
            if self.top_item().is_err() {
                self.recover_top();
            }
            if self.lx.pos == start {
                self.bump();
            }
        }
    }

    /// Skips to the next `rule`, `disabled rule` or block keyword.
    fn recover_top(&mut self) {
        while self.peek() != T::Eof {
            let t = self.tok();
            if t.t == T::Word
                && matches!(
                    self.text(t),
                    "rule" | "disabled" | "variables" | "subroutines" | "settings"
                )
                && self.at_line_start(t)
            {
                return;
            }
            if t.t == T::LBrace {
                self.skip_block();
            } else {
                self.bump();
            }
        }
    }

    fn at_line_start(&self, t: Tok) -> bool {
        let before = &self.lx.src[..t.lo as usize];
        before
            .rsplit('\n')
            .next()
            .is_some_and(|l| l.trim().is_empty())
    }

    fn top_item(&mut self) -> R<()> {
        let t = self.tok();
        match (t.t, self.text(t)) {
            (T::Word, "settings") => {
                self.bump();
                let open = self.tok();
                if open.t != T::LBrace {
                    return Err(self.error("expected `{` after `settings`"));
                }
                let Some(close) = self.skip_block() else {
                    return Err(self.error_at(self.span(open), "unclosed `settings` block"));
                };
                let raw = &self.lx.src[open.lo as usize..close.hi as usize];
                if self.b.prog.settings.is_some() {
                    return Err(self.error_at(self.span(t), "a second `settings` block"));
                }
                self.b.prog.settings = Some(raw.to_string());
                Ok(())
            }
            (T::Word, "variables") => {
                self.bump();
                self.variables()
            }
            (T::Word, "subroutines") => {
                self.bump();
                self.expect(T::LBrace, "`{`")?;
                while self.peek() == T::Num {
                    let (idx, name) = self.slot()?;
                    self.subs.declare(idx, &name);
                }
                self.expect(T::RBrace, "`}`")?;
                Ok(())
            }
            (T::Word, "rule") => {
                self.bump();
                self.rule(false)
            }
            (T::Word, "disabled") if self.text(self.peek_at(1)) == "rule" => {
                self.bump();
                self.bump();
                self.rule(true)
            }
            _ => {
                let found = self.describe(t);
                Err(self.error(format!(
                    "expected `rule`, `variables`, `subroutines` or `settings`, found {found}"
                )))
            }
        }
    }

    /// `N: name`
    fn slot(&mut self) -> R<(u16, String)> {
        let n = self.expect(T::Num, "a slot number")?;
        let idx = match self.text(n).parse::<u16>() {
            Ok(i) if i < 128 => i,
            _ => {
                // Reported, but read on: the names that follow still matter.
                let _ = self.error_at(self.span(n), "slot numbers go from 0 to 127");
                u16::MAX
            }
        };
        self.expect(T::Colon, "`:`")?;
        let w = self.expect(T::Word, "a name")?;
        Ok((idx, self.text(w).to_string()))
    }

    fn variables(&mut self) -> R<()> {
        self.expect(T::LBrace, "`{`")?;
        loop {
            let t = self.tok();
            let scope = match (t.t, self.text(t)) {
                (T::Word, "global") => Scope::Global,
                (T::Word, "player") => Scope::Player,
                (T::RBrace, _) => break,
                _ => {
                    let found = self.describe(t);
                    return Err(
                        self.error(format!("expected `global:` or `player:`, found {found}"))
                    );
                }
            };
            self.bump();
            self.expect(T::Colon, "`:`")?;
            while self.peek() == T::Num {
                let (idx, name) = self.slot()?;
                match scope {
                    Scope::Global => self.globals.declare(idx, &name),
                    _ => self.players.declare(idx, &name),
                }
            }
        }
        self.expect(T::RBrace, "`}`")?;
        Ok(())
    }

    fn rule(&mut self, disabled: bool) -> R<()> {
        self.expect(T::LParen, "`(`")?;
        let name = self.string_lit()?;
        self.expect(T::RParen, "`)`")?;
        self.expect(T::LBrace, "`{`")?;
        let event = self.event()?;
        let mut conditions = Vec::new();
        let mut actions = Vec::new();
        loop {
            let t = self.tok();
            match (t.t, self.text(t)) {
                (T::Word, "conditions") => {
                    self.bump();
                    self.expect(T::LBrace, "`{`")?;
                    self.conditions(&mut conditions);
                    self.expect(T::RBrace, "`}`")?;
                }
                (T::Word, "actions") => {
                    self.bump();
                    self.expect(T::LBrace, "`{`")?;
                    actions = self.actions();
                    self.expect(T::RBrace, "`}`")?;
                }
                (T::RBrace, _) => {
                    self.bump();
                    break;
                }
                _ => {
                    let found = self.describe(t);
                    return Err(self.error(format!(
                        "expected `conditions`, `actions` or `}}`, found {found}"
                    )));
                }
            }
        }
        self.b.prog.rules.push(Rule {
            name,
            event,
            conditions,
            actions,
            disabled,
            origin: None,
        });
        Ok(())
    }

    /// `event { Ongoing - Each Player; All; All; }`: the event name, then
    /// for player events the team and player filters, as written.
    fn event(&mut self) -> R<EventHeader> {
        let kw = self.expect(T::Word, "`event`")?;
        if self.text(kw) != "event" {
            return Err(self.error_at(self.span(kw), "expected `event`"));
        }
        if self.peek() != T::LBrace {
            return Err(self.error("expected `{`"));
        }
        let open = self.tok();
        let Some(close) = self.skip_block() else {
            return Err(self.error_at(self.span(open), "unclosed `event` block"));
        };
        let raw = &self.lx.src[open.hi as usize..close.lo as usize];
        let parts: Vec<&str> = raw
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        let sp = Span::new(self.span(open).lo, self.span(close).hi);
        let Some(&first) = parts.first() else {
            return Err(self.error_at(sp, "the event block is empty"));
        };
        if first.eq_ignore_ascii_case("Subroutine") {
            let Some(&name) = parts.get(1) else {
                return Err(self.error_at(sp, "a subroutine rule needs the subroutine's name"));
            };
            let (idx, _) = self.subs.get_or_add(name);
            return Ok(EventHeader::Subroutine(SubIdx(idx as u8)));
        }
        let Some(ev) = self.cat.event_by_wname(first) else {
            return Err(self.error_at(sp, format!("unknown event `{first}`")));
        };
        if !self.cat.event(ev).player {
            return Ok(EventHeader::Global(ev));
        }
        Ok(EventHeader::Player {
            event: ev,
            team: parts.get(1).copied().unwrap_or("All").into(),
            player: parts.get(2).copied().unwrap_or("All").into(),
        })
    }

    fn conditions(&mut self, out: &mut Vec<ExprId>) {
        while !matches!(self.peek(), T::RBrace | T::Eof) {
            let start = self.lx.pos;
            // A comment: a string on its own before the condition.
            if self.peek() == T::Str && self.peek_at(1).t != T::Semi {
                self.bump();
                continue;
            }
            let disabled = self.text(self.tok()) == "disabled" && self.peek_at(1).t != T::Dot;
            if disabled {
                self.bump();
            }
            match self
                .expr(None)
                .and_then(|e| self.expect(T::Semi, "`;`").map(|_| e))
            {
                Ok(e) if disabled => {
                    // The IR has no disabled conditions; one that does not
                    // apply is the same as none.
                    let sp = self.span(self.lx.toks[start]);
                    self.diags.push(Diagnostic::warning(
                        "W0700",
                        "a disabled condition is dropped",
                        sp,
                    ));
                    let _ = e;
                }
                Ok(e) => out.push(e),
                Err(Fail) => self.recover_stmt(),
            }
            if self.lx.pos == start {
                self.bump();
            }
        }
    }

    // ------------------------------------------------------------ actions

    fn actions(&mut self) -> Vec<Stmt> {
        let mut blocks: Vec<Vec<Stmt>> = vec![Vec::new()];
        let mut open: Vec<(Open, Span)> = Vec::new();
        while !matches!(self.peek(), T::RBrace | T::Eof) {
            let start = self.lx.pos;
            if self.action(&mut blocks, &mut open).is_err() {
                self.recover_stmt();
            }
            if self.lx.pos == start {
                self.bump();
            }
        }
        // Blocks still open close with the rule (check A7 verified this for
        // `If`; for loops it is unverified, so warn).
        while let Some((o, sp)) = open.pop() {
            if matches!(o, Open::While(_) | Open::For { .. }) {
                self.diags.push(Diagnostic::warning(
                    "W0701",
                    "a loop without `End` (closed by the end of the rule)",
                    sp,
                ));
            }
            self.implicit_ends |= !matches!(o, Open::Dead);
            let body = blocks.pop().unwrap_or_default();
            if let Some(s) = close(o, body, self.b.prog.origin(sp, Src::NONE)) {
                blocks.last_mut().expect("outer block").push(s);
            }
        }
        blocks.pop().unwrap_or_default()
    }

    fn action(&mut self, blocks: &mut Vec<Vec<Stmt>>, open: &mut Vec<(Open, Span)>) -> R<()> {
        let comment = if self.peek() == T::Str && self.peek_at(1).t != T::Semi {
            Some(self.string_lit()?)
        } else {
            None
        };
        // The action's own position, after its comment: a source map maps
        // the action's line, not the comment's.
        let at = self.span(self.tok());
        let at = self.b.prog.origin(at, Src::NONE);
        let disabled = self.text(self.tok()) == "disabled" && self.peek_at(1).t == T::Word;
        if disabled {
            self.bump();
        }
        let start_tok = self.tok();
        let start_sp = self.span(start_tok);
        let stmt = self.action_body()?;
        self.expect(T::Semi, "`;`")?;
        let sp = self.span(start_tok);
        let sp = Span::new(start_sp.lo, sp.hi);
        let sp_ = self.special();
        match stmt {
            Stmt::Action { id, ref args, .. } if !disabled && id == sp_.r#if => {
                open.push((
                    Open::If {
                        cond: args[0],
                        then: None,
                        elifs: Vec::new(),
                        elif: None,
                        in_else: false,
                    },
                    sp,
                ));
                blocks.push(Vec::new());
            }
            Stmt::Action { id, ref args, .. }
                if !disabled && (id == sp_.else_if || id == sp_.r#else) =>
            {
                let Some((
                    Open::If {
                        then,
                        elifs,
                        elif,
                        in_else,
                        ..
                    },
                    _,
                )) = open.last_mut()
                else {
                    if matches!(open.last(), Some((Open::Dead, _))) {
                        return Ok(());
                    }
                    // OverPy writes one for an `elif` with no `if` before it.
                    self.diags.push(Diagnostic::warning(
                        "W0705",
                        "`Else` without `If`: assumed to jump to its `End`, so nothing up to \
                         that `End` runs",
                        sp,
                    ));
                    open.push((Open::Dead, sp));
                    blocks.push(Vec::new());
                    return Ok(());
                };
                if *in_else {
                    if id == sp_.r#else {
                        // Another `Else` jumps to the `End`, as one in the
                        // first branch would; OverPy's `switch` writes
                        // them to end its cases. Kept as a bare action.
                        blocks.last_mut().expect("block").push(Stmt::Action {
                            id,
                            args: Box::new([]),
                            disabled: false,
                            comment: comment.map(Into::into),
                            src: at,
                        });
                        return Ok(());
                    }
                    return Err(self.error_at(sp, "`Else If` after `Else`"));
                }
                let body = blocks.pop().unwrap_or_default();
                match (then.is_none(), elif.take()) {
                    (true, _) => *then = Some(body),
                    (false, Some(c)) => elifs.push((c, body)),
                    (false, None) => unreachable!("an If's branches are set in order"),
                }
                if id == sp_.else_if {
                    *elif = Some(args[0]);
                } else {
                    *in_else = true;
                }
                blocks.push(Vec::new());
            }
            Stmt::Action { id, ref args, .. } if !disabled && id == sp_.r#while => {
                open.push((Open::While(args[0]), sp));
                blocks.push(Vec::new());
            }
            Stmt::Action { id, ref args, .. }
                if !disabled && (id == sp_.for_global_var || id == sp_.for_player_var) =>
            {
                let (player, rest) = if id == sp_.for_player_var {
                    (Some(args[0]), &args[1..])
                } else {
                    (None, &args[..])
                };
                let var = match self.b.get(rest[0]) {
                    Expr::VarRef(_, v) => *v,
                    _ => return Err(self.error_at(sp, "a `For` loop needs a variable name")),
                };
                open.push((
                    Open::For {
                        player,
                        var,
                        start: rest[1],
                        stop: rest[2],
                        step: rest[3],
                    },
                    sp,
                ));
                blocks.push(Vec::new());
            }
            Stmt::Action { id, .. } if !disabled && id == sp_.end => {
                let Some((o, opened)) = open.pop() else {
                    // The game writes these into its own exports (four
                    // snapshots of live modes, 2026-10-30) and keeps them.
                    self.diags.push(Diagnostic::warning(
                        "W0706",
                        "`End` without a block to close: dropped (assumed to do nothing)",
                        sp,
                    ));
                    return Ok(());
                };
                let body = blocks.pop().unwrap_or_default();
                if let Some(s) = close(o, body, self.b.prog.origin(opened, Src::NONE)) {
                    blocks.last_mut().expect("outer block").push(s);
                }
            }
            Stmt::Action { id, args, .. } => {
                blocks.last_mut().expect("block").push(Stmt::Action {
                    id,
                    args,
                    disabled,
                    comment: comment.map(Into::into),
                    src: at,
                });
            }
            other => blocks.last_mut().expect("block").push(other),
        }
        if open.len() > MAX_DEPTH as usize {
            open.pop();
            blocks.pop();
            return Err(self.error_at(sp, "blocks nested too deeply"));
        }
        Ok(())
    }

    fn special(&self) -> &'static crate::special::Special {
        self.b.sp
    }

    /// An action call, or an assignment written infix (`Global.a += 1`).
    fn action_body(&mut self) -> R<Stmt> {
        let save = self.lx.pos;
        if self.peek() == T::Word {
            let (name, sp) = self.name()?;
            if let Some(id) = self.cat.action_by_wname(&name)
                && matches!(self.peek(), T::LParen | T::Semi)
            {
                let params = &self.cat.action(id).params;
                let args = if self.eat(T::LParen) {
                    self.args(params, Ctx::Action(id), sp)?
                } else {
                    self.defaults(params, 0, sp)?
                };
                return Ok(Stmt::Action {
                    id,
                    args: args.into(),
                    disabled: false,
                    comment: None,
                    src: Src::NONE,
                });
            }
            self.lx.pos = save;
        }
        self.assignment()
    }

    fn assignment(&mut self) -> R<Stmt> {
        let start = self.span(self.tok());
        let target = self.unary()?;
        let op = match self.peek() {
            T::Assign => None,
            T::PlusEq => Some("Add"),
            T::MinusEq => Some("Subtract"),
            T::StarEq => Some("Multiply"),
            T::SlashEq => Some("Divide"),
            T::PercentEq => Some("Modulo"),
            T::CaretEq => Some("RaiseToPower"),
            _ => {
                let found = self.describe(self.tok());
                return Err(self.error(format!("expected an action, found {found}")));
            }
        };
        self.bump();
        let value = self.expr(None)?;
        let sp = self.special();
        // `x[i] = v` writes an element.
        let (place, index) = match self.b.get(target).clone() {
            Expr::Value(v, a) if v == sp.value_in_array => (a[0], Some(a[1])),
            _ => (target, None),
        };
        let (player, var) = match self.b.get(place).clone() {
            Expr::Global(v) => (None, v),
            Expr::Player(p, v) => (Some(p), v),
            _ => return Err(self.error_at(start, "only a variable can be assigned to")),
        };
        let scope = if player.is_some() {
            VarScope::Player
        } else {
            VarScope::Global
        };
        let var_ref = self.b.add(Expr::VarRef(scope, var));
        let op_lit = op.map(|o| {
            let e = sp.operation;
            let v = self.cat.enum_(e).variant(o).expect("Operation variant");
            self.b.literal(e, v)
        });
        let (id, mut args) = match (player, index, op_lit) {
            (None, None, None) => (sp.set_global_var, vec![var_ref, value]),
            (None, Some(i), None) => (sp.set_global_var_at_index, vec![var_ref, i, value]),
            (None, None, Some(o)) => (sp.modify_global_var, vec![var_ref, o, value]),
            (None, Some(i), Some(o)) => (sp.modify_global_var_at_index, vec![var_ref, i, o, value]),
            (Some(p), None, None) => (sp.set_player_var, vec![p, var_ref, value]),
            (Some(p), Some(i), None) => (sp.set_player_var_at_index, vec![p, var_ref, i, value]),
            (Some(p), None, Some(o)) => (sp.modify_player_var, vec![p, var_ref, o, value]),
            (Some(p), Some(i), Some(o)) => {
                (sp.modify_player_var_at_index, vec![p, var_ref, i, o, value])
            }
        };
        args.shrink_to_fit();
        Ok(Stmt::Action {
            id,
            args: args.into(),
            disabled: false,
            comment: None,
            src: Src::NONE,
        })
    }

    // -------------------------------------------------------- expressions

    fn expr(&mut self, ty: Option<Ty>) -> R<ExprId> {
        self.ternary(ty, 0)
    }

    fn ternary(&mut self, ty: Option<Ty>, depth: u32) -> R<ExprId> {
        if depth + self.nest > MAX_DEPTH {
            return Err(self.error("expression nested too deeply"));
        }
        let c = self.binary(0, ty, depth)?;
        if !self.eat(T::Question) {
            return Ok(c);
        }
        let a = self.ternary(None, depth + 1)?;
        self.expect(T::Colon, "`:`")?;
        let b = self.ternary(None, depth + 1)?;
        let v = self.special().if_then_else;
        Ok(self.b.value(v, &[c, a, b]))
    }

    fn binop(&self) -> Option<(u8, BinKind)> {
        let sp = self.special();
        Some(match self.peek() {
            T::OrOr => (1, BinKind::Value(sp.or)),
            T::AndAnd => (2, BinKind::Value(sp.and)),
            T::EqEq => (3, BinKind::Cmp("==")),
            T::Ne => (3, BinKind::Cmp("!=")),
            T::Lt => (3, BinKind::Cmp("<")),
            T::Le => (3, BinKind::Cmp("<=")),
            T::Gt => (3, BinKind::Cmp(">")),
            T::Ge => (3, BinKind::Cmp(">=")),
            T::Plus => (4, BinKind::Value(sp.add)),
            T::Minus => (4, BinKind::Value(sp.subtract)),
            T::Star => (5, BinKind::Value(sp.multiply)),
            T::Slash => (5, BinKind::Value(sp.divide)),
            T::Percent => (5, BinKind::Value(sp.modulo)),
            T::Caret => (6, BinKind::Value(sp.raise_to_power)),
            _ => return None,
        })
    }

    /// Left-associative binary operators of at least `min` precedence
    /// (`^` is right-associative).
    fn binary(&mut self, min: u8, ty: Option<Ty>, depth: u32) -> R<ExprId> {
        let mut lhs = self.unary_ty(ty, depth)?;
        while let Some((prec, kind)) = self.binop() {
            if prec < min {
                break;
            }
            self.bump();
            let next = if prec == 6 { prec } else { prec + 1 };
            let rhs = self.binary(next, None, depth + 1)?;
            lhs = match kind {
                BinKind::Value(v) => self.b.binary(v, lhs, rhs),
                BinKind::Cmp(op) => self.compare(lhs, op, rhs),
            };
        }
        Ok(lhs)
    }

    fn compare(&mut self, l: ExprId, op: &str, r: ExprId) -> ExprId {
        let e = self.special().operator;
        let v = self
            .cat
            .enum_(e)
            .variant_by_wname(op)
            .expect("comparison operator");
        let lit = self.b.literal(e, v);
        let c = self.special().compare;
        self.b.value(c, &[l, lit, r])
    }

    fn unary(&mut self) -> R<ExprId> {
        self.unary_ty(None, 0)
    }

    fn unary_ty(&mut self, ty: Option<Ty>, depth: u32) -> R<ExprId> {
        if depth + self.nest > MAX_DEPTH {
            return Err(self.error("expression nested too deeply"));
        }
        match self.peek() {
            T::Not => {
                self.bump();
                let x = self.unary_ty(None, depth + 1)?;
                let v = self.special().not;
                Ok(self.b.value(v, &[x]))
            }
            T::Minus if self.peek_at(1).t == T::Num => {
                self.bump();
                let n = self.number()?;
                let e = self.b.num(-n);
                self.postfix(e, depth)
            }
            _ => {
                let e = self.primary(ty, depth)?;
                self.postfix(e, depth)
            }
        }
    }

    fn postfix(&mut self, mut e: ExprId, depth: u32) -> R<ExprId> {
        loop {
            match self.peek() {
                T::Dot => {
                    self.bump();
                    let w = self.expect(T::Word, "a player variable name")?;
                    let idx = self.var(Scope::Player, self.text(w), self.span(w));
                    e = self.b.add(Expr::Player(e, VarIdx(idx)));
                }
                T::LBracket => {
                    self.bump();
                    let i = self.ternary(None, depth + 1)?;
                    self.expect(T::RBracket, "`]`")?;
                    let v = self.special().value_in_array;
                    e = self.b.value(v, &[e, i]);
                }
                _ => return Ok(e),
            }
        }
    }

    fn number(&mut self) -> R<f64> {
        let t = self.expect(T::Num, "a number")?;
        match self.text(t).parse::<f64>() {
            Ok(n) if n.is_finite() => Ok(n),
            _ => Err(self.error_at(self.span(t), "invalid number")),
        }
    }

    fn var(&mut self, scope: Scope, name: &str, sp: Span) -> u16 {
        let names = match scope {
            Scope::Global => &mut self.globals,
            Scope::Player => &mut self.players,
            Scope::Sub => &mut self.subs,
        };
        let (idx, added) = names.get_or_add(name);
        if added {
            let what = match scope {
                Scope::Global => "global variable",
                Scope::Player => "player variable",
                Scope::Sub => "subroutine",
            };
            self.diags.push(Diagnostic::warning(
                "W0702",
                format!("{what} `{name}` is not declared; given slot {idx}"),
                sp,
            ));
        }
        idx
    }

    fn primary(&mut self, ty: Option<Ty>, depth: u32) -> R<ExprId> {
        let t = self.tok();
        match t.t {
            T::Num => {
                let n = self.number()?;
                Ok(self.b.num(n))
            }
            T::LParen => {
                self.bump();
                let e = self.ternary(ty, depth + 1)?;
                self.expect(T::RParen, "`)`")?;
                Ok(e)
            }
            T::Word if self.text(t) == "Global" && self.peek_at(1).t == T::Dot => {
                self.bump();
                self.bump();
                let w = self.expect(T::Word, "a global variable name")?;
                let idx = self.var(Scope::Global, self.text(w), self.span(w));
                Ok(self.b.add(Expr::Global(VarIdx(idx))))
            }
            T::Word => self.named(ty, depth),
            // A bare comparison operator: the `op` argument of `Compare`.
            T::EqEq | T::Ne | T::Lt | T::Le | T::Gt | T::Ge
                if ty.is_some_and(|t| t.base == BaseTy::Literal(self.special().operator)) =>
            {
                self.bump();
                let e = self.special().operator;
                let v = self
                    .cat
                    .enum_(e)
                    .variant_by_wname(self.text(t))
                    .expect("operator");
                Ok(self.b.literal(e, v))
            }
            _ => {
                let found = self.describe(t);
                Err(self.error(format!("expected a value, found {found}")))
            }
        }
    }

    /// A name in value position: an enum constant where one is expected, a
    /// team constant, or a value (with or without arguments).
    fn named(&mut self, ty: Option<Ty>, depth: u32) -> R<ExprId> {
        let (name, sp) = self.name()?;
        if let Some(Ty {
            base: BaseTy::Literal(e),
            ..
        }) = ty
        {
            return match self.cat.enum_(e).variant_by_wname(&name) {
                Some(v) => Ok(self.b.literal(e, v)),
                None => Err(self.error_at(
                    sp,
                    format!(
                        "`{name}` is not one of the {} constants",
                        self.cat.enum_(e).name
                    ),
                )),
            };
        }
        let Some(id) = self.cat.value_by_wname(&name) else {
            return self.bare_constant(&name, ty, sp);
        };
        let f = self.cat.value(id);
        let args = if self.eat(T::LParen) {
            if depth + self.nest > MAX_DEPTH {
                return Err(self.error("expression nested too deeply"));
            }
            self.args(&f.params, Ctx::Value(id), sp)?
        } else {
            self.defaults(&f.params, 0, sp)?
        };
        let s = self.special();
        // Variables read through the function form are the same nodes as
        // the infix form.
        if id == s.global_var
            && let Expr::VarRef(_, v) = self.b.get(args[0])
        {
            let v = *v;
            return Ok(self.b.add(Expr::Global(v)));
        }
        if id == s.player_var
            && let Expr::VarRef(_, v) = self.b.get(args[1])
        {
            let v = *v;
            return Ok(self.b.add(Expr::Player(args[0], v)));
        }
        Ok(self.b.value(id, &args))
    }

    /// A constant written without its value: `All Teams` (as the game
    /// writes teams), or `White` and `Interact` (as older exports wrote
    /// `Color(White)` and `Button(Interact)`). Read as the value holding
    /// it. Where the type expected is known, only the matching kind is
    /// tried, so `Assault` is a map or a mode as the place requires.
    fn bare_constant(&mut self, name: &str, ty: Option<Ty>, sp: Span) -> R<ExprId> {
        let s = self.special();
        let kinds = [
            (s.team, s.team_enum),
            (s.color, s.color_enum),
            (s.button, s.button_enum),
            (s.hero, s.hero_enum),
            (s.map, s.map_enum),
            (s.game_mode, s.game_mode_enum),
        ];
        let wanted = ty.filter(|t| t.depth == 0 && t.base != BaseTy::Any);
        for (i, (wrap, e)) in kinds.into_iter().enumerate() {
            if wanted.is_some_and(|t| self.cat.value(wrap).ret.base != t.base) {
                continue;
            }
            let Some(v) = self.cat.enum_(e).variant_by_wname(name) else {
                continue;
            };
            if i > 0 {
                self.diags.push(Diagnostic::warning(
                    "W0707",
                    format!(
                        "`{name}` without `{}(...)`, as older exports wrote it: read as `{}({name})`",
                        self.cat.value(wrap).wname,
                        self.cat.value(wrap).wname
                    ),
                    sp,
                ));
            }
            let lit = self.b.literal(e, v);
            return Ok(self.b.value(wrap, &[lit]));
        }
        Err(self.error_at(sp, format!("unknown value `{name}`")))
    }

    /// Arguments after `(` up to `)`, then defaults for any left out.
    fn args(&mut self, params: &[Param], ctx: Ctx, sp: Span) -> R<Vec<ExprId>> {
        if self.nest > MAX_DEPTH {
            return Err(self.error("calls nested too deeply"));
        }
        self.nest += 1;
        let r = self.args_inner(params, ctx, sp);
        self.nest -= 1;
        r
    }

    fn args_inner(&mut self, params: &[Param], ctx: Ctx, sp: Span) -> R<Vec<ExprId>> {
        let variadic = match ctx {
            Ctx::Value(v) => self.cat.value(v).tags.has(Tags::VARIADIC),
            Ctx::Action(_) => false,
        };
        let mut out = Vec::with_capacity(params.len());
        while self.peek() != T::RParen {
            let k = out.len();
            let Some(p) = params
                .get(k)
                .or(if variadic { params.last() } else { None })
            else {
                return Err(self.error(format!("too many arguments (at most {})", params.len())));
            };
            let e = self.arg(p, ctx, k)?;
            out.push(e);
            if !self.eat(T::Comma) {
                break;
            }
        }
        self.expect(T::RParen, "`)` or `,`")?;
        let k = out.len();
        out.extend(self.defaults(params, k, sp)?);
        Ok(out)
    }

    fn arg(&mut self, p: &Param, ctx: Ctx, k: usize) -> R<ExprId> {
        let s = self.special();
        // The format string of `Custom String`.
        // `String("...")`: the game's own strings, written quoted. Any
        // text is accepted: the list is the game's, and long.
        if k == 0
            && (ctx == Ctx::Value(s.custom_string)
                || ctx == Ctx::Value(s.string) && self.peek() == T::Str)
        {
            let t = self.expect(T::Str, "a string")?;
            let text = unescape(self.text(t));
            return Ok(self.b.text(&text));
        }
        if p.ty.base == BaseTy::Var {
            let w = self.expect(T::Word, "a variable name")?;
            let scope = var_scope(self.cat, ctx);
            let idx = self.var(scope, self.text(w), self.span(w));
            return Ok(match scope {
                Scope::Sub => self.b.add(Expr::SubRef(SubIdx(idx as u8))),
                Scope::Global => self.b.add(Expr::VarRef(VarScope::Global, VarIdx(idx))),
                Scope::Player => self.b.add(Expr::VarRef(VarScope::Player, VarIdx(idx))),
            });
        }
        self.expr(Some(p.ty))
    }

    /// Defaults of `params[from..]`, parsed from the catalog's text.
    fn defaults(&mut self, params: &[Param], from: usize, sp: Span) -> R<Vec<ExprId>> {
        let mut out = Vec::new();
        for p in params.iter().skip(from) {
            let Some(d) = p.default else {
                return Err(self.error_at(sp, format!("missing argument `{}`", p.name)));
            };
            out.push(self.default_value(d, p.ty, sp)?);
        }
        Ok(out)
    }

    fn default_value(&mut self, text: &'static str, ty: Ty, sp: Span) -> R<ExprId> {
        let outer = std::mem::replace(&mut self.lx, Lexer::new(text, 0));
        let before = self.diags.list.len();
        let r = self.expr(Some(ty));
        let at_end = self.peek() == T::Eof;
        self.lx = outer;
        // Errors in catalog text belong to the call that used it.
        for d in &mut self.diags.list[before..] {
            d.span = sp;
        }
        match r {
            Ok(e) if at_end => Ok(e),
            Ok(_) => Err(self.error_at(sp, format!("cannot read the catalog default `{text}`"))),
            Err(f) => Err(f),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ctx {
    Value(overrust_catalog::ValueId),
    Action(overrust_catalog::ActionId),
}

enum BinKind {
    Value(overrust_catalog::ValueId),
    Cmp(&'static str),
}

/// What a `Var` argument of `ctx` names.
fn var_scope(cat: &Catalog, ctx: Ctx) -> Scope {
    let ident = match ctx {
        Ctx::Value(v) => cat.value(v).ident,
        Ctx::Action(a) => cat.action(a).ident,
    };
    if ident.contains("player") {
        Scope::Player
    } else if ident == "call_subroutine" || ident == "start_rule" {
        Scope::Sub
    } else {
        Scope::Global
    }
}

fn close(o: Open, body: Vec<Stmt>, src: Src) -> Option<Stmt> {
    Some(match o {
        Open::If {
            cond,
            then,
            mut elifs,
            elif,
            in_else,
        } => {
            let (then, els) = match (then, elif, in_else) {
                (None, _, _) => (body, None),
                (Some(t), Some(c), _) => {
                    elifs.push((c, body));
                    (t, None)
                }
                (Some(t), None, true) => (t, Some(body)),
                (Some(t), None, false) => (t, None),
            };
            Stmt::If {
                cond,
                then,
                elifs,
                els,
                src,
            }
        }
        Open::While(cond) => Stmt::While { cond, body, src },
        Open::For {
            player,
            var,
            start,
            stop,
            step,
        } => Stmt::For {
            player,
            var,
            start,
            stop,
            step,
            body,
            src,
        },
        Open::Dead => return None,
    })
}

/// The text of a Workshop string literal (with its quotes).
fn unescape(lit: &str) -> String {
    let inner = lit.strip_prefix('"').unwrap_or(lit);
    let inner = inner.strip_suffix('"').unwrap_or(inner);
    let mut out = String::with_capacity(inner.len());
    let mut it = inner.chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(c) => out.push(c),
            None => out.push('\\'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emit::{EmitOptions, emit};

    fn parse(src: &str) -> (Program, Diagnostics) {
        let mut d = Diagnostics::new();
        let p = parse_workshop(src, 0, &mut d);
        (p, d)
    }

    /// Check E1 (2026-12-01): the game's editor counts 53 elements for an
    /// action holding twenty `Hero(Ana)`, one more for every second hero
    /// constant than for any other two-element value.
    #[test]
    fn hero_constants_count_as_the_editor_does() {
        let heroes = vec!["Hero(Ana)"; 20].join(", ");
        let src = format!(
            "variables {{ global: 0: a }}\nrule(\"E1\") {{ event {{ Ongoing - Global; }} actions {{ Global.a = Array({heroes}); }} }}\n"
        );
        let (p, d) = parse(&src);
        assert!(!d.has_errors(), "{:?}", d.list);
        assert_eq!(crate::count::count(&p).elements, 53);
        // Three in one action: one more; one per action: none.
        let src = "variables { global: 0: a }\nrule(\"r\") { event { Ongoing - Global; } actions { Global.a = Array(Hero(Ana), Hero(Mercy), Hero(Ana)); Global.a = Hero(Ana); } }\n";
        let (p, _) = parse(src);
        // The rule; `Set Global Variable` 1, its top-level `Array` of three
        // heroes 7, one for the second hero; then 1 and a top-level hero 1.
        assert_eq!(crate::count::count(&p).elements, 1 + (1 + 7 + 1) + (1 + 1));
    }

    #[track_caller]
    fn round_trip(src: &str) {
        let (p, d) = parse(src);
        assert!(!d.has_errors(), "{:?}", d.list);
        assert_eq!(emit(&p, EmitOptions::default()), src);
    }

    const HEAD: &str = "variables\n{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\n\tplayer:\n\t\t0: hp\n}\n\n";

    fn rule(actions: &str) -> String {
        format!(
            "{HEAD}rule(\"r\")\n{{\n\tevent\n\t{{\n\t\tOngoing - Global;\n\t}}\n\n\tactions\n\t{{\n{actions}\t}}\n}}\n"
        )
    }

    #[test]
    fn assignments_and_operators() {
        round_trip(&rule(
            "\t\tGlobal.a = (Global.b + 1) * (-2);\n\t\tEvent Player.hp += Global.a[0];\n\
             \t\tGlobal.b[2] ^= 3;\n\t\tGlobal.a = (Global.b == 1) ? (Global.a > 2) : (!(Global.b != 3));\n",
        ));
    }

    #[test]
    fn string_escapes() {
        // `\r` is a carriage return; a raw one is never written.
        round_trip(&rule(
            "\t\tGlobal.a = Custom String(\"a\\r\\nb\\\\c\\\"d\");\n",
        ));
        let (p, _) = parse(&rule("\t\tGlobal.a = Custom String(\"x\\ry\");\n"));
        assert!(
            p.exprs
                .iter()
                .any(|e| matches!(e, crate::ir::Expr::Text(t) if &**t == "x\ry")),
            "{:?}",
            p.exprs
        );
    }

    #[test]
    fn multi_word_and_punctuated_names() {
        round_trip(&rule(
            "\t\tGlobal.a = Hero(D.Va);\n\t\tGlobal.a = Hero(Soldier: 76);\n\
             \t\tGlobal.a = Hero(Wrecking Ball);\n\t\tDestroy All In-World Text;\n\
             \t\tGlobal.a = Count Of(All Players(Team 1));\n",
        ));
    }

    #[test]
    fn structured_blocks() {
        round_trip(&rule(
            "\t\tIf(Global.a == 1);\n\t\t\tGlobal.b = 1;\n\t\tElse If(Global.a == 2);\n\
             \t\t\tGlobal.b = 2;\n\t\tElse;\n\t\t\tGlobal.b = 3;\n\t\tEnd;\n\
             \t\tWhile(Global.a < 3);\n\t\t\tGlobal.a += 1;\n\t\tEnd;\n\
             \t\tFor Global Variable(b, 0, 3, 1);\n\t\t\tWait(0.016, Ignore Condition);\n\t\tEnd;\n",
        ));
    }

    #[test]
    fn names_are_read_in_any_case() {
        // The game accepts names in any case (check Q5).
        let (p, d) = parse(
            "variables { global: 0: a }\n\
             rule(\"r\") { event { ongoing - each player; All; All; }\n\
             actions { Global.a = absolute value(-3); } }\n",
        );
        assert!(!d.has_errors(), "{:?}", d.list);
        assert_eq!(p.rules.len(), 1);
    }

    #[test]
    fn a_rule_may_end_inside_an_if() {
        let src = rule("\t\tIf(Global.a == 1);\n\t\t\tGlobal.b = 1;\n");
        let (p, d) = parse(&src);
        assert!(!d.has_errors());
        assert!(p.omit_trailing_end);
        assert_eq!(emit(&p, EmitOptions::default()), src);
    }

    #[test]
    fn a_lone_else_drops_what_follows_up_to_its_end() {
        // OverPy writes one for an `elif` with no `if` before it.
        let (p, d) = parse(&rule(
            "\t\tGlobal.a = 1;\n\t\tElse If(Global.a == 2);\n\t\t\tGlobal.b = 2;\n\
             \t\tElse;\n\t\t\tGlobal.b = 3;\n\t\tEnd;\n\t\tGlobal.a = 3;\n\
             \t\tElse If(Global.a == 4);\n",
        ));
        assert!(!d.has_errors(), "{:?}", d.list);
        assert!(d.list.iter().any(|x| x.code == "W0705"));
        assert_eq!(
            emit(&p, EmitOptions::default()),
            rule("\t\tGlobal.a = 1;\n\t\tGlobal.a = 3;\n")
        );
    }

    #[test]
    fn function_form_reads_like_infix() {
        let (p, d) = parse(&rule(
            "\t\tSet Global Variable(a, Add(Global Variable(b), 1));\n\
             \t\tModify Player Variable(Event Player, hp, Add, Compare(Global.a, ==, 2));\n",
        ));
        assert!(!d.has_errors(), "{:?}", d.list);
        assert_eq!(
            emit(&p, EmitOptions::default()),
            rule("\t\tGlobal.a = Global.b + 1;\n\t\tEvent Player.hp += Global.a == 2;\n")
        );
    }

    #[test]
    fn missing_arguments_take_catalog_defaults() {
        let (p, d) = parse(&rule(
            "\t\tGlobal.a = All Players;\n\t\tGlobal.a = Custom String(\"x\");\n",
        ));
        assert!(!d.has_errors(), "{:?}", d.list);
        let out = emit(&p, EmitOptions::default());
        assert!(out.contains("All Players(All Teams)"), "{out}");
    }

    #[test]
    fn errors_are_reported_and_parsing_continues() {
        let (p, d) = parse(&rule("\t\tGlobal.a = Frobnicate(1);\n\t\tGlobal.b = 2;\n"));
        assert!(d.has_errors());
        let Stmt::Action { args, .. } = &p.rules[0].actions[0] else {
            panic!()
        };
        assert_eq!(args.len(), 2);
    }

    #[test]
    fn unbalanced_end_is_dropped_with_a_warning() {
        // The game writes these into its own exports.
        let (p, d) = parse(&rule("\t\tEnd;\n\t\tWait(1, Ignore Condition);\n"));
        assert!(!d.has_errors(), "{:?}", d.list);
        assert!(d.list.iter().any(|x| x.code == "W0706"));
        assert_eq!(p.rules[0].actions.len(), 1);
    }

    #[test]
    fn bare_constants_of_older_exports_are_read() {
        let (p, d) = parse(&rule(
            "\t\tCreate HUD Text(All Players(All Teams), Null, Null, Null, Left, 0, White, White, White, Visible To and String, Default Visibility);\n",
        ));
        assert!(!d.has_errors(), "{:?}", d.list);
        assert!(d.list.iter().any(|x| x.code == "W0707"));
        assert_eq!(p.rules[0].actions.len(), 1);
    }

    #[test]
    fn deep_nesting_is_an_error_not_a_crash() {
        let n = 100_000;
        let calls = format!(
            "Global.a = {}1{};\n",
            "Absolute Value(".repeat(n),
            ")".repeat(n)
        );
        let parens = format!("Global.a = {}1{};\n", "(".repeat(n), ")".repeat(n));
        let ifs = "If(True);\n".repeat(n);
        for body in [calls, parens, ifs] {
            let (_, d) = parse(&rule(&body));
            assert!(d.has_errors());
        }
    }

    #[test]
    fn garbage_does_not_panic() {
        for src in [
            "",
            "rule",
            "rule(\"",
            "rule(\"x\") { event { } }",
            "}}}{{{",
            "variables { global: 999: x }",
        ] {
            let _ = parse(src);
        }
    }
}
