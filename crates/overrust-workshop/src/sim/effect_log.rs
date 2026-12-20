//! The effects a run records (`Outcome::effects`). A run that keeps them
//! logs every one; a profile run, which only counts them, keeps the last
//! alone (no-churn compares a new effect with it, `churn::repeats`). Both
//! count them alike, so the cap on effects (`MAX_EFFECTS`) and the
//! on-change model's stamp clip and count in both as one.

use super::{Effect, Sim};

impl<'p, const OBS: bool> Sim<'p, OBS> {
    /// The last effect recorded.
    pub(crate) fn last_effect(&self) -> Option<&Effect> {
        if self.log_effects {
            self.effects.last()
        } else {
            self.last_effect.as_ref()
        }
    }

    /// Records an effect: counted, and logged or kept as the last.
    pub(crate) fn record_effect(&mut self, effect: Effect) {
        self.effects_made += 1;
        if self.log_effects {
            self.effects.push(effect);
        } else {
            self.last_effect = Some(effect);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::parse_workshop;
    use overrust_syntax::Diagnostics;

    /// Effects every tick, a repeat no-churn leaves out, and two checks of
    /// the event state each tick with a death between them (the second sees
    /// it in the same tick only if the stamp counts the effect): a profile
    /// run keeps no log, and does and counts all else, tick by tick, as a
    /// run that keeps one.
    #[test]
    fn a_profile_run_counts_effects_as_a_logged_run_does() {
        let dead = "conditions { Hero Of(Players In Slot(0, Team 1)) == Hero(Ana); } \
                    actions { Global.b += 1; }";
        let src = format!(
            r#"variables {{ global: 0: a 1: b 2: h }}
rule("before") {{ event {{ Ongoing - Global; }} {dead} }}
rule("r") {{ event {{ Ongoing - Global; }} actions {{
    Wait(0.5, Ignore Condition);
    Global.a += 1;
    Small Message(All Players(All Teams), Global.a);
    Start Scaling Player(All Players(All Teams), 1, False);
    Start Scaling Player(All Players(All Teams), 1, False);
    Global.h = Global.a % 2 == 0 ? Hero(Ana) : Hero(Mercy);
    Start Forcing Player To Be Hero(Players In Slot(0, Team 1), Global.h);
    Loop;
}} }}
rule("after") {{ event {{ Ongoing - Global; }} {dead} }}
"#
        );
        let mut d = Diagnostics::new();
        let p = parse_workshop(&src, 0, &mut d);
        assert!(!d.has_errors(), "{:?}", d.list);
        let cfg = Config {
            ticks: 400,
            series: Some(Vec::new()),
            ..Config::from_start()
        };
        let logged = simulate_on_change(&p, &cfg);
        let (counted, _) = profile_on_change(&p, &cfg);
        assert!(logged.effects.len() > 20, "{}", logged.effects.len());
        assert!(counted.effects.is_empty());
        assert_eq!(logged.cost, counted.cost);
        let strict = |o: &Outcome| o.series.iter().map(|t| t.strict).collect::<Vec<_>>();
        assert_eq!(strict(&logged), strict(&counted));
        assert_eq!(logged.clip, counted.clip);
    }
}
