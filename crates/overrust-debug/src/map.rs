//! Where each action the simulator runs comes from in the source.
//!
//! The simulator runs the compiled Workshop text, read back. Each of its
//! actions has an origin in that text; the origin's output line has a
//! chain of source frames (the statement, then each call it was inlined
//! into) in the compilation's source map. [`DebugMap`] resolves every
//! action of every action list once, interning the chains, and indexes
//! them by source line for breakpoints.

use overrust_compiler::Compilation;
use overrust_compiler::debuginfo::DebugInfo;
use overrust_compiler::srcmap::{Frame, LineIndex, SourceLines};
use overrust_syntax::SourceMap;
use overrust_workshop::Program;
use overrust_workshop::sim::debug::{ActionList, EntryKind, VarRef, layout};
use std::collections::{HashMap, HashSet};

/// An action on a line: its list, its entry, the index of the line's
/// frame in the action's chain, counted from the outermost, and the place
/// it runs for ([`Place::copy`]).
pub type LineAction = (u32, u32, u32, u32);

/// Most frames of shared statements inside one another, and the frame that
/// calls them (`outline::kinds::MAX_DEPTH`).
const SHARED_DEPTH: usize = 4;

/// Where a thread is, as the source has it: statements the compiler shared
/// between places are where the place that runs them has them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// The interned chain ([`NO_CHAIN`]: no source).
    pub chain: u32,
    /// How many calls of the source deep.
    pub depth: usize,
    /// Which copy of shared statements (0: none are running).
    pub copy: u32,
    /// The list that runs, outside any shared statements, and the entry in
    /// it, then in each list of shared statements inside: later in the
    /// source's order, a greater `path`.
    pub list: usize,
    pub path: [usize; SHARED_DEPTH],
    /// The action that runs: its list and entry.
    pub at: (usize, usize),
}

/// A source position of an action: one frame of its inline chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Loc {
    /// Index into [`DebugMap::files`].
    pub file: u32,
    /// 1-based line and column.
    pub line: u32,
    pub column: u32,
    /// The compiled program's origin (index into `Compilation::origins`),
    /// `u32::MAX` when there is none (a Workshop file debugged as it is).
    pub origin: u32,
    /// The function or rule it is in (index into [`DebugMap::names`]).
    pub item: u32,
}

/// No chain: an action with no source (a generated rule's).
pub const NO_CHAIN: u32 = u32::MAX;

/// The source of every action of a simulated program.
pub struct DebugMap {
    /// Source files, as the compiler opened them.
    pub files: Vec<String>,
    /// The text of each file (for listings).
    pub texts: Vec<String>,
    /// Names of functions and rules, for frames.
    pub names: Vec<String>,
    /// Interned chains of frames, innermost first.
    chains: Vec<Vec<Loc>>,
    /// Chain of each action: `at[list][entry]`.
    at: Vec<Vec<u32>>,
    /// The simulator's action lists.
    pub lists: Vec<ActionList>,
    /// Statements the compiler shared between places.
    shared: Shared,
    /// Actions on each (file, line): (list, entry, the frame's index in
    /// its chain counted from the outermost).
    by_line: HashMap<(u32, u32), Vec<LineAction>>,
    /// The entries that write a value for a call (sorted), by list and
    /// then by copy: see [`Self::hand`].
    hands: Vec<Vec<(usize, Hand)>>,
    /// Name of each rule of the simulated program.
    pub rules: Vec<String>,
    /// The compiler's debug information, when the source is OverRust.
    pub debug: Option<DebugInfo>,
    /// (file, line) of each `continue`. The compiler emits no action for
    /// one: it moves what follows the `if` into the branches that go on.
    continues: HashSet<(u32, u32)>,
}

/// An action of a copy (0: outside shared statements): the copy, its list
/// and the entry.
pub type At = (u32, usize, usize);

