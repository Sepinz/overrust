//! Expression evaluation.
//!
//! The values the simulator models are listed in [`ops`]: arithmetic,
//! logic, arrays, vectors, strings, variables and the players of the
//! simulated world. Every other value is an *oracle*: a deterministic
//! function of the value, its evaluated arguments, the event player and
//! the tick, shaped by its return type. Two programs that compute the same
//! thing see the same oracle values, and moving an evaluation to another
//! tick (across a wait) changes them, as the game world would.

use super::Sim;
use super::entities::Counts;
use super::fidelity;
use super::oracle::{self, Hold};
use super::script::Query;
use super::strings::StrOp;
use super::value::Value;
use super::work::Class;
use crate::ir::{Expr, ExprId, VarScope};
use overrust_catalog::{BaseTy, ValueId, catalog};
use std::sync::OnceLock;

type F1 = fn(f64) -> f64;

/// The handles the world hands out: each value, and the actions that
/// create an object of its kind. Reading one gives the last created, so
/// reading it before or after a creation differs, as in the game. (Which
/// projectile actions set `Last Created Entity` is not measured: they are
/// counted, which can only make `compare` report more differences.)
pub const CREATIONS: &[(&str, &[&str])] = &[
    (
        "last_created_entity",
        &[
            "create_effect",
            "create_beam_effect",
            "create_icon",
            "create_projectile",
            "create_homing_projectile",
            "create_projectile_effect",
            "create_dummy_bot",
        ],
    ),
    (
        "last_text_id",
        &[
            "create_hud_text",
            "create_in_world_text",
            "create_progress_bar_hud_text",
            "create_progress_bar_in_world_text",
        ],
    ),
    (
        "last_damage_modification_id",
        &["start_damage_modification"],
    ),
    (
        "last_healing_modification_id",
        &["start_healing_modification"],
    ),
    ("last_heal_over_time_id", &["start_heal_over_time"]),
    ("last_damage_over_time_id", &["start_damage_over_time"]),
    ("last_created_health_pool", &["add_health_pool_to_player"]),
    ("last_assist_id", &["start_assist"]),
];

/// The handle of the `n`th object (from 1) of kind `k` of [`CREATIONS`].
pub(crate) fn handle(k: usize, n: u32) -> u64 {
    let mut h = 0x6c62_272e_07bb_0142 ^ k as u64;
    Value::Num(f64::from(n)).hash_into(&mut h);
    h
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Op {
    Oracle,
    Number,
    Unary(F1),
    /// `Absolute Value`: of a number, or of a vector its length (numerics.ow
    /// N9, 2026-12-09: `abs(vector(-3, 4, 0))` is 5).
    Abs,
    /// Arcsine or arccosine: an argument outside [-1, 1] is clamped. The
    /// second function says which arguments the game was measured at
    /// (`num.trig-domain`: the arcsine of 2, the arccosine of -2); at
    /// other ends the result is the same value or exact (`num.trig-ends`).
    Arc(F1, fn(f64) -> bool),
    Binary(Arith),
    Round,
    Atan(bool),
    RandInt,
    RandReal,
    RandValue,
    Randomized,
    Bool(bool),
    Null,
    And,
    Or,
    Not,
    Compare,
    IfThenElse,
    /// The first argument (`Evaluate Once`, `Update Every Frame`, and the
    /// constant wrappers `Hero(...)`, `Team(...)`, ...).
    First,
    /// A workshop setting: its default (argument 2).
    Setting,
    /// `Last Created Entity`, `Last Text ID`, ...: the handle of the last
    /// object of kind `k` created (`CREATIONS`).
    Last(u8),
    /// Entities alive that count towards a `* Count` value.
    Count(Counts),
    Array,
    EmptyArray,
    Append,
    Remove,
    Contains,
    Slice,
    CountOf,
    FirstOf,
    LastOf,
    IndexOf,
    ValueIn,
    Filtered,
    Mapped,
    Sorted,
    ForAll,
    ForAny,
    CurElem,
    CurIdx,
    Vector,
    Const([f64; 3]),
    Component(usize),
    Towards,
    Direction,
    Distance,
    Dot,
    Cross,
    Normalize,
    Magnitude,
    /// `Angle Between Vectors`, in degrees.
    AngleBetween,
    /// `Angle Difference`: the second angle less the first, in (-180, 180].
    AngleDiff,
    /// `Closest Player To` (false) or `Farthest Player From` (true).
    Nearest(bool),
    /// `Players Within Radius`; with a line-of-sight check, an oracle.
    WithinRadius,
    PositionOf,
    Health,
    MaxHealth,
    NormalizedHealth,
    EventPlayer,
    /// `Victim`, `Attacker`, `Healer` or `Healee`: the event player in the
    /// events listed (A10: in `Player Took Damage`, `Victim` is the event
    /// player), an oracle elsewhere.
    Role(&'static [&'static str]),
    /// A value the test world answers (`script.rs`); an oracle elsewhere.
    Script(super::script::Query),
    /// A value of a player event (`Event Damage`, ...): modelled in the
    /// events listed, null, 0 or false elsewhere (`check::events_of`).
    EventValue(&'static [&'static str]),
    Players(Life),
    CountPlayers(Life),
    IsAlive,
    IsDead,
    /// `Has Spawned`: True, but False of a player who left
    /// (`world.spawned-left`).
    HasSpawned,
    /// `Is On Objective`: see [`Sim::on_objective`].
    OnObjective,
    SlotOf,
    TeamOf,
    /// `Opposite Team Of`: Team 1 and Team 2 swap; All Teams stays.
    OppositeTeam,
    HeroOf,
    InSlot,
    OnHero,
    CountOnHero,
    /// `Is Hero Being Played`: whether `Players On Hero` holds anyone.
    HeroPlayed,
    GlobalVar,
    PlayerVar,
    CustomString,
    LocalString,
    StringContains,
    StringLength,
    Str(super::strings::StrOp),
    CustomColor,
    TotalTime,
    /// What a living text, effect or icon shows: a value only tests have
    /// (`shown.rs`).
    Shown(super::shown::Query),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Arith {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Min,
    Max,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Life {
    Any,
    Alive,
    Dead,
    /// On the objective, or not ([`Sim::on_objective`]).
    OnObjective,
    OffObjective,
}

/// Op of every catalog value, indexed by `ValueId`.
pub(crate) fn ops() -> &'static [Op] {
    static T: OnceLock<Vec<Op>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let deg = |f: F1| f;
        let table: Vec<(&str, Op)> = vec![
            ("number", Op::Number),
            ("abs", Op::Abs),
            ("sqrt", Op::Unary(|x| x.max(0.0).sqrt())),
            ("add", Op::Binary(Arith::Add)),
            ("subtract", Op::Binary(Arith::Sub)),
            ("multiply", Op::Binary(Arith::Mul)),
            ("divide", Op::Binary(Arith::Div)),
            ("modulo", Op::Binary(Arith::Mod)),
            ("raise_to_power", Op::Binary(Arith::Pow)),
            ("min", Op::Binary(Arith::Min)),
            ("max", Op::Binary(Arith::Max)),
            ("round_to_integer", Op::Round),
            ("sin_deg", Op::Unary(deg(|x| x.to_radians().sin()))),
            ("sin_rad", Op::Unary(f64::sin)),
            ("cos_deg", Op::Unary(deg(|x| x.to_radians().cos()))),
            ("cos_rad", Op::Unary(f64::cos)),
            ("tan_deg", Op::Unary(deg(|x| x.to_radians().tan()))),
            ("tan_rad", Op::Unary(f64::tan)),
            (
                "asin_deg",
                Op::Arc(
                    |x| {
                        if x.abs() >= 1.0 {
                            ASIN_ONE_DEG.copysign(x)
                        } else {
                            x.asin().to_degrees()
                        }
                    },
                    |x| matches!(x, 1.0 | 2.0 | -2.0),
                ),
            ),
            (
                "asin_rad",
                Op::Arc(
                    |x| {
                        if x.abs() >= 1.0 {
                            ASIN_ONE_RAD.copysign(x)
                        } else {
                            x.asin()
                        }
                    },
                    |x| x == 2.0,
                ),
            ),
            (
                "acos_deg",
                Op::Arc(
                    |x| {
                        if x <= -1.0 {
                            ACOS_NEG_ONE_DEG
                        } else if x >= 1.0 {
                            ACOS_ONE_DEG
                        } else {
                            x.acos().to_degrees()
                        }
                    },
                    |x| matches!(x, -1.0 | -2.0 | 2.0),
                ),
            ),
            (
                "acos_rad",
                Op::Arc(|x| x.clamp(-1.0, 1.0).acos(), |_| false),
            ),
            ("atan_deg", Op::Atan(true)),
            ("atan_rad", Op::Atan(false)),
            ("random_integer", Op::RandInt),
            ("random_real", Op::RandReal),
            ("random_value_in_array", Op::RandValue),
            ("randomized_array", Op::Randomized),
            ("true", Op::Bool(true)),
            ("false", Op::Bool(false)),
            ("null", Op::Null),
            ("and", Op::And),
            ("or", Op::Or),
            ("not", Op::Not),
            ("compare", Op::Compare),
            ("if_then_else", Op::IfThenElse),
            ("evaluate_once", Op::First),
            ("update_every_frame", Op::First),
            ("array", Op::Array),
            ("empty_array", Op::EmptyArray),
            ("append_to_array", Op::Append),
            ("remove_from_array", Op::Remove),
            ("array_contains", Op::Contains),
            ("array_slice", Op::Slice),
            ("count_of", Op::CountOf),
            ("first_of", Op::FirstOf),
            ("last_of", Op::LastOf),
            ("index_of_array_value", Op::IndexOf),
            ("value_in_array", Op::ValueIn),
            ("filtered_array", Op::Filtered),
            ("mapped_array", Op::Mapped),
            ("sorted_array", Op::Sorted),
            ("is_true_for_all", Op::ForAll),
            ("is_true_for_any", Op::ForAny),
            ("current_array_element", Op::CurElem),
            ("current_array_index", Op::CurIdx),
            ("vector", Op::Vector),
            ("up", Op::Const([0.0, 1.0, 0.0])),
            ("down", Op::Const([0.0, -1.0, 0.0])),
            ("left", Op::Const([1.0, 0.0, 0.0])),
            ("right", Op::Const([-1.0, 0.0, 0.0])),
            ("forward", Op::Const([0.0, 0.0, 1.0])),
            ("backward", Op::Const([0.0, 0.0, -1.0])),
            ("x_component_of", Op::Component(0)),
            ("y_component_of", Op::Component(1)),
            ("z_component_of", Op::Component(2)),
            ("vector_towards", Op::Towards),
            ("direction_towards", Op::Direction),
            ("distance_between", Op::Distance),
            ("dot_product", Op::Dot),
            ("cross_product", Op::Cross),
            ("normalize", Op::Normalize),
            ("magnitude_of", Op::Magnitude),
            ("angle_between_vectors", Op::AngleBetween),
            ("angle_difference", Op::AngleDiff),
            ("closest_player_to", Op::Nearest(false)),
            ("farthest_player_from", Op::Nearest(true)),
            ("players_within_radius", Op::WithinRadius),
            ("position_of", Op::PositionOf),
            ("health", Op::Health),
            ("max_health", Op::MaxHealth),
            ("normalized_health", Op::NormalizedHealth),
            ("event_player", Op::EventPlayer),
            ("is_button_held", Op::Script(Query::ButtonHeld)),
            ("score_of", Op::Script(Query::ScoreOf)),
            ("team_score", Op::Script(Query::TeamScore)),
            ("is_dummy_bot", Op::Script(Query::IsBot)),
            ("host_player", Op::Script(Query::Host)),
            ("is_in_spawn_room", Op::Script(Query::InSpawn)),
            ("victim", Op::Role(&["player_took_damage", "player_died"])),
            (
                "attacker",
                Op::Role(&[
                    "player_dealt_damage",
                    "player_earned_elimination",
                    "player_dealt_final_blow",
                ]),
            ),
            ("healer", Op::Role(&["player_dealt_healing"])),
            ("healee", Op::Role(&["player_received_healing"])),
            ("all_players", Op::Players(Life::Any)),
            ("all_living_players", Op::Players(Life::Alive)),
            ("all_dead_players", Op::Players(Life::Dead)),
            ("number_of_players", Op::CountPlayers(Life::Any)),
            ("number_of_living_players", Op::CountPlayers(Life::Alive)),
            ("number_of_dead_players", Op::CountPlayers(Life::Dead)),
            ("all_players_on_objective", Op::Players(Life::OnObjective)),
            (
                "all_players_not_on_objective",
                Op::Players(Life::OffObjective),
            ),
            (
                "number_of_players_on_objective",
                Op::CountPlayers(Life::OnObjective),
            ),
            ("is_on_objective", Op::OnObjective),
            ("is_alive", Op::IsAlive),
            ("is_dead", Op::IsDead),
            ("has_spawned", Op::HasSpawned),
            ("is_game_in_progress", Op::Bool(true)),
            ("slot_of", Op::SlotOf),
            ("team_of", Op::TeamOf),
            ("opposite_team_of", Op::OppositeTeam),
            ("hero_of", Op::HeroOf),
            ("players_in_slot", Op::InSlot),
            ("players_on_hero", Op::OnHero),
            ("number_of_heroes", Op::CountOnHero),
            ("is_hero_being_played", Op::HeroPlayed),
            ("global_var", Op::GlobalVar),
            ("player_var", Op::PlayerVar),
            ("custom_string", Op::CustomString),
            ("string", Op::LocalString),
            ("string_contains", Op::StringContains),
            ("string_length", Op::StringLength),
            ("string_slice", Op::Str(StrOp::Slice)),
            ("char_in_string", Op::Str(StrOp::CharAt)),
            ("index_of_string_char", Op::Str(StrOp::IndexOf)),
            ("string_split", Op::Str(StrOp::Split)),
            ("string_replace", Op::Str(StrOp::Replace)),
            ("custom_color", Op::CustomColor),
            ("hero", Op::First),
            ("button", Op::First),
            ("map", Op::First),
            ("game_mode", Op::First),
            ("color", Op::First),
            ("team", Op::First),
            ("total_time_elapsed", Op::TotalTime),
            ("workshop_setting_integer", Op::Setting),
            ("workshop_setting_real", Op::Setting),
            ("workshop_setting_toggle", Op::Setting),
            ("workshop_setting_combo", Op::Setting),
            ("workshop_setting_hero", Op::Setting),
        ];
        let mut t = vec![Op::Oracle; c.values.len()];
        for (ident, op) in table {
            let id = c.must_value(ident);
            t[id.0 as usize] = op;
        }
        for ident in [
            "event_damage",
            "event_healing",
            "event_was_critical_hit",
            "event_was_health_pack",
            "event_was_environment",
            "event_ability",
            "event_direction",
        ] {
            let events = crate::check::events_of(ident).expect("an event value");
            t[c.must_value(ident).0 as usize] = Op::EventValue(events);
        }
        for (k, (value, _)) in CREATIONS.iter().enumerate() {
            t[c.must_value(value).0 as usize] = Op::Last(k as u8);
        }
        for (ident, what) in [
            ("text_count", Counts::Text),
            ("entity_count", Counts::Entity),
            ("damage_modification_count", Counts::DamageModification),
            ("healing_modification_count", Counts::HealingModification),
            ("assist_count", Counts::Assist),
        ] {
            t[c.must_value(ident).0 as usize] = Op::Count(what);
        }
        for &(ident, q) in super::shown::QUERIES {
            t[c.must_value(ident).0 as usize] = Op::Shown(q);
        }
        t
    })
}

