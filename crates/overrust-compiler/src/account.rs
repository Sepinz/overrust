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
//! What no statement carries is glue: a rule's header and conditions are
//! the rule's own; code the compiler generated has no origin; a statement
//! outside every function and rule (a global's initial value) belongs to
//! no row. Own elements and glue add up to the program's elements.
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
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Function => "fn",
            Kind::Subroutine => "subroutine",
            Kind::Rule => "rule",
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
        self.rows.iter().map(|r| r.own).sum()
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
    let text = c.output.as_deref()?;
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
    for f in &data.fns {
        ranges.push((f.span.lo, f.span.hi, rows.len()));
        rows.push(Row {
            name: f.name.clone(),
            kind: if f.subroutine {
                Kind::Subroutine
            } else {
                Kind::Function
            },
            package: f.package.clone(),
            at: at(f.span),
            calls: f.calls,
            own: 0,
            total: 0,
        });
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
        rows.push(Row {
            name: format!("rule \"{name}\""),
            kind: Kind::Rule,
            package: String::new(),
            at: at(*sp),
            calls: 1,
            own: 0,
            total: 0,
        });
    }
    ranges.sort_unstable();
    let owners = Owners { ranges };

    let lines = SourceLines::new(c, sm);
    let index = LineIndex::new(text);
    let counter = Counter::new(&p);
    let mut glue = Glue::default();
    let mut counted = 0;
    for (k, r) in p.rules.iter().enumerate() {
        // A rule's header and conditions are the rule's own.
        let head = 1 + r
            .conditions
            .iter()
            .map(|&cond| counter.condition(cond))
            .sum::<u32>();
        counted += head;
        let home = c
            .rules
            .get(k)
            .filter(|_| aligned)
            .and_then(|(_, o)| o.and_then(|sp| owners.of(sp)));
        match home {
            Some(row) => {
                rows[row].own += head;
                rows[row].total += head;
            }
            None => glue.generated += head,
        }
        counter.by_statement(r, &mut |src, n| {
            counted += n;
            let chain = p
                .origin_of(src)
                .map(|o| lines.chain_origins(index.line(o.span.lo)))
                .unwrap_or_default();
            let mut at_frame = chain.iter().map(|&(_, o)| owners.of(c.origins[o].span));
            let Some(first) = at_frame.next() else {
                glue.generated += n;
                return;
            };
            let Some(own) = first else {
                glue.other_items += n;
                return;
            };
            rows[own].own += n;
            let mut seen = vec![own];
            for row in at_frame.flatten() {
                if !seen.contains(&row) {
                    seen.push(row);
                }
            }
            for row in seen {
                rows[row].total += n;
            }
        });
    }
    // The compiler's own count is the program's elements; the text read
    // back should agree.
    let total = c.counts.elements.max(counted);
    glue.unreconciled = total - counted;
    rows.retain(|r| r.calls > 0 || r.own > 0 || r.total > 0);
    rows.sort_by(|a, b| b.own.cmp(&a.own).then_with(|| a.name.cmp(&b.name)));
    Some(Report { rows, glue, total })
}
