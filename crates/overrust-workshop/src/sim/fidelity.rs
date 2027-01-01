//! What the simulator knows of the game, and how: the fidelity ledger.
//!
//! Every behaviour the simulator has to choose has an entry in
//! [`REGISTRY`] with its evidence: *measured* in game (an in-game check
//! names it), *derived* from measured behaviour or game data, *assumed* (a
//! choice applied the same way everywhere), *unknown* (no basis), or
//! *contradicted* (the game is known to differ, and the simulator does not
//! yet follow it). Values the simulator does not compute (the oracle, see
//! `eval::oracle_typed`) are unknown by class, one entry per catalog value;
//! so are actions that change state the simulator models but that it
//! ignores, such as `Set Status`.
//!
//! A run records in its [`Ledger`] each non-measured behaviour it relied
//! on: how often, the first tick and the first source location. The
//! [`Outcome`](super::Outcome) carries the result as a [`Reliance`], so a
//! test that passes only through unknown values, or a comparison that
//! rests on an unmeasured rule order, says so. Recording never changes what
//! the program does.
//!
//! The plan this is part of is `docs/design/simulator-fidelity.md`.

use crate::ir::Src;
use overrust_catalog::{ActionId, ValueId, catalog};
use std::fmt;
use std::sync::OnceLock;

/// How the simulator knows a behaviour.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Evidence {
    /// The game is known to behave otherwise; the simulator has not
    /// caught up.
    Contradicted,
    /// Nothing is known: the simulator invents a deterministic stand-in.
    Unknown,
    /// A choice the simulator applies consistently.
    Assumed,
    /// Follows from measured behaviour or from game data.
    Derived,
    /// Seen in game (the source names the check).
    Measured,
}

impl Evidence {
    pub fn name(self) -> &'static str {
        match self {
            Evidence::Contradicted => "contradicted",
            Evidence::Unknown => "unknown",
            Evidence::Assumed => "assumed",
            Evidence::Derived => "derived",
            Evidence::Measured => "measured",
        }
    }

    /// Whether a result that relies on it is not established: what
    /// `--fidelity strict` refuses.
    pub fn is_doubtful(self) -> bool {
        matches!(self, Evidence::Contradicted | Evidence::Unknown)
    }
}