/// The lists of statements shared between places, and each place's copy.
#[derive(Default)]
struct Shared {
    /// By list: is it shared statements? It is a frame of its own, but no
    /// call of the source.
    lists: Vec<bool>,
    /// By list and entry (rows end early): does it call them?
    calls: Vec<Vec<bool>>,
    /// The copy each call runs, by entry (0, or a row that ends early: the
    /// action is no such call). Rows as in [`Shared::row_of`].
    next: Vec<Vec<u32>>,
    /// Of copy `k + 1`: its list, and the chain of each entry.
    copies: Vec<(usize, Vec<u32>)>,
    /// Of copy `k + 1`: the call that runs it.
    callers: Vec<At>,
}

/// Whose value an action writes: a parameter is written by the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    /// The call's that writes it.
    Own,
    /// The call's that is made next.
    Call,
    /// A thread's that is started next.
    Start,
}

impl DebugMap {
    /// The map of a compiled program. `prog` is its output read back, as
    /// the simulator runs it.
    pub fn new(c: &Compilation, sm: &SourceMap, prog: &Program) -> DebugMap {
        let text = c.output.as_deref().unwrap_or("");
        let lines = SourceLines::new(c, sm);
        let index = LineIndex::new(text);
        let mut b = Builder::default();
        for (_, f) in sm.files() {
            b.file(&f.name, &f.text);
        }
        let debug = c.debug.clone();
        let lists = layout(prog);
        let mut at = Vec::with_capacity(lists.len());
        for list in &lists {
            let mut row = Vec::with_capacity(list.srcs.len());
            for &src in &list.srcs {
                let Some(o) = prog.origin_of(src) else {
                    row.push(NO_CHAIN);
                    continue;
                };
                let frames = lines.chain_origins(index.line(o.span.lo));
                row.push(b.source(c, &lines, frames, rule_name(prog, list.rule)));
            }
            at.push(row);
        }
        let shared = match &debug {
            Some(d) => Shared::new(&d.shared, &lists, |list, entry, stands| {
                let own = b.chains.get(at[list][entry] as usize)?[0].origin;
                let place = *stands.get(&own)?;
                let rule = rule_name(prog, lists[list].rule);
                Some(b.source(c, &lines, lines.origin_chain(place), rule))
            }),
            None => Shared::none(&lists),
        };
        let continues = debug
            .iter()
            .flat_map(|d| &d.continues)
            .filter_map(|span| {
                let f = sm.file(sm.lookup(span.lo)?);
                let (line, _) = f.line_col(span.lo - f.base);
                Some((b.file_id(&f.name), line as u32 + 1))
            })
            .collect();
        DebugMap {
            continues,
            ..b.finish(lists, at, prog, debug, shared)
        }
    }

    /// The map of a Workshop program debugged as it is: each action's
    /// source is its own line of `text`.
    pub fn workshop(path: &str, text: &str, prog: &Program) -> DebugMap {
        let index = LineIndex::new(text);
        let starts: Vec<usize> = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect();
        let mut b = Builder::default();
        b.file(path, text);
        let lists = layout(prog);
        let mut at = Vec::with_capacity(lists.len());
        for list in &lists {
            let name = b.name(rule_name(prog, list.rule));
            let row = list
                .srcs
                .iter()
                .map(|&src| {
                    let Some(o) = prog.origin_of(src) else {
                        return NO_CHAIN;
                    };
                    let line = index.line(o.span.lo);
                    let start = starts.get(line as usize).copied().unwrap_or(0);
                    let column = text
                        .get(start..o.span.lo as usize)
                        .map_or(1, |s| s.chars().count() + 1);
                    b.chain(vec![Loc {
                        file: 0,
                        line: line + 1,
                        column: column as u32,
                        origin: u32::MAX,
                        item: name,
                    }])
                })
                .collect();
            at.push(row);
        }
        let shared = Shared::none(&lists);
        b.finish(lists, at, prog, None, shared)
    }

    /// The chain of an action, innermost first (empty: no source). Of a
    /// shared statement, the first place's: see [`Self::chain_in`].
    pub fn chain(&self, list: usize, entry: usize) -> &[Loc] {
        match self.at.get(list).and_then(|r| r.get(entry)) {
            Some(&c) if c != NO_CHAIN => &self.chains[c as usize],
            _ => &[],
        }
    }

