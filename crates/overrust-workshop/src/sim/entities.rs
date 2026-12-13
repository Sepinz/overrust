//! Entities alive in the simulated game: what create actions made and
//! destroy actions have not removed yet. The simulator answers `Text
//! Count`, `Entity Count` and the modification counts from it, and the
//! analysis (`analysis::simulated`) replays a run's actions through it.
//!
//! What the game counts is partly unmeasured: `Text Count` is taken to
//! count HUD, in-world and progress bar texts (check L2), and `Entity
//! Count` effects, beam effects and icons (check L3). A player leaving
//! does not remove what was made for them by another rule (check L6), but
//! takes what their own rules made (entities.ow N3, 2026-12-09: a text
//! made by a bot's player rule went when the bot left; effects and icons
//! are taken to go the same way: [`Live::leave`]). The game keeps at
//! most 128 texts: a creation beyond that makes nothing and leaves `Last
//! Text ID` as it was (check L1, 2026-12-01). The simulator does the same;
//! the analysis replays without the cap, to see how many were asked for.
//! Effects, beam effects and icons stop at 128 as well (entities.ow N4
//! to N6, 2026-12-09: 128 of 200 of each kind alone). There a refused
//! creation does change `Last Created Entity`, once: 129 changes in 200
//! creations, read as null ([`Live::refused`]; pools.ow E3c, 2026-12-12).
//! The three kinds share the 128 (pools.ow E2a, 2026-12-12): a refusal
//! records `fidelity::ENTITY_CAP`.
//!
//! Kinds that end by themselves (damage and heal over time, after their
//! duration) are not tracked: nothing counts them and none re-evaluates.
//! A tracked entity lives until a destroy action removes it; what it
//! keeps evaluating meanwhile is `recurring.rs`.

use super::eval::{CREATIONS, handle};
use super::value::Value;
use crate::ir::Src;
use overrust_catalog::{ActionId, catalog};
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::OnceLock;

/// What a kind of entity counts towards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Counts {
    Text,
    Entity,
    DamageModification,
    HealingModification,
    /// `Assist Count`: the assists started and not stopped (taken to be
    /// what it counts; not measured).
    Assist,
    Other,
}

/// A kind of entity: what creates it and what removes it.
pub(crate) struct Kind {
    pub what: &'static str,
    pub creates: &'static [&'static str],
    /// The one-entity destroy first, then the destroy-all.
    pub destroys: &'static [&'static str],
    /// The game's limit, when known to OverRust.
    pub limit: Option<u32>,
    /// The in-game check that measured `limit`; `None` where the game's
    /// limit is not measured (the simulator then applies none).
    pub limit_check: Option<&'static str>,
    /// The parameter holding a duration after which it ends by itself.
    pub duration: Option<usize>,
    pub counts: Counts,
}

impl Kind {
    /// Effects and beam effects, which still "exist" once destroyed.
    fn is_effect(&self) -> bool {
        self.creates.contains(&"create_effect")
    }

    /// Whether its destroy-all names players: health pools.
    pub(crate) fn player_owned(&self) -> bool {
        self.creates == ["add_health_pool_to_player"]
    }
}

/// [`Live::tracked`] of an object of no [`KINDS`] kind.
const UNTRACKED: u8 = u8::MAX;

/// What `Entity Exists` finds of an entity this run made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Existence {
    Alive,
    /// An effect or beam effect destroyed, or gone with its player.
    DeadEffect,
    /// An icon destroyed, or gone with its player.
    DeadIcon,
    /// An in-world text, shown or destroyed: its id names no entity.
    InWorldText,
    /// A HUD text or a progress bar text, and whether it is shown.
    OtherText(bool),
    /// Another kind (health pools, modifications), removed.
    Gone,
}

impl Existence {
    pub(crate) fn is_true(self) -> bool {
        match self {
            Existence::Alive | Existence::DeadEffect => true,
            Existence::OtherText(shown) => shown,
            Existence::DeadIcon | Existence::InWorldText | Existence::Gone => false,
        }
    }