impl fmt::Display for Evidence {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One behaviour of the registry.
#[derive(Debug)]
pub struct Behaviour {
    /// Stable identifier (`num.eq-tolerance`).
    pub id: &'static str,
    pub evidence: Evidence,
    /// The in-game check or document it rests on.
    pub source: &'static str,
    /// What the simulator does.
    pub summary: &'static str,
}

/// A named behaviour, by index into [`REGISTRY`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rule(u16);

macro_rules! registry {
    ($($konst:ident = $id:literal, $ev:ident, $source:literal, $summary:literal;)*) => {
        /// The named behaviours the simulator records. Oracle values and
        /// ignored actions are entries by class, not listed here.
        pub static REGISTRY: &[Behaviour] = &[
            $(Behaviour { id: $id, evidence: Evidence::$ev, source: $source, summary: $summary },)*
        ];
        registry!(@consts 0u16; $($konst)*);
    };
    (@consts $n:expr; $konst:ident $($rest:ident)*) => {
        pub const $konst: Rule = Rule($n);
        registry!(@consts $n + 1u16; $($rest)*);
    };
    (@consts $n:expr;) => {};
}

registry! {
    EQ_TOLERANCE = "num.eq-tolerance", Unknown,
        "check A16 and numerics.ow N6, N8: `1 + 0.00001` is equal to 1; num-b.ow Q9 (2026-12-13, game 2.26.0.0 - 155905.1, run 12): `1 + 0.000012`, and each larger step tried up to `1 + 0.0001`, is not, nor are `1000 + 0.002` and `1000 + 0.005` equal to 1000; check X9 (2026-12-09): nor `1 + 0.001` and `1000 + 0.01`. So at 1 the band ends between 32-bit differences of 1.0014e-5 and 1.2040e-5, and a band relative to the larger number does not fit. Where in that gap it ends, and its form at magnitudes other than 1 and 1000, are not measured. e26.ow Q1, Q2 (2026-12-31, two equal runs) fit the band near 0 and at 10 but not at 100: `100 + 0.000015 == 100` was True (this simulator: False), `1000 + 0.00006` and `1000 + 0.00018` False. One fixed limit does not explain all of them; no rule is claimed",
        "`==` compared two numbers less than 0.1% apart, judged equal within 1.1e-5 (absolute)";
    ORDER_TOLERANCE = "num.order-tolerance", Derived,
        "numerics.ow N8 (2026-12-09): `1 < 1.00001` False and `1 >= 1.00001` True; check X9: `1 < 1 + 0.0001` True; e02a-ordered.ow T0, T19 (2026-12-21, game 2.26.0.1 - 156318.1): `0.00001 > 0` False and `0.00001 <= Null` True",
        "`<`, `<=`, `>` or `>=` took two numbers within the `==` band as equal (the band's size: `num.eq-tolerance`)";
    ORDER_FALSE = "num.order-false", Measured,
        "facts f1-coercion.ow F1q, F1r (2026-12-12, game 2.26.0.0), the False held in a variable or literal: `False < 0` True, `False <= 0` True, `-1 < False` False (and `False == 0` True, check A11); Null ordered as 0 in every row (`Null < 0` False, `Null <= 0` True, `-1 < Null` True); num-b.ow Q14 (2026-12-13, game 2.26.0.0 - 155905.1, run 12): `True < 2` True, `True > 0` False, `False > -1` False, `False >= False` True, `True <= 1` True, `0 > False` True. One reading fits every row of both sittings: any Bool is below any number, as if the types were compared first. A True taken as 1 does not fit `True > 0` False. e02a-ordered.ow T1 to T19 (2026-12-21, game 2.26.0.1 - 156318.1): a number in a variable against Null, on either side and in a rule condition, took Null as 0 in every row",
        "an ordered comparison of a Bool with a number, in one of the rows read, took the Bool as below the number (a False against a False, equal), and a Null as 0; equality still took False as 0 and True as any other number";
    ORDER_BOOL = "num.order-bool", Derived,
        "`num.order-false` gives the rows read. Other numbers (a Bool against a large negative number), `True >=` a number, `True` against a Bool, and a Bool against Null are not measured: they follow from the one reading that fits all the rows, except that a True is taken as above a False, which is assumed",
        "an ordered comparison with a Bool operand, other than the rows read, took the Bool as below every number and Null, and a False as below a True";
    MOD_NEGATIVE_DIVISOR = "num.modulo-negative-divisor", Measured,
        "check I1 measured `-7 % 3` (-1, truncated); numerics.ow N1 (2026-12-09, again 2026-12-10): `7 % -3` showed 1 and `-7 % -3` -1",
        "a modulo by a negative number took the sign of the dividend (truncated)";
    ZERO_TO_ZERO = "num.zero-to-zero", Measured,
        "numerics.ow N2 (2026-12-09, again 2026-12-10 and 2026-12-12): `Raise To Power(0, 0)` showed 0",
        "`Raise To Power(0, 0)` gave 0";
    OVERFLOW = "num.overflow", Measured,
        "numerics.ow N4 (2026-12-09): `3e38 * 10` showed 100000000, not 0; n-ledger.ow N4a, N4b (2026-12-12): `3e38 * 10`, `3e38` and `1e30`, built at run time, all acted as one value M (every quotient of two of them 1), above 1e8 and not equal to it, shown as 100000000; num-a.ow Q2 (2026-12-13, game 2.26.0.0 - 155905.1, run 11): powers of ten built by repeated `* 10`: `10^8 / 10^7` 10 (control), `10^k / 10^(k-1)` 1 for k = 9, 10, 12, 15, 20, 25 and 30, 9 the first k with a quotient under 9.9, and 10^9 and 10^12 shown as 100000000. So a computed number above 1e8 is held, not only one above 1e30. A literal above 1e8 that nothing is computed from was not read",
        "a number of 1e9 or more was held at the simulator's ceiling M (`value::NUMBER_CEILING`), written 100000000 in a text, and over 1e8 gave 1; a literal as well";
    OVERFLOW_BETWEEN = "num.overflow-between", Derived,
        "num-a.ow Q2 (2026-12-13, game 2.26.0.0 - 155905.1) read powers of ten: 10^8 as itself, 10^9 held. Nothing between the two was read; that the limit is one value, the 100000000 the game writes, is inferred",
        "a result between 1e8 and 1e9 was held at the ceiling too (a random number generator that multiplies by a large constant meets this)";
    CEILING_VALUE = "num.ceiling-value", Unknown,
        "two readings, kept side by side: n-ledger.ow N4b (2026-12-12): M `> 1e8` True, `== 1e8` False; num-a.ow Q2a (2026-12-13, game 2.26.0.0 - 155905.1, run 11): `10^9 / 10^8` showed `1` (two decimals at most), so M is less than 0.5% above 1e8 if 10^8 is exact. Both hold for an M a hair above 1e8, or if a comparison sees a number that the division holds; neither sitting tells which. Below: `(0 - 10^40) / 10^40` -1 and `0 - 10^40 < -1e8` True (Q2d) only bound the negative limit. What M plus, minus, times, over (but for 1e8 and another held number) or modulo a number gives is not measured",
        "a result above 1e8, or below -1e8, was held: at 100000008, the first 32-bit number above 1e8 (a stand-in for M), with its sign";
    SUBNORMAL = "num.subnormal", Derived,
        "numerics.ow N5 (2026-12-09): `1e-20 * 1e-20` (1e-40), scaled back by 1e40, showed 0; other results between the least subnormal (1.4e-45) and the least normal number are flushed the same way, not checked",
        "a number smaller than the least normal 32-bit number (about 1.2e-38) was flushed to 0";
    TRIG_DOMAIN = "num.trig-domain", Measured,
        "numerics.ow N3 (2026-12-09): `asin(2)` showed 90.00 and `acos(-2)` 180.00, neither equal to 90 or 180; n-ledger.ow N3a, N3b (2026-12-12): `(asin(2) - 90) * 1e6` -183.11, `(acos(-2) - 180) * 1e6` -167.85, `asin(2) - asin(1)` 0; num-a.ow Q3 (2026-12-13, game 2.26.0.0 - 155905.1, run 11): `(asin(1) - 90) * 1e6` -183.11, `(acos(-1) - 180) * 1e6` -167.85, `(asin(-2) + 90) * 1e6` 183.11, `acos(2) * 1e6` 184.42, all in degrees, and in radians `(asin(2) - 1.5707964) * 1e6` -3.22. The single-precision values are inferred from those differences: 90 - 24 * 2^-17, 180 - 11 * 2^-16, 1.57079637 - 27 * 2^-23, and those 27 steps in degrees",
        "`Arcsine In Degrees` of 1, 2 or -2, `Arccosine In Degrees` of -1, -2 or 2, or `Arcsine In Radians` of 2, gave the end value read in game, a hair short of the exact one";
    TRIG_ENDS = "num.trig-ends", Unknown,
        "not read: the arcsine of -1, the arccosine of 1, arguments beyond the ends other than 2 and -2, the arcsine in radians but for 2, and the arccosine in radians",
        "an arcsine or arccosine of -1, 1 or beyond, other than those read, gave the end value of the argument read on that side (in radians the arcsine's on both, and the arccosine's exact)";
    NUM_COERCION_READ = "num.coercion-read", Derived,
        "e26.ow N1 to N3 (2026-12-31, two equal runs), each held in a variable: `Max(x, -9)` was 0 for the vector (3, 4, 5), the host, a hero (Ana), the text 5 and Team 1, 5 for [5, 6] and 0 for []; host + 10 and text 5 + 10 were 10. Other values of these kinds, and other places a number is expected in, follow the same way, not read",
        "a vector, player, hero, team or text used as a number was 0, and an array its first element (an empty one 0)";
    NUM_COERCION = "num.coercion", Unknown,
        "null, numbers and booleans as numbers are measured (checks A2, A11), `num.coercion-read` gives the kinds read, and `Absolute Value` of a vector is its length (numerics.ow N9, 2026-12-09, not this entry); other uses are not",
        "an enum other than a hero or team was used as a number (0), or an array whose first element is no number (what that element is as one), or an unknown value";
    COMPONENT_OF_NUMBER = "num.component-of-number", Derived,
        "e26.ow P1 (2026-12-31, two equal runs): `X Component Of` and `Y Component Of` a variable holding 5 were 0. No other number was read",
        "the X or Y component of a number was 0";
    DISTANCE_FROM_NUMBER = "num.distance-from-number", Derived,
        "e37.ow A1 to A9 (2027-01-01, two equal runs), the numbers in variables: `Distance Between` of (3, 4, 0) and 0 was 0, of (3, 4, 0) and 7 7, of 0 and 0 0, of 5 and 7 2, of -5 and (3, 4, 0) 5, of a bot and 0, either way round, 0. e26.ow P1 to P3 and e28 V1, V2 (2026-12-31, equal in all runs), the value first and a position second: 5 gave 5, 0 and Null (also written out) 0, True 1, the text 5 0. One reading fits every row: a position or player beside a number counts as 0. Not read: Null, a Bool or text as the second argument, or beside another number",
        "`Distance Between` with a number, Bool, Null or text on either side was the difference of the two as numbers, without its sign, a position or player counting as 0";
    TOWARDS_NUMBER = "num.towards-number", Derived,
        "e37.ow B1 to B6 (2027-01-01, two equal runs), the numbers in variables: `Vector Towards` from 0 to (3, 4, 0) was 0, from 5 to (3, 4, 0) -5, from (3, 4, 0) to 0 0 and to 7 7, from 5 to 7 2, from a bot to 0 0. One reading fits every row: the second minus the first, a position or player beside a number counting as 0. Not read: Null, a Bool or text on either side",
        "`Vector Towards` with a number, Bool, Null or text on either side was a number: the second minus the first, a position or player counting as 0";
    TELEPORT_TO_NUMBER = "num.teleport-to-number", Measured,
        "e37.ow C2, C3 (2027-01-01, two equal runs): `Teleport` of a bot to a variable holding 0, and to one holding 5, put it at (0, 0, 0), where one to (0, 0, 0) did. No other number was read",
        "`Teleport` to a number went to (0, 0, 0)";
    VECTOR_ARGUMENT = "num.vector-argument", Unknown,
        "four forms were read (`num.component-of-number`, `num.distance-from-number`, `num.towards-number`, `num.teleport-to-number`), and `Distance Between(hero, origin)` 0 (e26.ow P3), which fits; nothing else. The zero vector is taken from the components of 5 and from the teleports",
        "a number, Bool, text, enum or entity given where a position or vector is expected was the zero vector";
    VECTOR_PLUS_NUMBER = "num.vector-plus-number", Measured,
        "num-a.ow Q1 (2026-12-13, game 2.26.0.0 - 155905.1, run 11), with v = (1, 2, 3): `v + 1` 1, `v - 1` -1, `1 + v` 1, `v + 0` 0, `v + True` 1, `v - True` -1, and the same through Modify (`w = v; w += 1` 1, `w += True` 1, `w -= True` -1); `v + (1, 1, 1)` and `v * 2` were vectors (control), and so was `v * True`. It repeats the low-confidence rows F1j and F1k of 2026-12-12",
        "a vector plus a number or a Bool (either order), or minus one, was the number: the vector counted as 0";
    VECTOR_PLUS_OTHER = "num.vector-plus-other", Assumed,
        "num-a.ow Q1 (2026-12-13, game 2.26.0.0 - 155905.1) read a vector first in every subtraction, and no Null",
        "a number minus a vector, or a vector plus or minus Null, was taken as `num.vector-plus-number`: the vector counted as 0";
    LEAVER_VARS = "var.leaver", Measured,
        "p8-leaver-heal.ow (2026-12-13, game 2.26.0.0 - 155905.1, run 21), the control read back 42 before the leave: in the bot's `Player Left Match` rule its variable read 0 through Event Player and through a reference stored before, and an effect's handle held in one was lost; p4-leave.ow V6 (run 7) the same; p9-left-writes.ow (run 25), the same steps in a joined rule as control: Set 7 read back 0, Modify + 3 read 0, an array of three Set counted 0, Set 9 and a wait of 0.25 s read 0, and a While on the leaver's counter never ended by it. Every leaver was a dummy bot destroyed by `Destroy Dummy Bot`: humans were not checked",
        "a `Player Left Match` rule read a variable of its Event Player as 0, and writes to it did nothing";
    LEAVER_VARS_OTHER = "var.leaver-other", Assumed,
        "p8-leaver-heal.ow (2026-12-13, game 2.26.0.0 - 155905.1, run 21): a global rule read 0 a second after the leave, through a stored reference. Nothing else was read outside the left rule: not a global rule in the ticks of the leave, nor a write, a write at an index or a chase by another rule. A rule of the leaver that is already waiting does not reach this: it ends when they leave (check L5)",
        "a rule other than the leaver's own `Player Left Match` rule, or a chase, used a variable of a player who left: it read 0 from the moment they left, and writes did nothing";
    LEAVER_FOR = "var.leaver-for", Measured,
        "p9-left-writes.ow (2026-12-13, game 2.26.0.0 - 155905.1, run 25): `For Player Variable(Event Player, i, 0, 5, 1)` in the bot's left rule ran no turn (its stop at 20 turns was not reached), where the For over a global ran 5 and the While 20. An observation only: it does not follow from `var.leaver`, by which the loop would never end. Other bounds, were not tried",
        "a `For Player Variable` on the Event Player of a `Player Left Match` rule ran no turn";
    LEAVER_FOR_OTHER = "var.leaver-for-other", Assumed,
        "p9-left-writes.ow (2026-12-13, game 2.26.0.0 - 155905.1) ran the loop in the leaver's own left rule only; another rule, and a loop already running when its player leaves, were not tried",
        "a `For Player Variable` on a player who left, in another rule than their `Player Left Match` rule, ran no turn (or no further one)";
    GROUP_READ_FIRST = "group.read-first", Measured,
        "e16-group-set-modify.ow G5, G6 (2026-12-23, game 2.26.0.1 - 156318.1, run twice): with 100, 200 and 400 on the host and two bots, a global set to `Player Variable(All Players(All Teams), n)` was the number 400, the second bot's; in a Set on an array written out, the first of that array decided",
        "a variable of several players read as the first one's";
    GROUP_READ_OTHER = "group.read-other", Measured,
        "e17-raw.ow D11 (2026-12-23, game 2.26.0.1 - 156318.1, run twice): the variable of an empty array and of an array of the number 3 and the host read 0, that of an array of the host alone its 100",
        "a variable of an empty array, or of an array that begins with a number, read 0";
    GROUP_READ_UNREAD = "group.read-unread", Unknown,
        "e17-raw.ow D11 (2026-12-23, game 2.26.0.1 - 156318.1) read an empty array and one that begins with the number 3",
        "a variable of an array that begins with something other than a player or a number read 0";
    GROUP_SET_REREADS = "group.set-rereads", Derived,
        "e16-group-set-modify.ow G2, G4, G6, G9s (2026-12-23, game 2.26.0.1 - 156318.1, run twice): `Set Player Variable(All Players(All Teams), n, n of All Players(All Teams) + 5)` from 100, 200 and 400 left 410, 410 and 405, the 405 on the player first in the group; the same at an index, on an array written out, and for `Append To Array`. One value for all would be 405 three times, and each player's own 105, 205 and 405 (a Modify gave that). Working the value out again for each player in order is the one reading found that fits them all. e17-raw.ow D6, D7 (the same day, run twice): so it is for a value that names one player, the first (410, 410, 405) or the second (210, 205, 205)",
        "a Set on several players, its value reading the variable it writes, worked the value out again for each, after the writes to the earlier ones";
    GROUP_SET_RANDOM = "group.set-random", Measured,
        "e17-raw.ow D9 (2026-12-23, game 2.26.0.1 - 156318.1, run twice): `Random Integer(1, 1000000)` set on three players gave 121979, 70819 and 70164, then 236856, 684981 and 375362",
        "a Set of a whole variable on several players, its value with a `Random Integer`, drew a number for each";
    GROUP_SET_UNREAD = "group.set-unread", Unknown,
        "e16-group-set-modify.ow and e17-raw.ow (2026-12-23, game 2.26.0.1 - 156318.1, each run twice) read `Random Integer` as the only random value, and constant indexes. The work of a value worked out again is counted for each player; whether the game charges it so was not read",
        "a Set on several players had a random value other than `Random Integer`, or any at an index (drawn for each player), or an index that is random or reads the variable written (worked out again for each)";
    GROUP_MODIFY_OPERAND = "group.modify-operand", Measured,
        "e17-raw.ow D10 (2026-12-23, game 2.26.0.1 - 156318.1, run twice): Add, with the group's own variable as operand, left 500, 600 and 800 from 100, 200 and 400: 400 for each, the first player's value before the action",
        "a Modify (Add, of a whole variable) on several players, its operand reading the variable it writes through the same players, changed each by the same value: it did not see its own writes";
    GROUP_MODIFY_UNREAD = "group.modify-unread", Unknown,
        "e16-group-set-modify.ow and e17-raw.ow (2026-12-23, game 2.26.0.1 - 156318.1) read as operands 5 and, for Add on a whole variable, the group's own variable. That one operand did not see the writes does not say that it is worked out once",
        "a Modify on several players had an operand or index that is random or reads the variable it writes, in another form than `group.modify-operand`: it was worked out once";
    GROUP_FOR = "group.for", Unknown,
        "e16-group-set-modify.ow (2026-12-23, game 2.26.0.1 - 156318.1) read Set, Modify and a plain read, no loop",
        "a `For Player Variable` ran on an array of players: its variable read 0 and was not written";
    ARRAY_SET_PAST_END = "array.set-past-end", Measured,
        "numerics.ow N13 (2026-12-09, again 2026-12-10): a write at index 3 of an empty array gave length 4, `arr[1]` 0; arrays.ow R7: a write at index 2 of 0 gave 0, 0, 5",
        "a write past an array's end filled the gap with 0";
    ARRAY_NEGATIVE_INDEX = "array.negative-index", Measured,
        "numerics.ow N12 (2026-12-09, again 2026-12-10): `arr[-1]` read 0 (reads out of range are 0: check A6)",
        "a negative index read 0";
    ARRAY_NEGATIVE_WRITE = "array.negative-write", Measured,
        "arrays.ow Q8a (2026-12-13, game 2.26.0.0 - 155905.1, run 15): `a = [10, 20, 30]; a[-1] = 7` gave [7, 20, 30], length 3. A Set was read; a Modify is `array.negative-modify`. (A read at -1 is 0: `array.negative-index`)",
        "a Set at index -1 wrote element 0";
    ARRAY_NEGATIVE_MODIFY = "array.negative-modify", Measured,
        "arrays.ow Q8a (2026-12-13, game 2.26.0.0 - 155905.1) read a Set at -1 only. A Modify reads the element as well as writing it, and a read at -1 is 0 where the Set wrote element 0, so `a[-1] += 5` on [10, 20, 30] could leave 15 or 5 in element 0. e06-assumptions.ow A1 (2026-12-21, game 2.26.0.1 - 156318.1): it left 15. Only that was read: Add, on a global variable; the other operations and player variables are taken the same way. OverRust through 1.0.0-rc.6 wrote `a[i] = a[i] + 5` (5 there) as this Modify (15) without knowing that i is not negative; it now writes a Set unless it knows (from `.opy` source it follows OverPy, which writes the Modify). e14-modify-at-index.ow (2026-12-22, game 2.26.0.1 - 156318.1): 15 again, beside 5 for the Set form; the two forms gave the same array for Add at 3 and 4 of a 3-element array, at 0 of an empty one, at 2 of the number 0 and at 0.5, 1.5 and 2.5, and for Multiply and Append at 3",
        "a Modify at index -1 changed element 0 from its own value (read for Add on a global variable)";
    ARRAY_NEGATIVE_WRITE_OTHER = "array.negative-write-other", Unknown,
        "arrays.ow Q8a (2026-12-13, game 2.26.0.0 - 155905.1) tried -1 only",
        "a write at a negative index other than -1 did nothing";
    ARRAY_FRACTIONAL_INDEX = "array.fractional-index", Derived,
        "numerics.ow N12 (2026-12-09): index 1.5 read index 2; arrays.ow R5: a slice from 1.5 began at index 2; rounding to the nearest, halves away from zero as `Round To Integer` (check X8), fits both; other fractions are not checked",
        "a fractional index was read rounded to the nearest, halves away from zero";
    ARRAY_FRACTIONAL_WRITE = "array.fractional-write", Derived,
        "arrays.ow Q8a, Q8b (2026-12-13, game 2.26.0.0 - 155905.1, run 15), on [10, 20, 30]: a write of 7 at 0.5 gave [10, 7, 30], at 1.5 [10, 20, 7], at 2.5 [10, 20, 30, 7]: halves round up, as reads do (numerics.ow N12). Other fractions, and negative ones, were not tried",
        "a write at a fractional index was rounded as a read is, to the nearest";
    ARRAY_INDEX_NON_ARRAY = "array.index-non-array", Derived,
        "arrays.ow R6 (2026-12-09, again 2026-12-10): `0[0]` 0, `0[1]` 0, `7[0]` 7, `7[1]` 0; R7: a write at index 2 of 0 made [0, 0, 5]; render.ow V10, V11: `First Of` 7 and Null, `7[0]`; reads of other values (a vector, a string, a player) and writes into a number other than 0 are taken the same way, not checked. `Append To Array` to such a value is `array.append-non-array`",
        "Value In Array, or a write at an index, of a value that is not an array: 0 and null were the empty array, any other value an array of itself";
    ARRAY_APPEND_NON_ARRAY = "array.append-non-array", Derived,
        "E34 (2026-12-31, two runs): 5 appended by a Modify to a global and to a player variable never set, and to one set to 0, gave length 2, 0, 5; to `Empty Array`, length 1. The sitting before (J2, 2026-12-31): length 2 after an append to 0, Null and 7. e14-modify-at-index.ow Q2 (2026-12-22, game 2.26.0.1 - 156318.1): 7 appended to element 3 of a 3-element array, which reads 0, gave length 2, first 0, last 7, by a Set and by a Modify. What the first element is after an append to Null, and a boolean, vector, string or other value, are taken the same way, not checked",
        "`Append To Array` to a value that is not an array, other than a number, made an array with that value first";
    COUNT_NON_ARRAY = "array.count-non-array", Derived,
        "nesting/t9 (2026-12-10): `Count Of(Host Player)` showed 0; render.ow V7 (2026-12-09, again 2026-12-10): `Count Of` of 7 and of Null showed 0. `First Of` of a number or a boolean is the value itself (t7, t8, V10), so only the count differs from an array of one. A boolean, vector, string, enum or other value is taken the same way, not checked",
        "`Count Of` of a value that is not an array and not a player, number or null gave 0";
    TEXT_ARRAY = "text.array", Measured,
        "render.ow V1 to V4 (2026-12-05): `{1, 2, 3}` showed `1`, `{5}` `5`, an empty array nothing, `{{1, 2}, {3}}` `1`",
        "an array written into a Custom String showed its first element (an array's own first, and so on), or nothing when empty";
    TEXT_VECTOR = "text.vector", Measured,
        "render.ow V6 (2026-12-05): `Up` and `First Of(Up)` showed `(0.00, 1.00, 0.00)`; V5: 3 showed `3` and 0.5 `0.50`, so only a vector's components always have two decimals. geometry.ow G10 (2026-12-05, 2026-12-09, 2026-12-12): a direction from angles (90, 0) showed `(1.00, 0.00, -0.00)`: the game writes a tiny negative component (the single-precision cosine of 90 degrees) as `-0.00`, as the simulator writes -0.001. Not checked: an exact -0.0 (the simulator writes it as `-0.00`) and rounding at the third decimal (the simulator rounds its f64 at .xx5, where the game's f32 may differ)",
        "a vector written into a Custom String showed each component with two decimals";
    TEXT_NUMBER_EDGE = "text.number-edge", Assumed,
        "whole numbers show without decimals (check A8) and others with two (I4: `0.30`; numerics.ow N3: a hair under 90 shows `90.00`). Not read: a negative number that rounds to 0, and one halfway at the third decimal. geometry.ow G10 shows a vector's tiny negative component as `-0.00`",
        "a number in a text that rounds to 0 from below showed as `-0.00`, or one halfway at the third decimal rounded as the simulator's 64-bit value does";
    TEXT_PATTERN = "text.pattern", Derived,
        "render.ow V13 to V15 (2026-12-05): `String Split` on `First Of(Up)` split at `(0.00, 1.00, 0.00)`, on `Empty Array` left the text whole, and `String Replace` by `Empty Array` removed the pattern; a non-empty array taken as its first element's text (V1) is not checked",
        "a vector or an array given to `String Split` or `String Replace` as a separator, pattern or replacement was taken as its text in a Custom String";
    TEXT_PUNCTUATION = "text.punctuation", Measured,
        "compressed.ow K1 to K16 (2026-12-11, the three-rule paste of p2/compressed-split): all passed. K2 to K5 read the 26 marks ! ? . , : ; ' ( ) [ ] * + - / = ^ _ # $ % & @ | ~ ` back through `Char In String`, `Index Of String Char` and `String Split`; K6 to K8 told them and the digits 1 to 9, and every pair of the 35, apart. Letters, digits and spaces were read before (checks A13, I9; render.ow V13 to V15). The other six ASCII marks are `text.punctuation-other`",
        "`Char In String`, `Index Of String Char` and `String Split` read a text with ASCII punctuation other than { } \\ \" < > in it one character at a time, as for letters, with each character kept and told from every other";
    TEXT_PUNCTUATION_OTHER = "text.punctuation-other", Assumed,
        "not checked in game: compressed.ow leaves out { } \\ \" < > (the compiler's alphabet avoids them: a placeholder, escapes, a text tag), so only the other 26 ASCII marks were read (`text.punctuation`)",
        "`Char In String`, `Index Of String Char` and `String Split` read a text with { } \\ \" < > in it one character at a time, as for letters, with each character kept and told from every other";
    EMPTY_ARRAY_EQ = "compare.empty-array", Measured,
        "render.ow V8 (2026-12-05): 0, 7 and Null are not equal to `Empty Array`",
        "a number or Null compared with an empty array was not equal to it";
    COMPARE_ARRAY_NUMBER = "compare.array-number", Derived,
        "e25.ow K1, K2 (2026-12-31, two equal runs), from variables: [5, 6] is not equal to 5, 6 or Null, nor [0, 7] to Null. Other arrays, one of a single element among them, follow the same way, not read",
        "a number or Null compared with an array that is not empty was not equal to it";
    COMPARE_NUMBER_OTHER = "compare.number-other", Derived,
        "e25.ow K5, K6 (2026-12-31, two equal runs): 1 is not equal to the host, 5 not to the text 5, 3 not to the vector (3, 4, 5). Other values of these kinds follow the same way, not read",
        "a number compared with a player, a text or a vector was not equal to it";
    COMPARE_BOOL = "compare.bool-other", Derived,
        "e25.ow K1, K2, K5, K7 (2026-12-31, two equal runs), from variables: True is equal to the host, the text 5, (1, 0, 0), a hero (Ana), Team 1 and [1, 2], and False to []. One reading fits them all: a Bool asks what the other value counts as in a condition",
        "True was equal to a player, text, vector, hero, team or array that counts as true, or False to an empty array";
    COMPARE_BOOL_OTHER = "compare.bool-other-unread", Assumed,
        "`compare.bool-other` gives the forms read: True against values that count as true, and `[] == False`. False against any other value, True against one that counts as false, and enums other than a hero or a team were not read",
        "a Bool compared with a value that is no number, Bool or Null was equal when that value counts as the same in a condition";
    COMPARE_KINDS = "compare.kinds", Assumed,
        "nulls.ow U1 to U14 (2026-12-09, again 2026-12-10): a player, an entity's or a text's id, a hero, a team, a button, a colour, a vector and a text are not equal to Null, nor a player, an id and a hero to 0. A Bool and a number against other kinds have entries of their own; other pairs were not read",
        "`==` of two values of different kinds was False";
    LOGIC_OPERAND = "logic.operand", Derived,
        "render.ow V9 (2026-12-05): `Or(3, 0)` showed 3, `Or(0, 5)` 5, `And(True, 5)` 5 and `And(False, 5)` False: each gave an operand, the first that decides (`Or` a true one, `And` a false one) or else the second; other operands are taken the same way, not checked",
        "`And` or `Or` gave one of its operands rather than True or False";
    TRUTHINESS_READ = "logic.truthiness-read", Derived,
        "e25.ow T1 to T4 (2026-12-31, two equal runs), each held in a variable and read through `Not(Not(x))` in an If-Then-Else: true for the host, a hero (Ana), Team 1, (3, 4, 5), (0, 0, 1), the texts 5 and 0, and [5, 6]; false for (0, 0, 0), the empty text, [] and [0, 7]. O1 fits (`Or` of the host or a text, `And` of [5, 6]). Other values of these kinds, and other places a condition stands in, follow the same way, not read",
        "a value that is no number, Bool or Null decided a condition, `If`, `And`, `Or`, `Not` or a filter: a player, hero and team true; a vector true unless it is zero, a text unless it is empty; an array what its first element is, an empty one false";
    TRUTHINESS = "logic.truthiness", Assumed,
        "`logic.truthiness-read` gives the kinds read; an enum other than a hero or a team, and an array whose first element is no number, were not read",
        "a value of a kind not read decided a condition: an enum true, an array what its first element is, an unknown value one or the other";
    ARRAY_SLICE_BOUNDS = "array.slice-bounds", Derived,
        "arrays.ow R5 (2026-12-09): `slice(-1, 2)` of 4 elements has 1, `slice(2, 10)` 2, `slice(1.5, 1)` begins at index 2; other starts before 0 or fractions are taken by the same rule, not each checked",
        "an Array Slice started before 0 or at a fraction, or ran past the end: it kept the part of [start, start + length) inside the array, the start rounded to the nearest as an index is";
    ARRAY_SLICE_COUNT = "array.slice-count", Measured,
        "arrays.ow Q8d (2026-12-13, game 2.26.0.0 - 155905.1, run 15), on [10, 20, 30] from 0: a length of 1.5 gave [10, 20], of 0.4 nothing and of -1 nothing; F4c: True and False as start and length counted 1 and 0",
        "an Array Slice had a length of 1.5 (two elements), 0.4 or -1 (none): rounded to the nearest, halves up, and a negative one taken as 0";
    ARRAY_SLICE_COUNT_OTHER = "array.slice-count-other", Derived,
        "arrays.ow Q8d (2026-12-13, game 2.26.0.0 - 155905.1) read the lengths 1.5, 0.4 and -1",
        "an Array Slice had another fractional or negative length: taken by the rule that fits those read";
    ARRAY_COMPARE_ARRAYS = "array.compare-arrays", Derived,
        "e25.ow K3, K4 (2026-12-31, two equal runs): [5, 6] is equal to [5, 6], not to [5, 7] or [5, 6, 7]; `Remove From Array([5, 6, 7, 5], [5, 6])` left [7]. Arrays of other values or of arrays were not read this way (`Array Contains` and `Index Of Array Value` were: `array.contains-rows`, `array.index-of-flat`)",
        "`==` of two arrays compared them element by element, and `Remove From Array` of an array removed each of its elements";
    ARRAY_CONTAINS_ROWS = "array.contains-rows", Measured,
        "n-ledger.ow R4a to R4h (2026-12-12, game 2.26.0.0; R4a repeats arrays.ow R4 of 2026-12-09): `Array Contains` of an array needle was True for an equal row ([5, 6] in [[1, 2], [5, 6], [7]], in [[9], [5, 6]], in [[1, 2, 3], [5, 6]], in [[5], [5, 6]], in [[5, 6], [1, 2]]) and False for the same elements in another order ([[1, 2], [6, 5]]) or flat ([1, 2, 5, 6]); a number needle (5 in [[1, 2], [5, 6]]) was False",
        "`Array Contains` compared whole elements: an array needle matched only an equal array element (element by element), a number never matched an array element (other single values were not tried)";
    ARRAY_INDEX_OF_FLAT = "array.index-of-flat", Measured,
        "n-ledger.ow R4a to R4h (2026-12-12, game 2.26.0.0; R4a repeats arrays.ow R4 of 2026-12-09), arrays.ow R4 (2026-12-12, row 4a): `Index Of Array Value` of an array needle searched the flattened haystack for the needle's first element: [5, 6] in [[1, 2], [5, 6], [7]] 2, in [[9], [5, 6]] 1, in [[1, 2, 3], [5, 6]] 3, in [[5], [5, 6]] 0, in [[5, 6], [1, 2]] 0, in [[1, 2], [6, 5]] 3 (the 5), in the flat [1, 2, 5, 6] 2; the number 5 in [[1, 2], [5, 6]] 2 and 2 in it 1; arrays.ow Q12 (2026-12-13, game 2.26.0.0 - 155905.1, run 15): `[]` in [[1, 2], [0]] -1, `[[5]]` in [[[5]], [1]] 0, 5 in [[[1], [5]]] 1, [5, 6] in [(5, 0, 0)] -1",
        "`Index Of Array Value` searched the haystack with its arrays spread into their elements, two levels of rows at most, for the first element of the needle (the first single value of a nested one, the needle itself if it is no array), and gave the position in that flat list; an empty needle was not found";
    ARRAY_INDEX_OF_EDGE = "array.index-of-edge", Unknown,
        "n-ledger.ow R4 (2026-12-12) and arrays.ow Q12 (2026-12-13, game 2.26.0.0 - 155905.1) read numbers in rows nested up to two levels; deeper rows, and a nested needle that starts with an empty array, are not measured",
        "`Index Of Array Value` met rows nested more than two levels deep, which it spread too, or a nested needle starting with an empty array, which it did not find";
    ARRAY_CONTAINS_DEEP = "array.contains-deep", Assumed,
        "n-ledger.ow R4 (2026-12-12) measured rows of numbers, one level of arrays; rows that hold arrays themselves were not tried",
        "`Array Contains` compared elements that hold arrays within arrays (two levels or more) element by element, as it does rows of numbers";
    ARRAY_NESTED_CAP = "array.nested-cap", Derived,
        "the limit of 1,000 elements is measured for flat arrays (check L4); arrays.ow R2 (PASS in the sittings of 2026-12-05, 2026-12-09, the batch of 2026-12-10 and 2026-12-12): 400 rows of three numbers, 1,200 numbers in all, were kept whole (400 rows, last row of length 3, last value 1197), and R3 popped a row back whole. So the limit counts rows, not the numbers inside them, at that size. Not measured: rows of 1,000 or more, a row that holds arrays, other shapes",
        "an array of arrays holding more than 1,000 numbers in all was kept whole: only its rows count against the limit";
    ARRAY_WRITE_CAP = "array.write-cap", Assumed,
        "appends keep 1,000 elements (check L4); what a write at a larger index does is not checked; arrays.ow Q13 (2026-12-13, game 2.26.0.0 - 155905.1, run 15): `a = []; a[1500] = 7` left 1,000 elements and `a[1500]` read 0, as the simulator does below its own limit",
        "a write at index 65,536 or more stopped the run (the simulator's limit, not the game's)";
    ARRAY_REMOVE_INDEX = "array.remove-index", Assumed,
        "check E8 read `Remove From Array By Index` at a whole index inside the array. A read and a Set round a fraction to the nearest (`array.fractional-index`, `array.fractional-write`) and a Set at -1 wrote element 0 (`array.negative-write`): this one was not tried with either, nor past the end",
        "`Remove From Array By Index` at a fraction removed the element below it, and at a negative index or past the end nothing";
    ARRAY_SORT_TIES = "array.sort-ties", Assumed,
        "check E9 sorted by distinct ranks; equal ones were not tried",
        "`Sorted Array` kept elements of equal rank in the order they had";
    TICK_BUDGET = "sched.tick-budget", Assumed,
        "the game closes a server on work inside one tick (v0.9 load sittings); the prices (an action 1 unit, a value 0.25) and the budget (100,000 units) are provisional, not fitted: S7 fits them from load sitting 2",
        "a tick stopped when its work passed the simulator's provisional budget";
    ACTION_CAP = "sched.action-cap", Assumed,
        "the game closes a server on work inside one tick, not on an action count (v0.9 load sittings)",
        "a tick stopped after the simulator's action limit";
    JOIN_TICK = "sched.join-tick", Assumed,
        "evidence/join-tick-2026-12-07 (J): the host joined 49 to 84 ticks after the global rules' first pass in eight runs, lobby AI over the 21 to 26 ticks after; the simulator joins the host a fixed 60 ticks after, each further player one tick later",
        "a rule's outcome depended on the tick the players joined in, which in the game varies from run to run";
    JOIN_SLOT = "sched.join-slot", Measured,
        "evidence/join-tick-2026-12-07 (S): a dummy bot made in the first pass in a starting player's slot is gone once the player joins and the player holds that slot; bots in other slots stay",
        "a dummy bot made before the players joined held the host's slot in Team 1: it left the match when the host joined";
    JOIN_SLOT_OTHER = "sched.join-slot-other", Measured,
        "evidence/join-tick-2026-12-07 (O, runs o1 to o6): first-pass bots in Team 1 slot 1 and Team 2 slot 0 are gone once lobby AI joins those slots, as the host's is; with the host alone they stay",
        "a dummy bot made before the players joined held the slot of a starting player other than the host, or a Team 2 slot: it left the match when that player joined, as the host's does";
    JOIN_SLOT_LEFT = "sched.join-slot-left", Measured,
        "evidence/join-tick-2026-12-07 (O, runs o1 to o6): `Player Left Match` fires once for each bot that gives way; its `Event Player` is already a missing entity (`Is Dummy Bot` False, `Hero Of` 0, `Team Of` All Teams, `Slot Of` 0); evidence/join-filter-2026-12-08 (JF, runs f1 to f4, two repeats): with the host alone one leave was counted by a rule filtered All/All and with two lobby AI three; every filtered rule read 0 (Team 1, Team 2, Slot 1, Ana, Mercy, and Team 1 with Slot 0). A bot that gave way fires only the rules with no team, slot or hero filter",
        "a dummy bot that gave way to a joining player fired `Player Left Match` for the rules of the program with no team, slot or hero filter, and for no filtered rule";
    JOIN_SLOT_TICK = "sched.join-slot-tick", Measured,
        "evidence/join-filter-2026-12-08 (JF F4 to F6, runs f1 to f4, exact repeats): in the tick a player joined, the bot was still there (`Entity Exists` 1) and `Number Of Players` of the team counted it with the player; one tick later it was gone. `Players In Slot` read the bot for the host's join (code 33: bot exists, occupant a dummy bot, 3 on Team 1) and the joining AI for a lobby AI's (31 in Team 1 slot 1, 21 in Team 2 slot 0); the next samples read 20 20 20, 20 20 20 and 10 10 10. evidence/join-tick-2026-12-07 (O5, O6) put the bot's leave 1 tick (16 ms, the host) to 2 ticks (31 ms, lobby AI) after the join; JF's samples show it gone at the second tick for both. Measured for the host alone and for each AI's own samples; a run with the host and both AI differs in the join order (`sched.join-order`). Not measured: a slot other than the three read, and `Players In Slot` of all teams in that tick (it lists both, in player order)",
        "a dummy bot that gave way to a joining player stayed for the tick the player joined (`Entity Exists`, `Number Of Players`, `All Players`) and left at the start of the next; `Players In Slot` read it for the host's join and the joining player for any other";
    JOIN_ORDER = "sched.join-order", Contradicted,
        "evidence/join-filter-2026-12-08 (JF, runs f3, f4): with the host and two lobby AI the players joined in the order Team 2 AI, Team 1 AI, the host (codes 10, 1, 0), as in o5 and o6, so the host's second sample, after the Team 1 AI's bot had gone, read 20 (two on Team 1). The simulator joins the host first, then the others in world order, one tick apart, so the same sample reads 30. Evidence from the join-delay runs (J6) has the host before the lobby AI, so the order is not settled for other setups and the simulator keeps world order. Recorded when a join gives way a bot while other starting players are still to join",
        "starting players joined in world order, the host first, one tick apart";
    DESTROY_LEFT = "sched.destroy-left", Assumed,
        "verify/events.ovr T8 (PASS in the sittings of 2026-12-05 and 2026-12-09; 2026-12-12 by its report code): `Destroy Dummy Bot` fired `Player Left Match` once for a rule with no filter and `Number Of Players` dropped by one. Not measured: a rule with a team, slot or hero filter (JF measured it only for a bot that gave way to a joining player), `Destroy All Dummy Bots`, and a destroy of a bot that gave way in the same tick (it fires once, not twice)",
        "a bot destroyed by `Destroy Dummy Bot` or `Destroy All Dummy Bots` fired `Player Left Match` for every rule of the program, a filtered one too, matched against the bot's team, slot and hero as it left; a bot that gave way and was destroyed in the join tick fired it once; recorded when a filtered rule exists, `Destroy All Dummy Bots` ran, or a displaced bot was destroyed";
    MATCH_TIME = "world.match-time", Measured,
        "facts f4j-tdm.ow F4j (2026-12-12, game 2.26.0.0, Team Deathmatch, after the host spawned): `Set Match Time(30)` then `Pause Match Time` in the same tick; `Match Time` read 29.75 after `Wait(0.25)`; `Set Match Time(True)` then read 0.75 after another `Wait(0.25)`: a True sets 1 second, and the clock kept counting down in both (the pause did not stop it there). The round did not end (it stayed at FIGHT, 0 was not reached). The simulator's own ticks differ from that by 0.006 s (`world.match-time-tick`). The hud-std countdown of check 9b (IG01) is `Total Time Elapsed`, not `Match Time`, and is no evidence for it",
        "after a `Set Match Time` the value `Match Time` read the time set less the time since it ran; before any `Set Match Time` it is `oracle:match_time`";
    MATCH_TIME_TICK = "world.match-time-tick", Assumed,
        "F4j read 29.75 and 0.75 after `Wait(0.25)`; the simulator counts the clock in its own ticks of 0.016 s, 16 of them for that wait (0.256 s), so it reads 29.744 and 0.744, shown as 29.74 and 0.74. The game's tick is not measured (the 31 ms of JT O6 for two ticks fits 1/64 s)",
        "`Match Time` after a `Set Match Time` was the time set less the ticks since, times 0.016 s: 0.006 s below the game's reading after 0.25 s; recorded at each such read";
    MATCH_TIME_NEGATIVE = "world.match-time-negative", Assumed,
        "no reading of a `Set Match Time` with a negative number; F4j set 30 and True",
        "`Set Match Time` of a negative number set 0";
    MATCH_TIME_END = "world.match-time-end", Unknown,
        "F4j read the clock only between 30 s and 0.75 s: what `Match Time` reads at 0 and after, what the mode does then (the round or the match ending, overtime) and `Pause Match Time` or `Unpause Match Time` anywhere but right after a `Set Match Time` (where it did not stop the clock) are not measured, nor is the start value, nor a `Set Match Time` in hero select, nor the mode changing the clock by itself",
        "`Match Time` held at 0 once the time set ran out (recorded when a read finds it at 0): the mode did not end the round or the match, `Pause Match Time` and `Unpause Match Time` were ignored (recorded as ignored actions), and nothing but `Set Match Time` changed the clock";
    NUM_F32 = "num.f32", Measured,
        "checks I2 (IG01, S05, S09, S12): `16777216 + 1` equals 16777216; A16 (IG01): `0.5 / 0.7 == 0.71428573`. Two results were measured; that every result is a 32-bit float is the reading they fit",
        "an arithmetic result was rounded to a 32-bit float (`value::f32_num`), as the two measured ones were";
    NUM_POWER_NEGATIVE = "num.power-negative-base", Measured,
        "check A17 (IG01, again S05 and S09): `Raise To Power` of -2 by 2, 3, 0.5, 1 and 0, and of 0 by -1, all gave 0",
        "`Raise To Power` of -2 to the power 2, 3, 0.5, 1 or 0, and of 0 to the power -1, gave 0";
    NUM_POWER_NEGATIVE_OTHER = "num.power-negative-other", Derived,
        "A17 read one negative base, -2, with five powers, and 0 with the power -1 (`num.power-negative-base`); all six gave 0, so the base's sign alone seems to decide",
        "`Raise To Power` of another negative base, of -2 to another power, or of 0 to another negative power, gave 0";
    NUM_SQRT_NEGATIVE = "num.sqrt-negative", Measured,
        "check I3 (IG01, S05, S09, S12): `Square Root(-4)` gave 0",
        "`Square Root` of a negative number gave 0";
    FOR_STEP_ZERO = "sched.for-step-zero", Measured,
        "check F1 of hud-std 9b (IG01) and hud-std F1 (S05): a `For` with a step of 0 looped for ever (its body ran on at about twice a second with a `Wait 0.5` in it)",
        "a `For` loop with a step of 0 never ended (the run stops at the action limit if the body has no wait)";
    FOR_REEVALUATES = "sched.for-reevaluates", Measured,
        "e06-assumptions.ow F1, F2 (2026-12-21, game 2.26.0.1 - 156318.1): a stop raised from 3 to 6 by the body gave 6 turns, one lowered from 6 to 3 gave 3. The compiler's hoisting counts it as evaluated every turn. The step is `sched.for-step`",
        "a `For` evaluated its stop again before every turn";
    FOR_STEP = "sched.for-step", Assumed,
        "not read in game: whether a loop sees its step change while it runs. Taken as its stop, which it does (`sched.for-reevaluates`)",
        "a `For` evaluated its step again before every turn (recorded where it is not a constant)";
    FOR_BAND = "sched.for-band", Assumed,
        "a `<` takes two numbers within the `==` band as equal (`num.order-tolerance`); whether the loop's own test does was not read",
        "a `For` compared its variable with a stop less than 0.1% away exactly, without the band of `<`";
    WAIT_LENGTH = "sched.wait-length", Assumed,
        "the game runs rules 62.5 times a second; that a wait ends at the first tick at or after its time is assumed. facts f4j-tdm.ow F4j (2026-12-12) read a match clock of 29.75 after `Wait(0.25)`, where 16 whole ticks are 0.256 s",
        "a `Wait` that is no whole number of ticks of 0.016 s lasted the next whole number, and at least one (not recorded by a run: nearly every one waits)";
    WAIT_UNTIL = "sched.wait-until", Derived,
        "e19.ow U1 to U3 (2026-12-31, two equal runs, each 40 changes held 0.32 s and 40 held 0.064 s, 4 ticks): a `Wait Until` on a variable, on `Total Time Elapsed` and on a bot's `Health` went on in the tick of the change, every time. Not read: a condition on another value (facing and position reach a rule condition late, `cond.volatile`), one true for a single tick, and whether it checks every tick or on a change",
        "a `Wait Until` whose condition was false checked it at every tick and went on in the first that found it true (not recorded for a count of players, with which every test starts)";
    START_RULE = "sched.start-rule", Derived,
        "e36.ow (2027-01-01, two equal runs, five listings, 8 of 8 trials each) and e38.ow (the same day, two listings, 8 of 8): a subroutine a global rule started, after a wait or begun by its condition, ran at its own place in the list: listed after that rule in the same tick, among the waits that ended and the conditions that became true (starter, then 7 0 8 as listed), listed before it one tick later, after the player rules. e22.ow R0, R1 (2026-12-31) fit. Not read: a start by a player rule (`sched.start-rule-player`), two rules starting one subroutine in a tick, and one rule starting it twice in one turn, which runs it once here, whichever the option. e22.ow R2, R3: started again 64 ms later while it waited, `Restart Rule` began it again and `Do Nothing` left it alone. p7-entity-facts.ow E (2026-12-13, game 2.26.0.0 - 155905.1, run 1): it does not run between two actions of the rule that starts it (`sched.no-interleaving`)",
        "a rule started by `Start Rule` ran at its own place in the list, among the rules of the kind that started it: in the same tick if listed after that rule, else in the next; one already running for the same player began again or was left alone, as the option says";
    START_RULE_PLAYER = "sched.start-rule-player", Assumed,
        "not read: the starts of e22, e36 and e38.ow were all by global rules (`sched.start-rule`)",
        "a subroutine started by a player rule ran for that player at its own place among the player rules: in the same tick if listed after the rule that started it, else in the next";
    SKIP_DISABLED = "exec.skip-disabled", Measured,
        "check P1 of strings-numbers.ow (IG01 row 8, S05 row 4, S09 row 4; not the P1 of verify.ow or packed.ow): `Skip(1)` counted the disabled action, 1 (1 yes, 0 no)",
        "`Skip(n)` passed a disabled action as one of its n";
    SKIP_COUNT = "exec.skip-count", Assumed,
        "not read in game",
        "`Skip` or `Skip If` by a negative number skipped nothing, and by a fraction the whole part";
    FILTER_ENDS_INSTANCE = "sched.filter-ends-instance", Measured,
        "checks A22c (IG01 twice, S12): an endless loop under a hero filter ran 0 times while the player was another hero, under a condition 13 times in the same 1.5 s; A22b: a wait with Restart When True under either resumed on return. A team or a slot filter was not read (`sched.filter-ends-other`)",
        "a running instance of a rule with a hero filter ended when its player changed to another hero; one with a condition went on";
    FILTER_ENDS_OTHER = "sched.filter-ends-other", Assumed,
        "check A22c read a hero filter; a player who leaves a filtered team or slot (`Move Player To Team`) was not tried; e13-team-moves.ow (2026-12-22, game 2.26.0.1 - 156318.1): a Team 2 rule's loop made no turn once the host was back in Team 1, but that it ran before rests on a row that was not counted",
        "a running instance of a rule with a team or slot filter ended when its player stopped matching it, as with a hero filter";
    PRESS_BUTTON = "world.press-button", Measured,
        "check T9 (S05, S09, S12): `Press Button` started no rule that waits on `Is Button Held` and left it False",
        "`Press Button` did not make `Is Button Held` true";
    DAMAGE_DELAY = "event.damage-delay", Measured,
        "check T12 (IG01 row 5b, S09, S12): the `Player Took Damage` event of a `Damage` reached its rule 0.02 s later, one tick being 0.016 s (the display rounds). The dealer's event fired in the same runs (T2); its delay was not read and is taken as the same. S05's reading (-34.17 s, `took_at` never set) is not evidence",
        "the `Player Took Damage` of an action ran one tick after it, and so `Player Dealt Damage`";
    HERO_SELECT = "world.hero-select", Contradicted,
        "f5-alive.ow F5c (2026-12-12) and S05 2i run C: in hero select `Is Alive` was True, `Is Dead` False and `Has Spawned` False; `Is In Spawn Room` was False there and, on 2026-12-01, inside a Skirmish spawn room (IG01 5a), but True for a host who stood in one on 2026-12-13 (bot-death.ow, game 2.26.0.0 - 155905.1, run 14; False for the bots beside him). The simulator has no hero select, so the first two agree and `Has Spawned` differs, which no run records; the spawn room is recorded where the scripted world answers it",
        "a player was alive, had spawned and was in the match from the join; `Is In Spawn Room` was False for every player (a script query)";
    LEFT_PLAYER = "entity.left-player", Measured,
        "nulls.ow U14 (S05, S09, B10): a player who left was not equal to Null and `Entity Exists` of them was False; facts f5-alive.ow F5e (2026-12-12): the same one second after the bot left. Their `Is Alive` and `Is Dead` are `world.alive-left`; p7-entity-facts.ow A (2026-12-13, game 2.26.0.0 - 155905.1, run 1): `Entity Exists` of a destroyed bot was 0 in the tick of the destroy and the two after, and it was still equal to the stored reference",
        "a player who left kept their handle: `Entity Exists` of it was False and it was not equal to Null";
    STATUS_RESTART = "world.status-restart", Measured,
        "check A24a (IG01 rows 10b and 11, 2026-12-01; S12 v09.ow, 2026-12-12): a `Set Status` re-issued after 1.5 s of 2 left the player rooted at 2.5 s (True): the duration restarts. The simulator ignores `Set Status` as an action (recorded as `ignored:set_status`) but its held value of `Has Status` restarts on a re-issue and reads True at 2.5 s too; nothing else of a status is measured",
        "a re-issued `Set Status` started its duration again (only where the held value of `Has Status` follows the action; the action itself is ignored)";
    ENTITY_POOLS = "entity.pools", Measured,
        "pools.ow (S12): E1a, E1b, E1c: the 128 texts are counted per text, not per viewer (one text for everyone counted 1; 127 of 200 for nobody fitted beside it); E2b: 128 texts and 128 effects fit together; E3a, E3b: a slot freed at the cap was reusable in the same tick and in the next. That the id is new is from p2-ids.ow I3 (2026-12-13, game 2.26.0.0 - 155905.1, run 3: 40 cycles with the pool full, none equal to the dead id); pools.ow showed only that it was neither Null nor the last creation's. E3c is `entity.cap`",
        "texts were counted per text, apart from effects, icons and beams; a freed slot was reusable at once with a new id";
    BOT_DEATH_KEEPS = "entity.bot-death-keeps", Measured,
        "pools.ow E5b, E5c (S12): a bot's death and its respawn removed no text or entity its rules made, and re-ran none; its leaving did (`entity.after-leave`)",
        "a death or a respawn of a bot removed none of its entities";
    ARRAY_APPEND_CAP = "array.append-cap", Measured,
        "check L4 (IG01): appending 1,100 elements kept 1,000; the array is capped at 1,000 elements",
        "an append to an array of 1,000 elements did nothing";
    KILL_NULL = "event.kill-null", Measured,
        "check T5 (S05, S09, S12): `Kill(player, Null)` fired `Player Died` whose `Attacker` was not Null: the victim itself",
        "`Kill(p, Null)` made the victim its own `Attacker`";
    HEAL_NULL = "event.heal-null", Measured,
        "p9-left-writes.ow (2026-12-13, game 2.26.0.0 - 155905.1, run 25, Skirmish): `Heal(bot, Null, 37)` took the bot's health from 100 to 137 and raised no `Player Received Healing`; `Heal(bot, host, 37)` took it to 174 and raised one; verify.ovr A1 (2026-11-28) had found damage and healing with no source to raise no event; world-tdm.ow Q10a (run 16) read the same in Team Deathmatch",
        "a `Heal` with no healer restored health and fired no `Player Received Healing`";
    DAMAGE_NULL = "event.damage-null", Derived,
        "verify.ovr A1 (2026-11-28): `Damage` with no damager took health from 250 to 220 and raised no event. The reading stands in the paste's comment and in commit 7631341f, with no screenshot; a `Heal` by Null, read three times since, does the same (`event.heal-null`)",
        "a `Damage` with no damager took health and fired no `Player Took Damage`";
    SEVERAL_EVENTS = "event.several-in-one-tick", Derived,
        "e22.ow E1 (2026-12-31, two equal runs): `Damage` of 5 and then 6 in one tick, one rule with no wait: it ran twice in the same tick, 16 ms after, for the 5 first. events.ow T17 (S05, S09, S12): twice, the tick not read; T13: a rule busy with a wait ran once. Other events follow the same way, not read. Nor were two cases of a rule still running when they come: one whose `Wait` ends in that tick runs for each of them here, and one that ends a tick later misses them all. Several rules on the same events: `event.several-rules-order`",
        "several events of one kind for one player in one tick ran a rule once for each, in order, in one tick";
    SEVERAL_EVENTS_RULES = "event.several-rules-order", Assumed,
        "not read in game: e22.ow E1 and events.ow T17 had one rule on the events (`event.several-in-one-tick`)",
        "several rules took the same several events of one tick: each rule ran for all of them before the next rule ran";
    DESTROY_NOTHING = "entity.destroy-nothing", Measured,
        "p3-destroys-vars.ow (2026-12-13, game 2.26.0.0 - 155905.1, run 6): destroying Null (an effect and an icon as a literal, the four text kinds through a variable), an id already destroyed, and an id with another kind's action (an icon with Destroy Effect, an effect with Destroy Icon, an in-world text with Destroy HUD Text) changed no count. At import the game refuses a literal Null in `Destroy HUD Text`, `Destroy In-World Text` and both progress bar destroys, and takes it in `Destroy Effect` (run 26, no screenshots)",
        "a destroy action given Null, an id already destroyed or an id of another kind did nothing";
    ENTITY_IDS = "entity.id-reuse", Derived,
        "p2-ids.ow (2026-12-13, game 2.26.0.0 - 155905.1, run 3): no id came back in 300 cycles of creating and destroying an effect, 40 with the pool full, and 300 of a HUD text; the ids counted up. Bounded evidence, not proof that none ever does",
        "every entity and text made in a run had an id of its own";
    LAST_TEXT_REFUSED = "text.last-id-refused", Measured,
        "check L1 (2026-12-01); p1-textcap.ow (2026-12-13, game 2.26.0.0 - 155905.1, run 2): with 128 texts shown, a refused HUD text, in-world text or either progress bar text left `Last Text ID` as it was, so destroying it removed another text (127 left); progress bars share the 128 (new ids 100, 28, 0); a slot freed was used again in the same tick. Effects, icons and beams likewise reuse a slot in the tick of the destroy (p7-entity-facts.ow B, run 1)",
        "a text refused at the limit of 128 left `Last Text ID` unchanged; a freed slot was usable at once";
    LAST_IDS_GLOBAL = "entity.last-ids-global", Measured,
        "p6-leave-texts.ow A1 (2026-12-13, game 2.26.0.0 - 155905.1, runs 4 and 5): after a wait in which another rule created one, `Last Created Entity` and `Last Text ID` named the other rule's",
        "`Last Created Entity` and `Last Text ID` were one value for every rule";
    EVENTS_LATER = "sched.no-interleaving", Measured,
        "p7-entity-facts.ow E (2026-12-13, game 2.26.0.0 - 155905.1, run 1): between two actions with no wait, the rules that Damage, Set Status, Create HUD Text, Start Rule, Kill, a bot's join and its leave set off had not run (stamp 1), and ran later. The row for Heal is inconclusive: its rule never ran (`event.heal-null` is the likely reason). The row for Damage is doubtful: a damage rule did run, but this Damage had no damager, and one without raised no event on 2026-11-28 (`event.damage-null`), so the burning status or the kill may have set it off; A1 also tried a Damage and a Heal by the bot itself and by the host: not in between either. e04-interleave.ow (2026-12-21, game 2.26.0.1 - 156318.1), three rounds each: a rule already waiting ran neither at once nor within 30 more actions after a global or player variable write, Call Subroutine, a loop of 300 turns, 100 actions, Teleport, Damage, Heal, Kill, Respawn or Create Effect. Move Player to Team is not read (I11: the move probably did nothing), nor are in-world texts and progress bars",
        "no other rule ran between two actions of a rule that has no wait between them";
    BOOL_ARGUMENT = "num.bool-argument", Measured,
        "the slots and values of `read_slots`, each read in game with a True or False in it (2026-12-12 on, each run with its build; game 2.26.0.0 where none is given): F1a (run 2b) `Wait(True)` took 1.01 s (`Wait(1)` 1.01 s); F1b (2c) `Vector(10, False, 5)` was shown as (10.00, 0.00, 5.00); F1c (2d) `Random Integer(False, True)` drew 0 and 1 only (11 zeros, 9 ones in 20, counted by `==`, which a drawn False or True passes too, so the compiler does not write it); F1d (2e) `a[True]` was 20 and `a[False]` 10 of [10, 20, 30]; F1e (2f) `Skip If(True, True)` and `Skip(True)` skipped one action; F1g (2h) a HUD text of sort order True sorted as 1 (Z -0.5, A 0.5, B True, C 1.5); F4a (2l) `Set Global Variable At Index` at True and False wrote elements 1 and 0; F4b (2m) `Modify Global Variable At Index` at True and False changed elements 1 and 0; F4d (2o) `String Slice` of abcde with (True, True), (False, True), (True, False) gave B, A and nothing; F4e (2p) `Absolute Value(True)` 1, `Absolute Value(False)` 0, `Round To Integer(True, Up)` 1; F4j (2s) `Set Match Time(True)` set 1 second; r9-f1f-expanse.ow (2026-12-13, game 2.26.0.0 - 155905.1, run 17), `Set Move Speed(Global.bot, True)` moved a dummy bot 0.12 m in 2 s, as 1% would (speed 100 gave 10.99 m), `(.., False)` 0 m; r9-slots-title.ow (run 18): `Players In Slot(True)` was slot 1 and `(False)` slot 0; arrays.ow F4c (run 15): `Array Slice` of [10, 20, 30] by (True, True), (False, True), (True, False) was [20], [10] and nothing; e01-size-slots.ow (2026-12-21, game 2.26.0.1 - 156318.1): `Set Player Variable At Index` and `Modify Player Variable At Index` at True and False wrote and changed elements 1 and 0 (S1 to S4); `For Global Variable(i, 0, 4, True)` counted 0 to 3 (L1; the variable and the stop were numbers whenever the step was added); `Vector(False, 2, 3)`, `(2, 3, False)`, `(True, 2, 3)`, `(2, 3, True)` and `(2, True, 3)` had the components of the numbers in arithmetic (V1 to V5, `read_slots::READ_IN_ARITHMETIC`). Those five were read with `X`, `Y` and `Z Component Of` in arithmetic only, where a component still holding the Bool reads the same: whether it is stored as the number, or as a False that orders differently (`num.order-false`), is open, and the compiler does not write them. Null is the number 0 where a number is read (check A2; F1m to F1r: `Null` ordered as 0). The simulator reads the argument of these slots as the number before an action records it or a value is drawn from it (`Sim::number_slots`; `Vector` and `Wait` read theirs as numbers themselves, in every form, and a run does not list this row for them)",
        "True given in a Number slot of one of the callees read counted as 1, False and Null as 0";
    BOOL_ARGUMENT_OTHER = "num.bool-argument-other", Assumed,
        "`num.bool-argument` gives the slots and values read. In every other Number slot a True, False or Null is left as written: the callee reads it as a number where it reads one (arithmetic and comparisons: `num.bool-operand`, A11), but an action records it, and a stand-in is drawn from it, as the form written. `Vector` is apart: it makes every component a number, also where a True, False or Null was not read (two in one `Vector`) or was read in arithmetic only (`num.bool-argument`), and a run does not list that. Not read: the start and stop of a `For`, the step of a `For Player Variable`, a False or Null step of a `For Global Variable`, any step added to a variable that then holds a Bool or Null, the other slots of `Random Integer`, `Wait`, `Skip`, `Round To Integer` and `Create HUD Text` than the ones above, `Damage`, `Set Status`, `Modify Player Score`, `Set Player Score` (F4i: its control failed, the score did not take in Team Deathmatch), `Set Ammo`, `Players Within Radius`, `Is In View Angle`, `Wait Until` (the last three compare the number with a distance, an angle or a time, which a False does not order as: `num.order-false`) and all the rest. `For Global Variable(i, False, 4, 1)` counted 0 to 3 (E01 L2), which does not tell whether the variable held the False, so the start is still here",
        "True, False or Null given in a Number slot not read in game stayed as written for what is recorded and drawn";
    BOOL_OPERAND = "num.bool-operand", Measured,
        "f1h.ow F1h (2026-12-12, game 2.26.0.0), x = 5: `x + True` 6, `x - True` 4, `x * True` 5; F1i `x += True` 6, `x -= True` 4, `x / True` 5; check A11 (2026-11-29) had `+`, `*`, `+=` and `==`. The other operand was a number in each row; a vector with a number is `num.vector-plus-number`",
        "True as an operand of `+`, `-`, `*`, `/`, `+=` or `-=` with a number counted as 1, and False and Null as 0";
    TEXT_SPLIT_LITERAL = "text.split-literal", Measured,
        "f2-split.ow F2a to F2k (2026-12-12, game 2.26.0.0): `String Split` on the number 0 of texts written with upper- and lower-case letters (F2b), double spaces (F2c), one space (F2d) and a space at the start (F2e), the end or both (F2f) gave pieces equal to the literals (`==` True), of the lengths written (F2g 5, 6, 6); a text of 128 characters gave 20 pieces, none unequal (F2i, F2j); `==` on texts was case-sensitive (F2h control: two differing in case were not equal). e03-strings.ow, e03b-long.ow (2026-12-21, game 2.26.0.1 - 156318.1): the same with accented Latin, Greek, Cyrillic, Japanese, Korean, Chinese, Thai, Arabic, Vietnamese and fullwidth letters, with 239 characters through a nested text, and with 127 characters of 319 bytes",
        "the pieces of `String Split` on 0 equalled the literals they were joined from, letter case and spaces included, and `==` on texts told letter case";
    ORDER_MIXED = "sched.order-mixed", Derived,
        "2027-01-01, the host and two dummy bots, each paste twice, all trials equal. e35.ow: where waits of a global and a player rule ended in one tick the player rule ran first (144 of 144, whichever was listed first and whichever wait began first). e36.ow: waits that ended and conditions that became true ran in one pass in list order among the global rules, and a player rule whose condition a global rule's write made true ran one tick later (80 of 80). e38.ow: so did a global rule listed before the writer, after the player rule (64 of 64). e22.ow (2026-12-31) fits, and so does check E9 (global rules run in list order). schedule.ow Q2 (2026-12-09) seemed to read otherwise; repeated on 2027-01-01 with the Inspector's history, it showed that no player had joined when its global rules ran, so it says nothing of the order. Not read, and assumed the same: player rules with other events, several player rules among themselves, real players other than the host, more than three players. Seen in e35, e36 and e38 and not followed here, since the cause is open: the player rule ran for the enemy bot, then the host's bot, then the host, where this simulator goes by player number",
        "a global rule and a player rule used one variable in one tick, one writing it: the player rules ran first, each player by player, then the global rules, each kind in list order";
    COND_SAMPLED = "cond.sampled", Contradicted,
        "check A20: a condition on `Position Of` saw 0.24 of 330 rises, on a ray cast 0.20, with `Update Every Frame` 0.99",
        "a rule started, ended or restarted on a change of `Position Of` or a ray cast its conditions read, seen in the tick it happened";
    COND_VOLATILE = "cond.volatile", Unknown,
        "checks A18 and A19 (and A19n: load, 2026-12-01) show conditions re-checked when a variable changes; how the game samples a value that changes without an event was read for `Position Of` and ray casts (`cond.sampled`), for a random value (`cond.random`) and in e19.ow (2026-12-31, two runs, each 40 changes held 0.32 s and 40 held 0.064 s, all seen; a shorter change was not read): `Total Time Elapsed` (C2) and a bot's `Health` (C3; C6 with `Update Every Frame`) in the tick of the change, as here; a bot's `Facing Direction Of` after `Set Facing` (C4) 16 ms later on average in one run and 40 in the other, at most 64; `Distance Between` after a teleport (C5) 29 to 33 ms and 16, at most 48. The delays differ between the runs, so no number is taken, and whether the condition or the facing and position were late was not separated: the simulator sees both at once. The entry stays unknown for the values not read",
        "a rule started, ended or restarted on a change of a value that changes without an event (time, facing, health, a player given as a point ...), seen in the tick it happened";
    COND_RANDOM = "cond.random", Contradicted,
        "e06-assumptions.ow D2 (2026-12-21, game 2.26.0.1 - 156318.1): a condition with `Random Integer(0, 1)` beside a global nothing writes started its rule 0 times in 20 s, where the simulator, which draws again every tick, starts it about 300 times. With a changing global beside it (C1) the game started the rule 328 times, and a run lists this row there too. This decides what runs, not only the work counted. Check A19n (load, 2026-12-01) fits it. Only `Random Integer` was read; the other random values are taken the same way. A run does not list a rule decided by its first draw, so such a test can pass strict under one seed and fail under another; and it lists a random value that decides nothing, as in `Count Of(Randomized Array(x))`",
        "a rule started, ended or restarted because a random value in its conditions was drawn again, with nothing else changed";
    COND_UNCHANGED = "cond.unchanged", Contradicted,
        "load only. It fits sums of globals (A18 -0.2; a same-value write, A19s +0.8; L2:S12_sum +0.1 and -0.5) and a `Vector` comparison (L2:S12_vector -0.2 and 0.0). It fails for `Distance Between` of points nothing moves: load experiment S12 +6.9, +7.7 and +5.9, L2:S12_distance +2.5 and +3.0 (2026-12-01, 12-05, 12-09; every interval above 0), where the count is 0. e06-assumptions.ow D1 (2026-12-21, game 2.26.0.1 - 156318.1): the condition `Random Integer(0, 1) + Distance Between(Global.p0, Global.p1) * 0 == 1`, with points nothing wrote, was checked 314 times in 20 s; with a global nothing wrote in its place 0 times, with a changing one 328. In that form the game re-checks, which would explain the load. Other values of unchanged inputs were not read. KNOWN UNDERCOUNT, kept so that registered figures stay comparable: a player given as a point (`Distance Between(Event Player, p)`) counts as unchanged though the player walks. Charging every such check, as for `Position Of`, would change the registered units of 9 of 46 comparable corpus programs, +7.6% in total and +35.2% in four of them (2026-12-14). Only the opt-in table `fitted-2026-12-13` charges them",
        "work counts only: `on-change-strict` charged no check of a condition whose inputs kept their values (not recorded by a run: the simulator checks every condition every tick, and a re-check of unchanged inputs gives the same result unless it draws a random value, `cond.random`)";
    TERNARY_BOTH = "value.ternary-both", Derived,
        "e12-operands.ow (2026-12-22, game 2.26.0.1 - 156318.1), a probe seen as a load spike, all controls held: the branch not taken was evaluated in 5 of 5 trials, with a false condition (L1) and with a true one and the probe in Else (L2). e08-evaluation.ow (2026-12-21) had read L1 249 246 240 and L2 mixed. One kind of probe; other values are taken the same way. Whether a random value in that branch is drawn was not read: the simulator lets it draw nothing that later draws notice. Until 2026-12-26 the simulator evaluated only the branch taken (`value.ternary-lazy`) and counted too little work",
        "`If-Then-Else` evaluated both branches, so that both count as work, and gave the one its condition picks (not recorded by a run)";
    RESTART_EVENT_RULE = "sched.restart-event-rule", Unknown,
        "not read: the Workshop's description of Restart When True names no kind of rule. schedule.ow Q3 (2026-12-09) was taken to show that a `Player Joined Match` rule is not restarted; repeated on 2027-01-01 with the Inspector's history, its condition had risen and fallen before the player joined, so the wait never saw a rise",
        "a player-event rule waited with Restart When True while its conditions became true again: it was not restarted, the wait running out as with Ignore Condition";
    SYNTHETIC_EVENT = "event.synthetic", Assumed,
        "stand-in world: events on a pseudo-random schedule, not caused by players",
        "a player event fired on the default world's random schedule";
    SYNTHETIC_DEATH = "event.synthetic-death", Assumed,
        "stand-in world",
        "a player died on the default world's random schedule";
    KILL_DEATH = "event.kill-death", Measured,
        "verify.ow A1 (2026-12-09): the death event from `Kill` fired (Kill PASS; it had not in the three earlier runs, F6); events.ow T4 to T6 measured its Attacker and credit",
        "`Kill` fired `Player Died`";
    RESPAWN_TIME = "world.respawn-time", Assumed,
        "read in Skirmish only: e22.ow B0 (2026-12-31, two equal runs, a bot killed by nobody), alive again 10,096 ms after the `Kill`; about 10 s in runs 13 and 14 (2026-12-13). The test world takes that for every mode, which no other mode's reading supports. The profiling worlds keep 2 s, chosen with their invented rate of deaths, not read",
        "a dead player respawned after 10.1 s in the test world, or 2 s in a profiling world";
    BOT_BEHAVIOUR = "world.bot-behaviour", Assumed,
        "the bot world (`--scenario bots`): T7/T8 measured a bot's join and leave events and L5 that its player rule runs and stops when it leaves. What a bot does by itself is not modelled, nor is what the game does to it. A bot can die without any action of the program: bot-death.ow (2026-12-13, game 2.26.0.0 - 155905.1, run 14) made two bots 3 m from the host, who stood in his spawn room: the enemy one died at 0.05 s with a `Player Died` event, the one on the host's team read alive in all 48 samples (12 s); in life.ow (run 13) an enemy bot spawned alive there and was dead within about 0.75 s. That the spawn room kills an enemy bot is likely, not checked: `Is In Spawn Room` read False for both bots at the end (True for the host), and the event's attacker looks to have been the bot itself. The bot read dead on 2026-12-12 (f5-alive.ow F5e) may have had the same cause, likewise not checked. In events.ow (T4 to T6) a bot's deaths were those its program caused. The stand-in world's random events and deaths, which stand for players fighting, leave bots out",
        "a dummy bot joined as a player that stands still, runs its player rules, and is hurt, healed or killed only by actions: in the game one may also die without any";
    BOT_ENTITY = "world.bot-entity", Measured,
        "events.ow T18 (2026-12-09): `Last Created Entity` after `Create Dummy Bot` was the bot (entity 406, bot entity 406)",
        "`Last Created Entity` after `Create Dummy Bot` was the new bot";
    DAMAGE_MODIFIERS = "world.damage-modifiers", Derived,
        "e21.ow D0 to D3 (2026-12-31, two equal runs), `Damage(enemy bot, host, 20)`: 40 with Damage Dealt 200 on the host, 10 with Damage Received 50 on the bot, 80 with both at 200. Other percentages follow the same way, not read; a negative one as 0 is assumed",
        "a `Damage` amount was multiplied by the dealer's damage dealt and the target's damage received";
    HEALING_MODIFIERS = "world.healing-modifiers", Derived,
        "e29.ow (2026-12-31, two equal runs), `Heal` of 20 on an ally: 40, 10 and 0 with Healing Received 200, 50 and 0; 20 with Healing Dealt 200 or 50 on the healer, 40 with both at 200. Other percentages follow the same way, not read. Of the `Heal` action only: healing by weapons and abilities was not read",
        "a `Heal` amount was multiplied by the target's healing received, and the healer's healing dealt changed nothing";
    RESPAWN_SETTINGS = "world.respawn-settings", Assumed,
        "e22.ow (2026-12-31, two equal runs, Skirmish, one bot, one death a row): alive again 2,032 ms after the death with Set Respawn Max Time 1 (B1) and 4,032 ms with 6 (B2); with 3, and respawning disabled 0.1 s after the death, still dead after 20 s (B3), and alive 2,096 ms after it was enabled again (B4: counted from the enabling, about 20 s after the death, so perhaps another clock). The rule, 2 s less than the maximum and at least 2 s, was chosen here because it fits these; others fit them too. Other maximums (10 and more above all), other modes, enabling with no maximum set, and a maximum set after the death, which leaves that respawn as it was here, were not read",
        "a respawn followed `Set Respawn Max Time` (2 s less than it, at least 2 s, never later than with no maximum) or `Disable Built-In Game Mode Respawning` (no respawn until enabled, then the full delay)";
    HEAL_REDUCED = "world.heal-amount", Derived,
        "e30.ow (2026-12-31, two equal runs), `Heal` of 20 after `Damage`: 14 for an Ana and a Soldier: 76 and 17 for a Reinhardt hurt by a player of the other team (the damager's hero and the amount, 60 or 1, did not matter), 0.1 s after it, and for the Ana also 1 and 2 s after; 20 after damage by nobody or by the own team. e29.ow M14: with Healing Received 200 it was 28. Before: 14 in events.ow T3 (2026-12-01, 2026-12-09, 2026-12-12), world-tdm.ow Q10 (2026-12-13) and e21.ow H4, H5, where the host, an enemy, had hurt the bot; 37 of 37 in p9-left-writes.ow, where nobody had",
        "a `Heal` within 2 s of damage from the other team restored 0.7 of its amount to an Ana, and within 0.1 s 0.7 to a Soldier: 76 and 0.85 to a Reinhardt";
    HEAL_REDUCED_OTHER = "world.heal-amount-other", Assumed,
        "`world.heal-amount` gives what was read: for Ana the reduction 2 s after the damage and none 3 s after, for Soldier: 76 and Reinhardt the reduction 0.1 s after. When it ends between 2 and 3 s, when it ends for anyone but Ana, what it is for other heroes (Reinhardt's 0.85 may be his role's), and whether it outlasts a respawn or a change of hero were not read",
        "a `Heal` some time after damage from the other team, in a case not read: 0.7 of its amount (0.85 for Reinhardt) until 2.5 s after the damage, the whole amount from there, also after a respawn or a change of hero";
    SCORE_ACTIONS = "world.score-actions", Contradicted,
        "in Skirmish events.ow T14 (IG01, 2026-12-01) read 0 after `Set Player Score` 5 and `Modify Player Score` +2: neither acted. In Team Deathmatch world-tdm.ow Q11a (2026-12-13, game 2.26.0.0 - 155905.1, run 16, a bot's score, game in progress): 0 before, 0 after Set 5, 2 after Modify +2, so Set did nothing and Modify worked; the host's row F4i failed its control. T14 in Team Deathmatch (S05, S09, S12) read 1, which fits that if the bot's score stood at -1 from its self-kill in T5, as its team's score did; the score before was not read",
        "`Set Player Score` and `Modify Player Score` set and added to `Score Of` as written, where Team Deathmatch ignored the Set and Skirmish both";
    TEAM_SCORE_ACTIONS = "world.team-score-actions", Contradicted,
        "in Team Deathmatch `Modify Team Score` +3 read back (events.ow T14: -1 to 2, S09 and S12; world-tdm.ow Q11c, 2026-12-13, game 2.26.0.0 - 155905.1, run 16: 0 to 3); in Skirmish the score stayed 0 (T14, IG01, 2026-12-01). The simulator has no mode",
        "`Set Team Score` and `Modify Team Score` acted in every mode, where Skirmish ignored them";
    SET_HEALTH = "world.set-health", Derived,
        "e21.ow S1 to S3 (2026-12-31, two equal runs): twice the maximum gave the maximum, 0 left the bot alive with a health of 1, and 100 on a dead bot left it dead with 0. Amounts between 0 and 1 and below 0 are taken as 0 is, not read",
        "`Set Player Health` set a living player's health, held within 1 and the maximum, and did nothing to a dead one";
    HERO_HEALTH = "world.hero-health", Measured,
        "heroes.ow (2026-12-09, build 2.26.0.0 - 135905.1, row 2g): `Max Health` and the health, armour and shield pools of all 55 heroes, each Max Health the sum of its pools (verify/heroes-observed.txt)",
        "a player's maximum health, and `Max Health Of Type`, were their hero's measured pools";
    HEALTH_POOLS = "world.health-pools", Assumed,
        "the pools' sizes are measured (heroes.ow); armour's damage reduction, the order in which damage and healing take the pools, and the health after a hero change are not",
        "`Damage` or `Heal` on a hero with armour or shields was taken from the total, without armour's reduction, or a hero change gave the new hero's pools full";
    ALIVE_NULL = "world.alive-null", Measured,
        "f5-alive.ow F5a (2026-12-12): `Is Alive(Null)` True, `Is Dead(Null)` False; num-b.ow Q15 (2026-12-13, game 2.26.0.0 - 155905.1, run 12): `Is Alive(5)` True, `Is Dead(5)` 0, `Is Alive((0, 0, 0))` True. `Is Alive(x) == !Is Dead(x)` held wherever both were read (Null, 5, the host at hero select, two bots). `Is Dead` of a vector is taken the same way, not checked",
        "`Is Alive` of Null, a number or a vector was True and `Is Dead` of it False";
    ALIVE_OTHER = "world.alive-other", Assumed,
        "f5-alive.ow F5a and num-b.ow Q15 read Null, 5 and (0, 0, 0); a Bool, a text, an entity and an array (of players as well) were not read",
        "`Is Alive` of another value that is no player, an array included, was True and `Is Dead` of it False, as of Null";
    ALIVE_LEFT = "world.alive-left", Derived,
        "life.ow Q6 (2026-12-13, game 2.26.0.0 - 155905.1, run 13): one second after `Destroy Dummy Bot` a stored bot, alive when it left, read Is Alive True, Is Dead 0, Has Spawned False, Entity Exists False; f5-alive.ow F5b (2026-12-12, partly covered): a bot read dead before it left read Is Alive True after. The second reading, if right, says a leaver reads as Null does, alive whatever their state was; the simulator keeps their last state, which agrees for a player who was alive. One who left dead was not read clearly",
        "`Is Alive` and `Is Dead` of a player who left gave the player's state when they left";
    SPAWNED_LEFT = "world.spawned-left", Derived,
        "life.ow Q6a (2026-12-13, game 2.26.0.0 - 155905.1, run 13; its control Q6c, `Is Alive` and `Is Dead` of Null, read True and 0): one second after `Destroy Dummy Bot` a stored bot, alive and spawned when it left, read `Has Spawned` False (and Is Alive True, Is Dead 0, Entity Exists False); in the match a bot read spawned while alive and while dead (life.ow Q5a, bot-death.ow, runs 13 and 14). One reading of a leaver: that it is False from the tick they left, in their own `Player Left Match` rule, and for one who left dead, is inferred, not read. Before 2026-12-17 the simulator gave True",
        "`Has Spawned` of a player who left was False";
    SPAWNED_OTHER = "world.spawned-other", Assumed,
        "not checked in game: `Has Spawned` of a value that is not a player (Null, a number; `Host Player` before the host joins)",
        "`Has Spawned` of a value that is not a player was True";
    ENTITY_REEVAL = "entity.reevaluation", Assumed,
        "the Workshop names the parts a text, effect or icon re-evaluates, not when or how often; entities.ow N1 (2026-12-09, two runs): a text re-evaluating its string showed the time counting on, the same text with None kept its creation time, as assumed; entities.ow N2 (2026-12-11, row 2t): a text a bot's damage rule made showed the bot's name and the damage, 30, from its creation until the bot left 2.7 s later, so it re-evaluates in its creator's context with that run's event values; that it is every tick is not measured; the cost, e09-reevaluation.ow (2026-12-21, game 2.26.0.1 - 156318.1): 100 texts re-evaluated while their input changed every tick took no more load than 100 fixed ones (7.55 against 8.30), the same values in a rule 38.45; p6-leave-texts.ow W7 (2026-12-13, game 2.26.0.0 - 155905.1, run 4, by eye): a text whose viewers were a variable appeared once the variable named the host, so `Visible To` is re-evaluated; row I: re-evaluated texts made in a global loop, each with `Evaluate Once` of the loop's player, kept their own player, seen for the host against the bots (three bots shared a name)",
        "a living text, effect or icon re-evaluated, once per tick after the rules from the tick after its creation, the parts its option names whose arguments can change, in its creator's context with the event values that run had, `Local Player` as at its creation; once for all its viewers, though the game may evaluate a part per viewer (a `Local Player` string most plausibly); its constant parts cost nothing (check A25 measured that they show, not what they cost); counted as `reevaluation` work, not as values, and not shown";
    ENTITY_SHOWN = "entity.shown", Assumed,
        "what a living text, effect or icon shows is not read back by any check; the parts re-evaluated rest on `entity.reevaluation`; that `Evaluate Once` keeps its creation value is seen (that entry, row I); that a viewer's `Local Player` is that viewer, and that a text not visible to a viewer shows them nothing, are what the names say, not measured; the strings joined, the colour of a HUD text's first line and a progress bar's colour, a beam's start as its position, are the simulator's own reading",
        "a test's `shown_*` query read what a living text, effect or icon shows: each part its option re-evaluates evaluated at the query, in its creator's context with `Evaluate Once` kept from the creation and `Local Player` the viewer asked about, the other parts as created";
    ENTITY_AFTER_LEAVE = "entity.after-leave", Measured,
        "entities.ow N3 (2026-12-09): a HUD text made by a bot's own player rule went when the bot left; check L6: a text made by another rule for a leaving player stays; p4-leave.ow (2026-12-13, game 2.26.0.0 - 155905.1, run 7): a bot's own effect, icon and beam each went (-1 each), and its in-world text and HUD progress bar (-2; an in-world bar was not tried), while an effect and an icon a global rule made, seen by the bot only, stayed (0); p6-leave-texts.ow W1 to W5 (runs 4 and 5): global texts for the bot, on the bot, and made last before the leave stayed, the bot's own icon (-1) and texts (-3) went, and destroying their ids after did nothing. Every leaver was a dummy bot destroyed by the program",
        "a player left the match, and the texts, effects and icons their own rules had made went with them";
    CHASE_REEVAL = "chase.reevaluation", Assumed,
        "not checked in game: when a chase re-evaluates its destination and rate, and whether it ends on arrival",
        "a re-evaluating chase evaluated its destination and rate every tick, before the rules, from the tick after it started (the game may reuse the start's evaluation for its first step) until a stop: it never ends on arrival; counted as `reevaluation` work for the rule that started it";
    CHASE_STEP = "chase.step", Assumed,
        "no chase was read in game: not when it takes its first step, nor the value of a tick",
        "a chased variable moved once a tick before the rules, from the tick after the chase started: at a rate by the rate times 0.016 s up to the destination, over time in a straight line from its value at the start; a vector along the line";
    ONGOING_REEVAL = "entity.ongoing-reevaluation", Assumed,
        "the parts of these options (direction and turn rate, receivers and percent, ...) are not modelled",
        "a `Start ...` action, health pool, `Set Objective Description` or `Create Projectile Effect` with a re-evaluating option ran: what it keeps evaluating was neither evaluated nor counted as work";
    EXISTS_DESTROYED = "entity.exists-destroyed", Measured,
        "nulls.ow U14 (2026-12-09): one second after `Destroy Effect`, `Entity Exists` of the effect showed True (and the value was not == Null); p3-destroys-vars.ow D0, D4 (2026-12-13, game 2.26.0.0 - 155905.1, run 6): True again for an effect, and True for a beam effect `Destroy Effect` removed",
        "`Entity Exists` of a destroyed effect or beam effect was True";
    EXISTS_DESTROYED_ICON = "entity.exists-destroyed-icon", Measured,
        "p3-destroys-vars.ow D4 (2026-12-13, game 2.26.0.0 - 155905.1, run 6): `Entity Exists` of an icon `Destroy Icon` removed was False (life.ow Q7, run 13, read the same, but a control of that row failed). An icon that went with its player is the same (`entity.exists-icon-left`)",
        "`Entity Exists` of an icon that was destroyed, or went with its player, was False";
    EXISTS_TEXT = "entity.exists-text", Measured,
        "p9-left-writes.ow (2026-12-13, game 2.26.0.0 - 155905.1, run 25): an in-world text just made (Text Count + 1) read `Entity Exists` False, and False after its destroy. Whether one exists cannot be asked this way",
        "`Entity Exists` of an in-world text's id was False, shown or destroyed";
    EXISTS_TEXT_OTHER = "entity.exists-text-other", Unknown,
        "p9-left-writes.ow (2026-12-13, game 2.26.0.0 - 155905.1) asked of an in-world text only; a HUD text and a progress bar text were not read",
        "`Entity Exists` of a HUD text or a progress bar text was True while it was shown and False after";
    EXISTS_ICON_LEFT = "entity.exists-icon-left", Measured,
        "pools.ow E5d (2026-12-12, game 2.26.0.0): a bot's own rule made a yellow ring (effect) and a skull icon on it; after `Destroy Dummy Bot`, `Entity Exists` read False for the icon (digits 101). The ring's True carries no information: a destroyed effect still exists (U14)",
        "`Entity Exists` of an icon made by a player's own rule, after the player left, was False";
    ENTITY_CAP = "entity.cap", Measured,
        "entities.ow N4 to N6 (2026-12-09): of 200 effects, icons or beam effects created with none of the others alive, 128 existed, and `Last Created Entity` changed 129 times (once at the first refusal, then not); pools.ow E2a (2026-12-12, game 2.26.0.0): 100 effects, 100 icons and 100 beams gave new ids 100, 28, 0 and a count of 128, so the three kinds share the 128; E3c: a creation at the cap left `Last Created Entity` Null; p7-entity-facts.ow B (2026-12-13, game 2.26.0.0 - 155905.1, run 1): with 128 alive, an icon or a beam made in the tick of a destroy was kept",
        "an effect, beam effect or icon was refused over the 128 alive at once, counting all three kinds together, and `Last Created Entity` read null";
    GEOM_ZERO_VECTOR = "geom.zero-vector", Measured,
        "geometry.ow G1 (2026-12-09, again 2026-12-10): `Angle Between Vectors` of a zero vector and forward showed 90",
        "`Angle Between Vectors` of a zero vector was taken as of normalized vectors, the zero vector staying zero (as `Normalize`): 90";
    GEOM_HALF_TURN = "geom.half-turn", Measured,
        "geometry.ow G2 (2026-12-09, again 2026-12-10): `Angle Difference(0, 180)` and `(0, -180)` showed 180",
        "`Angle Difference` of a half turn was +180 (the result lies in (-180, 180])";
    NEAREST_PLAYER = "world.nearest-player", Unknown,
        "Closest Player To and Farthest Player From are documented as the player closest to, or farthest from, a position, optionally of a team (workshop.codes wiki); geometry.ow (2026-12-09, again 2026-12-10) measured that a dead player counts (G6) and that an empty team gives null (G7; `Farthest Player From` is taken the same way); a tie (it needs two players) is not checked",
        "`Closest Player To` or `Farthest Player From` chose among players at the same distance (the first in player order), or met a distance that is not a number";
    WITHIN_RADIUS = "world.within-radius", Unknown,
        "Players Within Radius is documented as the players within the radius of a position, optionally of a team (workshop.codes wiki); a player exactly at the radius does not count (geometry.ow G5, 2026-12-09: the distance taken as the radius left the host out, 0.01 more took them in); a dead player counts (G6); e05-radius.ow (2026-12-21, game 2.26.0.1 - 156318.1): 0.001 less than the distance to the feet left a standing bot out and 0.001 more took it in, sideways at 4 and 6 m and from 5 m below; the distance itself, as the game computed it, left the bot out in all three directions (R1y, R2y, R3y 0), where the simulator counts the bot in one of them (R2y 1), so a player at the radius within rounding may differ; closer than that and a negative radius are not checked; the order of the result is not documented either, and the simulator gives player (slot) order without recording it (it decides `First Of` and indexing, unmeasured)",
        "`Players Within Radius` without a line-of-sight check met a player near the radius but not at it (within 0.1% of the larger, at least 0.001; counted only if strictly inside) had a negative radius (nobody), or met a radius or distance that is not a number";
    PLAYER_ORDER = "world.player-order", Assumed,
        "a filtered list keeps the order of the game's list (check A26a); what that order is (slot, join, team) was not read. The simulator gives the order of joining",
        "`First Of`, `Last Of` or an index took one of several players straight from a list the game makes (`All Players`, `Players Within Radius`, `Players On Hero`, ...)";
    BOT_SLOT = "world.bot-slot", Assumed,
        "events.ow T7, T18 and the join runs made bots in a named team and free slot; other calls were not read",
        "`Create Dummy Bot` for All Teams joined the smaller team, with a negative slot the first free one, and did nothing for a slot that is taken, fractional or above 11";
    MOVE_TO_TEAM = "world.move-to-team", Contradicted,
        "e13-team-moves.ow (2026-12-22, game 2.26.0.1 - 156318.1): the host moved to the other team and back (slot -1), and an Each Player rule for any team, not only the one for the new team, had started once more after the way back, where a death on the same team started neither (one move; a hero was picked again between the two, which the death does not control for, so the pick may be what started them). A dummy bot did not move at all, with slot 3 or -1. The simulator moves both and starts only the rules whose filter begins to match. A taken slot was not read",
        "`Move Player To Team` changed the player's team and slot at once and nothing else, and did nothing if the slot was taken";
    RULE_SIZE = "limit.rule-size", Derived,
        "Script Diagnostics' size of the largest rule, in KB: verify.ow 78, outline.ow 72, compressed.ow 101 (refused) and 43, promo-o9 95 (loaded), and the probes verify/rulesize/k-*.ow read 2026-12-12 (evidence/sitting-2026-12-12/pastes/rulesize/READINGS.tsv: acts 13 and 27, vals 35 and 75, lits 32 and 70, strs 39 and 82, strl 39 and 83, deep 39 and 83, cmt 40 and 86, dact 42 and 89, refp 63, refused: refg a and b, refp b); widths.ow and debug.ow loaded. Points in `rule_size::POINTS` and `PROBES`; fitted by non-negative least squares on relative error (evidence/rsize-2026-12-12/fit4.py), within 2% of each of those readings. Probes read afterwards (2026-12-13, run 20, import only, noted without screenshots) bear out player reads (1,244 and 2,484: 20 and 40 KB, as estimated) and not the rest: global reads 508, 1,306 and 2,608 gave 8, 21 and 43 KB, estimated 9.7, 25.1 and 50.2; subroutine names 460 and 1,141 gave 15 and 39, estimated 20 and 50. Not refitted",
        "a rule's size in the game's measure was estimated per kind: 30 bytes per number literal, 37 per global read, 31 per player variable read, 34 per bare name, 16 per value call, 23 per enum literal, 13 per string and 1 per character, 1 per comment character, 10 per action or condition; it warned at 1.03 times that reaching 98 KB (W0503); provisional (a global read is put about a fifth too high and a subroutine's name about 30% too high, so it warns early; the game's unit, 1000 or 1024 bytes, is not known)";
    SUBROUTINE_UNIQUE = "import.subroutine-unique", Measured,
        "sitting 2026-12-17 (game 2.26.0.1 - 156318.1), row 3: the Z2-calls paste (`baf390924be6afde`, phase3/sitting-prep 0bbdbd0f) defined `f3s1` in two rules and was refused at import, \"Multiple rules define the same subroutine.\"; rc.5 `check` had passed it. Rebuilt with one rule per subroutine (`de0c3c8a639aba95`). Every rule of that paste was enabled: a pair with a disabled rule is `import.unique-disabled`",
        "a text that defines a subroutine in more than one enabled rule is refused at import: `check` and `compile` report E0506 (the simulator does not run such a text)";
    SETTING_UNIQUE = "import.setting-unique", Measured,
        "sitting 2026-12-17 (game 2.26.0.1 - 156318.1), row 4: the Q-S1 paste (`qs1-settings.ow`, `85a66472f304`), one Workshop Setting Integer (same category, name, default, range and sort order) written at six places (two rule conditions, two actions, a subroutine, a HUD text), was refused at import, \"Each Workshop Setting may only be referenced once and must have a unique Name (ignoring case and spacing).\"; rc.5 `check` had passed it. Every place was enabled code: a repeat with a disabled place is `import.unique-disabled`. That one setting is its kind, category and name (a repeat with another default or range) is assumed",
        "a text that writes one Workshop setting (kind, category and name) at more than one enabled place is refused at import: `check` and `compile` report E0507 (the simulator reads each place as the setting's default)";
    SETTING_NAME_UNIQUE = "import.setting-name-unique", Assumed,
        "two readings that disagree: the game's message on refusing Q-S1 (sitting 2026-12-17, game 2.26.0.1 - 156318.1) says each setting \"must have a unique Name (ignoring case and spacing)\", but that paste repeated one setting and had no two names alike; the locale probe `verify/locale/4-values.ow` (sitting 2026-12-05, an earlier build) imported, and was copied back with, five settings of different kinds (Integer, Real, Toggle, Combo, Hero) all named \"p1\" in category \"p0\". Settings of one kind named alike but for case or spacing, and different kinds on 2.26.0.1, were never tried",
        "two different Workshop settings whose names are the same ignoring case and white space were taken as importing: `check` and `compile` warn (W0512), not refuse";
    UNIQUE_DISABLED = "import.unique-disabled", Unknown,
        "two forms read (2026-12-21, game 2.26.0.1 - 156318.1): e00a-w0513-sub.ow, a subroutine defined by a disabled rule and then by an enabled one, imported, and the enabled one ran; e00b-w0513-set.ow, a setting written again in a disabled action, was refused with the message of `import.setting-unique`. Neither is a warning any more: nothing is reported of the first, and the second is refused (E0507). The other order, and a setting written again in a disabled rule or condition, were not tried. 156 of the 1,972 OverPy corpus files define a subroutine twice by name, one of the two `@Disabled` (structure only reported, the files not read; review of 2026-12-18)",
        "a repeat (subroutine or setting) with a disabled place was taken as possibly refused: `check` and `compile` warn (W0513), not refuse";
}

/// Something a run relied on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dep {
    /// A named behaviour, by registry index.
    Rule(u16),
    /// A value the simulator does not compute (the oracle).
    Oracle(ValueId),
    /// An action that changes state the simulator models, ignored.
    Ignored(ActionId),
}