/// What the game gives for `Arcsine In Degrees` of 1 or more: 90 less 24
/// steps of 2^-17 (the 32-bit step at 90), not 90 (n-ledger.ow N3a, N3b,
/// 2026-12-12: `(asin(2) - 90) * 1e6` was -183.11, `asin(2) - asin(1)` 0;
/// num-a.ow Q3a, 2026-12-13: of 1 the same). Of -1 or less, the negative
/// (Q3b: `(asin(-2) + 90) * 1e6` 183.11).
pub(crate) const ASIN_ONE_DEG: f64 = 90.0 - 24.0 / 131_072.0;

/// What the game gives for `Arccosine In Degrees` of -1 or less: 180 less
/// 11 steps of 2^-16 (the 32-bit step at 180), not 180 (`(acos(-2) - 180)
/// * 1e6` was -167.85).
pub(crate) const ACOS_NEG_ONE_DEG: f64 = 180.0 - 11.0 / 65_536.0;

/// What the game gives for `Arcsine In Radians` of 1 or more: 27 steps of
/// 2^-23 under the 32-bit quarter turn 1.57079637 (num-a.ow Q3b,
/// 2026-12-13: `(asin_rad(2) - 1.5707964) * 1e6` was -3.22).
pub(crate) const ASIN_ONE_RAD: f64 = std::f32::consts::FRAC_PI_2 as f64 - 27.0 / 8_388_608.0;

/// What the game gives for `Arccosine In Degrees` of 1 or more: those 27
/// steps in degrees, not 0 (num-a.ow Q3b: `acos(2) * 1e6` was 184.42).
pub(crate) const ACOS_ONE_DEG: f64 = 27.0 / 8_388_608.0 * 180.0 / std::f64::consts::PI;

fn arith(op: Arith, a: f64, b: f64) -> f64 {
    match op {
        Arith::Add => a + b,
        Arith::Sub => a - b,
        Arith::Mul => a * b,
        // Division and modulo by zero give 0 (verified in game, check A5).
        Arith::Div if b == 0.0 => 0.0,
        Arith::Div => a / b,
        Arith::Mod if b == 0.0 => 0.0,
        Arith::Mod => a % b,
        // A negative base gives 0 whatever the exponent ((-2)^2, (-2)^0 and
        // (-2)^1 included), and so does 0 to a negative power (check A17,
        // 2026-12-01) or to the power 0 (numerics.ow N2, 2026-12-09).
        Arith::Pow if a < 0.0 || (a == 0.0 && b <= 0.0) => 0.0,
        Arith::Pow => a.powf(b),
        Arith::Min => a.min(b),
        Arith::Max => a.max(b),
    }
}

/// The element a fractional index reads: rounded to the nearest, halves
/// away from zero as `Round To Integer` (numerics.ow N12, 2026-12-09:
/// index 1.5 read index 2; `array.fractional-index`).
pub(crate) fn fractional_index(raw: f64) -> f64 {
    raw.round()
}

/// `b - a` when either is a number (or a Bool, Null or a text, which count
/// as one), a position or player beside it counting as 0: what `Vector
/// Towards` gives then, and, without its sign, `Distance Between`
/// (`num.towards-number`, `num.distance-from-number`).
fn beside_number(a: &Value, b: &Value) -> Option<f64> {
    let counts = |v: &Value| v.is_numeric() || matches!(v, Value::Str(_));
    (counts(a) || counts(b)).then(|| b.to_num() - a.to_num())
}

fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn len3(a: [f64; 3]) -> f64 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

fn norm3(a: [f64; 3]) -> [f64; 3] {
    let l = len3(a);
    if l == 0.0 { a } else { a.map(|c| c / l) }
}

