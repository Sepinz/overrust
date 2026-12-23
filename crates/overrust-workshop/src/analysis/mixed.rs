//! Recursion that waits while it keeps values on a stack, and runs of it
//! that overlap (W0110). The runs are those of `shared.rs`; what they
//! share here is the stack.
//!
//! There is one stack for the game and one for each player, whatever the
//! recursion: two runs mix their values when both are in recursion that
//! waits on one stack, be it one subroutine or two. Each takes back what is
//! on top, which may be the other's. Recursion that never waits leaves the
//! stack as it was before any other rule runs.

use super::shared::{Kinds, Run};
use crate::ir::VarScope;

/// Recursion that waits while values are on the stack of `scope`.
#[derive(Clone, Copy, Debug)]
pub struct Recursion {
    /// The rule of one of its subroutines: what runs one may run them all.
    pub rule: usize,
    pub scope: VarScope,
}

/// Recursion whose runs mix their saved values with another run's. Runs are
/// indices into [`super::Overlaps::runs`].
#[derive(Clone, Debug)]
pub struct Mixed {
    /// Which of the recursions given.
    pub recursion: usize,
    /// The runs of it that clash: one that overlaps itself, or one or more
    /// that overlap each other or one of `others`.
    pub runs: Vec<usize>,
    /// The runs of other recursion on the stack that overlap those, and
    /// which it is.
    pub others: Vec<(usize, usize)>,
    /// What clashes with it on its stack, with itself: one of the groups.
    pub group: usize,
    /// What a stack for each player would do, if this is the game's.
    pub split: Split,
    /// Every run on the stack comes from global rules: one can do it all.
    pub global_only: bool,
}

/// What a stack for each player does for recursion on the game's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Split {
    /// Nothing: a run of it has no player to keep one on.
    No,
    /// It keeps all runs apart.
    Apart,
    /// Runs of one player still clash: of this group.
    SamePlayer(usize),
}

/// The `recursions` that mix, and their groups.
pub(super) fn mixed(
    recursions: &[Recursion],
    runs: &[(Run, Vec<bool>)],
    kinds: &Kinds,
) -> (Vec<Mixed>, Vec<Vec<usize>>) {
    let on = |scope| move |c: usize| recursions[c].scope == scope;
    let reach = |c: usize| runs.iter().filter(move |r| r.1[recursions[c].rule]);
    let has_player = |c: usize| reach(c).all(|r| r.0.has_player());
    let own: Vec<bool> = (0..recursions.len())
        .map(|c| recursions[c].scope == VarScope::Player || has_player(c))
        .collect();
    let mut groups = Vec::new();
    // Each player's stack: as it is, and with all on it that could be.
    let player = Stack::of_players(recursions, &on(VarScope::Player), runs, kinds, &mut groups);
    let could = Stack::of_players(recursions, &|c| own[c], runs, kinds, &mut groups);
    let game = Stack::of_game(recursions, &on(VarScope::Global), runs, &mut groups);
    let global_only = game.runs.iter().all(|&(i, _)| runs[i].0.global_only());
    let mut out = Vec::new();
    for (recursion, r) in recursions.iter().enumerate() {
        let global = r.scope == VarScope::Global;
        let stack = if global { &game } else { &player };
        let Some(group) = stack.group[recursion] else {
            continue;
        };
        let (of, rest): (Vec<_>, Vec<_>) = (stack.runs.iter())
            .filter(|(i, _)| stack.clash[*i])
            .partition(|(i, _)| runs[*i].1[r.rule]);
        let of: Vec<usize> = of.into_iter().map(|&(i, _)| i).collect();
        let meets = kinds.met_by(&of);
        out.push(Mixed {
            recursion,
            runs: of,
            others: (rest.into_iter().copied())
                .filter(|&(i, _)| global || meets[kinds.kind[i]])
                .collect(),
            group,
            split: match could.group[recursion] {
                _ if !global || !own[recursion] => Split::No,
                None => Split::Apart,
                Some(g) => Split::SamePlayer(g),
            },
            global_only: global && global_only,
        });
    }
    (out, groups)
}

/// What runs on a stack.
struct Stack {
    /// The runs that reach recursion on it, each with the first it reaches.
    runs: Vec<(usize, usize)>,
    /// By run: it overlaps another here, or itself.
    clash: Vec<bool>,
    /// By recursion: its group, if a run of it clashes.
    group: Vec<Option<usize>>,
}