    /// The action physical frame `k` is at: an outer frame points past its
    /// call.
    pub fn entry_of(&self, frames: &[(usize, usize)], k: usize) -> (usize, usize) {
        let (list, pc) = frames[k];
        let len = self.lists.get(list).map_or(0, |l| l.srcs.len());
        let entry = if k + 1 < frames.len() {
            pc.saturating_sub(1)
        } else {
            pc
        };
        (list, entry.min(len.saturating_sub(1)))
    }

    /// Whether physical frame `k` has a frame of shared statements inside
    /// it, which says where in the source both are.
    pub fn goes_on(&self, frames: &[(usize, usize)], k: usize) -> bool {
        frames.get(k + 1).is_some_and(|f| self.is_shared(f.0))
    }

    /// The frame outside shared statements that runs physical frame `k`,
    /// and which copy that is (`None`: not known).
    pub fn copy_at(&self, frames: &[(usize, usize)], k: usize) -> (usize, Option<u32>) {
        let mut base = k;
        while base > 0 && self.is_shared(frames[base].0) {
            base -= 1;
        }
        let copy = (base..k).try_fold(0, |copy, j| {
            let (list, entry) = self.entry_of(frames, j);
            self.shared.next_of((copy, list, entry))
        });
        (base, copy)
    }

    /// The interned chain of physical frame `k` ([`NO_CHAIN`] for none).
    pub fn chain_in(&self, frames: &[(usize, usize)], k: usize) -> u32 {
        self.chain_of_copy(self.copy_at(frames, k).1, self.entry_of(frames, k))
    }

    /// The interned chain of an action of a copy ([`Self::copy_at`]).
    pub fn chain_of_copy(&self, copy: Option<u32>, (list, entry): (usize, usize)) -> u32 {
        let row = match copy {
            Some(0) if self.is_shared(list) => None,
            Some(0) => self.at.get(list),
            Some(c) => self.shared.copies.get(c as usize - 1).map(|x| &x.1),
            None => None,
        };
        row.and_then(|r| r.get(entry)).copied().unwrap_or(NO_CHAIN)
    }

    /// Where a thread with these physical frames is.
    pub fn place(&self, frames: &[(usize, usize)]) -> Place {
        let last = frames.len() - 1;
        let at = self.entry_of(frames, last);
        let (base, copy) = self.copy_at(frames, last);
        let mut path = [0; SHARED_DEPTH];
        for (to, k) in path.iter_mut().zip(base..=last) {
            *to = self.entry_of(frames, k).1;
        }
        Place {
            chain: self.chain_of_copy(copy, at),
            depth: self.depth(frames),
            copy: copy.unwrap_or(0),
            list: frames[base].0,
            path,
            at,
        }
    }

    /// Whether the action only calls shared statements: no action of the
    /// source, whose first is the one it calls.
    pub fn calls_shared(&self, at: (usize, usize)) -> bool {
        self.shared.calls.get(at.0).and_then(|r| r.get(at.1)) == Some(&true)
    }

    pub fn chain_of(&self, id: u32) -> &[Loc] {
        self.chains.get(id as usize).map_or(&[], Vec::as_slice)
    }

    /// Is this list a run of statements the compiler shared between places?
    pub fn is_shared(&self, list: usize) -> bool {
        self.shared.lists.get(list) == Some(&true)
    }

    /// How many calls deep the last of these physical frames is.
    pub fn depth(&self, frames: &[(usize, usize)]) -> usize {
        frames.iter().filter(|f| !self.is_shared(f.0)).count()
    }

    /// Whose value an action writes.
    pub fn hand(&self, at: At) -> Hand {
        let row = self
            .hands
            .get(self.row_of(at))
            .map_or(&[][..], Vec::as_slice);
        row.binary_search_by_key(&at.2, |x| x.0)
            .map_or(Hand::Own, |k| row[k].1)
    }

    /// The row of `hands` with an action: its list's, or its copy's.
    pub fn row_of(&self, at: At) -> usize {
        self.shared.row_of(at)
    }

