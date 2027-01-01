//! Which calls made each effect of a run. An effect names its action
//! (`Effect::at`); where the compiler shares statements between places, the
//! calls say for which of them the action ran. An observer, so that a plain
//! run pays nothing.

use overrust_workshop::ir::Program;
use overrust_workshop::sim::debug::{Control, Observer, Paused, observe};
use overrust_workshop::sim::{Config, Outcome};

/// (action list, position) per subroutine call, outermost first
/// (`ThreadView::frames`).
pub type Frames = Vec<(usize, usize)>;

/// The frames behind what a run did.
#[derive(Debug, Default)]
pub struct Calls {
    /// By index into `Outcome::effects`.
    pub effects: Vec<Frames>,
    /// Of the last action, where a stopped run stopped
    /// (`Outcome::stopped_at`).
    pub last: Frames,
}

impl Calls {
    /// The effects up to `made` that have no frames yet are of the last
    /// action.
    fn note(&mut self, made: usize) {
        if self.effects.len() < made {
            self.effects.resize(made, self.last.clone());
        }
    }
}

impl Observer for Calls {
    fn action(&mut self, p: &mut Paused<'_, '_>) -> Control {
        self.note(p.effects().len());
        self.last.clear();
        self.last.extend_from_slice(p.thread().frames);
        Control::Go
    }
}

/// `simulate_until`, and the calls behind its effects.
pub fn simulate(prog: &Program, cfg: &Config, rule: usize) -> (Outcome, Option<u32>, Calls) {
    let mut calls = Calls::default();
    let (out, ended) = observe(prog, cfg, Some(rule), &mut calls);
    calls.note(out.effects.len());
    (out, ended, calls)
}
