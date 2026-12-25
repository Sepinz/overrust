//! Which locals a run has set since its last wait, followed through the
//! branches of a body.

use overrust_workshop::ir::VarIdx;
use std::collections::HashMap;

/// The locals set since the last wait. A branch is taken back by what it
/// set, so its cost is that of the branch, not of every local there is.
#[derive(Default)]
pub(super) struct Fresh {
    /// When each was set.
    set: HashMap<VarIdx, u32>,
    /// What `set` had for each one set, to take it back.
    was: Vec<(VarIdx, Option<u32>)>,
    now: u32,
    /// The time of the last wait: what was set by then is not fresh.
    waited: u32,
    version: u32,
}

/// A place in a body: what was set by then, and its last wait.
#[derive(Clone, Copy)]
pub(super) struct Mark {
    set: usize,
    waited: u32,
}

impl Mark {
    /// This place, but with the last wait of either.
    pub(super) fn later(self, other: Mark) -> Mark {
        Mark {
            waited: self.waited.max(other.waited),
            ..self
        }
    }
}

impl Fresh {
    pub(super) fn has(&self, v: VarIdx) -> bool {
        self.set.get(&v).is_some_and(|&t| t > self.waited)
    }

    /// `v` is set.
    pub(super) fn add(&mut self, v: VarIdx) {
        if !self.has(v) {
            self.now += 1;
            self.version += 1;
            self.was.push((v, self.set.insert(v, self.now)));
        }
    }

    /// A wait, or what may be one: another run may set any of them.
    pub(super) fn wait(&mut self) {
        self.waited = self.now;
        self.version += 1;
    }

    pub(super) fn mark(&self) -> Mark {
        Mark {
            set: self.was.len(),
            waited: self.waited,
        }
    }

    /// Goes back to `to`; gives the place left.
    pub(super) fn back_to(&mut self, to: Mark) -> Mark {
        let from = self.mark();
        for (v, t) in self.was.drain(to.set..).rev() {
            match t {
                Some(t) => self.set.insert(v, t),
                None => self.set.remove(&v),
            };
        }
        self.waited = to.waited;
        self.version += 1;
        from
    }

    /// Changes with what [`Fresh::has`] says.
    pub(super) fn version(&self) -> u32 {
        self.version
    }
}
