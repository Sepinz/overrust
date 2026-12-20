//! The lean profile runs: [`super::profile_counts`] and its on-change
//! form count how often each action runs and nothing else; the marked
//! form also takes what the run had done every so many ticks ([`Mark`]),
//! for the size goal's research tool (`overrust-compiler`'s `size_work`
//! example).

use super::{Config, Outcome, Profile, Program, Sim, TICK};

/// What a run had done by the end of a tick
/// ([`profile_counts_on_change_marked`]).
#[doc(hidden)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mark {
    /// Ticks run.
    pub ticks: u32,
    /// Actions run, and values evaluated outside rule conditions, so far.
    pub actions: u64,
    pub values: u64,
    /// Runs of each rule's flat actions so far, as [`Profile::counts`].
    pub counts: Vec<Vec<u64>>,
}

/// [`profile_counts`] under the on-change models: the outcome and the
/// counts are [`profile_on_change`]'s, its cost counting condition checks
/// as that one's does, without the values per entry, condition statistics
/// or patterns, which take most of its time.
pub fn profile_counts_on_change(prog: &Program, cfg: &Config) -> (Outcome, Profile) {
    let mut sim = Sim::<false>::new(prog, cfg);
    sim.watch_conditions();
    counts_run(sim, cfg)
}

/// [`profile_counts_on_change`], with what the run had done at the end
/// of every `mark` ticks ([`Mark`]), in order: what the size goal's
/// research tool reads work at the marks of one long run by
/// (`overrust-compiler`'s `size_work` example, a research aid).
#[doc(hidden)]
pub fn profile_counts_on_change_marked(
    prog: &Program,
    cfg: &Config,
    mark: u32,
) -> (Outcome, Profile, Vec<Mark>) {
    let mut sim = Sim::<false>::new(prog, cfg);
    sim.watch_conditions();
    sim.marks = Some((mark.max(1), Vec::new()));
    let mut marks = Vec::new();
    let (o, p) = counts_run_marked(sim, cfg, &mut marks);
    (o, p, marks)
}

pub(super) fn counts_run(sim: Sim<'_, false>, cfg: &Config) -> (Outcome, Profile) {
    counts_run_marked(sim, cfg, &mut Vec::new())
}

fn counts_run_marked(
    mut sim: Sim<'_, false>,
    cfg: &Config,
    marks: &mut Vec<Mark>,
) -> (Outcome, Profile) {
    sim.profile = Some(sim.code.iter().map(|c| vec![0; c.len()]).collect());
    sim.log_effects = false;
    sim.run_ticks(cfg, None);
    if let Some((_, taken)) = sim.marks.take() {
        *marks = (taken.into_iter())
            .map(|m| Mark {
                counts: sim.per_rule(m.counts),
                ..m
            })
            .collect();
    }
    let p = sim.profile.take().unwrap_or_default();
    let counts = sim.per_rule(p);
    let seconds = f64::from(sim.tick + 1) * TICK;
    let prof = Profile {
        low: counts.clone(),
        counts,
        seconds,
        parked: std::mem::take(&mut sim.parked),
        ..Profile::default()
    };
    (sim.outcome(), prof)
}

impl<const OBS: bool> Sim<'_, OBS> {
    /// At the end of tick `tick`, what the run had done, when it is a
    /// marked run and the tick ends a mark.
    pub(super) fn take_mark(&mut self, tick: u32) {
        if let Some((every, marks)) = self.marks.as_mut()
            && (tick + 1).is_multiple_of(*every)
        {
            marks.push(Mark {
                ticks: tick + 1,
                actions: self.cost.actions,
                values: self.cost.values - self.cost.condition_values,
                counts: self.profile.clone().unwrap_or_default(),
            });
        }
    }
}