/// Uses of one dependency.
#[derive(Clone, Copy, Debug)]
struct Use {
    count: u64,
    first_tick: u32,
    first_at: Src,
}

impl Default for Use {
    fn default() -> Use {
        Use {
            count: 0,
            first_tick: 0,
            first_at: Src::NONE,
        }
    }
}

/// What a run relied on, kept in flat tables so that recording is a few
/// instructions (the oracle runs often).
#[derive(Clone, Debug, Default)]
pub struct Ledger {
    rules: Vec<Use>,
    oracle: Vec<Use>,
    ignored: Vec<Use>,
}

impl Ledger {
    pub fn new() -> Ledger {
        let c = catalog();
        Ledger {
            rules: vec![Use::default(); REGISTRY.len()],
            oracle: vec![Use::default(); c.values.len()],
            ignored: vec![Use::default(); c.actions.len()],
        }
    }

    fn slot(&mut self, d: Dep) -> Option<&mut Use> {
        match d {
            Dep::Rule(k) => self.rules.get_mut(usize::from(k)),
            Dep::Oracle(v) => self.oracle.get_mut(usize::from(v.0)),
            Dep::Ignored(a) => self.ignored.get_mut(usize::from(a.0)),
        }
    }

    /// Records one use.
    #[inline]
    pub fn record(&mut self, d: Dep, tick: u32, at: Src) {
        if let Some(u) = self.slot(d) {
            if u.count == 0 {
                u.first_tick = tick;
                u.first_at = at;
            }
            u.count += 1;
        }
    }