    /// The ledger entry the answer rests on, if it has one.
    pub(crate) fn rule(self) -> Option<super::fidelity::Rule> {
        use super::fidelity as f;
        match self {
            Existence::DeadEffect => Some(f::EXISTS_DESTROYED),
            Existence::DeadIcon => Some(f::EXISTS_DESTROYED_ICON),
            Existence::InWorldText => Some(f::EXISTS_TEXT),
            Existence::OtherText(_) => Some(f::EXISTS_TEXT_OTHER),
            Existence::Alive | Existence::Gone => None,
        }
    }
}

/// The game's limit on HUD and in-world texts at once (check L1: 128 of
/// 200 created, 2026-12-01).
pub const TEXT_LIMIT: u32 = 128;

/// The game's limit on effects, beam effects and icons at once
/// (entities.ow N4 to N6, 2026-12-09: 128 of 200 created, each kind
/// alone); shared by the three kinds (pools.ow E2a, 2026-12-12:
/// `fidelity::ENTITY_CAP`).
pub const ENTITY_LIMIT: u32 = 128;

pub(crate) const KINDS: &[Kind] = &[
    Kind {
        what: "HUD text",
        creates: &["create_hud_text"],
        destroys: &["destroy_hud_text", "destroy_all_hud_text"],
        limit: Some(TEXT_LIMIT),
        limit_check: Some("L1, 2026-12-01"),
        duration: None,
        counts: Counts::Text,
    },
    Kind {
        what: "in-world text",
        creates: &["create_in_world_text"],
        destroys: &["destroy_in_world_text", "destroy_all_in_world_text"],
        limit: Some(TEXT_LIMIT),
        limit_check: Some("L1, 2026-12-01"),
        duration: None,
        counts: Counts::Text,
    },
    Kind {
        what: "progress bar HUD text",
        creates: &["create_progress_bar_hud_text"],
        destroys: &[
            "destroy_progress_bar_hud_text",
            "destroy_all_progress_bar_hud_text",
        ],
        limit: Some(TEXT_LIMIT),
        limit_check: Some("L1, 2026-12-01"),
        duration: None,
        counts: Counts::Text,
    },
    Kind {
        what: "progress bar in-world text",
        creates: &["create_progress_bar_in_world_text"],
        destroys: &[
            "destroy_progress_bar_in_world_text",
            "destroy_all_progress_bar_in_world_text",
        ],
        limit: Some(TEXT_LIMIT),
        limit_check: Some("L1, 2026-12-01"),
        duration: None,
        counts: Counts::Text,
    },
    Kind {
        what: "effect",
        creates: &["create_effect", "create_beam_effect"],
        destroys: &["destroy_effect", "destroy_all_effects"],
        limit: Some(ENTITY_LIMIT),
        limit_check: Some("N4 and N6, 2026-12-09; shared 128: E2a, 2026-12-12"),
        duration: None,
        counts: Counts::Entity,
    },
    Kind {
        what: "icon",
        creates: &["create_icon"],
        destroys: &["destroy_icon", "destroy_all_icons"],
        limit: Some(ENTITY_LIMIT),
        limit_check: Some("N5, 2026-12-09; shared 128: E2a, 2026-12-12"),
        duration: None,
        counts: Counts::Entity,
    },
    Kind {
        what: "damage modification",
        creates: &["start_damage_modification"],
        destroys: &["stop_damage_modification", "stop_all_damage_modifications"],
        limit: None,
        limit_check: None,
        duration: None,
        counts: Counts::DamageModification,
    },
    Kind {
        what: "healing modification",
        creates: &["start_healing_modification"],
        destroys: &[
            "stop_healing_modification",
            "stop_all_healing_modifications",
        ],
        limit: None,
        limit_check: None,
        duration: None,
        counts: Counts::HealingModification,
    },
    Kind {
        what: "damage over time",
        creates: &["start_damage_over_time"],
        destroys: &["stop_damage_over_time", "stop_all_damage_over_time"],
        limit: None,
        limit_check: None,
        duration: Some(2),
        counts: Counts::Other,
    },
    Kind {
        what: "heal over time",
        creates: &["start_heal_over_time"],
        destroys: &["stop_heal_over_time", "stop_all_heal_over_time"],
        limit: None,
        limit_check: None,
        duration: Some(2),
        counts: Counts::Other,
    },
    Kind {
        what: "health pool",
        creates: &["add_health_pool_to_player"],
        destroys: &[
            "remove_health_pool_from_player",
            "remove_all_health_pools_from_player",
        ],
        limit: None,
        limit_check: None,
        duration: None,
        counts: Counts::Other,
    },
    Kind {
        what: "assist",
        creates: &["start_assist"],
        destroys: &["stop_assist", "stop_all_assists"],
        limit: None,
        limit_check: None,
        duration: None,
        counts: Counts::Assist,
    },
];

