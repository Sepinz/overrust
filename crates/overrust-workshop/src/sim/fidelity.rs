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
        "check A16 and numerics.ow N6, N8: `1 + 0.00001` is equal to 1; check X9 (2026-12-09): `1 + 0.0001`, `1 + 0.001` and `1000 + 0.01` are not. An absolute band in [1.0014e-5, 1e-4) fits all of them, a band relative to the larger number does not (it holds 1000 + 0.01 equal); its exact size and its form at large magnitudes are not measured",
        "`==` compared two numbers less than 0.1% apart, judged equal within 1/65536 (absolute)";
    ORDER_TOLERANCE = "num.order-tolerance", Derived,
        "numerics.ow N8 (2026-12-09): `1 < 1.00001` False and `1 >= 1.00001` True; check X9: `1 < 1 + 0.0001` True. `<=` and `>` are taken the same way, not checked",
        "`<`, `<=`, `>` or `>=` took two numbers within the `==` band as equal (the band's size: `num.eq-tolerance`)";
    ORDER_FALSE = "num.order-false", Measured,
        "n-ledger.ow F1q, F1r (facts f1-coercion.ow, 2026-12-12, game 2.26.0.0): with `Global.f` False, `Global.f < 0` True and `Global.f <= 0` True, with the literal False `-1 < False` False (and `False == 0` True, check A11); Null ordered as 0 in every row (`Null < 0` False, `Null <= 0` True, `-1 < Null` True). A False does not order as 0: it is below 0 and below -1. Only those two numbers were measured; a model in which any Bool is below any Number predicts the same three rows, so the rows cannot tell it from \"False below every number\" (`num.order-bool`)",
        "an ordered comparison (`<`, `<=`) of a False with 0, or of -1 with a False, took the False as below the number; a Null as 0; equality still took False as 0";
    ORDER_BOOL = "num.order-bool", Unknown,
        "n-ledger.ow F1q, F1r measured `False < 0`, `False <= 0` and `-1 < False` only; `>`, `>=`, False against any other number, against False or True, and True in an ordered comparison are not measured (True reads as 1 in arithmetic and as an argument, many contexts, F1a to F1e, F4e). The simulator's reading, a False below every number, is the most plausible extension, not a measurement; a type-rank model (any Bool below any Number) fits the three rows equally",
        "an ordered comparison with a Bool operand other than the three measured rows took a False below every number (a False against a False, equal), and a True as 1: assumed";
    MOD_NEGATIVE_DIVISOR = "num.modulo-negative-divisor", Measured,
        "check I1 measured `-7 % 3` (-1, truncated); numerics.ow N1 (2026-12-09, again 2026-12-10): `7 % -3` showed 1 and `-7 % -3` -1",
        "a modulo by a negative number took the sign of the dividend (truncated)";
    ZERO_TO_ZERO = "num.zero-to-zero", Measured,
        "numerics.ow N2 (2026-12-09): `Raise To Power(0, 0)` showed 0",
        "`Raise To Power(0, 0)` gave 0";
    OVERFLOW = "num.overflow", Measured,
        "numerics.ow N4 (2026-12-09): `3e38 * 10` showed 100000000, not 0; n-ledger.ow N4a, N4b (2026-12-12, game 2.26.0.0): `3e38 * 10`, `3e38` (built as `3 * 1e10 * 1e10 * 1e10 * 1e8`) and `1e30` (`1e10 * 1e10 * 1e10`) all acted as one value M: every quotient of two of them was 1 (`3e38 / 1e30` 1, not 300000032), `x > 1e8` True, `x == 1e8` and `x < 1e8` False; the HUD printed M as 100000000. The game holds a number that large at a ceiling; it does not overflow to 0",
        "a number beyond `value::NUMBER_CEILING` (1e30, the simulator's M) was held at the ceiling and written as 100000000 in a text; a run that made a number above 1e8 records that the ceiling may have begun lower (`num.ceiling-value`)";
    CEILING_VALUE = "num.ceiling-value", Unknown,
        "n-ledger.ow N4 (2026-12-12): M is above 1e8 and the ceiling begins somewhere in (1e8, 1e30]; neither is determined, nor what M plus or times a number gives, nor what a number between 1e8 and the ceiling shows in a text, nor whether the ceiling has a negative side (the sign here is the simulator's)",
        "a result above 1e8 may have been held at M by the game: the simulator holds only a number beyond 1e30 there (`value::NUMBER_CEILING`, shown as 100000000, and -100000000 negative) and leaves the others as they are";
    SUBNORMAL = "num.subnormal", Derived,
        "numerics.ow N5 (2026-12-09): `1e-20 * 1e-20` (1e-40), scaled back by 1e40, showed 0; other results between the least subnormal (1.4e-45) and the least normal number are flushed the same way, not checked",
        "a number smaller than the least normal 32-bit number (about 1.2e-38) was flushed to 0";
    TRIG_DOMAIN = "num.trig-domain", Measured,
        "numerics.ow N3 (2026-12-09): `asin(2)` showed 90.00 and `acos(-2)` 180.00, neither equal to 90 or 180; n-ledger.ow N3a, N3b (2026-12-12, game 2.26.0.0): `(asin(2) - 90) * 1e6` -183.11, `(acos(-2) - 180) * 1e6` -167.85, `asin(2) - asin(1)` exactly 0, `asin(2) == 90` False (the row N3b, which gives `asin(1)`, was partly under the title box). Measured: `Arcsine In Degrees(2)` and `Arccosine In Degrees(-2)` are not 90 and 180, but 183.11 and 167.85 millionths less (so the argument is clamped); the single-precision values 90 - 24 * 2^-17 and 180 - 11 * 2^-16 are inferred from those two differences",
        "`Arcsine In Degrees(2)` gave 183.11 millionths under 90 and `Arccosine In Degrees(-2)` 167.85 millionths under 180, as the simulator's inferred single-precision values 89.99981689453125 and 179.99983215332031";
    TRIG_ENDS = "num.trig-ends", Unknown,
        "n-ledger.ow N3 (2026-12-12) measured only the arcsine of 2 and the arccosine of -2, in degrees; the arcsine of 1 (it rests on a partly hidden row), of other numbers from 1 up, and of -1 and below, the arccosine of -1, of other numbers up to -1 and of 1 and above, and the radian forms are not measured",
        "an arcsine or arccosine of -1, 1 or beyond, other than the two measured arguments, was taken of the clamped argument: the end value of the measured ones for the arcsine from 1 up and the arccosine from -1 down, exact for the others";
    NUM_COERCION = "num.coercion", Unknown,
        "null, numbers and booleans as numbers are measured (checks A2, A11), and `Absolute Value` of a vector is its length (numerics.ow N9, 2026-12-09, not this entry); other uses are not",
        "a vector, array, player, string or unknown value was used as a number (a vector's X, an array's first element, a player's slot + 1, a string 0)";
    ARRAY_SET_PAST_END = "array.set-past-end", Measured,
        "numerics.ow N13 (2026-12-09, again 2026-12-10): a write at index 3 of an empty array gave length 4, `arr[1]` 0; arrays.ow R7: a write at index 2 of 0 gave 0, 0, 5",
        "a write past an array's end filled the gap with 0";
    ARRAY_NEGATIVE_INDEX = "array.negative-index", Measured,
        "numerics.ow N12 (2026-12-09, again 2026-12-10): `arr[-1]` read 0 (reads out of range are 0: check A6)",
        "a negative index read 0";
    ARRAY_NEGATIVE_WRITE = "array.negative-write", Unknown,
        "not checked in game (a read at a negative index is 0: numerics.ow N12)",
        "a write at a negative index did nothing";
    ARRAY_FRACTIONAL_INDEX = "array.fractional-index", Derived,
        "numerics.ow N12 (2026-12-09): index 1.5 read index 2; arrays.ow R5: a slice from 1.5 began at index 2; rounding to the nearest, halves away from zero as `Round To Integer` (check X8), fits both; other fractions are not checked",
        "a fractional index was read rounded to the nearest, halves away from zero";
    ARRAY_FRACTIONAL_WRITE = "array.fractional-write", Unknown,
        "not checked in game (reads: numerics.ow N12)",
        "a write at a fractional index was rounded as a read is, to the nearest";
    ARRAY_INDEX_NON_ARRAY = "array.index-non-array", Derived,
        "arrays.ow R6 (2026-12-09, again 2026-12-10): `0[0]` 0, `0[1]` 0, `7[0]` 7, `7[1]` 0; R7: a write at index 2 of 0 made [0, 0, 5]; render.ow V10, V11: `First Of` 7 and Null, `7[0]`; reads of other values (a vector, a string, a player) and writes into a number other than 0 are taken the same way, not checked",
        "Value In Array, or a write at an index, of a value that is not an array: 0 and null were the empty array, any other value an array of itself";
    COUNT_NON_ARRAY = "array.count-non-array", Derived,
        "nesting/t9 (2026-12-10): `Count Of(Host Player)` showed 0; render.ow V7 (2026-12-09, again 2026-12-10): `Count Of` of 7 and of Null showed 0. `First Of` of a number or a boolean is the value itself (t7, t8, V10), so only the count differs from an array of one. A boolean, vector, string, enum or other value is taken the same way, not checked",
        "`Count Of` of a value that is not an array and not a player, number or null gave 0";
    TEXT_ARRAY = "text.array", Measured,
        "render.ow V1 to V4 (2026-12-05): `{1, 2, 3}` showed `1`, `{5}` `5`, an empty array nothing, `{{1, 2}, {3}}` `1`",
        "an array written into a Custom String showed its first element (an array's own first, and so on), or nothing when empty";
    TEXT_VECTOR = "text.vector", Measured,
        "render.ow V6 (2026-12-05): `Up` and `First Of(Up)` showed `(0.00, 1.00, 0.00)`; V5: 3 showed `3` and 0.5 `0.50`, so only a vector's components always have two decimals. Not checked: negative zero (the simulator writes -0.0 and -0.001 as `-0.00`) and rounding at the third decimal (the simulator rounds its f64 at .xx5, where the game's f32 may differ)",
        "a vector written into a Custom String showed each component with two decimals";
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
    LOGIC_OPERAND = "logic.operand", Derived,
        "render.ow V9 (2026-12-05): `Or(3, 0)` showed 3, `Or(0, 5)` 5, `And(True, 5)` 5 and `And(False, 5)` False: each gave an operand, the first that decides (`Or` a true one, `And` a false one) or else the second; other operands are taken the same way, not checked",
        "`And` or `Or` gave one of its operands rather than True or False";
    ARRAY_SLICE_BOUNDS = "array.slice-bounds", Derived,
        "arrays.ow R5 (2026-12-09): `slice(-1, 2)` of 4 elements has 1, `slice(2, 10)` 2, `slice(1.5, 1)` begins at index 2; other starts before 0 or fractions are taken by the same rule, not each checked",
        "an Array Slice started before 0 or at a fraction, or ran past the end: it kept the part of [start, start + length) inside the array, the start rounded to the nearest as an index is";
    ARRAY_SLICE_COUNT = "array.slice-count", Unknown,
        "not checked in game",
        "an Array Slice had a negative or fractional length: rounded down, and a negative one taken as 0";
    ARRAY_COMPARE_ARRAYS = "array.compare-arrays", Unknown,
        "n-ledger.ow R4 (2026-12-12) measured `Array Contains` and `Index Of Array Value` (`array.contains-rows`, `array.index-of-flat`); `==` of two arrays and `Remove From Array` of an array value are not measured",
        "`==` of two arrays, and `Remove From Array` of an array, compared the arrays element by element";
    ARRAY_CONTAINS_ROWS = "array.contains-rows", Measured,
        "n-ledger.ow R4a to R4h (2026-12-12, game 2.26.0.0; R4a repeats arrays.ow R4 of 2026-12-09): `Array Contains` of an array needle was True for an equal row ([5, 6] in [[1, 2], [5, 6], [7]], in [[9], [5, 6]], in [[1, 2, 3], [5, 6]], in [[5], [5, 6]], in [[5, 6], [1, 2]]) and False for the same elements in another order ([[1, 2], [6, 5]]) or flat ([1, 2, 5, 6]); a number needle (5 in [[1, 2], [5, 6]]) was False",
        "`Array Contains` compared whole elements: an array needle matched only an equal array element (element by element), a number never matched an array element (other single values were not tried)";
    ARRAY_INDEX_OF_FLAT = "array.index-of-flat", Measured,
        "n-ledger.ow R4a to R4h (2026-12-12, game 2.26.0.0; R4a repeats arrays.ow R4 of 2026-12-09), arrays.ow R4 (2026-12-12, row 4a): `Index Of Array Value` of an array needle searched the flattened haystack for the needle's first element: [5, 6] in [[1, 2], [5, 6], [7]] 2, in [[9], [5, 6]] 1, in [[1, 2, 3], [5, 6]] 3, in [[5], [5, 6]] 0, in [[5, 6], [1, 2]] 0, in [[1, 2], [6, 5]] 3 (the 5), in the flat [1, 2, 5, 6] 2; the number 5 in [[1, 2], [5, 6]] 2 and 2 in it 1",
        "`Index Of Array Value` searched the haystack with its arrays spread into their elements, one level (the depth measured), for the first element of the needle (the needle itself if it is not an array), and gave the position in that flat list (one level of rows was measured)";
    ARRAY_INDEX_OF_EDGE = "array.index-of-edge", Unknown,
        "n-ledger.ow R4 (2026-12-12) measured arrays of numbers one level deep, needles of numbers and of arrays of numbers; an empty needle, a needle whose first element is an array, rows nested deeper, and rows of other values are not measured",
        "`Index Of Array Value` took an empty needle as searching for 0 (as `First Of` of an empty array is 0), spread rows at every depth (one level was measured), and compared the single values as `==` does";
    ARRAY_CONTAINS_DEEP = "array.contains-deep", Assumed,
        "n-ledger.ow R4 (2026-12-12) measured rows of numbers, one level of arrays; rows that hold arrays themselves were not tried",
        "`Array Contains` compared elements that hold arrays within arrays (two levels or more) element by element, as it does rows of numbers";
    ARRAY_NESTED_CAP = "array.nested-cap", Unknown,
        "the limit of 1,000 elements is measured for flat arrays (check L4); for arrays of arrays it is not",
        "an array of arrays holding more than 1,000 numbers in all was kept whole: only its rows count against the limit";
    ARRAY_WRITE_CAP = "array.write-cap", Assumed,
        "appends keep 1,000 elements (check L4); what a write at a larger index does is not checked",
        "a write at index 65,536 or more stopped the run (the simulator's limit, not the game's)";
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
        "evidence/join-filter-2026-12-08 (JF F4 to F6, runs f1 to f4, exact repeats): in the tick a player joined, the bot was still there (`Entity Exists` 1) and `Number Of Players` of the team counted it with the player; one tick later it was gone. `Players In Slot` read the bot for the host's join (code 33: bot exists, occupant a dummy bot, 3 on Team 1) and the joining AI for a lobby AI's (31 in Team 1 slot 1, 21 in Team 2 slot 0); the next three samples read 20, 20, 20 and 10, 10, 10. evidence/join-tick-2026-12-07 (O5, O6) put the bot's leave 1 tick (16 ms, the host) to 2 ticks (31 ms, lobby AI) after the join; JF's samples show it gone at the second tick for both. Not measured: the order of the joins (the game's AI joined before the host, the simulator joins in world order), a slot other than the three read, and `Players In Slot` of all teams in that tick (it lists both, in player order)",
        "a dummy bot that gave way to a joining player stayed for the tick the player joined (`Entity Exists`, `Number Of Players`, `All Players`) and left at the start of the next; `Players In Slot` read it for the host's join and the joining player for any other";
    DESTROY_LEFT = "sched.destroy-left", Assumed,
        "verify/events.ovr T8 (PASS in the sittings of 2026-12-05 to 2026-12-12): `Destroy Dummy Bot` fired `Player Left Match` once for a rule with no filter and `Number Of Players` dropped by one. Not measured: a rule with a team, slot or hero filter (JF measured it only for a bot that gave way to a joining player), and `Destroy All Dummy Bots`",
        "a bot destroyed by `Destroy Dummy Bot` or `Destroy All Dummy Bots` fired `Player Left Match` for every rule of the program, a filtered one too, matched against the bot's team, slot and hero as it left (the game's reading of a filter for a destroyed bot is not measured); recorded when a filtered rule exists or `Destroy All Dummy Bots` ran";
    MATCH_TIME = "world.match-time", Measured,
        "facts f4j-tdm.ow F4j (2026-12-12, game 2.26.0.0, Team Deathmatch, after the host spawned): `Set Match Time(30)` then `Pause Match Time` in the same tick; `Match Time` read 29.75 after `Wait(0.25)`; `Set Match Time(True)` then read 0.75 after another `Wait(0.25)`: a True sets 1 second, and the clock kept counting down in both (the pause did not stop it there). The round did not end (it stayed at FIGHT, 0 was not reached). The simulator counts in its own ticks (0.016 s: `Wait(0.25)` is 16 of them, 0.256 s), so it reads 29.744 and 0.744, which show as 29.74 and 0.74: 0.006 s under the game's readings. The hud-std countdown of check 9b (IG01) is `Total Time Elapsed`, not `Match Time`, and is no evidence for it",
        "after a `Set Match Time` the value `Match Time` read the time set less the time since it ran, in ticks of 0.016 s (a Bool as 1 or 0); before any `Set Match Time` it is `oracle:match_time`";
    MATCH_TIME_END = "world.match-time-end", Unknown,
        "F4j read the clock only between 30 s and 0.75 s: what `Match Time` reads at 0 and after, what the mode does then (the round or the match ending, overtime) and `Pause Match Time` or `Unpause Match Time` anywhere but right after a `Set Match Time` (where it did not stop the clock) are not measured, nor is the start value, nor a `Set Match Time` in hero select, nor the mode changing the clock by itself",
        "`Match Time` held at 0 once the time set ran out (recorded when a read finds it at 0): the mode did not end the round or the match, `Pause Match Time` and `Unpause Match Time` were ignored (recorded as ignored actions), and nothing but `Set Match Time` changed the clock";
    ORDER_MIXED = "sched.order-mixed", Derived,
        "global rules run in list order (check E9); schedule.ow Q2 (2026-12-09, again 2026-12-10): three rules listed global, each player, global, whose condition a global rule's write after a wait made true, ran 1, 2, then the player rule; the simulator resumes the waits that end in a tick first, then checks the global rules' conditions, then the player rules' (Q1 to Q3 agree); with one player in game, and Abort When False against a resume in the same tick, not checked",
        "a global rule and a player rule used one variable in one tick, one writing it: the rules ran in list order, each player rule player by player";
    COND_SAMPLED = "cond.sampled", Contradicted,
        "check A20: a condition on `Position Of` saw 0.24 of 330 rises, on a ray cast 0.20, with `Update Every Frame` 0.99",
        "a rule started, ended or restarted on a change of `Position Of` or a ray cast its conditions read, seen in the tick it happened";
    COND_VOLATILE = "cond.volatile", Unknown,
        "checks A18 and A19 show conditions re-checked when a variable changes; how the game samples other values that change without an event is not checked",
        "a rule started, ended or restarted on a change of a value that changes without an event (time, random values, facing, health ...), seen in the tick it happened";
    RESTART_EVENT_RULE = "sched.restart-event-rule", Derived,
        "schedule.ow Q3 (2026-12-09): a waiting `Player Joined Match` rule whose condition fell and rose again was not restarted (1 start, 1 finish); other events are taken the same way, not checked",
        "a player-event rule waited with Restart When True: it was not restarted, the wait running out as with Ignore Condition";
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
        "the game's respawn time depends on mode and settings",
        "a dead player respawned after 2 s";
    BOT_BEHAVIOUR = "world.bot-behaviour", Assumed,
        "the bot world (`--scenario bots`): T7/T8 measured a bot's join and leave events and L5 that its player rule runs and stops when it leaves; what a bot does by itself (moving, fighting) is not modelled",
        "a dummy bot joined as a player that stands still, takes part in the synthetic events, and runs its player rules";
    BOT_ENTITY = "world.bot-entity", Measured,
        "events.ow T18 (2026-12-09): `Last Created Entity` after `Create Dummy Bot` was the bot (entity 406, bot entity 406)",
        "`Last Created Entity` after `Create Dummy Bot` was the new bot";
    DAMAGE_MODIFIERS = "world.damage-modifiers", Unknown,
        "not checked in game: whether Damage and Heal actions follow the damage and healing modifiers, and how they combine",
        "a `Damage` or `Heal` amount was multiplied by the dealer's dealt and the target's received modifier (negative percentages as 0)";
    RESPAWN_SETTINGS = "world.respawn-settings", Unknown,
        "not checked in game: how Set Respawn Max Time combines with the mode's respawn time, and whether disabling respawning cancels one already pending",
        "a respawn followed `Set Respawn Max Time` (the shorter of it and 2 s) or `Disable Built-In Game Mode Respawning` (no respawn until enabled, then the full delay)";
    HEAL_AMOUNT = "world.heal-amount", Contradicted,
        "events.ow T3 (2026-12-01 and 2026-12-09): `Heal(bot, host, 20)` with 30 missing healed 14, as both healing events reported, with no modifier set (a factor of 0.7); the cause (the mode, the healer, the hero, a cap) is not established",
        "a `Heal` restored its whole amount (up to the maximum), where the game healed 0.7 of it in T3";
    SCORE_ACTIONS = "world.score-actions", Contradicted,
        "events.ow T14 (2026-12-09, Team Deathmatch): `Set Player Score` 5 then `Modify Player Score` +2 read back 1 (`Modify Team Score` worked); Score Of before the actions was not read, so the rule is not established",
        "`Set Player Score` and `Modify Player Score` set and added to `Score Of` as written";
    SET_HEALTH = "world.set-health", Unknown,
        "not checked in game: whether Set Player Health is bounded by the health pools, acts on a dead player, or kills at 0",
        "`Set Player Health` set a living player's health, held within 0 and the maximum; at 0 the player stayed alive";
    HERO_HEALTH = "world.hero-health", Measured,
        "heroes.ow (2026-12-09, build 2.26.0.0 - 135905.1, row 2g): `Max Health` and the health, armour and shield pools of all 55 heroes, each Max Health the sum of its pools (verify/heroes-observed.txt)",
        "a player's maximum health, and `Max Health Of Type`, were their hero's measured pools";
    HEALTH_POOLS = "world.health-pools", Assumed,
        "the pools' sizes are measured (heroes.ow); armour's damage reduction, the order in which damage and healing take the pools, and the health after a hero change are not",
        "`Damage` or `Heal` on a hero with armour or shields was taken from the total, without armour's reduction, or a hero change gave the new hero's pools full";
    ALIVE_NULL = "world.alive-null", Measured,
        "f5-alive.ow F5a (2026-12-12, game 2.26.0.0): `Is Alive(Null)` True, `Is Dead(Null)` False, and `Is Alive(x) == !Is Dead(x)` held for Null (F5a), the host at hero select (F5c, F5d) and a bot read dead a second after it spawned, for a reason not explained (F5e). A destroyed bot's reading (F5b) is low confidence and not counted here (`world.alive-left`)",
        "`Is Alive` of Null was True and `Is Dead` of Null False, so `Is Alive` is `!Is Dead` for every value";
    ALIVE_LEFT = "world.alive-left", Unknown,
        "f5-alive.ow F5b (2026-12-12): the stored player of a destroyed bot read Is Alive True? and Is Dead 0? (partly under the title box: low confidence); `Entity Exists` of it was False and it was not == Null (F5e); the host at hero select read Is Alive True, Is Dead 0, Has Spawned False (F5c), which the simulator has no hero select for",
        "`Is Alive` and `Is Dead` of a player who left gave the player's state when they left";
    ENTITY_REEVAL = "entity.reevaluation", Assumed,
        "the Workshop names the parts a text, effect or icon re-evaluates, not when or how often; entities.ow N1 (2026-12-09, two runs): a text re-evaluating its string showed the time counting on, the same text with None kept its creation time, as assumed; entities.ow N2 (2026-12-11, row 2t): a text a bot's damage rule made showed the bot's name and the damage, 30, from its creation until the bot left 2.7 s later, so it re-evaluates in its creator's context with that run's event values; that it is every tick and the cost are not measured",
        "a living text, effect or icon re-evaluated, once per tick after the rules from the tick after its creation, the parts its option names whose arguments can change, in its creator's context with the event values that run had, `Local Player` as at its creation; once for all its viewers, though the game may evaluate a part per viewer (a `Local Player` string most plausibly); its constant parts cost nothing (check A25 measured that they show, not what they cost); counted as `reevaluation` work, not as values, and not shown";
    ENTITY_AFTER_LEAVE = "entity.after-leave", Derived,
        "entities.ow N3 (2026-12-09, run 2): a HUD text made by a bot's own player rule went when the bot left; check L6: a text made by another rule for a leaving player stays; pools.ow E5a to E5d (2026-12-12, game 2.26.0.0): a bot's own rule made a text, an effect and an icon, and a global rule a text and an effect for the bot: after the bot left the entity count was +1 of +3 and the text count +1 of +2, so two of the bot's entities and its text went; that they were its own effect and icon (the icon's `Entity Exists` was False, the effect's True either way) is derived, and beams and in-world texts are taken to go the same way, not checked",
        "a player left the match, and the texts, effects and icons their own rules had made went with them";
    CHASE_REEVAL = "chase.reevaluation", Assumed,
        "not checked in game: when a chase re-evaluates its destination and rate, and whether it ends on arrival",
        "a re-evaluating chase evaluated its destination and rate every tick, before the rules, from the tick after it started (the game may reuse the start's evaluation for its first step) until a stop: it never ends on arrival; counted as `reevaluation` work for the rule that started it";
    ONGOING_REEVAL = "entity.ongoing-reevaluation", Assumed,
        "the parts of these options (direction and turn rate, receivers and percent, ...) are not modelled",
        "a `Start ...` action, health pool, `Set Objective Description` or `Create Projectile Effect` with a re-evaluating option ran: what it keeps evaluating was neither evaluated nor counted as work";
    EXISTS_DESTROYED = "entity.exists-destroyed", Derived,
        "nulls.ow U14 (2026-12-09): one second after `Destroy Effect`, `Entity Exists` of the effect showed True (and the value was not == Null); beams and other entities made by actions are taken the same way, not checked; an icon `Destroy Icon` removed is `entity.exists-destroyed-other`, since an icon of a bot that left did not exist (`entity.exists-icon-left`)",
        "`Entity Exists` of a destroyed effect was True (effects only: `entity.exists-destroyed-other` for the rest)";
    EXISTS_DESTROYED_OTHER = "entity.exists-destroyed-other", Unknown,
        "nulls.ow U14 (2026-12-09) saw only an effect; pools.ow E5d (2026-12-12) saw the icon of a bot that left not exist while its effect did, so an icon is not like an effect there; whether an icon `Destroy Icon` removed, a beam or another entity still exists is not measured",
        "`Entity Exists` of an icon, beam or other entity a destroy action removed was True, as an effect's is";
    EXISTS_ICON_LEFT = "entity.exists-icon-left", Measured,
        "pools.ow E5d (2026-12-12, game 2.26.0.0): a bot's own rule made a yellow ring (effect) and a skull icon on it; after `Destroy Dummy Bot`, `Entity Exists` read False for the icon (digits 101). The ring's True carries no information: a destroyed effect still exists (U14)",
        "`Entity Exists` of an icon made by a player's own rule, after the player left, was False";
    ENTITY_CAP = "entity.cap", Measured,
        "entities.ow N4 to N6 (2026-12-09): of 200 effects, icons or beam effects created with none of the others alive, 128 existed, and `Last Created Entity` changed 129 times (once at the first refusal, then not); pools.ow E2a (2026-12-12, game 2.26.0.0): 100 effects, 100 icons and 100 beams gave new ids 100, 28, 0 and a count of 128, so the three kinds share the 128; E3c: a creation at the cap left `Last Created Entity` Null",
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
        "Players Within Radius is documented as the players within the radius of a position, optionally of a team (workshop.codes wiki); a player exactly at the radius does not count (geometry.ow G5, 2026-12-09: the distance taken as the radius left the host out, 0.01 more took them in); a dead player counts (G6); within float noise of the radius and a negative radius are not checked; the order of the result is not documented either, and the simulator gives player (slot) order without recording it (it decides `First Of` and indexing, unmeasured)",
        "`Players Within Radius` without a line-of-sight check met a player near the radius but not at it (within 0.1% of the larger, at least 0.001; counted only if strictly inside) had a negative radius (nobody), or met a radius or distance that is not a number";
    RULE_SIZE = "limit.rule-size", Derived,
        "Script Diagnostics' size of the largest rule, in KB: verify.ow 78, outline.ow 72, compressed.ow 101 (refused) and 43, promo-o9 95 (loaded), and the probes verify/rulesize/k-*.ow read 2026-12-12 (evidence/sitting-2026-12-12/pastes/rulesize/READINGS.tsv: acts 13 and 27, vals 35 and 75, lits 32 and 70, strs 39 and 82, strl 39 and 83, deep 39 and 83, cmt 40 and 86, dact 42 and 89, refp 63, refused: refg a and b, refp b); widths.ow and debug.ow loaded. Points in `rule_size::POINTS` and `PROBES`; fitted by non-negative least squares on relative error (evidence/rsize-2026-12-12/fit4.py), within 2% of each reading",
        "a rule's size in the game's measure was estimated per kind: 30 bytes per number literal, 37 per global read, 31 per player variable read, 34 per bare name, 16 per value call, 23 per enum literal, 13 per string and 1 per character, 1 per comment character, 10 per action or condition; it warned at 1.03 times that reaching 98 KB (W0503); provisional (no reading isolates a bare name; global reads rest on large rules and refused probes; the game's unit, 1000 or 1024 bytes, is not known)";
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
    /// 1 assumed (...)`, or `None` when nothing is relied on.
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
        Some(format!("rests on {}", parts.join("; ")))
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
        "not wait for it.",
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
/// equal in game: within 0.1% of the larger (the game's tolerance is
/// larger than 1e-5 relative, check A16; its size is pending, X9).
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
    fn near_equal_is_the_band_around_but_not_at_equality() {
        assert!(near_equal(1.0, 1.00001));
        assert!(near_equal(1000.0, 1000.5));
        assert!(!near_equal(1.0, 1.0));
        assert!(!near_equal(1.0, 1.01));
        assert!(!near_equal(0.0, 0.01));
    }
}