    /// The uses, most doubtful first.
    pub fn reliance(&self) -> Reliance {
        let mut items = Vec::new();
        let mut push = |dep: Dep, u: &Use| {
            if u.count > 0 {
                items.push(Relied {
                    dep,
                    count: u.count,
                    first_tick: u.first_tick,
                    first_at: u.first_at,
                });
            }
        };
        for (k, u) in self.rules.iter().enumerate() {
            push(Dep::Rule(k as u16), u);
        }
        for (k, u) in self.oracle.iter().enumerate() {
            push(Dep::Oracle(ValueId(k as u16)), u);
        }
        for (k, u) in self.ignored.iter().enumerate() {
            push(Dep::Ignored(ActionId(k as u16)), u);
        }
        items.sort_by_key(|r| (r.evidence(), r.id()));
        Reliance { items }
    }
}

impl Rule {
    pub fn dep(self) -> Dep {
        Dep::Rule(self.0)
    }

    pub fn behaviour(self) -> &'static Behaviour {
        &REGISTRY[usize::from(self.0)]
    }
}

/// One dependency of a run, with its uses.
#[derive(Clone, Debug)]
pub struct Relied {
    pub dep: Dep,
    pub count: u64,
    pub first_tick: u32,
    /// Where it was first relied on (`Src::NONE` if outside any action).
    pub first_at: Src,
}

