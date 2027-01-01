//! Resource accounting: where a program's elements go, by source function
//! (`overrust stats --by-function`). Report only: it reads a finished
//! [`Compilation`] and changes nothing in it. (Where the variables go is
//! [`crate::alloc::VarSplit`], counted as the variables are allocated.)
//!
//! Every action of the compiled text has an origin: the source statement
//! it came from, and the calls that statement was inlined into
//! ([`crate::srcmap`]). A statement's elements are attributed
//!
//! * to the function (or rule) that holds the statement, as its *own*
//!   elements, and
//! * to every function and rule in the chain of calls, as part of their
//!   *total*.
//!
//! A rule's header and conditions are the rule's own. The statements that set
//! the globals' initial values have the origin of the global (one row, or the
//! function they call). A subroutine the size goal outlined has no source: it
//! is a row of its own, with the functions and rules that call it. What is
//! left is glue: code the compiler generated with no origin, and statements
//! from an item that is no function, rule or global. Own elements and glue
//! add up to the program's elements.
//!
//! The limit: a function whose body is one expression is inlined into the
//! expression that calls it, and an expression has no origin of its own,
//! so those elements are in the *caller's* statement. `calls` says how
//! often such a function was inlined; `docs/std-costs.md` says what one
//! call of each standard function costs.

use crate::Compilation;
use crate::srcmap::{LineIndex, SourceLines};
use overrust_syntax::{FxHashMap, SourceMap, Span};
use overrust_workshop::count::Counter;
use overrust_workshop::ir::{EventHeader, Expr, Src, Stmt};

/// One function of the program, as the lowering saw it.
#[derive(Clone, Debug)]
pub struct FnRow {
    /// Qualified: `std::timer::Countdown::start`, `heal`.
    pub name: String,
    /// `""` for the program's own, else the package (`std::timer`).
    pub package: String,
    /// The `fn` item (global offsets).
    pub span: Span,
    /// Calls lowered: inlined copies, or the call sites of a subroutine.
    pub calls: u32,
    /// A `#[subroutine]`: its body is emitted once.
    pub subroutine: bool,
}

/// What the compilation recorded for the accounting.
#[derive(Clone, Debug, Default)]
pub struct Data {
    pub fns: Vec<FnRow>,
    /// Subroutines the program declares.
    pub subroutines: u32,
    /// The items that declare a global or player variable.
    pub inits: Vec<Span>,
    /// The Workshop text, kept when the program is over the element limit
    /// (and so has no output), so that it can still be accounted.
    pub text: Option<String>,
}

/// What a row of the report is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An inlined function.
    Function,
    /// A `#[subroutine]` function.
    Subroutine,
    /// A rule: its header, conditions and own statements (every rule the
    /// item expands to).
    Rule,
    /// The initial values of the globals and players, which the first rule
    /// sets.
    Initialiser,
    /// A subroutine the size goal made of code several places had
    /// (`_outlineN`): its elements are its own, and `callers` says where it
    /// is called from.
    Outlined,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Function => "fn",
            Kind::Subroutine => "subroutine",
            Kind::Rule => "rule",
            Kind::Initialiser => "initialiser",
            Kind::Outlined => "outlined",
        }
    }
}

/// The elements of one function or rule.
#[derive(Clone, Debug)]
pub struct Row {
    pub name: String,
    pub kind: Kind,
    pub package: String,
    /// `file:line` of the item.
    pub at: String,
    /// Calls lowered (functions); the rules an item expands to (rules).
    pub calls: u32,
    /// Elements of its own statements, every inlined copy added up (and,
    /// for a rule, its header and conditions).
    pub own: u32,
    /// `own` and what its callees' statements add where it called them.
    pub total: u32,
    /// For an outlined subroutine: the functions and rules that call it, with
    /// how many call sites each has.
    pub callers: Vec<(String, u32)>,
}

/// Elements no row owns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Glue {
    /// Code the compiler generated: no source statement.
    pub generated: u32,
    /// Statements from an item that is no function or rule (a global's
    /// initial value).
    pub other_items: u32,
    /// Elements the count has that the statements and headers do not (none
    /// is expected).
    pub unreconciled: u32,
}

impl Glue {
    pub fn total(&self) -> u32 {
        self.generated + self.other_items + self.unreconciled
    }
}

/// Elements by function.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// Largest `own` first.
    pub rows: Vec<Row>,
    pub glue: Glue,
    /// The program's elements.
    pub total: u32,
}

