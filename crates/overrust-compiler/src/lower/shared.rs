//! W0109: a subroutine that waits keeps parameters or locals across the
//! wait, and another run of it can start meanwhile. They are variables of
//! the subroutine, so that run overwrites them. W0110: recursion that waits
//! keeps values on a stack, and another run of recursion on that stack
//! takes them. Which ones, and which runs overlap, is worked out from the
//! lowered program (`overrust_workshop::analysis::overlaps`); here they get
//! the names the source gives them, and each case its way out.

use super::stmt::{Place, PlaceBase};
use super::structs::Leaf;
use super::subcall::SUB_OWNER_BASE;
use super::*;
use overrust_catalog::ActionId;
use overrust_workshop::analysis::{Mixed, Overlaps, Recursion, Run, Shared, Split, overlaps};

pub(crate) const CODE: &str = "W0109";
pub(crate) const STACK_CODE: &str = "W0110";

/// What a warning names where the source has no name for it.
pub(crate) const UNNAMED: &str = "a value it works out";

/// Most rules a note lists by name.
const LISTED: usize = 4;

/// A cycle of subroutine calls that waits while values are on a stack.
struct Cycle {
    on: Recursion,
    /// Its subroutines that save values there, by function index. The
    /// first gives its name to the warning.
    saves: Vec<usize>,
}

