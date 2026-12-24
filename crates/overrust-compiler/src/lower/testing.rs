//! `#[test]` functions: their settings, the rule a test is compiled into,
//! and the checking of every test in ordinary builds.
//!
//! A test is lowered as the body of one more `Ongoing - Global` rule: a
//! one-tick wait for the players, the test function inlined, then a log of
//! [`TEST_PASSED`].
//! In a build for one test (`Options::test`) that rule is kept, last. In
//! every other build each test is lowered the same way and the rule is
//! dropped: its diagnostics (and, for the language server, its name
//! resolutions) are what remains, so `check` and the editor see errors in
//! tests where `test` would.

use super::*;

/// Text every failed `assert` logs to the Inspector, before its message.
pub const TEST_FAILED: &str = "[test] failed: ";
/// Text a test logs to the Inspector when it reaches its end.
pub const TEST_PASSED: &str = "[test] passed";
/// Prefix of the name of the rule a test is compiled into.
pub const TEST_RULE: &str = "test: ";

/// A `#[test]` function and the world it asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct TestInfo {
    pub name: String,
    /// The function item.
    pub span: Span,
    /// `#[ignore]`: listed, not run (unless asked for by name).
    pub ignore: bool,
    /// `seed:`: random values and the random world.
    pub seed: Option<u64>,
    /// `seconds:`: the longest the test may run.
    pub seconds: Option<f64>,
    /// `players:`: players in the match at the start, alternating teams.
    pub players: Option<u8>,
    /// `events:`: random player events, about every that many ticks per
    /// player (none by default).
    pub events: Option<u32>,
}

/// Players in a test's match when it does not say (`players:`).
pub const DEFAULT_TEST_PLAYERS: u8 = 4;

/// Longest a test waits for its players to join, in seconds. They joined
/// in about one second in the game (sitting 2026-12-07, row J).
pub const JOIN_WAIT_SECONDS: f64 = 5.0;

/// Most players a test's match may start with.
pub const MAX_TEST_PLAYERS: u8 = 24;

/// The settings `#[test(...)]` takes.
const SETTINGS: &[&str] = &["seed", "seconds", "players", "events"];

