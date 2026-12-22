//! What the work measure ([`super::work`]) knows of the paths through a
//! part of an action list: over them, the most work from its start to its
//! first wait (`to_y`), from its last wait to its end (`from_y`), between
//! two waits inside it (`inner`), and through it without waiting (`thru`).
//! `NEG` means no such path, `f64::INFINITY` a path whose length the
//! analysis cannot bound.

pub(super) const NEG: f64 = f64::NEG_INFINITY;

/// The work of two parts of one path: none (`NEG`) if either has none,
/// also beside an unbounded one.
fn add(first: f64, second: f64) -> f64 {
    if first == NEG || second == NEG {
        NEG
    } else {
        first + second
    }
}

/// The heaviest paths of each kind.
#[derive(Clone, Copy, Debug)]
pub(super) struct Seg {
    pub thru: f64,
    pub to_y: f64,
    pub from_y: f64,
    pub inner: f64,
}

impl Seg {
    /// No path gets here.
    pub const NONE: Seg = Seg {
        thru: NEG,
        to_y: NEG,
        from_y: NEG,
        inner: NEG,
    };

    /// Whether some path gets to the end of this.
    pub fn reached(self) -> bool {
        self.thru > NEG || self.from_y > NEG
    }

    pub fn plain(c: f64) -> Seg {
        Seg {
            thru: c,
            to_y: NEG,
            from_y: NEG,
            inner: NEG,
        }
    }

    pub fn wait(c: f64) -> Seg {
        Seg {
            thru: NEG,
            to_y: c,
            from_y: 0.0,
            inner: NEG,
        }
    }

    pub fn then(self, b: Seg) -> Seg {
        // Nothing runs after it; the stretches before its waits stand.
        if !self.reached() {
            return self;
        }
        Seg {
            thru: add(self.thru, b.thru),
            to_y: self.to_y.max(add(self.thru, b.to_y)),
            from_y: b.from_y.max(add(self.from_y, b.thru)),
            inner: self.inner.max(b.inner).max(add(self.from_y, b.to_y)),
        }
    }

    /// A whole list: `self` the paths to its end, `back` those that take a
    /// `Loop`, which run on from the start to the first wait or the end.
    pub fn restarted(self, back: Seg) -> Seg {
        let to_y = self.to_y.max(back.to_y);
        Seg {
            thru: self.thru,
            to_y,
            from_y: self.from_y.max(add(back.from_y, self.thru)),
            inner: self
                .inner
                .max(back.inner)
                .max(back.thru)
                .max(back.from_y)
                .max(add(back.from_y, to_y)),
        }
    }

    pub fn or(self, b: Seg) -> Seg {
        Seg {
            thru: self.thru.max(b.thru),
            to_y: self.to_y.max(b.to_y),
            from_y: self.from_y.max(b.from_y),
            inner: self.inner.max(b.inner),
        }
    }

    /// The stretches of `self`, with no way on: each ends where it is.
    pub fn stopped(self) -> Seg {
        Seg {
            thru: NEG,
            to_y: self.to_y,
            from_y: NEG,
            inner: self.inner.max(self.thru).max(self.from_y),
        }
    }

    /// With `extra` work on every stretch that leaves or ends the list:
    /// that of rounds which may have run first.
    pub fn after(self, extra: f64) -> Seg {
        Seg {
            thru: add(self.thru, extra),
            to_y: add(self.to_y, extra),
            from_y: add(self.from_y, extra),
            inner: self.most() + extra,
        }
    }

    /// The body run `n` times (`None`: an unknown number, possibly 0).
    /// `endless` is what an unknown number of turns without a wait adds:
    /// infinity, or nothing where one turn is to be counted.
    pub fn times(self, n: Option<f64>, endless: f64) -> Seg {
        let s = self;
        match n {
            Some(n) if n <= 0.0 => Seg::plain(0.0),
            Some(n) => Seg {
                thru: if s.thru == NEG { NEG } else { n * s.thru },
                to_y: s.to_y.max((n - 1.0) * s.thru.max(0.0) + s.to_y),
                from_y: s.from_y.max(s.from_y + (n - 1.0) * s.thru.max(0.0)),
                inner: if n >= 2.0 {
                    s.inner.max(s.from_y + (n - 2.0) * s.thru.max(0.0) + s.to_y)
                } else {
                    s.inner
                },
            },
            None => {
                let rep = if s.thru > NEG { endless } else { 0.0 };
                Seg {
                    thru: if rep > 0.0 { rep } else { s.thru.max(0.0) },
                    to_y: add(s.to_y, rep),
                    from_y: add(s.from_y, rep),
                    inner: s.inner.max(add(add(s.from_y, s.to_y), rep)),
                }
            }
        }
    }

    /// The body run any number of times up to `n` (`None`: any number).
    pub fn up_to(self, n: Option<f64>, endless: f64) -> Seg {
        match n {
            Some(n) if n > 0.0 => self.times(Some(n), endless).or(Seg::plain(0.0)),
            Some(_) => Seg::plain(0.0),
            None => self.times(None, endless),
        }
    }

    pub fn most(self) -> f64 {
        self.thru
            .max(self.to_y)
            .max(self.from_y)
            .max(self.inner)
            .max(0.0)
    }
}