/// What an action does to the entities, by action id.
#[derive(Clone, Copy)]
enum Does {
    Nothing,
    /// Creates handle `n` of its `CREATIONS` kind, of `KINDS` kind (if
    /// tracked: kinds that end by themselves are not).
    Create {
        handle: u8,
        kind: Option<u8>,
    },
    Destroy {
        kind: u8,
        all: bool,
    },
}

fn table() -> &'static [Does] {
    static T: OnceLock<Vec<Does>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![Does::Nothing; c.actions.len()];
        for (h, (_, acts)) in CREATIONS.iter().enumerate() {
            for a in *acts {
                t[c.must_action(a).0 as usize] = Does::Create {
                    handle: h as u8,
                    kind: None,
                };
            }
        }
        for (k, kind) in KINDS.iter().enumerate() {
            if kind.duration.is_some() {
                continue;
            }
            for a in kind.creates {
                if let Does::Create { kind: slot, .. } = &mut t[c.must_action(a).0 as usize] {
                    *slot = Some(k as u8);
                }
            }
            for (i, a) in kind.destroys.iter().enumerate() {
                t[c.must_action(a).0 as usize] = Does::Destroy {
                    kind: k as u8,
                    all: i > 0,
                };
            }
        }
        t
    })
}

/// The entities alive, by kind of [`KINDS`], with where each was made.
#[derive(Clone, Debug)]
pub struct Live {
    sets: Vec<HashMap<u64, Src>>,
    /// Objects created so far, per kind of `CREATIONS` (the `n` of the
    /// handle the last one got).
    made: Vec<u32>,
    /// Refuse creations over a kind's limit, as the game does.
    capped: bool,
    /// Per kind of `CREATIONS`, whether its last creation was an effect,
    /// beam or icon refused over the limit: `Last Created Entity` then
    /// reads null until the next creation (N4 to N6).
    refused: Vec<bool>,
    /// The player whose rule is making entities now (set around
    /// [`Self::apply`] by the simulator), and the player each text, effect
    /// or icon was made by, where a player's rule made it.
    pub(crate) maker: Option<u8>,
    made_by: HashMap<u64, u8>,
    /// Effects and beam effects destroyed: they still "exist" (nulls.ow
    /// U14; p3-destroys.ow D0, D4), as an icon does not (D4). One entry per one destroyed, for the run, like
    /// `tracked`'s byte per object made.
    destroyed: HashSet<u64, BuildHasherDefault<Handles>>,
    /// What the last [`Self::apply`] refused over a limit counts towards.
    last_refused: Option<Counts>,
    /// Per kind of `CREATIONS`, the [`KINDS`] kind of each object made, or
    /// [`UNTRACKED`] (one byte each: hashing every creation's handle into a set
    /// cost more than the run's other work in programs that create
    /// entities every tick). It grows by one byte per object made, for
    /// the run: bounded by the actions the run may take (the action and
    /// work limits), not by the entity limits.
    tracked: Vec<Vec<u8>>,
    /// The handles and kinds of [`Self::tracked`] objects, alive or not, filled in
    /// only when `Entity Exists` asks ([`Self::catch_up`]), up to
    /// `indexed` objects of each kind; it grows likewise, by one handle per
    /// object made before the last such read.
    seen: HashMap<u64, u8, BuildHasherDefault<Handles>>,
    indexed: Vec<u32>,
    /// The players each health pool was added to: removing all of a
    /// player's pools removes those added to that player (a pool added to
    /// several players goes when any of them is named; not measured).
    owners: HashMap<u64, Vec<u8>>,
}