    /// The compiler's origin of an action, where its copy has it.
    pub fn origin_at(&self, (copy, list, entry): At) -> Option<u32> {
        let row = match copy {
            0 => self.at.get(list)?,
            c => &self.shared.copies.get(c as usize - 1)?.1,
        };
        let loc = self.chain_of(*row.get(entry)?).first()?;
        (loc.origin != u32::MAX).then_some(loc.origin)
    }

    /// The list each copy runs (0: every list outside shared statements).
    pub fn copies(&self) -> impl Iterator<Item = (u32, usize)> {
        let own = (0..self.lists.len()).filter(|&l| !self.is_shared(l));
        let copies = (1..).zip(self.shared.copies.iter().map(|c| c.0));
        own.map(|l| (0, l)).chain(copies)
    }

    /// The action written after `at`, into shared statements at a call of
    /// them and out of them at their end.
    pub fn after(&self, (copy, list, entry): At) -> Option<At> {
        let mut at = (copy, list, entry + 1);
        loop {
            if at.2 >= self.lists[at.1].kinds.len() {
                let (from, l, call) = *self.shared.callers.get((at.0 as usize).checked_sub(1)?)?;
                at = (from, l, call + 1);
            } else if let Some(inside) = self.shared.next_of(at) {
                at = (inside, self.shared.copies[inside as usize - 1].0, 0);
            } else {
                return Some(at);
            }
        }
    }

    /// The variable the action at `(list, entry)`, whose chain is `chain`,
    /// writes and its origin. A player variable is taken for the event
    /// player's, as a local's is.
    pub fn writes(
        &self,
        (list, entry): (usize, usize),
        chain: u32,
        player: Option<u8>,
    ) -> Option<(VarRef, u32)> {
        let (global, slot) = (*self.lists.get(list)?.writes.get(entry)?)?;
        let var = if global {
            VarRef::Global(slot)
        } else {
            VarRef::Player(player?, slot)
        };
        let origin = self.chain_of(chain).first().map_or(u32::MAX, |l| l.origin);
        Some((var, origin))
    }

    pub fn kind(&self, list: usize, entry: usize) -> Option<EntryKind> {
        self.lists.get(list)?.kinds.get(entry).copied()
    }

    /// The file index of a path, comparing paths loosely (slashes, case
    /// on Windows, a relative path against an absolute one).
    pub fn file_index(&self, path: &str) -> Option<u32> {
        let want = normal(path);
        let exact = self.files.iter().position(|f| normal(f) == want);
        exact
            .or_else(|| {
                self.files
                    .iter()
                    .position(|f| want.ends_with(&normal(f)) || normal(f).ends_with(&want))
            })
            .map(|i| i as u32)
    }

    /// The actions a breakpoint on `line` binds to, and the line it binds
    /// on: `line` itself, or the next line with actions (a rule's `when`,
    /// a comment, a declaration with no action of its own). At most 20
    /// lines further.
    pub fn bind(&self, file: u32, line: u32) -> Option<(u32, &[LineAction])> {
        (line..line.saturating_add(20))
            .find_map(|l| self.by_line.get(&(file, l)).map(|v| (l, v.as_slice())))
    }

    /// Whether a line holds a `continue` and no action: a breakpoint there
    /// has nothing to stop on.
    pub fn only_continue(&self, file: u32, line: u32) -> bool {
        self.continues.contains(&(file, line)) && !self.by_line.contains_key(&(file, line))
    }

    /// Lines of a file that have actions (where a breakpoint binds).
    pub fn lines_with_actions(&self, file: u32) -> Vec<u32> {
        let mut v: Vec<u32> = self
            .by_line
            .keys()
            .filter(|(f, _)| *f == file)
            .map(|&(_, l)| l)
            .collect();
        v.sort_unstable();
        v
    }

    /// `main.ovr:12`.
    pub fn describe(&self, l: &Loc) -> String {
        let f = &self.files[l.file as usize];
        let base = f.rsplit(['/', '\\']).next().unwrap_or(f);
        format!("{base}:{}", l.line)
    }

