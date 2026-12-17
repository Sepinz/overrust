"""What the game showed on 2026-12-13 (2.26.0.0-155905.1), per EXPECTED reading.

Source: the sitting's NOTES.md, runs 1 to 9. One host, dummy bots, one run a
paste (P6 two). These are readings, not predictions: EXPECTED.tsv shows them in
its last column and leaves the predicted and simulator columns as they were
before the sitting. `PASS` is the paste's own verdict where its detail line was
covered; `(covered)` marks a value read from part of its glyphs.

P3 was run as `variants/p3-destroys-vars.ow` (sha256 15e847dce00a...): the
committed paste was refused at import for its literal Null in the four text
destroys. The regenerated P3 does the same actions with another variable order.
"""

from __future__ import annotations

COLUMN = "game 2.26.0.0-155905.1, 2026-12-13"

_P1, _P2, _P3, _P4 = "p1-textcap", "p2-ids", "p3-destroys", "p4-leave"
_P5, _P5U, _P6, _P7 = "p5-entity", "p5-ui", "p6-leave-texts", "p7-entity-facts"
_STAMPS = ("damage", "status", "hud", "start", "kill", "join", "leave")

# (paste, row) or (paste, row, reading) -> the game's reading.
GAME: dict[tuple, str] = {
    (_P1, "T0"): "1 (covered)",
    (_P1, "T1", "Text Count after 128 and after one more"): "PASS (covered)",
    (_P1, "T1", "LTI kind of a HUD text at the cap"): "0",
    (_P1, "T2"): "0, 0, 0 (covered)",
    (_P1, "T3"): "127",
    (_P1, "T4", "one text visible to all"): "+1",
    (_P1, "T4", "new ids HUD, bars, in-world; Text Count"): "100, 28, 0; 128",
    (_P1, "T5"): "2; 128",
    (_P2, "I0"): "PASS (covered)",
    (_P2, "I1"): "0, 0, 0",
    (_P2, "I2"): "0 (covered; the verdict is printed for 0 only)",
    (_P2, "I3", "Entity Count through 40 cycles at the cap"): "PASS (covered)",
    (_P2, "I3", "reused ids in 40 cycles at the cap"): "0 (covered)",
    (_P2, "I4"): "0, 0, 0; 0",
    (_P3, "D0", "Entity Count change"): "-1",
    (_P3, "D0", "Entity Exists after Destroy Effect"): "1",
    (_P3, "D1", "stage reached; a live destroy afterwards"): "6; -1",
    (_P3, "D1", "count changes after six destroys of Null"): "0, 0 (covered; verdict noop)",
    (_P3, "D2"): "0, 0",
    (_P3, "D3"): "0, 0, 0",
    (_P3, "D4", "entities made before the destroys"): "2",
    (_P3, "D4", "Destroy Effect of a beam"): "-1",
    (_P3, "D4", "Entity Exists of the destroyed beam"): "1",
    (_P3, "D4", "Entity Exists of the destroyed icon"): "0 (the simulator showed 1)",
    (_P4, "V0"): "7; PASS; -1 (covered)",
    (_P4, "V1-V3"): "1, 1, 1",
    (_P4, "V4", "texts the bot's own rule made"): "2",
    (_P4, "V5, V6"): "2; 1",
    (_P4, "V1"): "-1",
    (_P4, "V2"): "GOES (covered); 0",
    (_P4, "V3"): "-1",
    (_P4, "V4", "text change, own in-world text and bar"): "-2",
    (_P4, "V5"): "0",
    (_P4, "V6", "left rule: tag, exists, == stored"): "0, 0, 1 (rule ran; the simulator showed tag 42)",
    (_P4, "V6", "entity change of Destroy Effect(Event Player.h)"): "0 (rule ran; the simulator showed -1)",
    (_P6, "W0"): "6",
    (_P6, "W1-W3"): "PASS (covered)",
    (_P6, "W4", "the bot's own icon made; a live destroy afterwards"): "PASS (covered)",
    (_P6, "A1", "the other rule created two new ids"): "1",
    (_P6, "W1"): "0",
    (_P6, "W2"): "0 (covered)",
    (_P6, "W3"): "0",
    (_P6, "W4", "entity change of Destroy Icon of the icon the game removed on leave"): "0 (icon on leave -1)",
    (_P6, "A1", "LCE kind after a wait in which another rule created"): "2",
    (_P6, "A1", "LTI kind after a wait in which another rule created"): "2",
    (_P6, "W5", "texts the bot's own rule made"): "3",
    (_P6, "W6", "the re-evaluated text made"): "1",
    (_P6, "W5", "text change on the leave, three texts made in the bot's own rule"): "-3",
    (_P6, "W5", "text change of Destroy HUD / In-World / Progress Bar Text of the removed ids; ids reused"): "0, 0",
    (_P6, "W6", "text change at a bot's join and leave, a text visible to all_players() re-evaluated"): "0, 0",
    (_P6, "W7", "the three filtered, re-evaluated texts made"): "PASS (covered)",
    (_P6, "W7", "on screen: ALWAYS shown, NEVER not shown (controls)"): "ALWAYS yes, NEVER no",
    (_P6, "W7", "on screen: LATE, whose filter the host passes only after it was made"): "shown: visible_to is re-evaluated",
    (_P6, "I", "three bots joined; one text per player made"): "PASS",
    (_P6, "I", "on screen: the 'P6 I:' texts, one per player, evaluate_once(p) in a re-evaluated text"):
        "ANA, ANA, ANA, CHOCOMINT: host against bots only (the three bots share a name)",
    (_P5, "S1"): "21, 1",
    (_P5, "S2"): "PASS (covered)",
    (_P5, "S3"): "21, 1, 1",
    (_P5, "S4"): "42, 1",
    (_P5, "S5", "E2: pools after the leave"): "21",
    (_P5, "S6", "entities_free + count, texts_free + reserve + count, fit"): "128, 128, 1",
    (_P5, "S6", "Hud::create: names its text, none when the closure made none, destroy frees it"): "1, 1, 1",
    (_P5, "S7"): "0; 1, 0",
    (_P5, "S8", "E4 level"): "0",
    (_P5, "S5", "entities unaccounted after E2's sweep of the leaver (its own aura)"): "0",
    (_P5, "S8", "Server Load Average at the end, and the level"): "not read (covered), level 0",
    (_P7, "A", "the bot joined; the left rule fired"): "1, 1",
    (_P7, "A", "Entity Exists(Event Player) in the left rule at +0, +1, +2 ticks"): "0 / 0 / 0",
    (_P7, "A", "Event Player == stored reference at +0, +1, +2 ticks"): "1 / 1 / 1 (covered)",
    (_P7, "B", "the entity pool at 128 before each"): "128, 128",
    (_P7, "B", "icon created at 128 in the destroy's tick: kind, count"): "2, 128",
    (_P7, "B", "beam created at 128 in the destroy's tick: kind, count"): "2, 128 (covered)",
    (_P7, "D", "Pool<Hud> kept 128"): "128",
    (_P7, "D", "Hud::adopt after a refused text: kind, Text Count"): "0, 128",
    (_P7, "D", "Text Count after that handle's destroy"): "127",
    (_P7, "E", "every other rule fired (mask of 9)"):
        "1, 495: FAILED (Received Healing never ran: the heal had no healer)",
    (_P7, "E", "stamp after heal"): "1, INCONCLUSIVE: its rule never ran",
    **{(_P7, "E", f"stamp after {s}"): "1" for s in _STAMPS},
    (_P7, "E", "stamp after damage"): "1, DOUBTFUL: a damage rule ran, but a Damage with no damager raised no event on 2026-11-28",
    (_P7, "C", "60 samples of Server Load Average"): "60",
    (_P7, "C", "the samples, s1-s60"):
        "0 45 65 21 6 8 8 7 7 5 5 4 8 8 5 5 5 8 7 4 4 4 8 8 4 4 4 17 19 7 6 7 10 9 6 6 6 10 10 6 "
        "6 7 10 10 6 7 8 10 9 7 6 6 10 7 6 6 8 9 6 7 (s47-s49, s57-s58 less certain)",
    (_P5U, "S1"): "2, 1 (covered)",
    (_P5U, "S2"): "PASS (covered)",
    (_P5U, "S3", "U1: panels back to S1's; accounted"): "1, 1",
    (_P5U, "S4"): "128, 1",
    (_P5U, "S5"): "0, 0, 0; 1, 1",
    (_P5U, "S6", "at 127 right() makes a text; count"): "1, 128",
    (_P5U, "S6", "at 128 every creating function gives none (mask)"): "255",
    (_P5U, "S6", "Text Count after the refusals, and after destroying a none handle"): "128, 128",
    (_P5U, "S3", "texts gone in the leave's tick (the leaver's own panel, made by a global rule)"): "0",
}


def game_for(paste: str, row: str, reading: str) -> str:
    """The game's reading of one EXPECTED row."""
    return GAME.get((paste, row, reading)) or GAME[(paste, row)]