impl Default for Live {
    fn default() -> Live {
        Live {
            sets: vec![HashMap::new(); KINDS.len()],
            made: vec![0; CREATIONS.len()],
            capped: false,
            refused: vec![false; CREATIONS.len()],
            maker: None,
            made_by: HashMap::new(),
            destroyed: HashSet::default(),
            last_refused: None,
            tracked: vec![Vec::new(); CREATIONS.len()],
            seen: HashMap::default(),
            indexed: vec![0; CREATIONS.len()],
            owners: HashMap::new(),
        }
    }
}

impl Live {
    /// Entities as the game keeps them: a creation over a kind's limit
    /// makes nothing.
    pub(crate) fn capped() -> Live {
        Live {
            capped: true,
            ..Live::default()
        }
    }

    /// Applies action `id` with its evaluated arguments, made at `at`.
    /// Returns the `KINDS` kind it created, if any.
    pub(crate) fn apply(&mut self, id: ActionId, args: &[Value], at: Src) -> Option<usize> {
        self.last_refused = None;
        match table().get(id.0 as usize).copied().unwrap_or(Does::Nothing) {
            Does::Nothing => None,
            Does::Create { handle: h, kind } => {
                let h = usize::from(h);
                if self.capped
                    && let Some(k) = kind.map(usize::from)
                    && KINDS[k]
                        .limit
                        .is_some_and(|l| self.count(KINDS[k].counts) >= l as usize)
                {
                    self.last_refused = Some(KINDS[k].counts);
                    // A refused text keeps `Last Text ID` (L1); a refused
                    // effect, beam or icon changes `Last Created Entity`
                    // (N4 to N6).
                    self.refused[h] = KINDS[k].counts == Counts::Entity;
                    return None;
                }
                self.refused[h] = false;
                self.made[h] += 1;
                self.tracked[h].push(kind.unwrap_or(UNTRACKED));
                let k = usize::from(kind?);
                self.sets[k].insert(handle(h, self.made[h]), at);
                if let Some(p) = self.maker
                    && matches!(KINDS[k].counts, Counts::Text | Counts::Entity)
                {
                    self.made_by.insert(handle(h, self.made[h]), p);
                }
                if KINDS[k].player_owned() {
                    let mut ps = Vec::new();
                    if let Some(a) = args.first() {
                        super::oracle::players_in(a, &mut ps);
                    }
                    self.owners.insert(handle(h, self.made[h]), ps);
                }
                Some(k)
            }
            Does::Destroy { kind, all } => {
                if KINDS[usize::from(kind)].is_effect() {
                    let set = &self.sets[usize::from(kind)];
                    if all {
                        self.destroyed.extend(set.keys().copied());
                    } else if let Some(Value::Opaque(h)) = args.first()
                        && set.contains_key(h)
                    {
                        self.destroyed.insert(*h);
                    }
                }
                let set = &mut self.sets[usize::from(kind)];
                if all && KINDS[usize::from(kind)].player_owned() {
                    // Only the pools of the players named.
                    let mut named = Vec::new();
                    if let Some(a) = args.first() {
                        super::oracle::players_in(a, &mut named);
                    }
                    let owners = &self.owners;
                    set.retain(|h, _| {
                        !owners
                            .get(h)
                            .is_some_and(|ps| ps.iter().any(|p| named.contains(p)))
                    });
                    let set = &self.sets[usize::from(kind)];
                    self.owners.retain(|h, _| set.contains_key(h));
                } else if all {
                    if !self.made_by.is_empty() {
                        let made_by = &mut self.made_by;
                        for h in set.keys() {
                            made_by.remove(h);
                        }
                    }
                    set.clear();
                    if KINDS[usize::from(kind)].player_owned() {
                        self.owners.clear();
                    }
                } else if let Some(Value::Opaque(h)) = args.first()
                    && set.remove(h).is_some()
                {
                    // An id of another kind is left alone, its maker as well
                    // (p3-destroys-vars.ow D3, 2026-12-13).
                    self.owners.remove(h);
                    self.made_by.remove(h);
                }
                None
            }
        }
    }