    /// The text of a source line (1-based), without its line break.
    pub fn line_text(&self, file: u32, line: u32) -> &str {
        self.texts
            .get(file as usize)
            .and_then(|t| t.lines().nth(line.saturating_sub(1) as usize))
            .unwrap_or("")
    }

    /// Actions with a source, and all actions: how much of the program the
    /// map covers.
    pub fn coverage(&self) -> (usize, usize) {
        let all = self.at.iter().map(Vec::len).sum();
        let mapped = self.at.iter().flatten().filter(|&&c| c != NO_CHAIN).count();
        (mapped, all)
    }
}

impl Shared {
    /// Of a program that shares nothing.
    fn none(lists: &[ActionList]) -> Shared {
        Shared {
            lists: vec![false; lists.len()],
            calls: vec![Vec::new(); lists.len()],
            ..Shared::default()
        }
    }

    /// A row for each list, then one for each copy.
    fn row_of(&self, (copy, list, _): At) -> usize {
        match copy {
            0 => list,
            c => self.lists.len() + c as usize - 1,
        }
    }

    /// The copy a call of shared statements runs.
    fn next_of(&self, at: At) -> Option<u32> {
        let row = self.next.get(self.row_of(at))?;
        row.get(at.2).copied().filter(|&c| c != 0)
    }

    /// `chain(list, entry, stands)`: the chain of an entry of shared
    /// statements, at the place where their origins stand for `stands`.
    fn new(
        found: &overrust_workshop::ir::Shared,
        lists: &[ActionList],
        mut chain: impl FnMut(usize, usize, &HashMap<u32, u32>) -> Option<u32>,
    ) -> Shared {
        let of_rule: HashMap<usize, usize> =
            lists.iter().enumerate().map(|(i, l)| (l.rule, i)).collect();
        let list = |rule: u32| of_rule.get(&(rule as usize)).copied();
        let mut out = Shared::none(lists);
        for l in found.bodies.iter().filter_map(|&r| list(r)) {
            out.lists[l] = true;
        }
        // The entry of a rule's `n`th call.
        let call = |(rule, n): (u32, u32)| {
            let l = list(rule)?;
            let calls = |k: &EntryKind| matches!(k, EntryKind::Action { call: true, .. });
            let mut at = (lists[l].kinds.iter().enumerate()).filter(|(_, k)| calls(k));
            Some((l, at.nth(n as usize)?.0))
        };
        // A place's callers are numbered before it.
        let mut copies: Vec<_> = found.copies.iter().collect();
        copies.sort_by_key(|c| c.path.len());
        for c in copies {
            let Some(body) = list(c.body) else { continue };
            let at: Option<Vec<_>> = c.path.iter().map(|&x| call(x)).collect();
            let Some((last, before)) = at.as_deref().and_then(<[_]>::split_last) else {
                continue;
            };
            let from = before
                .iter()
                .try_fold(0, |copy, &(l, e)| out.next_of((copy, l, e)));
            let Some(from) = from else { continue };
            let stands: HashMap<u32, u32> = (c.stands.iter())
                .filter_map(|(x, y)| Some((x.index()? as u32, y.index()? as u32)))
                .collect();
            let row = (0..lists[body].srcs.len())
                .map(|e| chain(body, e, &stands).unwrap_or(NO_CHAIN))
                .collect();
            out.copies.push((body, row));
            out.callers.push((from, last.0, last.1));
            let row = &mut out.calls[last.0];
            row.resize(row.len().max(last.1 + 1), false);
            row[last.1] = true;
            let row = out.row_of((from, last.0, last.1));
            out.next.resize(out.next.len().max(row + 1), Vec::new());
            let row = &mut out.next[row];
            row.resize(row.len().max(last.1 + 1), 0);
            row[last.1] = out.copies.len() as u32;
        }
        out
    }
}

fn rule_name(prog: &Program, rule: usize) -> &str {
    prog.rules.get(rule).map_or("rule", |r| r.name.as_str())
}