/// Reads a test item's attributes; `err` is told each malformed setting.
fn test_info(
    ast: &Ast,
    int: &Interner,
    item: &Item,
    name: String,
    err: &mut dyn FnMut(&'static str, String, Span),
) -> TestInfo {
    let mut t = TestInfo {
        name,
        span: item.span,
        ignore: false,
        seed: None,
        seconds: None,
        players: None,
        events: None,
    };
    for a in &item.attrs {
        match int.resolve(a.name.sym) {
            "ignore" => {
                t.ignore = true;
                if !a.args.is_empty() {
                    err("E0478", "`#[ignore]` takes no arguments".into(), a.span);
                }
            }
            "test" => {
                let mut seen: Vec<&str> = Vec::new();
                for arg in &a.args {
                    let span = ast.expr(arg.value).span;
                    let Some(key) = arg.name else {
                        err(
                            "E0478",
                            "test settings are named: `#[test(seed: 7, players: 2)]`".into(),
                            span,
                        );
                        continue;
                    };
                    let k = int.resolve(key.sym);
                    if SETTINGS.contains(&k) {
                        if seen.contains(&k) {
                            err("E0478", format!("`{k}` is set twice"), key.span);
                            continue;
                        }
                        seen.push(k);
                    }
                    let n = match ast.expr(arg.value).kind {
                        ExprKind::Num(n) if n >= 0.0 && n.is_finite() => n,
                        _ => {
                            err("E0478", format!("`{k}` takes a number, 0 or more"), span);
                            continue;
                        }
                    };
                    let whole = n.fract() == 0.0;
                    match k {
                        "seed" if whole && n < 2f64.powi(53) => t.seed = Some(n as u64),
                        "seconds" if n > 0.0 => t.seconds = Some(n),
                        "players" if whole && n <= f64::from(MAX_TEST_PLAYERS) => {
                            t.players = Some(n as u8)
                        }
                        "events" if whole && n <= f64::from(u32::MAX) => t.events = Some(n as u32),
                        "seed" | "events" => {
                            err("E0478", format!("`{k}` takes a whole number"), span)
                        }
                        "seconds" => err("E0478", "`seconds` must be more than 0".into(), span),
                        "players" => err(
                            "E0478",
                            format!("`players` takes a whole number up to {MAX_TEST_PLAYERS}"),
                            span,
                        ),
                        _ => {
                            let list: Vec<String> =
                                SETTINGS.iter().map(|s| format!("`{s}`")).collect();
                            err(
                                "E0478",
                                format!(
                                    "unknown test setting `{k}` (the settings are {})",
                                    list.join(", ")
                                ),
                                key.span,
                            );
                        }
                    }
                }
            }
            _ => {}
        }
    }
    t
}

/// What the tests of `tested` write ([`Lowered::test_writes`]) as the
/// variables of `mode`, matched by name: the mode is lowered without its
/// tests, and a package only the tests use may number its variables
/// otherwise.
pub fn test_writes_in(tested: &Lowered, mode: &Lowered) -> Vec<(VarScope, u16)> {
    fn list(l: &Lowered, s: VarScope) -> &[VarInfo] {
        match s {
            VarScope::Global => &l.globals,
            VarScope::Player => &l.players,
        }
    }
    let mut out = Vec::new();
    for &(s, i) in &tested.test_writes {
        let Some(name) = list(tested, s)
            .iter()
            .find(|v| v.idx.0 == i)
            .map(|v| v.name)
        else {
            continue;
        };
        if let Some(v) = list(mode, s).iter().find(|v| v.name == name) {
            out.push((s, v.idx.0));
        }
    }
    out
}

/// The program's `#[test]` functions, in source order.
pub fn tests(ast: &Ast, int: &mut Interner) -> Vec<TestInfo> {
    let test = int.intern("test");
    let mut out = Vec::new();
    for item in &ast.items {
        // A dependency's tests are its own business.
        if let ItemKind::Fn(f) = &item.kind
            && item.attr(test).is_some()
            && ast.packages.of(item.span) == 0
        {
            let name = int.resolve(f.name.sym).to_string();
            out.push(test_info(ast, int, item, name, &mut |_, _, _| {}));
        }
    }
    out
}

impl<'a> Lowerer<'a> {
    /// The global and player variables the tests may write, for W0609
    /// (D3). Read from the source: a test is lowered here for its
    /// diagnostics only, and the functions it runs as subroutines are not.
    fn note_test_writes(&mut self, tests: &[&Item]) {
        let bodies: Vec<&Block> = tests
            .iter()
            .filter_map(|i| match &i.kind {
                ItemKind::Fn(f) => Some(&f.body),
                _ => None,
            })
            .collect();
        for item in &self.ast.items {
            let (scope, d) = match &item.kind {
                ItemKind::Global(d) => (VarScope::Global, d),
                ItemKind::Player(d) => (VarScope::Player, d),
                _ => continue,
            };
            if !bodies.iter().any(|b| self.block_may_write(b, d.name.sym)) {
                continue;
            }
            // A struct variable is one Workshop variable per leaf, each
            // declared where the struct variable is.
            let list = match scope {
                VarScope::Global => &self.globals,
                VarScope::Player => &self.players,
            };
            let found: Vec<(VarScope, u16)> = list
                .iter()
                .filter(|v| v.span == d.name.span)
                .map(|v| (scope, v.idx.0))
                .collect();
            self.test_writes.extend(found);
        }
    }

    fn test_items(&self) -> Vec<&'a Item> {
        let ast = self.ast;
        ast.items
            .iter()
            .filter(|item| {
                matches!(item.kind, ItemKind::Fn(_))
                    && item.attr(self.sym.test).is_some()
                    && ast.packages.of(item.span) == 0
            })
            .collect()
    }

    /// The tests: in a build for one test, its rule, last; otherwise each
    /// test is lowered for its diagnostics only.
    /// `next`: the functions from that index on are copies not lowered yet.
    pub(super) fn lower_tests(&mut self, next: usize) {
        let items = self.test_items();
        // `#[ignore]` belongs to tests only.
        let ast = self.ast;
        for item in &ast.items {
            if let Some(a) = item.attr(self.sym.ignore)
                && item.attr(self.sym.test).is_none()
            {
                self.err("E0478", "`#[ignore]` is for `#[test]` functions", a.span);
            }
        }
        let Some(want) = self.test else {
            self.note_test_writes(&items);
            self.count_tests = true;
            self.assigned = Default::default();
            for item in items {
                let ItemKind::Fn(f) = &item.kind else {
                    continue;
                };
                let name = self.name(f.name.sym).to_string();
                let int: &Interner = self.int;
                let mut found = Vec::new();
                test_info(ast, int, item, name, &mut |c, m, s| found.push((c, m, s)));
                for (c, m, s) in found {
                    self.err(c, m, s);
                }
                let locals = self.locals.len();
                let calls = self.sub_calls.len();
                let rules = self.rules.len();
                let vis = (self.vis.len(), self.vis_at.len(), self.vis_writes.len());
                self.lower_test(item);
                // Checked, not kept.
                self.rules.truncate(rules);
                self.locals.truncate(locals);
                self.sub_calls.truncate(calls);
                self.call_span.truncate(calls);
                self.sub_flow.truncate(calls);
                self.vis.truncate(vis.0);
                self.vis_at.truncate(vis.1);
                self.vis_owner.truncate(vis.1);
                self.vis_writes.truncate(vis.2);
            }
            return;
        };
        match items.get(want) {
            Some(item) => {
                let rules = self.rules.len();
                self.mode_rules = Some(rules);
                self.lower_test(item);
                // The copies the test runs; its rule stays the last.
                let test = self.rules.split_off(rules);
                self.lower_subroutines(next);
                self.rules.extend(test);
            }
            None => {
                self.err(
                    "E0476",
                    format!("the program has no test {want}"),
                    Span::DUMMY,
                );
            }
        }
    }

    /// The test `item` as the last rule: `Ongoing - Global`, named
    /// `test: name`, a one-tick wait, its body inlined and followed by a
    /// log of [`TEST_PASSED`].
    fn lower_test(&mut self, item: &Item) {
        let ItemKind::Fn(f) = &item.kind else {
            return;
        };
        let name = self.name(f.name.sym).to_string();
        if (TEST_RULE.len() + name.chars().count()) > MAX_RULE_NAME_LEN {
            self.err(
                "E0326",
                format!(
                    "test name is too long for its rule name (`{TEST_RULE}` and at most {} \
                     characters)",
                    MAX_RULE_NAME_LEN - TEST_RULE.len()
                ),
                f.name.span,
            );
            return;
        }
        if item.attr(self.sym.subroutine).is_some() || !f.params.is_empty() || f.ret.is_some() {
            self.err(
                "E0477",
                "a `#[test]` function takes no parameters, returns nothing and is not a subroutine",
                f.name.span,
            );
            return;
        }
        let Some(ItemRef::Fn(fi)) = self.item(&f.name).copied() else {
            return;
        };
        let Some(global) = self.cat.event_by_ident("ongoing_global") else {
            return;
        };
        self.begin_body(Context::Global);
        // Only checked, it is no caller and needs no copies.
        let run = self.test.is_some();
        self.root = if run { callers::root::ASIDE } else { 0 };
        self.apart = run;
        self.testing = run;
        self.in_subroutine = false;
        self.in_test = true;
        self.rule_event = Some(global);
        self.cur_src = Src::NONE;
        self.frame = Src::NONE;
        // The wait comes from the test's name.
        self.cur_src = self.b.prog.origin(f.name.span, Src::NONE);
        let players = test_info(self.ast, self.int, item, name.clone(), &mut |_, _, _| {})
            .players
            .unwrap_or(DEFAULT_TEST_PLAYERS);
        self.wait_for_players(players);
        self.cur_src = Src::NONE;
        self.user_call(fi as usize, None, &[], f.name.span, true);
        // The pass log comes from the test's closing brace.
        self.cur_src = self.b.prog.origin(
            Span::new(item.span.hi.saturating_sub(1), item.span.hi),
            Src::NONE,
        );
        if let Some(log) = self.cat.action_by_ident("log_to_inspector") {
            let text = self.string_literal(TEST_PASSED, item.span);
            self.emit(action(log, &[text]));
        }
        self.cur_src = Src::NONE;
        self.in_test = false;
        self.testing = false;
        let actions = self.end_body();
        self.rules.push(Rule {
            name: format!("{TEST_RULE}{name}"),
            event: EventHeader::Global(global),
            conditions: Vec::new(),
            actions,
            disabled: false,
            origin: Some(item.span),
        });
    }

    /// Waits until the test's `players` have joined, then one tick more:
    /// a test acts on a match its players are in, after their own join
    /// rules ran. The global rules' first pass runs before any player is
    /// present (sitting 2026-12-07, `s1-init-order`), and the players join
    /// about a second later, over several ticks with lobby bots (sitting
    /// 2026-12-07, row J); the simulator seats them right after the first
    /// pass. The wait ends after [`JOIN_WAIT_SECONDS`] even if they have not
    /// all joined. Without players, the one tick only.
    fn wait_for_players(&mut self, players: u8) {
        // The catalog is built in: a rename must fail here, not drop the wait.
        let c = self.cat;
        let wait = c.action_by_ident("wait").expect("the catalog has Wait");
        let (e, v) = c
            .action(wait)
            .params
            .get(1)
            .and_then(|p| match p.ty.base {
                overrust_catalog::BaseTy::Literal(e) => {
                    c.enum_(e).variant("IgnoreCondition").map(|v| (e, v))
                }
                _ => None,
            })
            .expect("Wait's second parameter has Ignore Condition");
        if players > 0 {
            let until = c
                .action_by_ident("wait_until")
                .expect("the catalog has Wait Until");
            let count = c
                .value_by_ident("number_of_players")
                .expect("the catalog has Number Of Players");
            let team = &c.value(count).params[0];
            let all = team
                .default
                .and_then(|d| crate::defaults::lower_default(&mut self.b, d, team.ty))
                .expect("Number Of Players defaults to All Teams");
            let n = self.b.value(count, &[all]);
            let want = self.b.num(f64::from(players));
            let joined = self.b.compare(n, "Ge", want);
            // Bounded: a build pasted into a lobby with fewer players still
            // runs its test, as it did before the wait.
            let limit = self.b.num(JOIN_WAIT_SECONDS);
            self.emit(action(until, &[joined, limit]));
        }
        let (time, how) = (self.b.num(0.016), self.b.literal(e, v));
        self.emit(action(wait, &[time, how]));
    }
}