impl Relied {
    /// The identifier: the registry's, or `oracle:<value>` and
    /// `ignored:<action>` by catalog identifier.
    pub fn id(&self) -> String {
        let c = catalog();
        match self.dep {
            Dep::Rule(k) => REGISTRY[usize::from(k)].id.to_string(),
            Dep::Oracle(v) => format!("oracle:{}", c.value(v).ident),
            Dep::Ignored(a) => format!("ignored:{}", c.action(a).ident),
        }
    }

    pub fn evidence(&self) -> Evidence {
        match self.dep {
            Dep::Rule(k) => REGISTRY[usize::from(k)].evidence,
            Dep::Oracle(_) => Evidence::Unknown,
            Dep::Ignored(_) => Evidence::Contradicted,
        }
    }

    /// What the simulator did, in a sentence.
    pub fn summary(&self) -> String {
        let c = catalog();
        match self.dep {
            Dep::Rule(k) => REGISTRY[usize::from(k)].summary.to_string(),
            Dep::Oracle(v) => format!(
                "`{}` is not modelled: its value was a deterministic stand-in",
                c.value(v).wname
            ),
            Dep::Ignored(a) => format!(
                "`{}` changes state the simulator models, and was not applied",
                c.action(a).wname
            ),
        }
    }

    /// The evidence it rests on.
    pub fn source(&self) -> &'static str {
        match self.dep {
            Dep::Rule(k) => REGISTRY[usize::from(k)].source,
            Dep::Oracle(_) => "no model",
            Dep::Ignored(_) => "no model of its effect",
        }
    }
}