impl Lowerer<'_> {
    /// Remembers the name a body gives the locals of `b`: the first one,
    /// which declares them.
    pub(crate) fn note_local_name(&mut self, name: Ident, b: Binding) {
        match b {
            Binding::Local(id) => {
                self.local_names.entry(id).or_insert(name);
            }
            Binding::Agg(k) => {
                for l in &self.agg_binds[k as usize].leaves {
                    if let Leaf::P(Place {
                        base: PlaceBase::Local(id),
                        ..
                    }) = l
                    {
                        self.local_names.entry(*id).or_insert(name);
                    }
                }
            }
            _ => {}
        }
    }

    /// Warns of every subroutine whose runs share what they keep across a
    /// wait, unless W0106 or W0112 said it, and of all recursion whose runs
    /// mix what they keep on a stack. Once every body is lowered and the
    /// spills are placed. `reach[f][g]`: subroutine `f` calls `g`.
    pub(crate) fn warn_shared_waits(&mut self, reach: &[Vec<bool>]) {
        let rule_of = self.rules_of_subs();
        let cycles = self.waiting_cycles(reach, &rule_of);
        let on: Vec<Recursion> = cycles.iter().map(|c| c.on).collect();
        let found = self.overlaps(&rule_of, &on);
        self.warn_mixed(&cycles, &found, reach);
        for s in &found.shared {
            let fi = rule_of.iter().position(|&r| r == Some(s.rule));
            if let Some(fi) = fi
                && !self.shared_said.contains(&fi)
            {
                self.warn_shared_wait(fi, s);
            }
        }
    }

    /// The rule of each subroutine, by function index.
    fn rules_of_subs(&self) -> Vec<Option<usize>> {
        let mut by_slot = [None; 256];
        for (i, r) in self.rules.iter().enumerate() {
            if let EventHeader::Subroutine(s) = r.event {
                by_slot[usize::from(s.0)] = Some(i);
            }
        }
        (self.fns.iter())
            .map(|f| f.sub.and_then(|s| by_slot[usize::from(s.0)]))
            .collect()
    }

    fn overlaps(&self, rule_of: &[Option<usize>], recursions: &[Recursion]) -> Overlaps {
        let own = |_: VarScope, v: u16| {
            let id = v.checked_sub(VIRTUAL_BASE).filter(|_| v != u16::MAX)?;
            let l = self.locals.get(usize::from(id))?;
            let fi = l.owner.checked_sub(SUB_OWNER_BASE)? as usize;
            // The result is written as the body returns: no wait comes
            // between that and the caller's read.
            let ret = (self.sub_sigs.get(fi)?.as_ref()).and_then(|s| s.ret.as_ref());
            if ret.is_some_and(|r| r.1.contains(&u32::from(id))) {
                return None;
            }
            rule_of.get(fi).copied().flatten()
        };
        let again = |id: ActionId, args: &[ExprId]| {
            super::live::reevaluated(&self.b, self.cat.action(id), args)
        };
        overlaps(&self.b.prog, &self.rules, &own, &again, recursions)
    }

    /// The recursion that waits while a call of it has values on a stack.
    fn waiting_cycles(&self, reach: &[Vec<bool>], rule_of: &[Option<usize>]) -> Vec<Cycle> {
        let mut out: Vec<Cycle> = Vec::new();
        for s in (self.spills.iter()).filter(|s| self.really_waits[s.callee]) {
            let f = (s.owner - SUB_OWNER_BASE) as usize;
            let scope = self.locals[s.stack as usize].scope;
            let with = |c: &&mut Cycle| {
                let g = c.saves[0];
                c.on.scope == scope && (g == f || (reach[f][g] && reach[g][f]))
            };
            if let Some(c) = out.iter_mut().find(with) {
                if !c.saves.contains(&f) {
                    c.saves.push(f);
                }
            } else if let Some(rule) = rule_of[f] {
                out.push(Cycle {
                    on: Recursion { rule, scope },
                    saves: vec![f],
                });
            }
        }
        out
    }

    fn warn_mixed(&mut self, cycles: &[Cycle], found: &Overlaps, reach: &[Vec<bool>]) {
        let names: Vec<String> = (found.groups.iter())
            .map(|g| match &g[..] {
                [_] => "it".to_string(),
                _ => self.sub_names(g.iter().map(|&c| cycles[c].saves[0])),
            })
            .collect();
        for m in &found.mixed {
            // Of this cycle only: others on the stack are still said.
            let f = cycles[m.recursion].saves[0];
            let in_cycle = |g: usize| g == f || (reach[f][g] && reach[g][f]);
            let silenced = |g: usize| self.allowed(STACK_CODE, self.fn_decl(g).name.span);
            if !(0..self.fns.len()).any(|g| in_cycle(g) && silenced(g)) {
                self.warn_mixed_stack(cycles, m, &found.runs, &names);
            }
        }
    }

    /// W0110 for the recursion `m`.
    fn warn_mixed_stack(&mut self, cycles: &[Cycle], m: &Mixed, all: &[Run], names: &[String]) {
        let Cycle { on, saves } = &cycles[m.recursion];
        let fi = saves[0];
        let per_player = on.scope == VarScope::Player;
        let runs: Vec<&Run> = m.runs.iter().map(|&i| &all[i]).collect();
        let others = m.others.iter().map(|&(i, _)| &all[i]);
        let together: Vec<&Run> = runs.iter().copied().chain(others).collect();
        let of = if m.others.is_empty() {
            "it"
        } else {
            "it or other recursion on that stack"
        };
        let clash = self.clash(
            &together,
            of,
            per_player,
            [
                "their run mixes its saved values with the first's",
                "their saved values mix",
                "their saved values mix",
            ],
        );
        let notes = self.about_stack(cycles, m, all);
        let help = ways_apart(m, per_player, &self.sub_names(saves.iter().copied()), names);
        let (n, span) = (self.sub_name(fi), self.fn_decl(fi).name.span);
        let d = self.warn(
            STACK_CODE,
            format!(
                "`{n}` saves values on the stack across a recursive call that waits, and {clash}"
            ),
            span,
        );
        d.notes.extend(notes);
        d.help.extend(help);
    }

    /// What to note of `m`: its stack, and who runs what on it.
    fn about_stack(&self, cycles: &[Cycle], m: &Mixed, all: &[Run]) -> Vec<String> {
        let Cycle { on, saves } = &cycles[m.recursion];
        let stack = match on.scope {
            VarScope::Player => "one stack for each player",
            VarScope::Global => "one stack for the whole game",
        };
        let runs: Vec<&Run> = m.runs.iter().map(|&i| &all[i]).collect();
        let mut notes = vec![
            format!("recursive calls keep the caller's values on {stack}, not one for each run"),
            format!("run by {}", self.run_names(&runs)),
        ];
        if !m.others.is_empty() {
            let each = m.others.iter().map(|&(i, c)| {
                let of = self.sub_names([cycles[c].saves[0]]);
                format!("{} runs {of}", self.run_name(&all[i]))
            });
            notes.push(format!("{}, on the same stack", listed(each)));
        }
        notes.extend(self.about_copy(saves[0]));
        notes
    }

    /// What a warning calls function `f`: a method with its type, as other
    /// types may have one of that name.
    pub(crate) fn sub_name(&self, f: usize) -> String {
        let (info, name) = (&self.fns[f], self.name(self.fn_decl(f).name.sym));
        let of = (info.self_ty).or_else(|| info.of_struct.map(|s| Type::of(Base::Struct(s))));
        of.map_or(name.to_string(), |t| format!("{}::{name}", self.ty_str(t)))
    }

    /// The names of subroutines, once each (a generic one may be several).
    fn sub_names(&self, fns: impl IntoIterator<Item = usize>) -> String {
        let mut names: Vec<String> = Vec::new();
        for f in fns {
            let n = format!("`{}`", self.sub_name(f));
            if !names.contains(&n) {
                names.push(n);
            }
        }
        listed(names.into_iter())
    }

    /// How `runs` overlap, which run `of`: one that overlaps itself, for
    /// one slot or for several players, or two or more. `then` says what
    /// comes of it in each case.
    fn clash(&self, runs: &[&Run], of: &str, per_player: bool, then: [&str; 3]) -> String {
        match runs {
            [one] if one.one_slot() => format!(
                "{} can overlap itself: if another player takes the slot during the wait, {}",
                self.run_name(one),
                then[0]
            ),
            [one] => format!(
                "{} runs {of} for several players at once: {}",
                self.run_name(one),
                then[1]
            ),
            _ => {
                let what = if runs.iter().any(|r| r.started.is_some()) {
                    "runs of"
                } else {
                    "rules that run"
                };
                let whose = if per_player {
                    " for the same player"
                } else {
                    ""
                };
                let n = runs.len();
                format!("{n} {what} {of}{whose} can overlap: {}", then[2])
            }
        }
    }

    fn warn_shared_wait(&mut self, fi: usize, s: &Shared) {
        let span = self.fn_decl(fi).name.span;
        if self.allowed(CODE, span) {
            return;
        }
        let n = self.sub_name(fi);
        let names = self.shared_names(fi, &s.vars);
        let when = if s.read_after.is_empty() {
            "during"
        } else {
            "after"
        };
        let it = if names.len() > 1 { "them" } else { "it" };
        let reads = if names.is_empty() {
            "uses a value it worked out before a wait".to_string()
        } else {
            format!("reads {} {when} a wait", names.join(", "))
        };
        let per_player = s.vars.iter().any(|v| v.0 == VarScope::Player);
        let runs: Vec<&Run> = s.runs.iter().collect();
        let clash = self.clash(
            &runs,
            "it",
            per_player,
            [
                &format!("their run overwrites {it}"),
                "each overwrites the others'",
                &format!("one that starts during the wait overwrites {it}"),
            ],
        );
        let set = if per_player {
            "one set for each player"
        } else {
            "one set for the whole game"
        };
        let runs = self.run_names(&runs);
        let reread = match &self.shared_names(fi, &s.reread)[..] {
            [] => "that value".to_string(),
            names => names.join(", "),
        };
        let help = ways_out(s, it, per_player);
        let d = self.warn(CODE, format!("`{n}` {reads}, and {clash}"), span);
        d.notes.push(format!(
            "a subroutine's parameters and locals are variables of its own, {set}, not one for each call"
        ));
        d.notes.push(format!("run by {runs}"));
        if !s.reread.is_empty() {
            d.notes.push(format!(
                "the game goes on evaluating {reread} during the wait, for an action before it that goes on reading its arguments (a chase, a text, an effect, a `start_..` action)"
            ));
        }
        d.help.extend(help);
    }

    /// The names the source gives `vars`, once each: the
    /// parameters, then the locals as they are declared.
    fn shared_names(&self, fi: usize, vars: &[(VarScope, u16)]) -> Vec<String> {
        let mut ids: Vec<u32> = (vars.iter())
            .map(|v| u32::from(v.1 - VIRTUAL_BASE))
            .collect();
        ids.sort_unstable();
        self.source_names(Some(fi), &ids)
    }

    /// The names the source gives locals `ids` of subroutine `fi`, or of a
    /// rule, once each.
    pub(crate) fn source_names(&self, fi: Option<usize>, ids: &[u32]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for &id in ids {
            if let Some(n) = self.source_name(fi, id)
                && !out.contains(&n)
            {
                out.push(n);
            }
        }
        out
    }

    /// What the source calls local `id` of subroutine `fi` (or of a rule);
    /// `None` for a temporary of the compiler's.
    fn source_name(&self, fi: Option<usize>, id: u32) -> Option<String> {
        let Some(name) = self.local_names.get(&id) else {
            let n = self.name(self.locals[id as usize].name);
            return (!n.starts_with('_')).then(|| format!("`{n}`"));
        };
        let n = self.name(name.sym);
        let within = |f: usize| {
            let sp = self.fn_item(f).span;
            sp.lo <= name.span.lo && name.span.lo < sp.hi
        };
        if fi.is_some_and(within) {
            return Some(format!("`{n}`"));
        }
        // Of a function written in place of its call.
        let of = (0..self.fns.len()).find(|&f| within(f));
        Some(match of {
            Some(f) => format!("`{n}` of `{}`", self.sub_name(f)),
            None => format!("`{n}`"),
        })
    }

    fn run_name(&self, r: &Run) -> String {
        let rule = &self.rules[r.rule];
        let place = match rule.event {
            EventHeader::Subroutine(_) => format!("`{}`", self.sub_name_of_rule(r.rule)),
            _ => format!("rule \"{}\"", rule.name),
        };
        match r.started {
            Some(sub) => format!(
                "`start_rule({}, ..)` in {place}",
                self.sub_name_of_rule(sub)
            ),
            None => place,
        }
    }

    /// What a warning calls the subroutine whose rule is number `rule`.
    fn sub_name_of_rule(&self, rule: usize) -> String {
        let rule = &self.rules[rule];
        let of = match rule.event {
            EventHeader::Subroutine(s) => self.fns.iter().position(|f| f.sub == Some(s)),
            _ => None,
        };
        of.map_or_else(|| rule.name.to_string(), |f| self.sub_name(f))
    }

    fn run_names(&self, runs: &[&Run]) -> String {
        listed(runs.iter().map(|r| self.run_name(r)))
    }
}

