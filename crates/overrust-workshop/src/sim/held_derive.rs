//! Held values derived from modelled state, or drawn together with the
//! values they must agree with (`held.rs` says which, and why).

use super::held::{Group, MATCH, SPECS, Scope, Source, Spec, WHOLE, variant_key};
use super::oracle::{finish, key, slow_epoch};
use super::value::Value;
use overrust_catalog::{BaseTy, EnumId, ValueId, catalog};
use std::sync::OnceLock;

/// A split of a player's maximum health between health, armour and
/// shields (variants 0, 1, 2 of the health type), from a draw `h`: at
/// least half is health (an assumption), and the three add up to `max`.
pub(crate) fn split(max: f64, h: u64, variant: u16) -> Option<f64> {
    let u = |s: u32| ((h >> s) % 1001) as f64 / 1000.0;
    let health_share = 0.5 + 0.5 * u(0);
    let armour = (max * (1.0 - health_share) * u(20)).round();
    let shields = (max * (1.0 - health_share)).round() - armour;
    match variant {
        0 => Some(max - armour - shields),
        1 => Some(armour),
        2 => Some(shields),
        _ => None,
    }
}

/// The three counts drawn for a player at the start, from `h`: deaths and
/// final blows 0 to 20, eliminations no fewer than final blows.
pub(crate) fn start_counts(h: u64) -> [u32; 3] {
    let deaths = (h % 21) as u32;
    let final_blows = ((h >> 8) % 21) as u32;
    let eliminations = final_blows + ((h >> 16) % 11) as u32;
    [deaths, eliminations, final_blows]
}

/// The first value of each group: its slow draws are the group's.
fn group_lead(g: Group) -> ValueId {
    let lead = match g {
        Group::Counts => "number_of_deaths",
        Group::Sides => "is_team_on_offense",
        Group::Flag => "is_flag_at_base",
        Group::Duplicate => "is_duplicating",
    };
    catalog().must_value(lead)
}

/// Value ids and enum variants the derivations use, looked up once.
struct Ids {
    max_health_of_type: ValueId,
    entity_exists: ValueId,
    counts: [ValueId; 3],
    player_hero_stat: ValueId,
    offense: ValueId,
    flag_at_base: ValueId,
    flag_carried: ValueId,
    duplicating: ValueId,
    /// Each group's values, by `Group as usize`.
    members: [Vec<ValueId>; 4],
    /// Each group's first value: its slow draws are the group's.
    leads: [ValueId; 4],
    /// The `Statistic` variants that are the counts, in [`start_counts`]
    /// order.
    count_stats: [u16; 3],
    /// The `Statistic` variants that are percentages.
    percent_stats: Vec<u16>,
}

fn ids() -> &'static Ids {
    static T: OnceLock<Ids> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let v = |i: &str| c.must_value(i);
        let groups = [Group::Counts, Group::Sides, Group::Flag, Group::Duplicate];
        let members = groups.map(|g| {
            SPECS
                .iter()
                .filter(|s| s.source == Source::Joint(g))
                .filter_map(|s| c.value_by_ident(s.value))
                .collect()
        });
        let stats: Vec<&str> = match c.value(v("player_stat")).params[1].ty.base {
            BaseTy::Literal(e) => c.enum_(e).variants.iter().map(|x| x.ident).collect(),
            _ => Vec::new(),
        };
        let stat = |i: &str| {
            stats
                .iter()
                .position(|&x| x == i)
                .map_or(u16::MAX, |k| k as u16)
        };
        Ids {
            max_health_of_type: v("max_health_of_type"),
            entity_exists: v("entity_exists"),
            counts: [
                v("number_of_deaths"),
                v("number_of_eliminations"),
                v("number_of_final_blows"),
            ],
            player_hero_stat: v("player_hero_stat"),
            offense: v("is_team_on_offense"),
            flag_at_base: v("is_flag_at_base"),
            flag_carried: v("is_flag_being_carried"),
            duplicating: v("is_duplicating"),
            leads: groups.map(group_lead),
            members,
            count_stats: [stat("Deaths"), stat("Eliminations"), stat("FinalBlows")],
            percent_stats: (0..stats.len())
                .filter(|&k| stats[k].contains("Accuracy"))
                .map(|k| k as u16)
                .collect(),
        }
    })
}