fn normal(p: &str) -> String {
    let s = p.replace('\\', "/");
    let s = s.strip_prefix("./").unwrap_or(&s).to_string();
    if cfg!(windows) { s.to_lowercase() } else { s }
}

#[derive(Default)]
struct Builder {
    files: Vec<String>,
    texts: Vec<String>,
    names: Vec<String>,
    name_ids: HashMap<String, u32>,
    chains: Vec<Vec<Loc>>,
    chain_ids: HashMap<Vec<Loc>, u32>,
}

impl Builder {
    fn file(&mut self, name: &str, text: &str) {
        self.files.push(name.to_string());
        self.texts.push(text.to_string());
    }

    fn file_id(&mut self, name: &str) -> u32 {
        match self.files.iter().position(|f| f == name) {
            Some(i) => i as u32,
            None => {
                self.file(name, "");
                self.files.len() as u32 - 1
            }
        }
    }

    fn name(&mut self, n: &str) -> u32 {
        if let Some(&i) = self.name_ids.get(n) {
            return i;
        }
        self.names.push(n.to_string());
        let i = self.names.len() as u32 - 1;
        self.name_ids.insert(n.to_string(), i);
        i
    }

    fn chain(&mut self, c: Vec<Loc>) -> u32 {
        if c.is_empty() {
            return NO_CHAIN;
        }
        if let Some(&i) = self.chain_ids.get(&c) {
            return i;
        }
        self.chains.push(c.clone());
        let i = self.chains.len() as u32 - 1;
        self.chain_ids.insert(c, i);
        i
    }

    /// The chain of `frames`, which are in rule `rule` of the output.
    fn source<'l>(
        &mut self,
        c: &Compilation,
        lines: &'l SourceLines,
        mut frames: Vec<(&'l Frame, usize)>,
        rule: &str,
    ) -> u32 {
        let debug = c.debug.as_ref();
        // A subroutine written in place still has its callers.
        while let Some(&call) = frames
            .last()
            .and_then(|f| debug?.in_place.get(&(f.1 as u32)))
        {
            let up = lines.origin_chain(call);
            if up.is_empty() {
                break;
            }
            frames.extend(up);
        }
        let chain: Vec<Loc> = frames
            .into_iter()
            .map(|(f, origin)| {
                let item = c
                    .origins
                    .get(origin)
                    .and_then(|o| debug?.item_at(o.span.lo))
                    .unwrap_or(rule);
                Loc {
                    file: self.file_id(&f.file),
                    line: f.line,
                    column: f.column,
                    origin: origin as u32,
                    item: self.name(item),
                }
            })
            .collect();
        self.chain(chain)
    }

    fn finish(
        self,
        lists: Vec<ActionList>,
        at: Vec<Vec<u32>>,
        prog: &Program,
        debug: Option<DebugInfo>,
        shared: Shared,
    ) -> DebugMap {
        let mut by_line: HashMap<(u32, u32), Vec<LineAction>> = HashMap::new();
        let own = (at.iter().enumerate())
            .filter(|(li, _)| shared.lists.get(*li) != Some(&true))
            .map(|(li, row)| (0, li, row));
        let copies = (shared.copies.iter().zip(1..)).map(|((li, row), copy)| (copy, *li, row));
        for (copy, li, row) in own.chain(copies) {
            for (e, &c) in row.iter().enumerate() {
                if c == NO_CHAIN {
                    continue;
                }
                let chain = &self.chains[c as usize];
                for (k, loc) in chain.iter().rev().enumerate() {
                    let v = by_line.entry((loc.file, loc.line)).or_default();
                    let item = (li as u32, e as u32, k as u32, copy);
                    if !v.contains(&item) {
                        v.push(item);
                    }
                }
            }
        }
        let mut map = DebugMap {
            hands: Vec::new(),
            files: self.files,
            texts: self.texts,
            names: self.names,
            chains: self.chains,
            at,
            lists,
            shared,
            by_line,
            rules: prog.rules.iter().map(|r| r.name.clone()).collect(),
            debug,
            continues: HashSet::new(),
        };
        map.hands = crate::spill::hands(&map);
        map
    }
}
