//! W0109: a subroutine that waits keeps parameters or locals across the
//! wait, and another run of it can start meanwhile. They are variables of
//! the subroutine, so that run overwrites them. Which ones, and which runs
//! overlap, is worked out from the lowered program
//! (`overrust_workshop::analysis::shared_waits`); here they get the names
//! the source gives them, and each case its way out.

use super::stmt::{Place, PlaceBase};
use super::structs::Leaf;
use super::subcall::SUB_OWNER_BASE;
use super::*;
use overrust_catalog::ActionId;
use overrust_workshop::analysis::{Run, Shared, shared_waits};

pub(crate) const CODE: &str = "W0109";

/// Most rules a note lists by name.
const LISTED: usize = 4;

impl Lowerer<'_> {
    /// Remembers the name a subroutine's body gives the locals of `b`: the
    /// first one, which declares them.
    pub(crate) fn note_local_name(&mut self, name: Ident, b: Binding) {
        if self.cur_sub.is_none() {
            return;
        }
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
    /// wait, unless W0106 or W0112 said it. Once every body is lowered.
    pub(crate) fn warn_shared_waits(&mut self) {
        // The rule of each subroutine, by function index.
        let rule_of: Vec<Option<usize>> = {
            let mut by_slot = [None; 256];
            for (i, r) in self.rules.iter().enumerate() {
                if let EventHeader::Subroutine(s) = r.event {
                    by_slot[usize::from(s.0)] = Some(i);
                }
            }
            (self.fns.iter())
                .map(|f| f.sub.and_then(|s| by_slot[usize::from(s.0)]))
                .collect()
        };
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
        for s in shared_waits(&self.b.prog, &self.rules, &own, &again) {
            let fi = rule_of.iter().position(|&r| r == Some(s.rule));
            if let Some(fi) = fi
                && !self.shared_said.contains(&fi)
            {
                self.warn_shared_wait(fi, &s);
            }
        }
    }

    fn warn_shared_wait(&mut self, fi: usize, s: &Shared) {
        let f = self.fn_decl(fi);
        let span = f.name.span;
        if self.allowed(CODE, span) {
            return;
        }
        let n = self.name(f.name.sym).to_string();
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
        let clash = match &s.runs[..] {
            [one] if one.one_slot() => format!(
                "{} can overlap itself: if another player takes the slot during the wait, their run overwrites {it}",
                self.run_name(one)
            ),
            [one] => format!(
                "{} runs it for several players at once: each overwrites the others'",
                self.run_name(one)
            ),
            runs => format!(
                "{} {}can overlap: one that starts during the wait overwrites {it}",
                if runs.iter().any(|r| r.started.is_some()) {
                    format!("{} runs of it", runs.len())
                } else {
                    format!("{} rules that run it", runs.len())
                },
                if per_player {
                    "for the same player "
                } else {
                    ""
                }
            ),
        };
        let set = if per_player {
            "one set for each player"
        } else {
            "one set for the whole game"
        };
        let runs = self.run_names(&s.runs);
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
        let mut out: Vec<String> = Vec::new();
        for id in ids {
            if let Some(n) = self.source_name(fi, id)
                && !out.contains(&n)
            {
                out.push(n);
            }
        }
        out
    }

    /// What the source calls local `id` of subroutine `fi`; `None` for a
    /// temporary of the compiler's.
    fn source_name(&self, fi: usize, id: u32) -> Option<String> {
        let Some(name) = self.local_names.get(&id) else {
            let n = self.name(self.locals[id as usize].name);
            return (!n.starts_with('_')).then(|| format!("`{n}`"));
        };
        let n = self.name(name.sym);
        let within = |f: usize| {
            let sp = self.fn_item(f).span;
            sp.lo <= name.span.lo && name.span.lo < sp.hi
        };
        if within(fi) {
            return Some(format!("`{n}`"));
        }
        // Of a function written in place of its call.
        let of = (0..self.fns.len()).find(|&f| within(f));
        Some(match of {
            Some(f) => format!("`{n}` of `{}`", self.name(self.fn_decl(f).name.sym)),
            None => format!("`{n}`"),
        })
    }

    fn run_name(&self, r: &Run) -> String {
        let rule = &self.rules[r.rule];
        let place = match rule.event {
            EventHeader::Subroutine(_) => format!("`{}`", rule.name),
            _ => format!("rule \"{}\"", rule.name),
        };
        match r.started {
            Some(sub) => format!("`start_rule({}, ..)` in {place}", self.rules[sub].name),
            None => place,
        }
    }

    fn run_names(&self, runs: &[Run]) -> String {
        let mut names: Vec<String> = (runs.iter().take(LISTED).map(|r| self.run_name(r))).collect();
        if runs.len() > LISTED {
            names.push(format!("{} more", runs.len() - LISTED));
        }
        match names.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
            _ => names.concat(),
        }
    }
}

/// What to do about `s`, the best way first.
fn ways_out(s: &Shared, it: &str, per_player: bool) -> Vec<String> {
    let mut out = Vec::new();
    if s.set_per_player_helps {
        let still = if s.same_player {
            " (two rules of the same player still share it)"
        } else {
            ""
        };
        out.push(format!(
            "every caller is a player's rule: `#[subroutine(player)]` gives each player a set of their own{still}"
        ));
    }
    if !s.read_after.is_empty() {
        out.push(format!(
            "finish with {it} before the first wait, or work {it} out again after each wait"
        ));
    }
    if !s.reread.is_empty() {
        out.push("where the action need not follow a change, give it the re-evaluation option `None` (`false` where the option is a `Bool`), or in a text, an effect or an icon made with `create_..` (not `create_projectile_effect`) wrap the argument in `evaluate_once(..)`".to_string());
    }
    let flag = if per_player {
        "a player variable"
    } else {
        "a global variable"
    };
    out.push(format!(
        "or make the callers take turns: run it from one rule only, or let each wait until {flag} says that no other is running it; then `#[allow({CODE})]` on the subroutine silences this"
    ));
    out
}