/// Echo's variant of the hero enum, looked up once.
fn echo(hero_enum: EnumId) -> Option<u16> {
    static T: OnceLock<Option<u16>> = OnceLock::new();
    *T.get_or_init(|| {
        catalog()
            .enum_(hero_enum)
            .variants
            .iter()
            .position(|x| x.ident == "Echo")
            .map(|k| k as u16)
    })
}

/// The share of player `p`'s counts that hero `hero` has: a drawn weight
/// over the sum of every hero's, the same for each count, so a hero's
/// final blows are no more than its eliminations and the heroes' counts
/// add up to no more than the player's.
fn hero_share(base: u64, p: u8, e: EnumId, hero: u16) -> f64 {
    let n = catalog().enum_(e).variants.len();
    let mut h = base;
    Value::Player(p).hash_into(&mut h);
    let h = finish(h);
    let w = |k: usize| (1 + rank(h, k) % 1000) as f64;
    let all: f64 = (0..n).map(w).sum();
    if usize::from(hero) >= n || all == 0.0 {
        return 0.0;
    }
    w(usize::from(hero)) / all
}

/// A draw `h` mixed with player `k`: a rank that does not depend on the
/// other players.
fn rank(h: u64, k: usize) -> u64 {
    finish(h ^ (k as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15))
}