impl Report {
    /// What the rows' own elements add up to.
    pub fn attributed(&self) -> u32 {
        self.rows
            .iter()
            .fold(0, |n, r| u32::saturating_add(n, r.own))
    }
}

/// Sorted, disjoint source ranges and the row each belongs to.
struct Owners {
    ranges: Vec<(u32, u32, usize)>,
}

impl Owners {
    fn of(&self, span: Span) -> Option<usize> {
        let k = self.ranges.partition_point(|r| r.0 <= span.lo);
        let &(lo, hi, row) = self.ranges.get(k.checked_sub(1)?)?;
        (span.lo >= lo && span.lo < hi.max(lo + 1)).then_some(row)
    }
}

/// Elements by function of a compiled program: `None` if there is no text
/// (it did not compile), or the compilation was not asked to record the
/// accounting ([`crate::Options::account`]).
pub fn by_function(c: &Compilation, sm: &SourceMap) -> Option<Report> {
    let data = c.account.as_ref()?;
    let text = c.output.as_deref().or(data.text.as_deref())?;
    let mut d = overrust_syntax::Diagnostics::new();
    let p = overrust_workshop::parse_workshop(text, 0, &mut d);
    if d.has_errors() {
        return None;
    }
    let (mut rows, mut ranges) = (Vec::new(), Vec::new());
    let at = |sp: Span| -> String {
        sm.lookup(sp.lo)
            .map(|id| {
                let f = sm.file(id);
                let (line, _) = f.line_col(sp.lo - f.base);
                let base = f.name.rsplit(['/', '\\']).next().unwrap_or(&f.name);
                format!("{base}:{}", line + 1)
            })
            .unwrap_or_default()
    };
    let row = |name: String, kind, package: String, at: String, calls| Row {
        name,
        kind,
        package,
        at,
        calls,
        own: 0,
        total: 0,
        callers: Vec::new(),
    };
    for f in &data.fns {
        ranges.push((f.span.lo, f.span.hi, rows.len()));
        let kind = if f.subroutine {
            Kind::Subroutine
        } else {
            Kind::Function
        };
        rows.push(row(
            f.name.clone(),
            kind,
            f.package.clone(),
            at(f.span),
            f.calls,
        ));
    }
    // The rules: one row per source item, whatever it expands to.
    let aligned = c.rules.len() == p.rules.len();
    let mut rule_row: FxHashMap<u32, usize> = FxHashMap::default();
    // A subroutine is emitted as a rule: it stays the function's row.
    for (i, f) in data.fns.iter().enumerate() {
        if f.subroutine {
            rule_row.insert(f.span.lo, i);
        }
    }
    for (name, origin) in &c.rules {
        let Some(sp) = origin else { continue };
        if let Some(&r) = rule_row.get(&sp.lo) {
            if rows[r].kind == Kind::Rule {
                rows[r].calls += 1;
            }
            continue;
        }
        rule_row.insert(sp.lo, rows.len());
        ranges.push((sp.lo, sp.hi, rows.len()));
        rows.push(row(
            format!("rule \"{name}\""),
            Kind::Rule,
            String::new(),
            at(*sp),
            1,
        ));
    }
    // The initial values of the globals are one row.
    let init_row = rows.len();
    rows.push(row(
        "initial values of globals".into(),
        Kind::Initialiser,
        String::new(),
        String::new(),
        data.inits.len() as u32,
    ));
    for sp in &data.inits {
        ranges.push((sp.lo, sp.hi, init_row));
    }
    // Subroutines the size goal made have no source: a row each.
    let mut outlined: FxHashMap<usize, usize> = FxHashMap::default();
    let mut outlined_sub: FxHashMap<u8, usize> = FxHashMap::default();
    for (k, r) in p.rules.iter().enumerate() {
        if let EventHeader::Subroutine(sub) = r.event
            && r.name.starts_with("_outline")
            && c.rules.get(k).is_some_and(|x| x.1.is_none())
        {
            outlined.insert(k, rows.len());
            outlined_sub.insert(sub.0, rows.len());
            rows.push(row(
                r.name.clone(),
                Kind::Outlined,
                String::new(),
                String::new(),
                0,
            ));
        }
    }
    ranges.sort_unstable();
    let owners = Owners { ranges };

    let lines = SourceLines::new(c, sm);
    let index = LineIndex::new(text);
    let counter = Counter::new(&p);
    let mut glue = Glue::default();
    let mut counted = 0u32;
    // The row of the first frame of a statement's origin chain, and the
    // rows of the whole chain.
    let chain_rows = |src| -> Vec<Option<usize>> {
        p.origin_of(src)
            .map(|o| lines.chain_origins(index.line(o.span.lo)))
            .unwrap_or_default()
            .iter()
            .map(|&(_, o)| owners.of(c.origins[o].span))
            .collect()
    };
    let home_of = |k: usize| {
        outlined.get(&k).copied().or_else(|| {
            c.rules
                .get(k)
                .filter(|_| aligned)
                .and_then(|(_, o)| o.and_then(|sp| owners.of(sp)))
        })
    };
    for (k, r) in p.rules.iter().enumerate() {
        // A rule's header and conditions are the rule's own.
        let head = 1 + r
            .conditions
            .iter()
            .map(|&cond| counter.condition(cond))
            .fold(0, u32::saturating_add);
        counted = counted.saturating_add(head);
        let home = home_of(k);
        match home {
            Some(row) => {
                rows[row].own = rows[row].own.saturating_add(head);
                rows[row].total = rows[row].total.saturating_add(head);
            }
            None => glue.generated = glue.generated.saturating_add(head),
        }
        let whole = outlined.get(&k).copied();
        counter.by_statement(r, &mut |src, n| {
            counted = counted.saturating_add(n);
            if let Some(row) = whole {
                rows[row].own = rows[row].own.saturating_add(n);
                rows[row].total = rows[row].total.saturating_add(n);
                return;
            }
            let chain = chain_rows(src);
            let Some(&first) = chain.first() else {
                glue.generated = glue.generated.saturating_add(n);
                return;
            };
            let Some(own) = first else {
                glue.other_items = glue.other_items.saturating_add(n);
                return;
            };
            rows[own].own = rows[own].own.saturating_add(n);
            let mut seen = vec![own];
            for row in chain.iter().skip(1).flatten() {
                if !seen.contains(row) {
                    seen.push(*row);
                }
            }
            for row in seen {
                rows[row].total = rows[row].total.saturating_add(n);
            }
        });
    }
    // Where the outlined subroutines are called from.
    let mut calls: FxHashMap<(usize, usize), u32> = FxHashMap::default();
    for (k, r) in p.rules.iter().enumerate() {
        let home = home_of(k);
        let mut found = Vec::new();
        call_sites(&p, &r.actions, &outlined_sub, &mut found);
        for (sub_row, src) in found {
            let caller = chain_rows(src).first().copied().flatten().or(home);
            if let Some(caller) = caller {
                *calls.entry((sub_row, caller)).or_default() += 1;
            }
        }
    }
    let mut calls: Vec<_> = calls.into_iter().collect();
    calls.sort_unstable();
    for ((sub_row, caller), n) in calls {
        let name = rows[caller].name.clone();
        rows[sub_row].calls += n;
        rows[sub_row].callers.push((name, n));
    }
    // The compiler's own count is the program's elements; the text read
    // back should agree.
    let total = c.counts.elements.max(counted);
    glue.unreconciled = total - counted;
    rows.retain(|r| {
        if r.kind == Kind::Initialiser {
            r.own > 0
        } else {
            r.calls > 0 || r.own > 0 || r.total > 0
        }
    });
    rows.sort_by(|a, b| b.own.cmp(&a.own).then_with(|| a.name.cmp(&b.name)));
    Some(Report { rows, glue, total })
}

/// The calls of outlined subroutines in `block`: the row of the subroutine
/// and the call's origin.
fn call_sites(
    p: &overrust_workshop::Program,
    block: &[Stmt],
    outlined: &FxHashMap<u8, usize>,
    out: &mut Vec<(usize, Src)>,
) {
    for s in block {
        match s {
            Stmt::Action { args, src, .. } => {
                for &a in args.iter() {
                    if let Expr::SubRef(sub) = p.expr(a)
                        && let Some(&row) = outlined.get(&sub.0)
                    {
                        out.push((row, *src));
                    }
                }
            }
            Stmt::If {
                then, elifs, els, ..
            } => {
                call_sites(p, then, outlined, out);
                for (_, b) in elifs {
                    call_sites(p, b, outlined, out);
                }
                if let Some(b) = els {
                    call_sites(p, b, outlined, out);
                }
            }
            Stmt::While { body, .. } | Stmt::For { body, .. } => {
                call_sites(p, body, outlined, out);
            }
        }
    }
}