/// Everything a run relied on that is not measured, most doubtful first.
#[derive(Clone, Debug, Default)]
pub struct Reliance {
    pub items: Vec<Relied>,
}

impl Reliance {
    /// Several runs' reliance as one (counts added, the earliest use kept),
    /// most doubtful first.
    pub fn merge<'a>(all: impl IntoIterator<Item = &'a Reliance>) -> Reliance {
        let mut items: Vec<Relied> = Vec::new();
        for x in all.into_iter().flat_map(|r| &r.items) {
            match items.iter_mut().find(|y| y.dep == x.dep) {
                Some(y) => {
                    y.count += x.count;
                    if x.first_tick < y.first_tick {
                        (y.first_tick, y.first_at) = (x.first_tick, x.first_at);
                    }
                }
                None => items.push(x.clone()),
            }
        }
        items.sort_by_key(|r| (r.evidence(), r.id()));
        Reliance { items }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Whether anything relied on is unknown or contradicted.
    pub fn is_doubtful(&self) -> bool {
        self.items.iter().any(|r| r.evidence().is_doubtful())
    }

    /// Counts by evidence: contradicted, unknown, assumed.
    pub fn counts(&self) -> (usize, usize, usize) {
        let n = |e| self.items.iter().filter(|r| r.evidence() == e).count();
        (
            n(Evidence::Contradicted),
            n(Evidence::Unknown),
            n(Evidence::Assumed),
        )
    }

    /// One line: `rests on 2 unknown (oracle:facing_direction_of, ...),
    /// 1 assumed (...)`, or `None` when nothing of these is relied on (what
    /// is derived from measured behaviour is not named).
    pub fn line(&self, limit: usize) -> Option<String> {
        if self.items.is_empty() {
            return None;
        }
        let mut parts = Vec::new();
        for e in [Evidence::Contradicted, Evidence::Unknown, Evidence::Assumed] {
            let ids: Vec<String> = self
                .items
                .iter()
                .filter(|r| r.evidence() == e)
                .map(Relied::id)
                .collect();
            if ids.is_empty() {
                continue;
            }
            let shown: Vec<&str> = ids.iter().take(limit).map(String::as_str).collect();
            let more = match ids.len().saturating_sub(limit) {
                0 => String::new(),
                n => format!(", {n} more"),
            };
            parts.push(format!("{} {e} ({}{more})", ids.len(), shown.join(", ")));
        }
        (!parts.is_empty()).then(|| format!("rests on {}", parts.join("; ")))
    }
}