/// Replaces `{0}`, `{1}` and `{2}` in a format text.
fn format_text(text: &str, args: &[Value]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let b = tail.as_bytes();
        if b.len() >= 3 && (b'0'..=b'2').contains(&b[1]) && b[2] == b'}' {
            // As the game writes each value (`value::write_text`): Null
            // as 0 (check Q4), an array as its first element (V1 to V4).
            if let Some(v) = args.get(usize::from(b[1] - b'0')) {
                super::value::write_text(&mut out, v);
            }
            rest = &tail[3..];
        } else {
            out.push('{');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

impl<const OBS: bool> Sim<'_, OBS>
where
    Self: super::debug::Hooks,
{
    pub(crate) fn eval(&mut self, id: ExprId, ev: Option<u8>) -> Value {
        self.count_value();
        let prog = self.prog;
        match prog.expr(id) {
            Expr::Num(n) => Value::num(*n),
            Expr::Text(t) => Value::Str(match self.texts.get(id.0 as usize) {
                Some(Some(s)) => s.clone(),
                _ => t.as_ref().into(),
            }),
            Expr::Literal(e, v) => Value::Enum(*e, *v),
            Expr::Global(v) => self.read_global(v.0),
            Expr::Player(p, v) => {
                let p = self.eval(*p, ev);
                self.read_player_var(&p, v.0)
            }
            Expr::VarRef(s, v) => Value::Str(self.var_name(*s, v.0).into()),
            Expr::SubRef(s) => Value::Str(self.sub_name(s.0).into()),
            Expr::Value(v, args) => self.call(*v, args, ev),
        }
    }

    /// Evaluates `e` for its value alone: no values and no work of any
    /// class are counted, in the run or in a kept condition's echoes, and
    /// the random state is left as it was. What it reads and relies on is
    /// recorded as usual.
    fn eval_uncounted(&mut self, e: ExprId, ev: Option<u8>) -> Value {
        let saved = (self.rng, self.quiet, self.evaluated);
        let outer = self.echo.take();
        if outer.is_some() {
            self.echo = Some(Vec::new());
        }
        self.quiet = true;
        let v = self.eval(e, ev);
        (self.rng, self.quiet, self.evaluated) = saved;
        let inner = std::mem::replace(&mut self.echo, outer);
        if let (Some(log), Some(inner)) = (self.echo.as_mut(), inner) {
            for x in inner {
                if !matches!(x, super::memo::Echo::Class(..)) {
                    super::memo::push(log, x);
                }
            }
        }
        v
    }

    /// Evaluates `e` for its work alone, its value going unused: its values
    /// and work are counted, the random state is left as it was, and what it
    /// reads and relies on is not recorded, as it decides nothing. Not for
    /// a `shown_*` query, which wants a value alone: a text that asks for
    /// itself in the branch not taken would never end.
    fn eval_unused(&mut self, e: ExprId, ev: Option<u8>) {
        if self.value_only {
            return;
        }
        let saved = (self.rng, self.reevaluating);
        let outer = self.echo.take();
        if outer.is_some() {
            self.echo = Some(Vec::new());
        }
        self.reevaluating = true;
        self.eval(e, ev);
        (self.rng, self.reevaluating) = saved;
        let inner = std::mem::replace(&mut self.echo, outer);
        if let (Some(log), Some(inner)) = (self.echo.as_mut(), inner) {
            for x in inner {
                if matches!(x, super::memo::Echo::Class(..)) {
                    super::memo::push(log, x);
                }
            }
        }
    }

    fn arg(&mut self, args: &[ExprId], i: usize, ev: Option<u8>) -> Value {
        match args.get(i) {
            Some(&e) => self.eval(e, ev),
            None => Value::Null,
        }
    }

    /// Whether expression `e` is true, as a condition takes it: numbers,
    /// Bools and Null are measured, other kinds read for a few values
    /// (`fidelity::TRUTHINESS_READ`) or the simulator's choice
    /// (`fidelity::TRUTHINESS`).
    pub(crate) fn eval_true(&mut self, e: ExprId, ev: Option<u8>) -> bool {
        let v = self.eval(e, ev);
        self.truth(&v)
    }

    fn truth(&mut self, v: &Value) -> bool {
        if !v.is_numeric() {
            self.rely(if super::value::known_truth(v) {
                super::fidelity::TRUTHINESS_READ.dep()
            } else {
                super::fidelity::TRUTHINESS.dep()
            });
        }
        v.truthy()
    }

    /// Whether `e` is a constant the parser kept as one.
    pub(crate) fn constant(&self, e: ExprId) -> bool {
        match self.prog.expr(e) {
            Expr::Num(_) | Expr::Literal(..) => true,
            Expr::Value(v, args) => {
                matches!(
                    self.ops[usize::from(v.0)],
                    Op::Number | Op::Bool(_) | Op::Null
                ) && args.iter().all(|&a| self.constant(a))
            }
            _ => false,
        }
    }

    /// Does this condition only count players against a constant, as the
    /// one every `#[test]` starts with does? The tests wait a tick more
    /// after it, so when exactly it is seen decides nothing, and recording
    /// it would put `sched.wait-until` beside every test.
    pub(crate) fn waits_for_joins(&self, e: ExprId) -> bool {
        let counts = |a: ExprId| {
            matches!(self.prog.expr(a), Expr::Value(v, _)
                if matches!(self.ops[usize::from(v.0)], Op::CountPlayers(Life::Any)))
        };
        matches!(self.prog.expr(e), Expr::Value(_, args)
            if args.iter().any(|&a| counts(a))
                && args.iter().all(|&a| counts(a) || self.constant(a)))
    }

    /// One element is taken of the list `args[0]`: when that is a list of
    /// several players as the game gives it, its order decides which
    /// (`fidelity::PLAYER_ORDER`).
    fn picks_player(&mut self, args: &[ExprId], list: &[Value]) {
        if list.len() > 1
            && let Some(Expr::Value(v, _)) = args.first().map(|&e| self.prog.expr(e))
            && matches!(
                self.ops[usize::from(v.0)],
                Op::Players(_) | Op::WithinRadius | Op::OnHero | Op::InSlot
            )
        {
            self.rely(super::fidelity::PLAYER_ORDER.dep());
        }
    }

    fn num_arg(&mut self, args: &[ExprId], i: usize, ev: Option<u8>) -> f64 {
        let v = self.arg(args, i, ev);
        self.num_rely(&v)
    }

    /// A value used as a number. Null, numbers and booleans are measured
    /// (checks A2, A11); of a vector, an array, a player, a string, a hero
    /// and a team one value each was read (`fidelity::NUM_COERCION_READ`);
    /// others are the simulator's choice (`fidelity::NUM_COERCION`).
    pub(crate) fn num_rely(&mut self, v: &Value) -> f64 {
        if !v.is_numeric() {
            // The same kinds as were read as conditions.
            self.rely(if super::value::known_truth(v) {
                super::fidelity::NUM_COERCION_READ.dep()
            } else {
                super::fidelity::NUM_COERCION.dep()
            });
        }
        v.to_num()
    }

    /// [`arith`], recording what of it is not measured in game.
    fn arith_rely(&mut self, op: Arith, a: f64, b: f64) -> f64 {
        use super::fidelity as f;
        match op {
            Arith::Mod if b < 0.0 => self.rely(f::MOD_NEGATIVE_DIVISOR.dep()),
            // The powers check A17 read, and the rest of their kind.
            Arith::Pow if a < 0.0 || (a == 0.0 && b < 0.0) => {
                let read = (a == -2.0 && [2.0, 3.0, 0.5, 1.0, 0.0].contains(&b))
                    || (a == 0.0 && b == -1.0);
                if !read {
                    self.rely(f::NUM_POWER_NEGATIVE_OTHER.dep());
                }
            }
            _ => {}
        }
        let a = match op {
            Arith::Div => super::value::ceiling_dividend(a, b),
            _ => a,
        };
        let r = arith(op, a, b);
        // A result above 1e8 is held (`num.overflow`); just where, and
        // below -1e8, is not settled (`num.ceiling-value`).
        if !r.is_finite() || r.abs() > super::value::LARGEST_PLAIN {
            // Read for powers of ten from 10^9 up.
            self.rely(if r.abs() < 1e9 {
                f::OVERFLOW_BETWEEN.dep()
            } else {
                f::OVERFLOW.dep()
            });
            self.rely(f::CEILING_VALUE.dep());
        }
        // Held at the ceiling by `f32_num` (`num.overflow`), or flushed
        // to 0 below; seen for one result only (N5).
        if r != 0.0 && r.abs() < f64::from(f32::MIN_POSITIVE) {
            self.rely(f::SUBNORMAL.dep());
        }
        r
    }

    fn vec_arg(&mut self, args: &[ExprId], i: usize, ev: Option<u8>) -> [f64; 3] {
        let v = self.arg(args, i, ev);
        self.as_vec(&v)
    }

    /// The value as a vector: a player is its position.
    pub(crate) fn as_vec(&mut self, v: &Value) -> [f64; 3] {
        match v {
            Value::Vector(v) => *v,
            Value::Player(p) => {
                self.read_world(usize::from(*p), super::memo::POSITION);
                if let Some(t) = self.traced.as_mut() {
                    t.push(super::recurring::place_key(*p));
                }
                self.world
                    .get(usize::from(*p))
                    .map_or([0.0; 3], |p| p.position)
            }
            Value::Array(a) => match a.first() {
                Some(x) => {
                    let x = x.clone();
                    self.as_vec(&x)
                }
                None => [0.0; 3],
            },
            Value::Null => [0.0; 3],
            _ => {
                self.rely(super::fidelity::VECTOR_ARGUMENT.dep());
                [0.0; 3]
            }
        }
    }

    /// Binary arithmetic; with a vector operand it works per component,
    /// a number standing for itself in every component, except that a
    /// vector plus or minus a number is a number, the vector counted as 0
    /// (num-a.ow Q1, 2026-12-13: `num.vector-plus-number`), as is `Max` or
    /// `Min` of the two (`num.coercion-read`).
    pub(crate) fn arith(&mut self, op: Arith, l: &Value, r: &Value) -> Value {
        let is_vec = |v: &Value| matches!(v, Value::Vector(_));
        if matches!(op, Arith::Add | Arith::Sub)
            && ((is_vec(l) && r.is_numeric()) || (l.is_numeric() && is_vec(r)))
        {
            return self.vector_plus_number(op, l, r);
        }
        // `Max` and `Min` are of numbers: a vector counts as 0 (e26.ow N1).
        let numbers = matches!(op, Arith::Max | Arith::Min) && is_vec(l) != is_vec(r);
        if (is_vec(l) || is_vec(r)) && !numbers {
            let spread = |s: &mut Self, v: &Value| match v {
                Value::Vector(_) | Value::Player(_) => s.as_vec(v),
                v => [s.num_rely(v); 3],
            };
            let (a, b) = (spread(self, l), spread(self, r));
            return Value::vector([0, 1, 2].map(|k| self.arith_rely(op, a[k], b[k])));
        }
        let (a, b) = (self.num_rely(l), self.num_rely(r));
        Value::num(self.arith_rely(op, a, b))
    }

    /// A vector and a number (or Bool, or Null) added or subtracted.
    fn vector_plus_number(&mut self, op: Arith, l: &Value, r: &Value) -> Value {
        use super::fidelity as f;
        let is_vec = |v: &Value| matches!(v, Value::Vector(_));
        let null = matches!(l, Value::Null) || matches!(r, Value::Null);
        // A number less a vector, and Null, were not read.
        let read = !null && (op == Arith::Add || is_vec(l));
        self.rely(if read {
            f::VECTOR_PLUS_NUMBER.dep()
        } else {
            f::VECTOR_PLUS_OTHER.dep()
        });
        let n = |v: &Value| if is_vec(v) { 0.0 } else { v.to_num() };
        Value::num(self.arith_rely(op, n(l), n(r)))
    }

    fn call(&mut self, v: ValueId, args: &[ExprId], ev: Option<u8>) -> Value {
        let op = self.ops[v.0 as usize];
        // A `shown_*` query's viewer. (Not match guards: `if let` guards
        // need a newer Rust than the minimum supported, 1.88.)
        if matches!(op, Op::Oracle)
            && v == super::recurring::local_player()
            && let Some(p) = self.shown_viewer
        {
            return Value::Player(p);
        }
        // `Evaluate Once` in what a `shown_*` query reads: as created.
        if matches!(op, Op::First)
            && !self.shown_once.is_empty()
            && v == super::shown::evaluate_once()
            && let Some(kept) = args.first().and_then(|&a| self.kept_once(a))
        {
            return kept;
        }
        match op {
            Op::Oracle => {
                if let Some(&Some(c)) = self.oracle_classes.get(usize::from(v.0)) {
                    self.count_class(c, 1);
                }
                let vals = self.take_value_args(v, args, ev);
                let r = self.oracle_typed(v, &vals, ev);
                self.give_args(vals);
                r
            }
            Op::Script(q) => {
                let vals = self.take_value_args(v, args, ev);
                // The host is a player of every world; a drawn one would be
                // another player each tick.
                let modeled = self.script.on
                    || matches!(q, Query::Host)
                    || (self.script.bots && matches!(q, Query::IsBot));
                let r = if modeled {
                    if matches!(q, Query::InSpawn) {
                        self.rely(super::fidelity::HERO_SELECT.dep());
                    }
                    self.query(q, &vals, ev)
                } else if matches!(q, Query::IsBot) {
                    // The standard worlds ignore Create Dummy Bot: nobody
                    // in them is one.
                    Value::Bool(false)
                } else {
                    self.oracle_typed(v, &vals, ev)
                };
                self.give_args(vals);
                r
            }
            Op::Role(events) if self.cur_data.is_some() => {
                // The event player in `events`; the event's other player
                // in the other events the value belongs to.
                if self.running_event_in(events) {
                    return ev.map_or(Value::Null, Value::Player);
                }
                let defined = crate::check::events_of(self.cat.value(v).ident);
                match self.cur_data {
                    Some(d) if defined.is_some_and(|e| self.running_event_in(e)) => {
                        d.other.map_or(Value::Null, Value::Player)
                    }
                    _ => Value::Null,
                }
            }
            Op::EventValue(events) if self.cur_data.is_some() => {
                let d = self.cur_data.unwrap_or(super::script::EventData {
                    other: None,
                    amount: 0.0,
                    kill: false,
                });
                let ident = self.cat.value(v).ident;
                match ident {
                    "event_damage" | "event_healing" if self.running_event_in(events) => {
                        Value::num(d.amount)
                    }
                    "event_was_critical_hit"
                    | "event_was_health_pack"
                    | "event_was_environment" => Value::Bool(false),
                    "event_damage" | "event_healing" => Value::ZERO,
                    _ if self.running_event_in(events) => self.oracle_typed(v, &[], ev),
                    _ => Value::Null,
                }
            }
            Op::Role(events) => {
                if let Some(p) = ev.filter(|_| self.running_event_in(events)) {
                    return Value::Player(p);
                }
                let defined = crate::check::events_of(self.cat.value(v).ident);
                if defined.is_some_and(|d| !self.running_event_in(d)) {
                    return Value::Null;
                }
                self.oracle_typed(v, &[], ev)
            }
            Op::EventValue(events) => {
                if self.running_event_in(events) {
                    return self.oracle_typed(v, &[], ev);
                }
                match self.cat.value(v).ret.base {
                    BaseTy::Number => Value::Num(0.0),
                    BaseTy::Bool => Value::Bool(false),
                    BaseTy::Vector => Value::Vector([0.0; 3]),
                    _ => Value::Null,
                }
            }
            Op::Str(op) => {
                let vals = self.take_value_args(v, args, ev);
                let r = match super::strings::eval(op, &vals) {
                    Some(v) => {
                        if super::strings::reads_unmeasured_punctuation(op, &vals) {
                            self.rely(super::fidelity::TEXT_PUNCTUATION_OTHER.dep());
                        }
                        v
                    }
                    None => self.oracle_typed(v, &vals, ev),
                };
                self.give_args(vals);
                r
            }
            // `Evaluate Once` in a creation a query may read: recorded.
            Op::First
                if self.once_seen.is_some()
                    && !self.reevaluating
                    && v == super::shown::evaluate_once() =>
            {
                let r = self.arg(args, 0, ev);
                if let (Some(seen), Some(&a)) = (self.once_seen.as_mut(), args.first()) {
                    seen.push((a, r.clone()));
                }
                r
            }
            Op::Number | Op::First => self.arg(args, 0, ev),
            Op::Setting => self.arg(args, 2, ev),
            Op::Last(k) => {
                // Handle n of kind k; 0 before the first creation.
                let n = self.live.made(usize::from(k));
                if self.live.refused(usize::from(k)) {
                    // An effect, beam or icon refused over the limit
                    // (entities.ow N4 to N6).
                    return Value::Null;
                }
                if n == 0 {
                    return Value::ZERO;
                }
                if k == 0
                    && let Some((m, p)) = self.script.last_bot
                    && m == n
                {
                    self.rely(super::fidelity::BOT_ENTITY.dep());
                    return Value::Player(p);
                }
                Value::Opaque(handle(usize::from(k), n))
            }
            Op::Unary(f) => Value::num(f(self.num_arg(args, 0, ev))),
            Op::Abs => match self.arg(args, 0, ev) {
                Value::Vector(v) => Value::num(len3(v)),
                v => Value::num(self.num_rely(&v).abs()),
            },
            Op::Arc(f, measured) => {
                let x = self.num_arg(args, 0, ev);
                if measured(x) {
                    self.rely(super::fidelity::TRIG_DOMAIN.dep());
                } else if x.abs() >= 1.0 {
                    self.rely(super::fidelity::TRIG_ENDS.dep());
                }
                Value::num(f(x))
            }
            Op::Binary(a) => {
                let l = self.arg(args, 0, ev);
                let r = self.arg(args, 1, ev);
                self.arith(a, &l, &r)
            }
            Op::Round => {
                let x = self.num_arg(args, 0, ev);
                let mode = self.arg(args, 1, ev);
                Value::num(match mode {
                    Value::Enum(_, 1) => x.floor(),
                    Value::Enum(_, 2) => x.round(),
                    _ => x.ceil(),
                })
            }
            Op::Atan(deg) => {
                let (n, d) = (self.num_arg(args, 0, ev), self.num_arg(args, 1, ev));
                let r = n.atan2(d);
                Value::num(if deg { r.to_degrees() } else { r })
            }
            Op::RandInt => {
                let (a, b) = (self.num_arg(args, 0, ev), self.num_arg(args, 1, ev));
                let (lo, hi) = (a.min(b).ceil(), a.max(b).floor());
                if hi < lo {
                    return Value::num(lo);
                }
                // A range wider than u64 (or NaN bounds) saturates: the
                // span stays at least 1, so the modulo cannot divide by 0.
                let span = ((hi - lo) as u64).saturating_add(1);
                Value::num(lo + (self.random() % span) as f64)
            }
            Op::RandReal => {
                let (a, b) = (self.num_arg(args, 0, ev), self.num_arg(args, 1, ev));
                let u = (self.random() >> 11) as f64 / (1u64 << 53) as f64;
                Value::num(a + (b - a) * u)
            }
            Op::RandValue => {
                let a = self.arg(args, 0, ev).items();
                if a.is_empty() {
                    return Value::Null;
                }
                let i = (self.random() % a.len() as u64) as usize;
                a[i].clone()
            }
            Op::Randomized => {
                let mut a = self.arg(args, 0, ev).items().as_ref().clone();
                for i in (1..a.len()).rev() {
                    let j = (self.random() % (i as u64 + 1)) as usize;
                    a.swap(i, j);
                }
                Value::array(a)
            }
            Op::Bool(b) => Value::Bool(b),
            Op::Null => Value::Null,
            // The hottest values of the corpus (S8 census), dispatched here
            // rather than two matches down.
            Op::EventPlayer => ev.map_or(Value::Null, Value::Player),
            Op::CurElem => self.elems.last().map_or(Value::Null, |e| e.0.clone()),
            Op::ValueIn => self.value_in(args, ev),
            Op::WithinRadius => self.within_radius(v, args, ev),
            // An operand, not True or False (render.ow V9,
            // `logic.operand`): the first if it decides, else the second.
            // Both are evaluated, as before.
            Op::And | Op::Or => {
                let l = self.arg(args, 0, ev);
                let r = self.arg(args, 1, ev);
                let decides = self.truth(&l) != matches!(op, Op::And);
                let pick = if decides { l } else { r };
                match pick {
                    Value::Bool(_) => pick,
                    v => {
                        self.rely(super::fidelity::LOGIC_OPERAND.dep());
                        v
                    }
                }
            }
            Op::Not => {
                let v = self.arg(args, 0, ev);
                Value::Bool(!self.truth(&v))
            }
            Op::Compare => {
                let l = self.arg(args, 0, ev);
                let o = self.arg(args, 1, ev);
                let r = self.arg(args, 2, ev);
                if matches!(o, Value::Enum(_, 2..=5)) {
                    if matches!(l, Value::Bool(_)) || matches!(r, Value::Bool(_)) {
                        return Value::Bool(self.order_bool(&o, &l, &r));
                    }
                    let (a, b) = (self.num_rely(&l), self.num_rely(&r));
                    // Two numbers within the `==` band are equal to `<` and
                    // `>=` too (numerics.ow N8, 2026-12-09: `1 < 1.00001` is
                    // False and `1 >= 1.00001` True). The band's size is
                    // `num.eq-tolerance`'s.
                    let (eq, banded) = super::value::num_eq(a, b);
                    if banded {
                        self.rely(super::fidelity::EQ_TOLERANCE.dep());
                    }
                    return Value::Bool(match o {
                        Value::Enum(_, 2) => a < b && !eq,
                        Value::Enum(_, 3) => a <= b || eq,
                        Value::Enum(_, 4) => a > b && !eq,
                        _ => a >= b || eq,
                    });
                }
                let eq = self.eq_rely(&l, &r);
                Value::Bool(if matches!(o, Value::Enum(_, 1)) {
                    !eq
                } else {
                    eq
                })
            }
            Op::IfThenElse => {
                // The branch not taken is evaluated too
                // (`fidelity::TERNARY_BOTH`).
                let c = self.arg(args, 0, ev);
                let (take, leave) = if self.truth(&c) { (1, 2) } else { (2, 1) };
                let v = self.arg(args, take, ev);
                if let Some(&e) = args.get(leave) {
                    self.eval_unused(e, ev);
                }
                v
            }
            _ => self.call_more(op, args, ev),
        }
    }

    /// `Array Contains` compares whole elements (n-ledger.ow R4a to R4h,
    /// 2026-12-12: `array.contains-rows`): an array needle matches an equal
    /// array element and nothing else, and a needle that is not an array
    /// matches no array element. Elements that are no arrays are compared
    /// as `==` does.
    fn contains_eq(&mut self, element: &Value, needle: &Value) -> bool {
        match (element, needle) {
            (Value::Array(_), Value::Array(_)) => {
                self.rely(super::fidelity::ARRAY_CONTAINS_ROWS.dep());
                let deep = |v: &Value| matches!(v, Value::Array(a) if a.iter().any(|x| matches!(x, Value::Array(_))));
                if deep(element) || deep(needle) {
                    self.rely(super::fidelity::ARRAY_CONTAINS_DEEP.dep());
                }
                let (eq, banded) = element.eq_banded(needle);
                if banded {
                    self.rely(super::fidelity::EQ_TOLERANCE.dep());
                }
                eq
            }
            (Value::Array(_), _) | (_, Value::Array(_)) => {
                self.rely(super::fidelity::ARRAY_CONTAINS_ROWS.dep());
                false
            }
            _ => self.eq_rely(element, needle),
        }
    }

    /// `Index Of Array Value`: the needle's first element (the needle
    /// itself if it is no array) is looked for in the haystack with its
    /// arrays spread into their elements, and the position is that of the
    /// flat list (n-ledger.ow R4a to R4h, 2026-12-12: `array.index-of-flat`).
    /// Gives the position and how many elements were looked at. An empty
    /// needle is found nowhere, and nested rows are spread, the needle's as
    /// well: `[[5]]` is searched for as its 5 (arrays.ow Q12, 2026-12-13).
    /// What was not read is `array.index-of-edge`.
    fn index_of_flat(&mut self, hay: &[Value], needle: &Value) -> (Option<usize>, usize) {
        let mut first = Some(needle.clone());
        while let Some(Value::Array(n)) = first {
            self.rely(super::fidelity::ARRAY_INDEX_OF_FLAT.dep());
            first = n.first().cloned();
        }
        // A nested needle that starts with an empty array was not read.
        if first.is_none() && !matches!(needle, Value::Array(n) if n.is_empty()) {
            self.rely(super::fidelity::ARRAY_INDEX_OF_EDGE.dep());
        }
        let mut at = 0;
        let mut found = None;
        let mut spread = false;
        let mut stack: Vec<std::slice::Iter<'_, Value>> = vec![hay.iter()];
        while let Some(it) = stack.last_mut() {
            let Some(x) = it.next() else {
                stack.pop();
                continue;
            };
            if let Value::Array(row) = x {
                if !spread {
                    spread = true;
                    self.rely(super::fidelity::ARRAY_INDEX_OF_FLAT.dep());
                }
                // Two levels of rows were read (arrays.ow Q12), not more.
                if stack.len() > 2 {
                    self.rely(super::fidelity::ARRAY_INDEX_OF_EDGE.dep());
                }
                stack.push(row.iter());
                continue;
            }
            if let Some(first) = &first
                && self.eq_rely(x, first)
            {
                found = Some(at);
                at += 1;
                break;
            }
            at += 1;
        }
        (found.map(|_| at - 1), at)
    }

    /// An ordered comparison (`<`, `<=`, `>`, `>=`: `o`) with a Bool
    /// operand. A Bool does not order as 0 or 1: it is below every number,
    /// as if the types were compared first. The rows read (n-ledger.ow F1q,
    /// F1r, 2026-12-12; num-b.ow Q14, 2026-12-13): `False < 0`, `False <=
    /// 0`, `True < 2`, `True <= 1`, `0 > False` and `False >= False` True;
    /// `-1 < False`, `False > -1` and `True > 0` False (`num.order-false`).
    /// The rest (other numbers; a True against a Bool, as 1 against 0) is
    /// the same reading, unmeasured (`num.order-bool`).
    fn order_bool(&mut self, o: &Value, l: &Value, r: &Value) -> bool {
        use super::fidelity as f;
        let measured = match (l, o, r) {
            (Value::Bool(false), Value::Enum(_, 2 | 3), Value::Num(z)) => *z == 0.0,
            (Value::Num(m), Value::Enum(_, 2), Value::Bool(false)) => *m == -1.0,
            (Value::Bool(true), Value::Enum(_, 2), Value::Num(z)) => *z == 2.0,
            (Value::Bool(true), Value::Enum(_, 3), Value::Num(z)) => *z == 1.0,
            (Value::Bool(true), Value::Enum(_, 4), Value::Num(z)) => *z == 0.0,
            (Value::Bool(false), Value::Enum(_, 4), Value::Num(z)) => *z == -1.0,
            (Value::Num(m), Value::Enum(_, 4), Value::Bool(false)) => *m == 0.0,
            (Value::Bool(false), Value::Enum(_, 5), Value::Bool(false)) => true,
            _ => false,
        };
        self.rely(if measured {
            f::ORDER_FALSE.dep()
        } else {
            f::ORDER_BOOL.dep()
        });
        let is_bool = |v: &Value| matches!(v, Value::Bool(_));
        let (a, b) = (self.num_rely(l), self.num_rely(r));
        let (below, equal) = match (is_bool(l), is_bool(r)) {
            (true, false) => (true, false),
            (false, true) => (false, false),
            _ => (a < b, a == b),
        };
        let above = !below && !equal;
        match o {
            Value::Enum(_, 2) => below,
            Value::Enum(_, 3) => below || equal,
            Value::Enum(_, 4) => above,
            _ => above || equal,
        }
    }

    /// `Angle Between Vectors`: documented in degrees, of vectors that
    /// need not be normalized; from the cross and dot products, exact near
    /// 0 and 180 as well. A zero vector gives 90, as if both were
    /// normalized with `Normalize`'s zero (`geom.zero-vector`).
    fn angle_between(&mut self, a: [f64; 3], b: [f64; 3]) -> f64 {
        if len3(a) == 0.0 || len3(b) == 0.0 {
            self.rely(fidelity::GEOM_ZERO_VECTOR.dep());
            return 90.0;
        }
        let cross = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        len3(cross).atan2(dot).to_degrees()
    }

    /// `Angle Difference`: documented as wrapped to within 180 either
    /// way, positive if the second angle is greater; a half turn is +180
    /// (`geom.half-turn`).
    fn angle_diff(&mut self, a: f64, b: f64) -> f64 {
        let w = (b - a).rem_euclid(360.0);
        if w == 180.0 || fidelity::near_equal(w, 180.0) {
            self.rely(fidelity::GEOM_HALF_TURN.dep());
        }
        if w > 180.0 { w - 360.0 } else { w }
    }

    /// `Closest Player To` or, `far`, `Farthest Player From`: of the
    /// players of team `team` (0: all), by distance to `c`. Dead players
    /// count (geometry.ow G6) and no player gives null (G7); a tie goes to
    /// the first in player order (`world.nearest-player`, recorded when a
    /// tie decides, or when a distance is not a number).
    fn nearest(&mut self, c: [f64; 3], team: u8, far: bool) -> Value {
        let mut best: Option<(usize, f64)> = None;
        let (mut tie, mut nan) = (false, false);
        self.read_world_all(super::memo::POSITION);
        for i in self.players_iter(team, Life::Any) {
            let d = len3(sub3(self.world[i].position, c));
            nan |= d.is_nan();
            match best {
                None => best = Some((i, d)),
                Some((_, b)) if (far && d > b) || (!far && d < b) => {
                    tie = fidelity::near_equal(d, b);
                    best = Some((i, d));
                }
                Some((_, b)) => tie |= d == b || fidelity::near_equal(d, b),
            }
        }
        let Some((i, _)) = best else {
            return Value::Null;
        };
        if tie || nan {
            self.rely(fidelity::NEAREST_PLAYER.dep());
        }
        Value::Player(i as u8)
    }

    /// `Players Within Radius`: without a line-of-sight check, the players
    /// of the team (0: all) within the radius of the centre, in player
    /// order; a dead player counts (geometry.ow G6), a player at the radius
    /// does not (G5); near it (within `fidelity::near_equal`), a negative
    /// radius (nobody), or a radius or distance that is not a number
    /// record `world.within-radius`.
    /// The order is player (slot) order, not recorded (see the entry).
    /// With a check (no map geometry), the oracle as before.
    fn within_radius(&mut self, v: ValueId, args: &[ExprId], ev: Option<u8>) -> Value {
        let vals = self.take_value_args(v, args, ev);
        let r = self.within_radius_of(v, &vals, ev);
        self.give_args(vals);
        r
    }

    fn within_radius_of(&mut self, v: ValueId, vals: &[Value], ev: Option<u8>) -> Value {
        let off = match vals.get(3) {
            None => true,
            Some(Value::Enum(e, k)) => Some((*e, *k)) == los_off(),
            Some(_) => false,
        };
        if !off {
            return self.oracle_typed(v, vals, ev);
        }
        let c = vals.first().map_or([0.0; 3], |x| self.as_vec(&x.clone()));
        let r = vals.get(1).map_or(0.0, |x| self.num_rely(&x.clone()));
        let team = match vals.get(2) {
            Some(Value::Enum(e, t)) if *e == self.sp.team_enum => *t as u8,
            _ => 0,
        };
        let mut doubt = r.is_nan() || r < 0.0;
        let mut out = Vec::new();
        for i in self.players_iter(team, Life::Any) {
            let p = Value::Player(i as u8);
            let pl = &self.world[i];
            let d = len3(sub3(pl.position, c));
            // Strictly inside: a player exactly at the radius is not within
            // it (geometry.ow G5, 2026-12-09). Near it, the game's rounding
            // of the distance decides, which is not modelled.
            let edge = r >= 0.0 && fidelity::near_equal(d, r);
            doubt |= d.is_nan() || edge;
            if r >= 0.0 && d < r {
                out.push(p);
            }
        }
        if doubt {
            self.rely(fidelity::WITHIN_RADIUS.dep());
        }
        Value::array(out)
    }

    /// Records what an append to `a` rests on.
    pub(super) fn rely_on_append_to(&mut self, a: &Value) {
        if !matches!(a, Value::Array(_) | Value::Num(_)) {
            self.rely(super::fidelity::ARRAY_APPEND_NON_ARRAY.dep());
        }
    }

    /// `Value In Array`.
    fn value_in(&mut self, args: &[ExprId], ev: Option<u8>) -> Value {
        let a = self.arg(args, 0, ev);
        let is_array = matches!(a, Value::Array(_));
        if !is_array {
            self.rely(super::fidelity::ARRAY_INDEX_NON_ARRAY.dep());
        }
        let a = a.items();
        // Out of range gives 0 (verified in game, check A6).
        let raw = self.num_arg(args, 1, ev);
        if raw.fract() != 0.0 {
            self.rely(super::fidelity::ARRAY_FRACTIONAL_INDEX.dep());
        }
        let i = fractional_index(raw);
        if i < 0.0 {
            self.rely(super::fidelity::ARRAY_NEGATIVE_INDEX.dep());
            return Value::ZERO;
        }
        self.picks_player(args, &a);
        a.get(i as usize).cloned().unwrap_or(Value::ZERO)
    }

    fn call_more(&mut self, op: Op, args: &[ExprId], ev: Option<u8>) -> Value {
        match op {
            Op::Array => Value::array(args.iter().map(|&a| self.eval(a, ev)).collect()),
            Op::EmptyArray => Value::array(Vec::new()),
            Op::Append => {
                let a = self.arg(args, 0, ev);
                let b = self.arg(args, 1, ev);
                self.rely_on_append_to(&a);
                append(&a, &b)
            }
            Op::Remove => {
                let a = self.arg(args, 0, ev);
                let b = self.arg(args, 1, ev);
                self.count_class(Class::ArrayElement, a.items().len() as u64);
                let (out, banded) = remove(&a, &b);
                if banded {
                    self.rely(super::fidelity::EQ_TOLERANCE.dep());
                }
                out
            }
            Op::Contains => {
                let a = self.arg(args, 0, ev).items();
                let v = self.arg(args, 1, ev);
                let found = a.iter().position(|x| self.contains_eq(x, &v));
                self.count_class(Class::ArrayElement, found.map_or(a.len(), |i| i + 1) as u64);
                Value::Bool(found.is_some())
            }
            Op::Slice => {
                let a = self.arg(args, 0, ev).items();
                let (raw_start, raw_count) = (self.num_arg(args, 1, ev), self.num_arg(args, 2, ev));
                if raw_start < 0.0
                    || raw_start.fract() != 0.0
                    || raw_start + raw_count > a.len() as f64
                {
                    self.rely(super::fidelity::ARRAY_SLICE_BOUNDS.dep());
                }
                if raw_count < 0.0 || raw_count.fract() != 0.0 {
                    self.rely(super::fidelity::ARRAY_SLICE_COUNT.dep());
                    // The lengths 1.5, 0.4 and -1 were read (arrays.ow Q8d).
                    if ![1.5, f64::from(0.4_f32), -1.0].contains(&raw_count) {
                        self.rely(super::fidelity::ARRAY_SLICE_COUNT_OTHER.dep());
                    }
                }
                // The slice is the part of [start, start + count) inside the
                // array, the start rounded as an index is (arrays.ow R5,
                // 2026-12-09: a start of -1 with 2 gives 1 element, a start
                // of 1.5 begins at index 2).
                let n = a.len() as f64;
                let start = fractional_index(raw_start);
                let end = start + (raw_count + 0.5).floor().max(0.0);
                let s = start.clamp(0.0, n) as usize;
                let e = end.clamp(0.0, n) as usize;
                Value::array(a[s..e.max(s)].to_vec())
            }
            // Only an array has a count: any other value counts 0, not 1 as
            // an array of one would (nesting/t9, render.ow V7).
            Op::CountOf => match self.arg(args, 0, ev) {
                Value::Array(a) => Value::num(a.len() as f64),
                Value::Null | Value::Num(_) | Value::Player(_) => Value::ZERO,
                _ => {
                    self.rely(super::fidelity::COUNT_NON_ARRAY.dep());
                    Value::ZERO
                }
            },
            // Like indexing: 0 for an empty array (check A4).
            Op::FirstOf | Op::LastOf => {
                let a = self.arg(args, 0, ev).items();
                self.picks_player(args, &a);
                let x = if matches!(op, Op::FirstOf) {
                    a.first()
                } else {
                    a.last()
                };
                x.cloned().unwrap_or(Value::ZERO)
            }
            Op::IndexOf => {
                let a = self.arg(args, 0, ev).items();
                let v = self.arg(args, 1, ev);
                let (found, scanned) = self.index_of_flat(&a, &v);
                self.count_class(Class::ArrayElement, scanned as u64);
                Value::num(found.map_or(-1.0, |i| i as f64))
            }
            Op::Filtered | Op::Mapped | Op::Sorted | Op::ForAll | Op::ForAny => {
                self.array_fn(op, args, ev)
            }
            Op::CurIdx => self
                .elems
                .last()
                .map_or(Value::ZERO, |e| Value::num(e.1 as f64)),
            Op::Vector => {
                let x = self.num_arg(args, 0, ev);
                let y = self.num_arg(args, 1, ev);
                let z = self.num_arg(args, 2, ev);
                Value::vector([x, y, z])
            }
            Op::Const(v) => Value::vector(v),
            Op::Component(k) => {
                let v = self.arg(args, 0, ev);
                if matches!(v, Value::Num(_)) && k < 2 {
                    self.rely(super::fidelity::COMPONENT_OF_NUMBER.dep());
                    return Value::ZERO;
                }
                Value::num(self.as_vec(&v)[k])
            }
            Op::Distance | Op::Towards => {
                let length = matches!(op, Op::Distance);
                let (a, b) = (self.arg(args, 0, ev), self.arg(args, 1, ev));
                if let Some(d) = beside_number(&a, &b) {
                    self.rely(if length {
                        super::fidelity::DISTANCE_FROM_NUMBER.dep()
                    } else {
                        super::fidelity::TOWARDS_NUMBER.dep()
                    });
                    return Value::num(if length { d.abs() } else { d });
                }
                let (a, b) = (self.as_vec(&a), self.as_vec(&b));
                let d = sub3(b, a);
                if length {
                    Value::num(len3(d))
                } else {
                    Value::vector(d)
                }
            }
            Op::Direction | Op::Dot | Op::Cross => {
                let a = self.vec_arg(args, 0, ev);
                let b = self.vec_arg(args, 1, ev);
                match op {
                    Op::Direction => Value::vector(norm3(sub3(b, a))),
                    Op::Dot => Value::num(a[0] * b[0] + a[1] * b[1] + a[2] * b[2]),
                    _ => Value::vector([
                        a[1] * b[2] - a[2] * b[1],
                        a[2] * b[0] - a[0] * b[2],
                        a[0] * b[1] - a[1] * b[0],
                    ]),
                }
            }
            Op::Normalize => Value::vector(norm3(self.vec_arg(args, 0, ev))),
            Op::Magnitude => Value::num(len3(self.vec_arg(args, 0, ev))),
            Op::AngleBetween => {
                let a = self.vec_arg(args, 0, ev);
                let b = self.vec_arg(args, 1, ev);
                Value::num(self.angle_between(a, b))
            }
            Op::AngleDiff => {
                let a = self.num_arg(args, 0, ev);
                let b = self.num_arg(args, 1, ev);
                Value::num(self.angle_diff(a, b))
            }
            Op::Nearest(far) => {
                let c = self.vec_arg(args, 0, ev);
                let t = self.team_filter(args, 1, ev);
                self.nearest(c, t, far)
            }
            Op::PositionOf => {
                let p = self.arg(args, 0, ev);
                Value::vector(self.as_vec(&p))
            }
            _ => self.call_world(op, args, ev),
        }
    }

    fn array_fn(&mut self, op: Op, args: &[ExprId], ev: Option<u8>) -> Value {
        let a = self.arg(args, 0, ev).items();
        let Some(&f) = args.get(1) else {
            return Value::array(a.as_ref().clone());
        };
        let mut out = Vec::new();
        let mut ranks = Vec::new();
        for (i, x) in a.iter().enumerate() {
            self.count_class(Class::ArrayElement, 1);
            self.elems.push((x.clone(), i));
            let r = self.eval(f, ev);
            self.elems.pop();
            match op {
                Op::Filtered if self.truth(&r) => out.push(x.clone()),
                Op::Mapped => out.push(r),
                Op::Sorted => ranks.push((self.num_rely(&r), x.clone())),
                Op::ForAll if !self.truth(&r) => return Value::Bool(false),
                Op::ForAny if self.truth(&r) => return Value::Bool(true),
                _ => {}
            }
        }
        match op {
            Op::ForAll => Value::Bool(true),
            Op::ForAny => Value::Bool(false),
            Op::Sorted => {
                ranks.sort_by(|a, b| a.0.total_cmp(&b.0));
                // Equal ranks keep the order of the array; two equal
                // elements are the same either way.
                if ranks
                    .windows(2)
                    .any(|w| super::value::num_eq(w[0].0, w[1].0).0 && !w[0].1.same(&w[1].1))
                {
                    self.rely(super::fidelity::ARRAY_SORT_TIES.dep());
                }
                Value::array(ranks.into_iter().map(|r| r.1).collect())
            }
            _ => Value::array(out),
        }
    }

    fn team_filter(&mut self, args: &[ExprId], i: usize, ev: Option<u8>) -> u8 {
        match self.arg(args, i, ev) {
            Value::Enum(e, t) if e == self.sp.team_enum => t as u8,
            _ => 0,
        }
    }

    /// The players of team `team` (0: all) and state `life`, in player
    /// order: an array kept while the world does not change.
    fn players_where(&mut self, team: u8, life: Life) -> Value {
        self.read_world_all(super::memo::ID);
        let at = match life {
            Life::Any => Some(0),
            Life::Alive => Some(1),
            Life::Dead => Some(2),
            Life::OnObjective | Life::OffObjective => None,
        };
        let seen = at.and_then(|l| self.players_seen.get(usize::from(team))?.get(l));
        if let Some(Some((g, a))) = seen
            && *g == self.world_gen
        {
            let a = a.clone();
            // Debug builds: the kept array is the one found afresh.
            #[cfg(debug_assertions)]
            if self.verify {
                let fresh: Vec<usize> = self.players_iter(team, life).collect();
                let kept: Vec<usize> = a
                    .iter()
                    .map(|v| match v {
                        Value::Player(p) => usize::from(*p),
                        _ => usize::MAX,
                    })
                    .collect();
                assert!(
                    kept == fresh,
                    "missed invalidation: the kept players of team {team} ({life:?}) at tick {} are {kept:?}, the world has {fresh:?}: the world changed, its generation did not",
                    self.tick
                );
            }
            return Value::Array(a);
        }
        let mut out = Vec::with_capacity(self.world.len());
        out.extend(
            self.players_iter(team, life)
                .map(|i| Value::Player(i as u8)),
        );
        let out = std::rc::Rc::new(out);
        if let Some(l) = at
            && let Some(row) = self.players_seen.get_mut(usize::from(team))
        {
            row[l] = Some((self.world_gen, out.clone()));
        }
        Value::Array(out)
    }

    /// The players of [`Sim::players_where`], by index, in player order.
    fn players_iter(&self, team: u8, life: Life) -> impl Iterator<Item = usize> + '_ {
        self.read_world_all(super::memo::ID);
        (0..self.world.len()).filter(move |&i| {
            let p = &self.world[i];
            !self.is_gone(i)
                && (team == 0 || p.team == team)
                && match life {
                    Life::Any => true,
                    Life::Alive => p.alive,
                    Life::Dead => !p.alive,
                    Life::OnObjective => self.on_objective(i),
                    Life::OffObjective => !self.on_objective(i),
                }
        })
    }

    /// The values of `args`, in a list taken from the spare ones; hand it
    /// back with [`Sim::give_args`]. The same values, in the same order,
    /// as collecting them into a new vector.
    pub(crate) fn take_args(&mut self, args: &[ExprId], ev: Option<u8>) -> Vec<Value> {
        let mut vals = self.arg_pool.pop().unwrap_or_default();
        for &a in args {
            let x = self.eval(a, ev);
            vals.push(x);
        }
        vals
    }

    /// [`Sim::take_args`] for the value `v`, the arguments in its `Number`
    /// slots read as numbers ([`Sim::number_slots`]).
    fn take_value_args(&mut self, v: ValueId, args: &[ExprId], ev: Option<u8>) -> Vec<Value> {
        let mut vals = self.take_args(args, ev);
        let f = self.cat.value(v);
        self.number_slots(f.ident, &f.params, &mut vals);
        vals
    }

    /// The arguments in the `Number` slots that were read in game with a
    /// `True`, `False` or `Null` in them ([`crate::read_slots`]) read as
    /// numbers: a `True` is 1, a `False` or `Null` is 0
    /// (`num.bool-argument`), before an action records it or a value is
    /// drawn from it. In any other `Number` slot the argument stays as
    /// written (the callee reads it as a number where it reads one, as it
    /// always did) and the run records `num.bool-argument-other`, which is
    /// assumed, so a result that rests on it is reported.
    pub(crate) fn number_slots(
        &mut self,
        ident: &str,
        params: &[overrust_catalog::Param],
        vals: &mut [Value],
    ) {
        let (mut read, mut other) = (false, false);
        for (p, v) in params.iter().zip(vals.iter_mut()) {
            if p.ty != overrust_catalog::Ty::NUMBER || !matches!(v, Value::Bool(_) | Value::Null) {
                continue;
            }
            let value = !matches!(v, Value::Null | Value::Bool(false));
            if crate::read_slots::is_read(ident, p.name, value) {
                *v = Value::Num(v.to_num());
                read = true;
            } else {
                other = true;
            }
        }
        if read {
            self.rely(super::fidelity::BOOL_ARGUMENT.dep());
        }
        if other {
            self.rely(super::fidelity::BOOL_ARGUMENT_OTHER.dep());
        }
    }

    pub(crate) fn give_args(&mut self, mut vals: Vec<Value>) {
        vals.clear();
        self.arg_pool.push(vals);
    }

    fn call_world(&mut self, op: Op, args: &[ExprId], ev: Option<u8>) -> Value {
        let player = |s: &mut Self, g: usize| match s.arg(args, 0, ev) {
            Value::Player(p) => {
                s.read_world(usize::from(p), g);
                s.world.get(usize::from(p)).copied()
            }
            _ => None,
        };
        // `Hero Of`, `Slot Of` and `Team Of` of a player who left the match
        // read as a missing entity: 0, 0 and All Teams in game
        // (evidence/join-tick-2026-12-07, O). Only these three are measured;
        // the other values keep the player's last state.
        let stayed = |s: &mut Self| match s.arg(args, 0, ev) {
            Value::Player(p) => {
                s.read_world(usize::from(p), super::memo::ID);
                if s.has_left(usize::from(p)) {
                    None
                } else {
                    s.world.get(usize::from(p)).copied()
                }
            }
            _ => None,
        };
        match op {
            Op::Players(life) => {
                let t = self.team_filter(args, 0, ev);
                self.players_where(t, life)
            }
            Op::CountPlayers(life) => {
                let t = self.team_filter(args, 0, ev);
                Value::num(self.players_iter(t, life).count() as f64)
            }
            Op::Health => {
                self.rely(fidelity::HERO_HEALTH.dep());
                player(self, super::memo::HEALTH).map_or(Value::ZERO, |p| Value::num(p.health))
            }
            Op::MaxHealth => {
                self.rely(fidelity::HERO_HEALTH.dep());
                player(self, super::memo::HEALTH).map_or(Value::ZERO, |p| Value::num(p.max_health))
            }
            Op::NormalizedHealth => {
                self.rely(fidelity::HERO_HEALTH.dep());
                player(self, super::memo::HEALTH).map_or(Value::ZERO, |p| {
                    Value::num(if p.max_health > 0.0 {
                        p.health / p.max_health
                    } else {
                        0.0
                    })
                })
            }
            // `Is Dead` is `Not(Is Alive)` for every value, Null included:
            // the rewrite of `opt` and the experimental `skip-if` rest on it
            // (check A9; f5-alive.ow F5a, F5c to F5e, 2026-12-12). Of Null the
            // game gives Is Alive True and Is Dead False, of 5 the same and
            // of the vector (0, 0, 0) Is Alive True (num-b.ow Q15,
            // 2026-12-13); other values that are no player are taken alike
            // (`world.alive-other`). A player who left gives the state they
            // left in (`world.alive-left`).
            Op::IsAlive | Op::IsDead => {
                let alive = match self.arg(args, 0, ev) {
                    Value::Player(p) => {
                        self.read_world(usize::from(p), super::memo::ID);
                        if self.has_left(usize::from(p)) {
                            self.rely(fidelity::ALIVE_LEFT.dep());
                        }
                        self.world.get(usize::from(p)).is_some_and(|w| w.alive)
                    }
                    v => {
                        self.rely(match v {
                            Value::Null | Value::Num(_) | Value::Vector(_) => {
                                fidelity::ALIVE_NULL.dep()
                            }
                            _ => fidelity::ALIVE_OTHER.dep(),
                        });
                        true
                    }
                };
                Value::Bool(alive == matches!(op, Op::IsAlive))
            }
            // The simulator has no hero select, so a player in the match
            // has spawned (`world.hero-select`), and so has a value that
            // is no player, as before. A player who left has not: life.ow
            // Q6a (2026-12-13) read `Has Spawned` False of a stored bot a
            // second after `Destroy Dummy Bot` (`world.spawned-left`).
            // Before, the argument was not evaluated at all; it is now,
            // uncounted, so that no work count moves (the registered
            // measure among them).
            Op::HasSpawned => {
                let who = match args.first() {
                    Some(&e) => self.eval_uncounted(e, ev),
                    None => Value::Null,
                };
                match who {
                    Value::Player(p) => {
                        self.read_world(usize::from(p), super::memo::ID);
                        if self.has_left(usize::from(p)) {
                            self.rely(fidelity::SPAWNED_LEFT.dep());
                            Value::Bool(false)
                        } else {
                            Value::Bool(true)
                        }
                    }
                    _ => {
                        self.rely(fidelity::SPAWNED_OTHER.dep());
                        Value::Bool(true)
                    }
                }
            }
            Op::OnObjective => match self.arg(args, 0, ev) {
                Value::Player(p) if usize::from(p) < self.world.len() => {
                    Value::Bool(self.on_objective(usize::from(p)))
                }
                _ => Value::Bool(false),
            },
            Op::SlotOf => stayed(self).map_or(Value::Null, |p| Value::num(f64::from(p.slot))),
            Op::TeamOf => match self.arg(args, 0, ev) {
                Value::Player(p) => match self.world_of(usize::from(p), super::memo::ID) {
                    Some(w) if !self.has_left(usize::from(p)) => {
                        Value::Enum(self.sp.team_enum, u16::from(w.team))
                    }
                    // All Teams, which is variant 0 (see `Op::OppositeTeam`).
                    Some(_) => Value::Enum(self.sp.team_enum, 0),
                    None => Value::Null,
                },
                _ => Value::Null,
            },
            Op::OppositeTeam => {
                let t = match self.team_filter(args, 0, ev) {
                    1 => 2,
                    2 => 1,
                    _ => 0,
                };
                Value::Enum(self.sp.team_enum, t)
            }
            Op::HeroOf => {
                stayed(self).map_or(Value::Null, |p| Value::Enum(self.sp.hero_enum, p.hero))
            }
            Op::InSlot => {
                let slot = self.num_arg(args, 0, ev);
                let t = self.team_filter(args, 1, ev);
                let all: Vec<Value> = self
                    .players_iter(t, Life::Any)
                    .filter(|&i| f64::from(self.world[i].slot) == slot)
                    .map(|i| Value::Player(i as u8))
                    .collect();
                if t != 0
                    && let Some(b) = self.displaced_in_slot(slot, t)
                {
                    Value::Player(b as u8)
                } else if t == 0 {
                    Value::array(all)
                } else {
                    all.into_iter().next().unwrap_or(Value::Null)
                }
            }
            Op::OnHero | Op::CountOnHero | Op::HeroPlayed => {
                let h = self.arg(args, 0, ev);
                let t = self.team_filter(args, 1, ev);
                let hero = match h {
                    Value::Enum(_, hv) => Some(hv),
                    _ => None,
                };
                let mut on = self
                    .players_iter(t, Life::Any)
                    .filter(|&i| hero == Some(self.world[i].hero));
                // `Number of Heroes` counts `Players On Hero` (A12).
                if matches!(op, Op::CountOnHero) {
                    Value::num(on.count() as f64)
                } else if matches!(op, Op::HeroPlayed) {
                    Value::Bool(on.next().is_some())
                } else {
                    Value::array(on.map(|i| Value::Player(i as u8)).collect())
                }
            }
            Op::GlobalVar => match args.first().map(|&a| self.prog.expr(a)) {
                Some(Expr::VarRef(_, v)) => self.read_global(v.0),
                _ => Value::ZERO,
            },
            Op::PlayerVar => {
                let p = self.arg(args, 0, ev);
                match args.get(1).map(|&a| self.prog.expr(a)) {
                    Some(Expr::VarRef(_, v)) => self.read_player_var(&p, v.0),
                    _ => Value::ZERO,
                }
            }
            Op::CustomString | Op::LocalString => {
                if matches!(op, Op::CustomString) {
                    self.count_class(Class::CustomString, 1);
                }
                let t = self.arg(args, 0, ev);
                let vals = self.take_args(args.get(1..).unwrap_or_default(), ev);
                if vals.iter().any(super::value::text_edge) {
                    self.rely(super::fidelity::TEXT_NUMBER_EDGE.dep());
                }
                let s = match &t {
                    Value::Str(t) => format_text(t, &vals),
                    t => format_text(&t.to_string(), &vals),
                };
                self.give_args(vals);
                Value::Str(s.into())
            }
            Op::StringContains => {
                let (a, b) = (self.arg(args, 0, ev), self.arg(args, 1, ev));
                Value::Bool(a.to_string().contains(&b.to_string()))
            }
            Op::StringLength => {
                Value::num(self.arg(args, 0, ev).to_string().chars().count() as f64)
            }
            Op::TotalTime => Value::num(f64::from(self.tick) * super::TICK),
            // Entities alive (see `entities.rs` for what each counts).
            Op::Count(c) => Value::num(self.live.count(c) as f64),
            Op::CustomColor => self.custom_color(args, ev),
            Op::Shown(q) => self.shown(q, args, ev),
            _ => Value::Null,
        }
    }

    /// Player `p`'s state, noting that group `g` of it was read.
    fn world_of(&self, p: usize, g: usize) -> Option<&super::SimPlayer> {
        self.read_world(p, g);
        self.world.get(p)
    }

    /// `Custom Color(r, g, b, a)`. The components that are exactly a named
    /// colour are that colour (OverPy writes them so; observed: White,
    /// Black, Yellow). Any other colour depends only on its components.
    fn custom_color(&mut self, args: &[ExprId], ev: Option<u8>) -> Value {
        let c: Vec<f64> = (0..4).map(|k| self.arg(args, k, ev).to_num()).collect();
        let named = [
            ("White", [255.0, 255.0, 255.0]),
            ("Black", [0.0; 3]),
            ("Yellow", [255.0, 255.0, 0.0]),
        ];
        if c[3] == 255.0
            && let Some((n, _)) = named.iter().find(|(_, rgb)| rgb[..] == c[..3])
            && let Some(v) = catalog().enum_(self.sp.color_enum).variant_by_wname(n)
        {
            return Value::Enum(self.sp.color_enum, v);
        }
        let mut h = 0x9e37_79b9_7f4a_7c15;
        c.iter().for_each(|x| Value::Num(*x).hash_into(&mut h));
        Value::Opaque(h)
    }

    /// Whether player `i` stands on the objective this tick. The world has
    /// no map, so it is a fixed pseudo-random choice per player and tick;
    /// what matters is that `Is On Objective`, `All Players On Objective`,
    /// `All Players Not On Objective` and `Number of Players On Objective`
    /// agree on it, as they do in the game (the assumption of the
    /// `living-players` rewrite, A26).
    pub(crate) fn on_objective(&self, i: usize) -> bool {
        let mut h = 0x0b1e_c71e_5eed_0001 ^ self.seed;
        Value::Num(i as f64).hash_into(&mut h);
        Value::Num(f64::from(self.tick)).hash_into(&mut h);
        h ^= h >> 31;
        h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 29;
        h & 1 == 1
    }

    /// Is the running rule (or the rule running the subroutine) one of
    /// these player events?
    fn running_event_in(&self, events: &[&str]) -> bool {
        let Some(r) = self.prog.rules.get(self.current) else {
            return false;
        };
        let crate::ir::EventHeader::Player { event, .. } = &r.event else {
            return false;
        };
        // By ident, as the catalog names each event once: no lookup by
        // name (this runs at every evaluation of an event value).
        events.contains(&self.cat.event(*event).ident)
    }

    /// The value of an unmodelled function, shaped by its return type.
    pub(crate) fn oracle_typed(&mut self, v: ValueId, args: &[Value], ev: Option<u8>) -> Value {
        use super::held::{MATCH, Scope, WHOLE, variant_key};
        if let Some((at, set)) = self.match_clock
            && v == match_time_id()
        {
            // `Match Time` after a `Set Match Time` counts down in real
            // time (F4j: 30 read 29.75 after 0.25 s); it holds at 0
            // (`world.match-time-end`).
            let left = set - f64::from(self.tick - at) * super::TICK;
            self.rely(super::fidelity::MATCH_TIME_TICK.dep());
            if left <= 0.0 {
                self.rely(super::fidelity::MATCH_TIME_END.dep());
            }
            return Value::num(left.max(0.0));
        }
        // How long the stand-in holds (`oracle.rs`).
        let hold = match oracle::hold(v) {
            Hold::PerTick => Hold::PerTick,
            _ if oracle::reads_position(v, args) => Hold::PerTick,
            other => other,
        };
        if hold == Hold::Phase {
            // False while the game is in progress, which it always is.
            self.rely(super::fidelity::Dep::Oracle(v));
            return Value::Bool(false);
        }
        let spec = if hold == Hold::PerTick {
            None
        } else {
            super::held::spec_of(v)
        };
        if spec.is_some_and(|s| s.scope == Scope::Entity) {
            self.live.catch_up();
            if let Some(Value::Opaque(h)) = args.first()
                && let Some(rule) = self
                    .live
                    .exists(*h)
                    .and_then(super::entities::Existence::rule)
            {
                self.rely(rule.dep());
            }
        }
        // What modelled state or an action settles (`held.rs`): not a draw.
        if let Some(x) = spec.and_then(|s| self.held_settled(v, s, args)) {
            return x;
        }
        self.rely(super::fidelity::Dep::Oracle(v));
        let mut h = 0xcbf2_9ce4_8422_2325 ^ self.seed;
        Value::Num(f64::from(v.0)).hash_into(&mut h);
        // Derived with a draw, or drawn with its group (`held.rs`).
        if let Some(x) = spec.and_then(|s| self.held_derived(v, s, args, h)) {
            return x;
        }
        args.iter().for_each(|a| oracle::key(a, &mut h));
        // The players named: only a held value's draw needs them, in a
        // buffer the simulator keeps (other reads leave it alone).
        let mut ps = Vec::new();
        if !matches!(hold, Hold::Static | Hold::Match | Hold::PerTick) {
            ps = std::mem::take(&mut self.players_named);
            ps.clear();
            args.iter().for_each(|a| oracle::players_in(a, &mut ps));
        }
        if let Some(s) = spec {
            // Drawn again when an action changed it (`held.rs`), the whole
            // value or this variant, for each player it names or the
            // match. A count of 0 adds nothing, so a draw no action reached
            // is the draw it would be had no action run.
            if !self.held.untouched() {
                let variant = variant_key(args.get(1..).unwrap_or(&[]));
                // Each count with its own tag: (n, 0) and (0, n) differ.
                let mut redrawn = |tag: f64, n: u32| {
                    if n > 0 {
                        Value::Num(tag).hash_into(&mut h);
                        Value::Num(f64::from(n)).hash_into(&mut h);
                    }
                };
                match s.scope {
                    Scope::Player => {
                        for &i in &ps {
                            redrawn(0.0, self.held.redrawn(v, u32::from(i), WHOLE));
                            redrawn(1.0, self.held.redrawn(v, u32::from(i), variant));
                        }
                    }
                    Scope::Match => redrawn(2.0, self.held.redrawn(v, MATCH, WHOLE)),
                    Scope::Entity => {}
                }
            }
            // Kept per hero (a slow value too: `Weapon`).
            if s.per_hero && hold == Hold::Slow {
                for &i in &ps {
                    let hero = self.world.get(usize::from(i)).map_or(u16::MAX, |p| p.hero);
                    Value::Num(self.hero_hash_key(hero)).hash_into(&mut h);
                }
            }
        }
        match hold {
            // The match: one draw, until an action draws it again.
            Hold::Static | Hold::Phase | Hold::Match => {}
            Hold::PerPlayer => {
                for &i in &ps {
                    let hero = self.world.get(usize::from(i)).map_or(u16::MAX, |p| p.hero);
                    Value::Num(self.hero_hash_key(hero)).hash_into(&mut h);
                }
            }
            Hold::Slow => {
                Value::Num(f64::from(oracle::slow_epoch(v, self.tick))).hash_into(&mut h);
            }
            Hold::PerTick => {
                Value::Num(f64::from(ev.map_or(255, u16::from))).hash_into(&mut h);
                let tick = match self.viewer_tick {
                    Some(t) if v == super::recurring::local_player() => t,
                    _ => self.tick,
                };
                Value::Num(f64::from(tick)).hash_into(&mut h);
            }
        }
        if ps.capacity() != 0 {
            self.players_named = ps;
        }
        let h = oracle::finish(h);
        let ret = self.cat.value(v).ret;
        // Before the players join, the oracle names none of them; while
        // they are joining, only those seated (the first `seated`).
        let n = if self.seated >= self.present {
            self.world.len()
        } else {
            self.seated
        } as u64;
        let pick_enum = |e: overrust_catalog::EnumId| {
            if e == self.sp.hero_enum {
                // Not a hero added since the results were set (`oracle`).
                let older = oracle::older_heroes(e);
                return Value::Enum(e, older[(h % older.len().max(1) as u64) as usize]);
            }
            let k = catalog().enum_(e).variants.len().max(1) as u64;
            Value::Enum(e, (h % k) as u16)
        };
        if ret.depth > 0 || ret.base == BaseTy::Players {
            if matches!(ret.base, BaseTy::Player | BaseTy::Players) {
                let ps = (0..n).filter(|i| h >> (i % 64) & 1 == 1);
                return Value::array(ps.map(|i| Value::Player(i as u8)).collect());
            }
            return oracle::list(v, h, self.seed, self.sp.hero_enum);
        }
        match ret.base {
            BaseTy::Number => {
                let n = match spec.map_or(super::held::Range::Any, |s| s.range) {
                    super::held::Range::Any => (h % 2001) as f64 / 10.0 - 100.0,
                    super::held::Range::Whole(lo, hi) => {
                        f64::from(lo) + (h % (u64::from(hi - lo) + 1)) as f64
                    }
                };
                Value::num(n)
            }
            BaseTy::Bool => Value::Bool(h & 1 == 1),
            BaseTy::Vector => {
                Value::vector([0, 21, 42].map(|s| ((h >> s) % 2001) as f64 / 10.0 - 100.0))
            }
            BaseTy::Player if n > 0 => Value::Player((h % n) as u8),
            BaseTy::Player => Value::Null,
            BaseTy::Hero => pick_enum(self.sp.hero_enum),
            BaseTy::Team => pick_enum(self.sp.team_enum),
            BaseTy::Color => pick_enum(self.sp.color_enum),
            BaseTy::Button => pick_enum(self.sp.button_enum),
            BaseTy::Map => pick_enum(self.sp.map_enum),
            BaseTy::GameMode => pick_enum(self.sp.game_mode_enum),
            BaseTy::String => Value::Str(format!("<{:04x}>", h & 0xffff).into()),
            _ => Value::Opaque(h),
        }
    }

    /// A player's hero as a number to hash: its key among the older heroes
    /// (see `oracle::hero_key`), and a missing one stays as it was.
    pub(crate) fn hero_hash_key(&self, hero: u16) -> f64 {
        if hero == u16::MAX {
            return f64::from(hero);
        }
        oracle::hero_key(self.sp.hero_enum, self.sp.hero_enum, hero) as f64
    }

    pub(crate) fn var_name(&self, s: VarScope, i: u16) -> String {
        let names = match s {
            VarScope::Global => &self.prog.global_names,
            VarScope::Player => &self.prog.player_names,
        };
        names
            .get(usize::from(i))
            .cloned()
            .flatten()
            .unwrap_or_else(|| format!("_{i}"))
    }

    fn sub_name(&self, i: u8) -> String {
        self.prog
            .subroutine_names
            .get(usize::from(i))
            .cloned()
            .flatten()
            .unwrap_or_else(|| format!("_sub{i}"))
    }
}

/// `Append To Array`: an array operand contributes its elements. Anything
/// else appended to is the first element, 0 and Null too: a variable never
/// set, given 5, is `[0, 5]` in game (`array.append-non-array`).
pub(crate) fn append(a: &Value, b: &Value) -> Value {
    let mut out = match a {
        Value::Array(x) => x.as_ref().clone(),
        x => vec![x.clone()],
    };
    match b {
        Value::Array(x) => out.extend(x.iter().cloned()),
        x => out.push(x.clone()),
    }
    Value::array(out)
}

/// `Remove From Array`: removes every element equal to the value, or to
/// any element of an array value; and whether a verdict rested on the
/// `==` band.
pub(crate) fn remove(a: &Value, b: &Value) -> (Value, bool) {
    let drop = match b {
        Value::Array(x) => x.as_ref().clone(),
        x => vec![x.clone()],
    };
    let mut banded = false;
    let out = a
        .items()
        .iter()
        .filter(|x| {
            !drop.iter().any(|d| {
                let (eq, b) = d.eq_banded(x);
                banded |= b;
                eq
            })
        })
        .cloned()
        .collect();
    (Value::array(out), banded)
}

/// The `Off` constant of `Line of Sight Check`, as (enum, variant).
fn los_off() -> Option<(overrust_catalog::EnumId, u16)> {
    static T: OnceLock<Option<(overrust_catalog::EnumId, u16)>> = OnceLock::new();
    *T.get_or_init(|| {
        let c = catalog();
        let e = c.enum_by_name("LosCheck")?;
        Some((e, c.enum_(e).variant("Off")?))
    })
}

/// The catalog value `Match Time`.
fn match_time_id() -> ValueId {
    static ID: std::sync::OnceLock<ValueId> = std::sync::OnceLock::new();
    *ID.get_or_init(|| {
        catalog()
            .value_by_ident("match_time")
            .unwrap_or(ValueId(u16::MAX))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_modelled_value_exists() {
        // `ops()` panics on a catalog value that does not exist.
        assert!(!ops().is_empty());
    }

    #[test]
    fn format_texts() {
        let v = [Value::Num(3.0), Value::Str("x".into())];
        assert_eq!(format_text("a {0} b {1} {2} {9}", &v), "a 3 b x  {9}");
    }

    #[test]
    fn null_shows_as_zero_in_text() {
        // Check Q4, in game: `Custom String("[{0}]", Null)` shows `[0]`.
        assert_eq!(format_text("[{0}]", &[Value::Null]), "[0]");
    }

    #[test]
    fn array_helpers() {
        let a = Value::array(vec![Value::Num(1.0), Value::Num(2.0), Value::Num(1.0)]);
        assert_eq!(remove(&a, &Value::Num(1.0)).0.to_string(), "{2}");
        assert_eq!(
            append(&a, &Value::array(vec![Value::Num(4.0)])).to_string(),
            "{1, 2, 1, 4}"
        );
        for first in [Value::ZERO, Value::Null, Value::Num(7.0)] {
            let Value::Array(x) = append(&first, &Value::Num(4.0)) else {
                panic!("no array");
            };
            assert_eq!((x.len(), x[0].to_num()), (2, first.to_num()));
        }
    }

    /// One operation computed in f64 and rounded to 32 bits equals the
    /// 32-bit operation (f64 has more than twice f32's precision plus two
    /// bits), so only values made of several operations can differ from
    /// the game's 32-bit arithmetic (the f32 audit, S2).
    #[test]
    fn single_operations_round_as_32_bit_arithmetic() {
        use super::super::value::f32_num;
        let mut s: u64 = 0x2545_f491_4f6c_dd1d;
        let mut next = |wide: bool| {
            s ^= s << 13;
            s ^= s >> 7;
            s ^= s << 17;
            let bits = (s >> 32) as u32;
            if wide {
                f32::from_bits(bits)
            } else {
                (bits as f32 / u32::MAX as f32 - 0.5) * 20_000.0
            }
        };
        let mut checked = 0;
        for i in 0..400_000 {
            let (a, b) = (next(i % 2 == 0), next(i % 3 == 0));
            if !a.is_finite() || !b.is_finite() {
                continue;
            }
            let mut cases = vec![
                (Arith::Add, a + b),
                (Arith::Sub, a - b),
                (Arith::Mul, a * b),
                (Arith::Min, a.min(b)),
                (Arith::Max, a.max(b)),
            ];
            if b != 0.0 {
                cases.push((Arith::Div, a / b));
                cases.push((Arith::Mod, a % b));
            }
            for (op, want) in cases {
                let got = f32_num(arith(op, f64::from(a), f64::from(b)));
                assert_eq!(got, f32_num(f64::from(want)), "{a} {b}");
                checked += 1;
            }
            let root = f32_num(f64::from(a.abs()).sqrt());
            assert_eq!(root, f32_num(f64::from(a.abs().sqrt())), "sqrt {a}");
        }
        assert!(checked > 1_000_000, "{checked}");
    }
}
