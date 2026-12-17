"""The behavioural contract (design section 1), one entry per row.

Each row: status, statement, evidence. Status words as in the design:
measured, derived, assumed, unknown. An inconclusive reading is unknown.

`T8` is not in the design's table: it is the measured event row the
differential runner needed (a destroyed dummy bot fires Player Left
Match, verify/events.ovr T8, 2026-12-01). `X1`-`X3` name assumptions the
model makes that the table does not list: entities nobody's leave
concerns, Last Created Entity after Create Dummy Bot (the first
differential run showed the simulator applies it), and Entity Exists of
a live entity.

"run N" is a run of the 2026-12-13 sitting (game 2.26.0.0-155905.1, one
host and dummy bots); a run whose control row failed is not cited as
evidence. A row with a letter (C7b, C9b) holds the part of its row that
was not read.
"""

from __future__ import annotations

ROWS: dict[str, tuple[str, str, str]] = {
    "C1": ("measured", "effects, beams and icons share one cap of 128", "pools E2a"),
    "C2": ("measured", "texts have their own cap of 128", "L1; pools E2b"),
    "C3": ("measured", "in-world texts and both progress bars share the text cap", "P1 T2, T4 (run 2); P5-ui S6 (run 9); L2"),
    "C4": ("measured", "text slots are counted per text, not per viewer", "pools E1a, E1c"),
    "C5": ("measured", "a text visible to nobody holds a slot; one visible to all holds one", "pools E1b, E1c"),
    "C6": ("measured", "Entity Count counts effects, beams, icons; Text Count the four text kinds", "L2, L3"),
    "C7": ("measured", "Entity Count updates in the same tick as a destroy of an effect", "pools E3a (effects only)"),
    "C7b": ("assumed", "counts update in the same tick as a destroy of an icon, beam or text", "C7 by analogy; the sitting's pastes read the counts 0.25 s later"),
    "C8": ("measured", "a freed slot of a destroyed effect is usable in the same tick", "pools E3a (effects only)"),
    "C8b": ("measured", "a freed slot of a destroyed icon or beam is usable in the same tick", "P7 B (run 1): icon for icon, beam for beam"),
    "C9": ("measured", "a freed HUD text slot is usable by a HUD text in the same tick", "P1 T5 (run 2)"),
    "C9b": ("assumed", "the same for the other text kinds, and across kinds", "C9 by analogy; not measured"),
    "C10": ("measured", "a refused effect, beam or icon creation sets Last Created Entity to Null", "pools E2a, E3c; N4-N6"),
    "C11": ("measured", "a refused text creation keeps the previous Last Text ID", "L1 (2.25.1); P1 T1-T3 (run 2), P7 D (run 1) on 2.26"),
    "C12": ("measured", "an accepted creation sets LCE / LTI to a non-Null id", "N4-N6, L1, pools E1-E3"),
    "C13": ("unknown", "a new id never equals an id held before", "no reuse seen: P2 (run 3), 300 effect and 300 HUD text cycles, 40 at the cap; P7 B. Bounded, so not a fact"),
    "C14": ("measured", "an effect id or a text id is never == Null or == 0", "U3-U4 (effect and text ids only)"),
    "C14b": ("assumed", "an icon id or a beam id is never == Null or == 0", "C14 by analogy; not measured"),
    "C15": ("measured", "LCE and LTI carry across subroutine calls", "G1a-G1d, G6a-G6b, G8c"),
    "C16": ("measured", "after a wait in which another rule created, LCE and LTI name that rule's creation", "P6 A1 (runs 4, 5)"),
    "C17": ("measured", "Entity Exists of a destroyed effect reads True", "U14; P3 D0 (run 6)"),
    "C18": ("measured", "Entity Exists of a destroyed icon reads False, of a destroyed beam True", "P3 D4 (run 6)"),
    "C19": ("measured", "Entity Exists of an icon whose owner left reads False", "pools E5d; P4 V2 (run 7)"),
    "C19b": ("unknown", "Entity Exists of an effect or beam whose owner left", "E5d's effect digit carries no information"),
    "C20": ("measured", "destroy of Null, of an already destroyed id, of an id the game removed: nothing happens. "
            "The four text destroys refuse a literal Null at import, so a Null reaches them through a variable",
            "P3 D1, D2 (run 6), P6 W4, W5 (runs 4, 5); the refusal: runs 5, 26"),
    "C21": ("measured", "Destroy Effect of an icon, Destroy Icon of an effect, Destroy HUD Text of an in-world text: nothing happens",
            "P3 D3 (run 6)"),
    "C21b": ("assumed", "any other destroy action of the wrong kind does nothing", "C21 by analogy; not measured"),
    "C22": ("measured", "Destroy Effect removes a beam", "P3 D4 (run 6)"),
    "C22b": ("assumed", "Destroy All Effects removes beams", "Workshop documentation"),
    "C23": ("assumed", "more than about 20 creations or destroys in one tick can close the server", "W0654"),
    "C24": ("measured", "a death removes nothing", "pools E5b"),
    "C25": ("measured", "a respawn removes nothing and re-runs no each_player rule", "pools E5c"),
    "C26": ("measured", "a HUD text made by the leaver's own rule goes when it leaves", "N3; P6 W5 (runs 4, 5)"),
    "C27": ("measured", "a text another rule made, visible only to the leaver, stays", "L6; P6 W1 (runs 4, 5), HUD text"),
    "C27b": ("unknown", "the same for an in-world text, a bar or a beam", "none"),
    "C28": ("measured", "an effect and an icon made by the leaver's own rule go", "P4 V1, V2 (run 7); pools E5d, reading (a)"),
    "C29": ("measured", "an effect and an icon another rule made, visible only to the leaver, stay", "P4 V5 (run 7); pools E5d, reading (a)"),
    "C30": ("measured", "a beam, an in-world text and a HUD progress bar made by the leaver's own rule go", "P4 V3, V4 (run 7); P6 W5 (runs 4, 5)"),
    "C30b": ("unknown", "an in-world progress bar made by the leaver's own rule", "none"),
    "C31": ("unknown", "C26-C30 for a human leaving", "bots only"),
    "C32": ("measured", "a left rule cannot read the leaver's player variables: they read 0 (and what it writes is lost)",
            "P4 V6 (run 7), P8 A (run 21), P9 (run 25); dummy bots destroyed by Destroy Dummy Bot only"),
    "C33": ("measured", "in its own left tick the leaver does not exist and equals a stored reference", "P4 V6 (run 7), P7 A (run 1)"),
    "C34": ("measured", "after leaving, Entity Exists(player) is False", "F5e; U14; P7 A (run 1): 0 at +0, +1 and +2 ticks"),
    "C35": ("measured", "a looping player rule stops when its bot leaves", "L5"),
    "T8": ("measured", "destroying a dummy bot fires Player Left Match", "verify/events.ovr T8, 2026-12-01"),
    "X1": ("assumed", "a leave removes nothing the leaver neither made nor alone sees", "not read in general; P4 V0 (run 7), P6 W2, W3 (runs 4, 5): a global in-world text placed on the leaver and a HUD text made last stay"),
    "X2": ("assumed", "Create Dummy Bot sets Last Created Entity to the new bot", "Workshop documentation; found by the differential run"),
    "X3": ("assumed", "Entity Exists of a live entity reads True", "none in a clean row (run 13: effect, icon and beam read True, but its control row failed on the in-world text, which reads False)"),
}

# Rows the model does not implement as a state rule, and why.
OUT_OF_MODEL: dict[str, str] = {
    "C23": "a pacing constraint, enforced by the generator (heavy actions per tick)",
    "C31": "the generator only makes dummy bots leave",
    "C34": "the model reads presence directly; libspec.ReleaseGone relies on it (an owner that left reads not existing)",
    "C35": "generated programs have no looping player rules",
}


def status(row: str) -> str:
    return ROWS[row][0]


def worst_status(rows) -> str:
    """The weakest status among `rows` (unknown < assumed < derived < measured)."""
    order = ["unknown", "assumed", "derived", "measured"]
    found = [order.index(status(r)) for r in rows if r in ROWS]
    return order[min(found)] if found else "measured"