/// Actions that change state the simulator models (health, life, team,
/// position, respawn, damage taken) but that it does not apply. Reading
/// that state after one of them is a guess.
fn ignored_table() -> &'static [bool] {
    static T: OnceLock<Vec<bool>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![false; c.actions.len()];
        for ident in IGNORED {
            if let Some(id) = c.action_by_ident(ident) {
                t[usize::from(id.0)] = true;
            }
        }
        t
    })
}

/// Catalog identifiers of [`ignored_table`]'s actions. The scripted
/// world's own actions (`script.rs`) are added at run time when it is off.
const IGNORED: &[&str] = &[
    "add_health_pool_to_player",
    "remove_health_pool_from_player",
    "remove_all_health_pools_from_player",
    "start_damage_modification",
    "start_healing_modification",
    "start_damage_over_time",
    "start_heal_over_time",
    "set_status",
    "clear_status",
    "apply_impulse",
    "start_accelerating",
    "set_move_speed",
    "set_gravity",
    "start_forcing_player_position",
    "attach_players",
    "start_throttle_in_direction",
    "start_forcing_throttle",
    "remove_player",
    "pause_match_time",
    "unpause_match_time",
];

/// Actions the scripted world applies (`script.rs`), and the default
/// world ignores.
const SCRIPTED_ONLY: &[&str] = &[
    "create_dummy_bot",
    "destroy_dummy_bot",
    "destroy_all_dummy_bots",
    "start_forcing_player_to_be_hero",
    "move_player_to_team",
    "set_player_score",
    "modify_player_score",
    "set_team_score",
    "modify_team_score",
];