/// The first of `names`, and how many more there are.
fn listed(names: impl ExactSizeIterator<Item = String>) -> String {
    let more = names.len().saturating_sub(LISTED);
    let mut names: Vec<String> = names.take(LISTED).collect();
    if more > 0 {
        names.push(format!("{more} more"));
    }
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// The rule that can be the only one to run something, as its callers are.
/// One rule is one run for each player, so on what the whole game shares it
/// must be a global rule, or each player must have their own first.
#[derive(Clone, Copy)]
enum OneRule {
    /// Any: each player has their own.
    Any,
    /// Any, once `#[subroutine(player)]` gives each player their own.
    Split,
    /// A global rule: they all are.
    Global,
}

impl OneRule {
    /// To have only one run of `what`. A `start_rule` in the rule, or in
    /// what it calls, makes a run beside it.
    fn text(self, what: &str) -> String {
        let (first, rule) = match self {
            OneRule::Any => ("", "rule"),
            OneRule::Split => ("with `#[subroutine(player)]`, ", "rule"),
            OneRule::Global => ("", "global rule"),
        };
        format!(
            "{first}call {what} from one {rule} only, without `start_rule` anywhere on the way, or "
        )
    }
}

/// How to keep the runs of `what` apart in time, and how to say so: turns
/// are not followed. `one`: what one rule could run alone, if one can.
fn take_turns(one: Option<(OneRule, &str)>, what: &str, per_player: bool, code: &str) -> String {
    let flag = if per_player {
        "a player variable"
    } else {
        "a global variable"
    };
    let one = one.map_or(String::new(), |(rule, all)| rule.text(all));
    let any = if what == "it" { "" } else { "any of " };
    format!(
        "or make the callers take turns: {one}let each wait until {flag} says that no other is running {any}{what}; then `#[allow({code})]` on the subroutine silences this"
    )
}

/// That a set or a stack (`own`) for each player helps, on `subs`.
fn for_each_player(subs: &str, own: &str, same_player: bool) -> String {
    let still = if same_player {
        " (two rules of the same player still share it)"
    } else {
        ""
    };
    format!(
        "every caller is a player's rule: `#[subroutine(player)]`{subs} gives each player a {own} of their own{still}"
    )
}

/// What to do about `m`, the best way first. `saves`: the subroutines of
/// it that keep values on the stack; `names`: those of each group.
fn ways_apart(m: &Mixed, per_player: bool, saves: &str, names: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    if m.split != Split::No {
        let same_player = m.split != Split::Apart;
        out.push(for_each_player(
            &format!(" on {saves}"),
            "stack",
            same_player,
        ));
    }
    out.push("wait before or after the recursion, not inside it".to_string());
    let here = &names[m.group][..];
    let one = match m.split {
        Split::SamePlayer(g) => Some((OneRule::Split, &names[g][..])),
        Split::Apart => None,
        Split::No if per_player => Some((OneRule::Any, here)),
        Split::No => m.global_only.then_some((OneRule::Global, here)),
    };
    out.push(take_turns(one, here, per_player, STACK_CODE));
    out
}

/// What to do about `s`, the best way first.
fn ways_out(s: &Shared, it: &str, per_player: bool) -> Vec<String> {
    let mut out = Vec::new();
    if s.set_per_player_helps {
        out.push(for_each_player("", "set", s.same_player));
    }
    if !s.read_after.is_empty() {
        out.push(format!(
            "finish with {it} before the first wait, or work {it} out again after each wait"
        ));
    }
    if !s.reread.is_empty() {
        out.push("where the action need not follow a change, give it the re-evaluation option `None` (`false` where the option is a `Bool`), or in a text, an effect or an icon made with `create_..` (not `create_projectile_effect`) wrap the argument in `evaluate_once(..)`".to_string());
    }
    let one = match () {
        () if per_player => Some(OneRule::Any),
        () if s.set_per_player_helps => s.same_player.then_some(OneRule::Split),
        () => s.global_only.then_some(OneRule::Global),
    };
    out.push(take_turns(one.map(|o| (o, "it")), "it", per_player, CODE));
    out
}