    /// The handle of the object action `id` created last, if it creates
    /// objects of a tracked kind: after [`Self::apply`] returned a kind,
    /// the entity it made.
    pub(crate) fn last_made(&self, id: ActionId) -> Option<u64> {
        match table().get(id.0 as usize).copied()? {
            Does::Create {
                handle: h,
                kind: Some(_),
            } => {
                let h = usize::from(h);
                Some(handle(h, self.made[h]))
            }
            _ => None,
        }
    }

    /// Player `p` left the match: the texts, effects and icons their own
    /// rules made go with them (N3; pools.ow E5a to E5d, 2026-12-12). An
    /// effect that goes still "exists" for `Entity Exists`, as a destroyed
    /// one does (nulls.ow U14), but an icon does not: E5d read True for the
    /// bot's ring and False for its skull
    /// (`fidelity::EXISTS_ICON_LEFT`). Returns how many went.
    pub(crate) fn leave(&mut self, p: u8) -> usize {
        if !self.made_by.values().any(|&q| q == p) {
            return 0;
        }
        let mut gone = 0;
        let made_by = &self.made_by;
        for (k, set) in self.sets.iter_mut().enumerate() {
            let before = set.len();
            let effect = KINDS[k].is_effect();
            let destroyed = &mut self.destroyed;
            set.retain(|h, _| {
                let keep = made_by.get(h) != Some(&p);
                if !keep && effect {
                    destroyed.insert(*h);
                }
                keep
            });
            gone += before - set.len();
        }
        self.made_by.retain(|_, q| *q != p);
        gone
    }

    /// Whether the entity `handle` of kind `k` is alive.
    pub(crate) fn alive(&self, k: usize, handle: u64) -> bool {
        self.sets[k].contains_key(&handle)
    }

    /// Indexes the handles of the tracked objects made since the last
    /// call: before [`Self::exists`].
    pub(crate) fn catch_up(&mut self) {
        for (h, made) in self.tracked.iter().enumerate() {
            let from = self.indexed[h] as usize;
            for (i, &k) in made.iter().enumerate().skip(from) {
                if k != UNTRACKED {
                    self.seen.insert(handle(h, i as u32 + 1), k);
                }
            }
            self.indexed[h] = made.len() as u32;
        }
    }

    /// What `Entity Exists` finds of `handle`: `Some` for an entity of a
    /// tracked kind this run made, `None` for any other. Indexed as of the
    /// last [`Self::catch_up`].
    pub(crate) fn exists(&self, handle: u64) -> Option<Existence> {
        let k = usize::from(*self.seen.get(&handle)?);
        let alive = self.alive(k, handle);
        Some(if KINDS[k].creates == ["create_in_world_text"] {
            Existence::InWorldText
        } else if KINDS[k].counts == Counts::Text {
            Existence::OtherText(alive)
        } else if alive {
            Existence::Alive
        } else if self.destroyed.contains(&handle) {
            Existence::DeadEffect
        } else if KINDS[k].counts == Counts::Entity {
            Existence::DeadIcon
        } else {
            Existence::Gone
        })
    }

    /// What the last [`Self::apply`] refused over a limit counts towards,
    /// if it refused a creation.
    pub(crate) fn last_refused(&self) -> Option<Counts> {
        self.last_refused
    }

    /// Whether the last creation of handle kind `h` was an effect, beam or
    /// icon refused over the limit.
    pub(crate) fn refused(&self, h: usize) -> bool {
        self.refused[h]
    }

    /// Objects of handle kind `h` created so far.
    pub(crate) fn made(&self, h: usize) -> u32 {
        self.made[h]
    }

    /// Entities alive that count towards `c`.
    pub(crate) fn count(&self, c: Counts) -> usize {
        KINDS
            .iter()
            .zip(&self.sets)
            .filter(|(k, _)| k.counts == c)
            .map(|(_, s)| s.len())
            .sum()
    }

    /// Entities of kind `k` alive, with where each was made.
    pub(crate) fn of(&self, k: usize) -> &HashMap<u64, Src> {
        &self.sets[k]
    }
}

/// A hasher for handles, which are hashes already: no second mix.
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Handles(u64);

impl Hasher for Handles {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(b);
        }
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = n;
    }
}