/// Whether the simulator ignores `id`'s effect on state it models, in a
/// world scripted or not.
pub(crate) fn ignores(id: ActionId, scripted: bool) -> bool {
    if ignored_table()
        .get(usize::from(id.0))
        .copied()
        .unwrap_or(false)
    {
        return true;
    }
    !scripted
        && scripted_only()
            .get(usize::from(id.0))
            .copied()
            .unwrap_or(false)
}

/// Is `id` one of the actions the bot world applies?
pub(crate) fn is_bot_action(id: ActionId) -> bool {
    static T: OnceLock<Vec<bool>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![false; c.actions.len()];
        for ident in [
            "create_dummy_bot",
            "destroy_dummy_bot",
            "destroy_all_dummy_bots",
        ] {
            if let Some(id) = c.action_by_ident(ident) {
                t[usize::from(id.0)] = true;
            }
        }
        t
    })
    .get(usize::from(id.0))
    .copied()
    .unwrap_or(false)
}

fn scripted_only() -> &'static [bool] {
    static T: OnceLock<Vec<bool>> = OnceLock::new();
    T.get_or_init(|| {
        let c = catalog();
        let mut t = vec![false; c.actions.len()];
        for ident in SCRIPTED_ONLY {
            if let Some(id) = c.action_by_ident(ident) {
                t[usize::from(id.0)] = true;
            }
        }
        t
    })
}

/// `docs/fidelity.md`: every entry of the registry, and the actions the
/// simulator ignores, generated so that the page lists exactly what runs
/// report.
pub fn reference() -> String {
    use std::fmt::Write;
    const HEAD: &[&str] = &[
        "# What the simulator knows of the game",
        "",
        "<!-- Generated from `crates/overrust-workshop/src/sim/fidelity.rs`:",
        "`BLESS=1 cargo test -p overrust-workshop fidelity` rewrites it. -->",
        "",
        "`overrust simulate`, `test`, `cost` and `compare` run programs in a",
        "simulator, not in the game. Where the simulator has to choose a",
        "behaviour that is not measured in game, a run records it, and the",
        "commands report what each run rested on:",
        "",
        "* *contradicted*: the game is known to behave otherwise;",
        "* *unknown*: there is no basis for the choice;",
        "* *assumed*: a choice applied the same way everywhere, reasonable",
        "  but not checked.",
        "",
        "`overrust test --fidelity strict` fails a test that passes only by",
        "relying on something contradicted or unknown. Measured and derived",
        "behaviour is not reported. A test that relies on the rule order",
        "(`sched.order-mixed`) or on when a condition sees a sampled value",
        "(`cond.sampled`, `cond.volatile`) is run again under the",
        "alternative (player rules first; such conditions re-checked every",
        "4 ticks): it fails if its verdict changes, and that reliance no",
        "longer fails it if the verdict holds. A test with players in its",
        "world is always run again with them joining at the earliest and",
        "at the latest delay measured in game, 49 and 84 ticks after the",
        "first pass (`sched.join-tick`): the recorded reliance sees only",
        "some of the ways a run can depend on the join tick, so strict does",
        "not wait for it. A condition that starts a rule by drawing a random",
        "value again (`cond.random`) always fails it: no alternative does what",
        "the game did.",
        "",
        "## Behaviours",
        "",
        "| Identifier | Evidence | What the simulator does | Basis |",
        "|---|---|---|---|",
    ];
    const VALUES: &[&str] = &[
        "",
        "## Unmodelled values (`oracle:<value>`, unknown)",
        "",
        "A value the simulator does not compute, such as `Ultimate Charge",
        "Percent`, gets a deterministic stand-in drawn from the value, its",
        "arguments and the seed. The identifier names the value as the",
        "catalog does (`oracle:ultimate_charge_percent`). How long a draw",
        "holds is the simulator's reading of what the value is, not a",
        "measurement (`sim/oracle.rs`): *static* for the run (no action sets",
        "it); *per player* (of each player argument and the hero it plays);",
        "*not while the game is in progress* (false: the simulator's game is",
        "always in progress, and the documentation's phases exclude one",
        "another; declaring a victory or a draw changes neither, and the run",
        "records the action as ignored, so code waiting on a phase, such as",
        "`Wait Until(Is Match Complete)`, never runs); *slow* (drawn again",
        "about every 5 seconds, each value at its own tick, the same for",
        "every player); or *per tick*. A value given a player where it",
        "expects a position is drawn per tick. The ledger does not record",
        "that a draw held: a rule gated on a held stand-in fires, or not, for",
        "the whole run, by the seed.",
        "",
        "Held values follow the state they depend on (`sim/held.rs`, the",
        "tables below): an action that gives a value sets it; one whose",
        "result is not known draws it again for the players it names, or the",
        "match; `Entity Exists`, `Max Health of Type` and the death counts",
        "are derived from state the simulator models; and a change the",
        "simulator does not follow is recorded as an ignored action.",
        "",
        "List stand-ins keep a list's shape, by assumption, not as game",
        "facts: `All Heroes` holds every hero, and `Allowed Heroes` too until",
        "an action sets it; the role lists split every hero in three by the",
        "seed; lists of players hold some of the players; other lists hold 1",
        "to 8 opaque elements (8 is arbitrary).",
        "",
    ];
    const IGNORED_HEAD: &[&str] = &[
        "",
        "## Ignored actions (`ignored:<action>`, contradicted)",
        "",
        "These actions change state the simulator models, and it does not",
        "apply them:",
        "",
    ];
    const CLIPPED: &[&str] = &[
        "",
        "## Clipped runs",
        "",
        "The simulator stops a run at the first tick that passes one of its caps.",
        "Nothing runs after that tick, and the tick that passed the cap did less",
        "than the program asked for. The figures of such a run (`overrust cost`,",
        "`simulate`, and a script that sums them) cover only the ticks that ran, up",
        "to and including the clipped one, so they are the cap's, not the program's:",
        "two builds that both clip in the same tick report the same work whatever",
        "their real difference (two real-world programs gave exactly 2,584,000",
        "actions a second on both of two builds, hiding a -11.6% difference that an",
        "older simulator saw). The reports say so (reporting only: no cap, tick or",
        "figure changed):",
        "",
        "| cap | stops a run at | evidence |",
        "|---|---|---|",
        "| `sched.action-cap` | more than 50,000 actions in one tick (`Config::max_actions_per_tick`) | assumed, the entry above |",
        "| `sched.tick-budget` | more than 100,000 work units in one tick (an action 1, a value 0.25) | provisional, not fitted, the entry above |",
        "| `sim.call-depth` | subroutine calls nested more than 10,000 deep | the simulator's own bound, not the game's |",
        "| `sim.array-len` | a variable grown past 65,536 elements, or a write at that index or beyond (`array.write-cap`) | the simulator's memory bound, not the game's |",
        "| `sim.effects` | more than 1,048,576 actions on the game in one run | the simulator's memory bound, not the game's |",
        "",
        "A run stops at its first clipped tick, so it clips one tick at most",
        "(`ticks` 0 or 1) and the ticks after it are not run (`ticks_run` of",
        "`ticks_requested`). `overrust cost` prints `clipping: none` or a `WARNING:",
        "clipped in the NAME scenario` line for each scenario clipped, a `clipped at",
        "tick` row, and the same in `--json` as `clipped` (see `overrust help cost`);",
        "`overrust simulate` prints the warning and `--json` has `clipped` (schema 2,",
        "[getting-started](getting-started.md)); `overrust compare` names a world in",
        "which a side was clipped, since it compares only the ticks before the cut;",
        "`analyze --simulate` already raises W0650, W0652 and W0653 for these stops.",
        "The scripts that compare work refuse a clipped run or leave it out",
        "(`bench/clipping.py`). The per-tick figures of `simulate` divide by the ticks",
        "asked for, as they always did; read `ticks_run` beside them.",
        "",
        "Not caps in this sense: the limits of 1,000 array elements, 128 entities and",
        "128 texts act within a tick (the entries `array.*`, `entity.cap`), and a run",
        "the debugger halts (`halted`) is not clipped.",
    ];
    const LIMITS: &[&str] = &[
        "",
        "## Entity limits",
        "",
        "How many of each kind of entity the simulator lets be alive at once.",
        "Where the game's limit is not measured the simulator applies none;",
        "a run with more than 128 effects, beam effects and icons alive",
        "records `entity.cap`.",
        "",
        "| Entity | Limit | Basis |",
        "|---|---|---|",
    ];
    const SCRIPTED: &[&str] = &[
        "",
        "The scripted world of OverRust's own conformance tests and load",
        "harness (`sim/script.rs`) applies these; the world the commands use",
        "ignores them:",
        "",
    ];
    let c = catalog();
    let mut s = String::new();
    let lines = |s: &mut String, ls: &[&str]| {
        for l in ls {
            let _ = writeln!(s, "{l}");
        }
    };
    lines(&mut s, HEAD);
    for b in REGISTRY {
        let _ = writeln!(
            s,
            "| `{}` | {} | {} | {} |",
            b.id, b.evidence, b.summary, b.source
        );
    }
    lines(&mut s, CLIPPED);
    lines(&mut s, LIMITS);
    for k in super::entities::KINDS {
        let shared = match k.counts {
            super::entities::Counts::Text => ", with the other texts",
            super::entities::Counts::Entity => ", with effects, beams and icons (shared)",
            _ => "",
        };
        let (limit, basis) = match (k.limit, k.limit_check, k.duration) {
            (_, _, Some(_)) => (
                "none applied".to_string(),
                "ends by itself; not tracked".to_string(),
            ),
            // Progress bars are taken to count as the other texts do.
            (Some(l), Some(_), _) if k.what.starts_with("progress bar") => (
                format!("{l}{shared}"),
                "derived (taken to count as the other texts; not measured)".to_string(),
            ),
            (Some(l), Some(check), _) => {
                (format!("{l}{shared}"), format!("measured (check {check})"))
            }
            (Some(l), None, _) => (format!("{l}{shared}"), "assumed".to_string()),
            (None, _, _) => ("none applied".to_string(), "not measured".to_string()),
        };
        let _ = writeln!(s, "| {} | {limit} | {basis} |", k.what);
    }
    lines(&mut s, VALUES);
    for (what, hold) in [
        ("Static", super::oracle::Hold::Static),
        ("Per player", super::oracle::Hold::PerPlayer),
        (
            "Not while the game is in progress",
            super::oracle::Hold::Phase,
        ),
        (
            "Held for the match, until an action changes it",
            super::oracle::Hold::Match,
        ),
        ("Slow", super::oracle::Hold::Slow),
        ("Per tick", super::oracle::Hold::PerTick),
    ] {
        let vs: Vec<String> = super::oracle::oracle_values()
            .into_iter()
            .filter(|&(_, h)| h == hold)
            .map(|(v, _)| format!("`{}`", c.value(v).wname))
            .collect();
        let _ = writeln!(s, "* {what}: {}.", vs.join(", "));
    }
    super::held_audit::describe(&mut s);
    lines(&mut s, IGNORED_HEAD);
    let names = |list: &[&str]| -> Vec<String> {
        list.iter()
            .filter_map(|i| c.action_by_ident(i))
            .map(|id| format!("`{}`", c.action(id).wname))
            .collect()
    };
    for n in names(IGNORED) {
        let _ = writeln!(s, "* {n}");
    }
    lines(&mut s, SCRIPTED);
    for n in names(SCRIPTED_ONLY) {
        let _ = writeln!(s, "* {n}");
    }
    s
}

/// Whether two numbers that `==` judges different would plausibly be
/// equal in game: within 0.1% of the larger. Wider than the band read in
/// game (between 1.0e-5 and 1.2e-5 at 1, `num.eq-tolerance`), on purpose:
/// what it is at other magnitudes is not measured.
pub(crate) fn near_equal(a: f64, b: f64) -> bool {
    a != b && (a - b).abs() <= 1e-3 * a.abs().max(b.abs()).max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reference_page_is_current() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/fidelity.md");
        let want = reference();
        if std::env::var_os("BLESS").is_some() {
            std::fs::write(&path, &want).unwrap();
            return;
        }
        let have = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(
            have.replace("\r\n", "\n") == want,
            "docs/fidelity.md is out of date: run `BLESS=1 cargo test -p overrust-workshop fidelity`"
        );
    }

    #[test]
    fn identifiers_are_unique_and_every_ignored_action_exists() {
        let mut ids: Vec<&str> = REGISTRY.iter().map(|b| b.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), REGISTRY.len());
        let c = catalog();
        for ident in IGNORED.iter().chain(SCRIPTED_ONLY) {
            assert!(c.action_by_ident(ident).is_some(), "{ident}");
        }
        assert_eq!(EQ_TOLERANCE.behaviour().id, "num.eq-tolerance");
        assert_eq!(RESPAWN_TIME.behaviour().id, "world.respawn-time");
    }

    #[test]
    fn a_ledger_reports_most_doubtful_first_with_the_first_use() {
        let c = catalog();
        let mut l = Ledger::new();
        l.record(RESPAWN_TIME.dep(), 3, Src::NONE);
        let facing = c.value_by_ident("facing_direction_of").unwrap();
        l.record(Dep::Oracle(facing), 5, Src::NONE);
        l.record(Dep::Oracle(facing), 9, Src::NONE);
        let health = c.action_by_ident("set_status").unwrap();
        l.record(Dep::Ignored(health), 7, Src::NONE);
        let r = l.reliance();
        let ids: Vec<String> = r.items.iter().map(Relied::id).collect();
        assert_eq!(
            ids,
            [
                "ignored:set_status",
                "oracle:facing_direction_of",
                "world.respawn-time"
            ]
        );
        assert_eq!((r.items[1].count, r.items[1].first_tick), (2, 5));
        assert!(r.is_doubtful());
        assert_eq!(r.counts(), (1, 1, 1));
        assert_eq!(
            r.line(4).unwrap(),
            "rests on 1 contradicted (ignored:set_status); 1 unknown (oracle:facing_direction_of); 1 assumed (world.respawn-time)"
        );
    }

    #[test]
    fn a_run_that_relies_on_derived_behaviour_only_has_no_line() {
        let mut l = Ledger::new();
        l.record(ORDER_TOLERANCE.dep(), 3, Src::NONE);
        let r = l.reliance();
        assert_eq!((r.items.len(), r.counts()), (1, (0, 0, 0)));
        assert_eq!(r.line(4), None);
    }

    #[test]
    fn near_equal_is_the_band_around_but_not_at_equality() {
        assert!(near_equal(1.0, 1.00001));
        assert!(near_equal(1000.0, 1000.5));
        assert!(!near_equal(1.0, 1.0));
        assert!(!near_equal(1.0, 1.01));
        assert!(!near_equal(0.0, 0.01));
    }
}