impl<const OBS: bool> super::Sim<'_, OBS>
where
    Self: super::debug::Hooks,
{
    /// A held value that modelled state or an action settles: no draw,
    /// and nothing for the ledger.
    pub(crate) fn held_settled(&self, v: ValueId, s: &Spec, args: &[Value]) -> Option<Value> {
        if s.scope == Scope::Entity {
            return match args.first()? {
                Value::Opaque(h) => self.live.exists(*h).map(Value::Bool),
                Value::Player(p) => {
                    let k = usize::from(*p);
                    Some(Value::Bool(k < self.world.len() && !self.is_gone(k)))
                }
                Value::Null => Some(Value::Bool(false)),
                _ => None,
            };
        }
        if s.scope != Scope::Player || self.held.untouched() {
            return None;
        }
        let Value::Player(p) = args.first()? else {
            return None;
        };
        self.held
            .known(v, *p, variant_key(&args[1..]), self.tick)
            .cloned()
    }

    /// The hash of a group's draw: the group, its keys, its slow draw and
    /// how often its values were drawn again.
    fn group_hash(&self, g: Group, keys: &[&Value], scope: u32, slow: bool) -> u64 {
        let ids = ids();
        let mut h = 0x2545_f491_4f6c_dd1d ^ self.seed;
        Value::Num(f64::from(g as u8)).hash_into(&mut h);
        keys.iter().for_each(|k| key(k, &mut h));
        if slow {
            let lead = ids.leads[g as usize];
            Value::Num(f64::from(slow_epoch(lead, self.tick))).hash_into(&mut h);
        }
        if !self.held.untouched() {
            let n: u32 = ids.members[g as usize]
                .iter()
                .map(|&v| self.held.redrawn(v, scope, WHOLE))
                .sum();
            if n > 0 {
                Value::Num(f64::from(n)).hash_into(&mut h);
            }
        }
        finish(h)
    }

    /// Player `p`'s deaths, eliminations and final blows: drawn at the
    /// start (none for a player who joined during the run), plus the
    /// world's deaths since.
    fn counts(&self, p: u8) -> [u32; 3] {
        let start = if self.held.late(p) {
            [0; 3]
        } else {
            let k = Value::Player(p);
            start_counts(self.group_hash(Group::Counts, &[&k], u32::from(p), false))
        };
        let added = self.held.counted(p);
        [0, 1, 2].map(|i| start[i] + added[i])
    }

    /// `Player Stat` and `Player Hero Stat` (assumed, module docs).
    fn statistic(&self, v: ValueId, args: &[Value], p: u8, base: u64) -> Option<Value> {
        let ids = ids();
        let of_hero = v == ids.player_hero_stat;
        let stat = args.get(if of_hero { 2 } else { 1 })?;
        let Value::Enum(_, st) = stat else {
            return None;
        };
        let mut h = base;
        Value::Player(p).hash_into(&mut h);
        stat.hash_into(&mut h);
        if of_hero {
            args.get(1)?.hash_into(&mut h);
        }
        let h = finish(h);
        let moved = self.held.redrawn(v, u32::from(p), WHOLE);
        let n = if let Some(i) = ids.count_stats.iter().position(|c| c == st) {
            let total = f64::from(self.counts(p)[i]);
            if of_hero {
                let Some(Value::Enum(e, hero)) = args.get(1) else {
                    return None;
                };
                (total * hero_share(base, p, *e, *hero)).floor()
            } else {
                total
            }
        } else if ids.percent_stats.contains(st) {
            let x = if moved > 0 {
                rank(h, moved as usize)
            } else {
                h
            };
            (x % 101) as f64
        } else {
            let start = if self.held.late(p) { 0 } else { h % 1001 };
            let step = 1 + (h >> 16) % 50;
            (start + u64::from(moved) * step) as f64
        };
        Some(Value::num(n))
    }

    /// A held value derived from modelled state with a draw, or drawn with
    /// its group (module docs); `None` for the others, or for arguments it
    /// cannot read (then drawn alone).
    pub(crate) fn held_derived(
        &self,
        v: ValueId,
        s: &Spec,
        args: &[Value],
        base: u64,
    ) -> Option<Value> {
        let ids = ids();
        let player = match args.first() {
            Some(Value::Player(p)) => self.world.get(usize::from(*p)).map(|pl| (*p, pl)),
            _ => None,
        };
        match s.source {
            Source::Derived if v == ids.max_health_of_type => {
                let ((p, pl), Some(Value::Enum(_, k))) = (player?, args.get(1)) else {
                    return None;
                };
                let mut h = base;
                Value::Player(p).hash_into(&mut h);
                Value::Num(self.hero_hash_key(pl.hero)).hash_into(&mut h);
                split(pl.max_health, finish(h), *k).map(Value::num)
            }
            Source::Derived if v == ids.entity_exists => {
                // An entity the simulator does not track: one draw for the
                // entity, held for the run.
                let e @ Value::Opaque(_) = args.first()? else {
                    return None;
                };
                let mut h = base;
                e.hash_into(&mut h);
                Some(Value::Bool(finish(h) & 1 == 1))
            }
            Source::Derived => self.statistic(v, args, player?.0, base),
            Source::Joint(Group::Counts) => {
                let (p, _) = player?;
                let i = ids.counts.iter().position(|&c| c == v)?;
                Some(Value::num(f64::from(self.counts(p)[i])))
            }
            Source::Joint(Group::Sides) => {
                let Value::Enum(_, t) = args.first()? else {
                    return None;
                };
                // One draw for the match: Team 1 on offense and Team 2 on
                // defense, the other way round, or neither (a mode without
                // sides). All Teams is read as Team 1 (assumed).
                let r = self.group_hash(Group::Sides, &[], MATCH, false) % 3;
                let offense = match (r, *t) {
                    (2, _) => None,
                    (0, 2) | (1, 0 | 1) => Some(false),
                    _ => Some(true),
                };
                let on = if v == ids.offense {
                    offense == Some(true)
                } else {
                    offense == Some(false)
                };
                Some(Value::Bool(on))
            }
            Source::Joint(Group::Flag) => {
                let team = args.first()?;
                let t = match team {
                    Value::Enum(_, k) => *k,
                    _ => 0,
                };
                let h = self.group_hash(Group::Flag, &[team], MATCH, false);
                // The carrier: of the players of another team in the match,
                // the first by a rank of the draw; a player who joined
                // during the run ranks after those at the start, so joining
                // does not take the flag.
                let carrier = (0..self.world.len())
                    .filter(|&k| !self.is_gone(k) && (t == 0 || u16::from(self.world[k].team) != t))
                    .max_by_key(|&k| (!self.held.late(k as u8), rank(h, k)));
                let mut r = h % 3;
                if r == 1 && carrier.is_none() {
                    r = 2;
                }
                Some(if v == ids.flag_at_base {
                    Value::Bool(r == 0)
                } else if v == ids.flag_carried {
                    Value::Bool(r == 1)
                } else {
                    match carrier {
                        Some(k) if r == 1 => Value::Player(k as u8),
                        _ => Value::Null,
                    }
                })
            }
            Source::Joint(Group::Duplicate) => {
                let (p, pl) = player?;
                let echo = echo(self.sp.hero_enum)?;
                let me = Value::Player(p);
                let duplicating = pl.hero == echo
                    && self.group_hash(Group::Duplicate, &[&me], u32::from(p), true) & 1 == 1;
                if v == ids.duplicating {
                    return Some(Value::Bool(duplicating));
                }
                if !duplicating {
                    return Some(Value::Null);
                }
                let h = self.group_hash(Group::Duplicate, &[&me, &Value::Null], u32::from(p), true);
                // The older heroes but Echo, in order (see `oracle`).
                let others: Vec<u16> = super::oracle::older_heroes(self.sp.hero_enum)
                    .iter()
                    .copied()
                    .filter(|&k| k != echo)
                    .collect();
                let k = (h % (others.len() as u64).max(1)) as usize;
                Some(Value::Enum(self.sp.hero_enum, others[k]))
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_split_adds_up_and_is_mostly_health() {
        for h in [0, 1, u64::MAX, 0x1234_5678_9abc_def0] {
            for max in [0.0, 1.0, 200.0, 650.0] {
                let parts: Vec<f64> = (0..3).map(|k| split(max, h, k).unwrap()).collect();
                assert_eq!(parts.iter().sum::<f64>(), max);
                assert!(parts.iter().all(|&x| x >= 0.0), "{parts:?}");
                assert!(parts[0] >= max / 2.0 - 1.0, "{parts:?}");
            }
        }
        assert_eq!(split(100.0, 0, 3), None);
    }

    /// With a fractional maximum the parts may miss the maximum by a
    /// rounding step, but never by enough for the game's `==` to fail.
    /// The simulator never adds the parts itself; a program may add them
    /// in any order, so every order is checked.
    #[test]
    fn a_fractional_split_still_compares_equal() {
        let orders = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        for h in [0, 1, u64::MAX, 0x1234_5678_9abc_def0, 0xdead_beef_cafe_f00d] {
            for max in [0.1, 0.3, 1.7, 199.99, 333.333_333, 650.05, 1e7 + 0.1] {
                let parts: Vec<f64> = (0..3).map(|k| split(max, h, k).unwrap()).collect();
                for o in orders {
                    let sum = parts[o[0]] + parts[o[1]] + parts[o[2]];
                    let what = format!("{max} {o:?}: {parts:?}");
                    assert!(super::super::value::num_eq(sum, max).0, "{what}");
                    assert!((sum - max).abs() <= 1e-9 * max.max(1.0), "{what}");
                }
            }
        }
    }

    #[test]
    fn start_counts_are_whole_and_final_blows_are_eliminations() {
        for h in [0, 1, 255, u64::MAX, 0xdead_beef_cafe_f00d] {
            let [d, e, f] = start_counts(h);
            assert!(d <= 20 && f <= 20 && f <= e && e <= 30, "{h}");
        }
    }
}
