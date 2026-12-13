//! Entity creates and destroys by kind, counted beside the work classes
//! (`work.rs`), whose two entity classes do not tell the kinds apart.
//!
//! The fitted price tables need the kind: in game an effect costs about
//! four times a HUD text. The counts are part of no class, default report,
//! prices file or budget, so nothing that does not ask for them moves.

use overrust_catalog::{ActionId, catalog};
use std::sync::OnceLock;

/// A kind of entity, as its create action names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntityKind {
    HudText,
    InWorldText,
    Icon,
    Effect,
    Beam,
    /// Both progress bar texts.
    ProgressBar,
}

/// Every kind, in index order.
pub const ENTITY_KINDS: [EntityKind; 6] = [
    EntityKind::HudText,
    EntityKind::InWorldText,
    EntityKind::Icon,
    EntityKind::Effect,
    EntityKind::Beam,
    EntityKind::ProgressBar,
];

/// Counts of one rule, or of a run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EntityWork {
    creates: [u64; ENTITY_KINDS.len()],
    destroys: [u64; ENTITY_KINDS.len()],
}

impl EntityWork {
    pub fn creates(&self, k: EntityKind) -> u64 {
        self.creates[k as usize]
    }

    /// Destroy actions by the kind they name, one per action whatever it
    /// removes. `Destroy Effect` and `Destroy All Effects` count under
    /// [`EntityKind::Effect`], though they also destroy beams.
    pub fn destroys(&self, k: EntityKind) -> u64 {
        self.destroys[k as usize]
    }

    /// The counts with `creates` and `destroys` more of kind `k`.
    pub fn with(mut self, k: EntityKind, creates: u64, destroys: u64) -> EntityWork {
        self.creates[k as usize] += creates;
        self.destroys[k as usize] += destroys;
        self
    }

    /// The sum of the rules' counts.
    pub fn sum(rules: impl IntoIterator<Item = EntityWork>) -> EntityWork {
        rules.into_iter().fold(EntityWork::default(), |a, b| {
            ENTITY_KINDS
                .into_iter()
                .fold(a, |a, k| a.with(k, b.creates(k), b.destroys(k)))
        })
    }

    /// Counts an action that creates or destroys an entity; any other
    /// action counts nothing.
    pub(crate) fn count(&mut self, id: ActionId) {
        match table().get(usize::from(id.0)) {
            Some(&Some(Does::Create(k))) => self.creates[k as usize] += 1,
            Some(&Some(Does::Destroy(k))) => self.destroys[k as usize] += 1,
            _ => {}
        }
    }
}

#[derive(Clone, Copy)]
enum Does {
    Create(EntityKind),
    Destroy(EntityKind),
}

const ACTIONS: &[(&str, Does)] = {
    use Does::{Create, Destroy};
    use EntityKind::*;
    &[
        ("create_hud_text", Create(HudText)),
        ("create_in_world_text", Create(InWorldText)),
        ("create_progress_bar_hud_text", Create(ProgressBar)),
        ("create_progress_bar_in_world_text", Create(ProgressBar)),
        ("create_effect", Create(Effect)),
        ("create_beam_effect", Create(Beam)),
        ("create_icon", Create(Icon)),
        ("destroy_hud_text", Destroy(HudText)),
        ("destroy_all_hud_text", Destroy(HudText)),
        ("destroy_in_world_text", Destroy(InWorldText)),
        ("destroy_all_in_world_text", Destroy(InWorldText)),
        ("destroy_progress_bar_hud_text", Destroy(ProgressBar)),
        ("destroy_all_progress_bar_hud_text", Destroy(ProgressBar)),
        ("destroy_progress_bar_in_world_text", Destroy(ProgressBar)),
        (
            "destroy_all_progress_bar_in_world_text",
            Destroy(ProgressBar),
        ),
        ("destroy_effect", Destroy(Effect)),
        ("destroy_all_effects", Destroy(Effect)),
        ("destroy_icon", Destroy(Icon)),
        ("destroy_all_icons", Destroy(Icon)),
    ]
};

/// What each action does, by `ActionId`.
fn table() -> &'static [Option<Does>] {
    static T: OnceLock<Vec<Option<Does>>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![None; c.actions.len()];
        for &(ident, does) in ACTIONS {
            t[usize::from(c.must_action(ident).0)] = Some(does);
        }
        t
    })
}

#[cfg(test)]
mod tests {
    use super::super::work::{Class, ENTITY_CREATES, ENTITY_DESTROYS};
    use super::super::{Config, simulate};
    use super::*;
    use overrust_syntax::Diagnostics;

    #[test]
    fn the_actions_are_those_of_the_two_entity_classes() {
        let mut mine: Vec<&str> = ACTIONS.iter().map(|a| a.0).collect();
        let mut classes: Vec<&str> = [ENTITY_CREATES, ENTITY_DESTROYS].concat();
        mine.sort_unstable();
        classes.sort_unstable();
        assert_eq!(mine, classes);
        for (i, k) in ENTITY_KINDS.into_iter().enumerate() {
            assert_eq!(k as usize, i);
        }
    }

    #[test]
    fn kinds_are_counted_per_rule_and_sum_to_the_classes() {
        let src = r#"
rule("a") { event { Ongoing - Global; } actions {
    Create Effect(Null, Sphere, Color(White), Vector(0, 0, 0), 1, None);
    Create Beam Effect(Null, Good Beam, Vector(0, 0, 0), Vector(0, 1, 0), Color(White), None);
    Destroy Effect(Last Created Entity);
    Destroy All Effects;
} }
rule("b") { event { Ongoing - Global; } actions {
    Create Icon(Null, Vector(0, 0, 0), Arrow: Down, None, Color(White), False);
    Destroy All Icons;
} }"#;
        let mut d = Diagnostics::new();
        let p = crate::parse_workshop(src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let cfg = Config {
            ticks: 5,
            ..Config::from_start()
        };
        let o = simulate(&p, &cfg);
        let (a, b) = (o.rules[0].entities, o.rules[1].entities);
        assert_eq!(a.creates(EntityKind::Effect), 1);
        assert_eq!(a.creates(EntityKind::Beam), 1);
        assert_eq!(a.destroys(EntityKind::Effect), 2);
        assert_eq!(a.creates(EntityKind::Icon), 0);
        assert_eq!(b.creates(EntityKind::Icon), 1);
        assert_eq!(b.destroys(EntityKind::Icon), 1);
        let all = EntityWork::sum([a, b]);
        let total = |f: fn(&EntityWork, EntityKind) -> u64| {
            ENTITY_KINDS.into_iter().map(|k| f(&all, k)).sum::<u64>()
        };
        let w = &o.cost.work;
        assert_eq!(total(EntityWork::creates), w.get(Class::EntityCreate));
        assert_eq!(total(EntityWork::destroys), w.get(Class::EntityDestroy));
    }
}