impl Stack {
    /// Of the recursions `on` it, with nothing known of clashes.
    fn of(
        recursions: &[Recursion],
        on: &dyn Fn(usize) -> bool,
        runs: &[(Run, Vec<bool>)],
    ) -> Stack {
        let on: Vec<usize> = (0..recursions.len()).filter(|&c| on(c)).collect();
        let first = |reach: &[bool]| on.iter().copied().find(|&c| reach[recursions[c].rule]);
        Stack {
            runs: (runs.iter().enumerate())
                .filter_map(|(i, (_, reach))| Some((i, first(reach)?)))
                .collect(),
            clash: vec![false; runs.len()],
            group: vec![None; recursions.len()],
        }
    }

    /// The game's: any two runs overlap, whoever they run for.
    fn of_game(
        recursions: &[Recursion],
        on: &dyn Fn(usize) -> bool,
        runs: &[(Run, Vec<bool>)],
        groups: &mut Vec<Vec<usize>>,
    ) -> Stack {
        let mut s = Stack::of(recursions, on, runs);
        let several = s.runs.len() > 1;
        for &(i, _) in &s.runs {
            s.clash[i] = several || runs[i].0.many();
        }
        let all: Vec<usize> = (0..recursions.len())
            .filter(|&c| on(c) && s.clashes(recursions[c], runs))
            .collect();
        s.add_group(all, groups);
        s
    }

    /// One for each player: runs overlap that may be of one player.
    fn of_players(
        recursions: &[Recursion],
        on: &dyn Fn(usize) -> bool,
        runs: &[(Run, Vec<bool>)],
        kinds: &Kinds,
        groups: &mut Vec<Vec<usize>>,
    ) -> Stack {
        let mut s = Stack::of(recursions, on, runs);
        let of: Vec<usize> = s.runs.iter().map(|&(i, _)| kinds.kind[i]).collect();
        for (&(i, _), meets) in s.runs.iter().zip(kinds.meeting(&of)) {
            s.clash[i] = meets;
        }
        // By recursion: the kinds of its runs that clash.
        let mut left: Vec<(usize, Vec<bool>)> = (0..recursions.len())
            .filter(|&c| on(c) && s.clashes(recursions[c], runs))
            .map(|c| {
                let mut has = vec![false; kinds.meets.len()];
                (0..runs.len())
                    .filter(|&i| s.clash[i] && runs[i].1[recursions[c].rule])
                    .for_each(|i| has[kinds.kind[i]] = true);
                (c, has)
            })
            .collect();
        let mut here = vec![false; kinds.meets.len()];
        (s.runs.iter().filter(|r| s.clash[r.0])).for_each(|r| here[kinds.kind[r.0]] = true);
        while let Some((_, first)) = left.first() {
            let linked = link(first.clone(), &here, &left, kinds);
            let (group, rest) = left
                .into_iter()
                .partition(|(_, has)| has.iter().zip(&linked).any(|(h, l)| *h && *l));
            let group: Vec<(usize, Vec<bool>)> = group;
            s.add_group(group.into_iter().map(|(c, _)| c).collect(), groups);
            left = rest;
        }
        s
    }

    fn clashes(&self, r: Recursion, runs: &[(Run, Vec<bool>)]) -> bool {
        (self.runs.iter()).any(|&(i, _)| self.clash[i] && runs[i].1[r.rule])
    }

    fn add_group(&mut self, of: Vec<usize>, groups: &mut Vec<Vec<usize>>) {
        of.iter().for_each(|&c| self.group[c] = Some(groups.len()));
        groups.push(of);
    }
}

/// `from` and every kind that clashes with one of them: a run of it may be
/// of the same player, or runs the same recursion.
fn link(
    mut from: Vec<bool>,
    here: &[bool],
    recursions: &[(usize, Vec<bool>)],
    kinds: &Kinds,
) -> Vec<bool> {
    let mut todo: Vec<usize> = (0..from.len()).filter(|&k| from[k]).collect();
    let mut joined = vec![false; recursions.len()];
    while let Some(k) = todo.pop() {
        let mut add = |o: usize| {
            if !std::mem::replace(&mut from[o], true) {
                todo.push(o);
            }
        };
        (0..here.len())
            .filter(|&o| here[o] && kinds.meets[k][o])
            .for_each(&mut add);
        for (r, (_, has)) in recursions.iter().enumerate() {
            if has[k] && !std::mem::replace(&mut joined[r], true) {
                (0..has.len()).filter(|&o| has[o]).for_each(&mut add);
            }
        }
    }
    from
}
