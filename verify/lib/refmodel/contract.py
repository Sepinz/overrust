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
"""

from __future__ import annotations

ROWS: dict[str, tuple[str, str, str]] = {
    "C1": ("measured", "effects, beams and icons share one cap of 128", "pools E2a"),
    "C2": ("measured", "texts have their own cap of 128", "L1; pools E2b"),
    "C3": ("derived", "in-world texts and both progress bars share the text cap", "L2; finding 5"),
    "C4": ("measured", "text slots are counted per text, not per viewer", "pools E1a, E1c"),
    "C5": ("measured", "a text visible to nobody holds a slot; one visible to all holds one", "pools E1b, E1c"),
    "C6": ("measured", "Entity Count counts effects, beams, icons; Text Count the four text kinds", "L2, L3"),
    "C7": ("measured", "Entity Count updates in the same tick as a destroy of an effect", "pools E3a (effects only)"),
    "C7b": ("assumed", "counts update in the same tick as a destroy of an icon, beam or text", "C7 by analogy; not measured"),
    "C8": ("measured", "a freed slot of a destroyed effect is usable in the same tick", "pools E3a (effects only)"),
    "C8b": ("assumed", "a freed slot of a destroyed icon or beam is usable in the same tick", "C8 by analogy; not measured"),
    "C9": ("assumed", "a freed text slot is usable in the same tick", "none"),
    "C10": ("measured", "a refused effect, beam or icon creation sets Last Created Entity to Null", "pools E2a, E3c; N4-N6"),
    "C11": ("measured", "a refused text creation keeps the previous Last Text ID (2.25.1, one run)", "L1; finding 1"),
    "C12": ("measured", "an accepted creation sets LCE / LTI to a non-Null id", "N4-N6, L1, pools E1-E3"),
    "C13": ("unknown", "a new id never equals an id held before", "finding 2"),
    "C14": ("measured", "an effect id or a text id is never == Null or == 0", "U3-U4 (effect and text ids only)"),
    "C14b": ("assumed", "an icon id or a beam id is never == Null or == 0", "C14 by analogy; not measured"),
    "C15": ("measured", "LCE and LTI carry across subroutine calls", "G1a-G1d, G6a-G6b, G8c"),
    "C16": ("unknown", "LCE/LTI after a wait when another rule created meanwhile", "none"),
    "C17": ("measured", "Entity Exists of a destroyed effect reads True", "U14"),
    "C18": ("unknown", "Entity Exists of a destroyed icon or beam", "none"),
    "C19": ("measured", "Entity Exists of an icon whose owner left reads False", "pools E5d"),
    "C20": ("unknown", "destroy of Null, of an already destroyed id", "none"),
    "C21": ("unknown", "a destroy action of the wrong kind", "none"),
    "C22": ("assumed", "Destroy Effect (and Destroy All Effects) removes beams", "Workshop documentation"),
    "C23": ("assumed", "more than about 20 creations or destroys in one tick can close the server", "W0654"),
    "C24": ("measured", "a death removes nothing", "pools E5b"),
    "C25": ("measured", "a respawn removes nothing and re-runs no each_player rule", "pools E5c"),
    "C26": ("measured", "a HUD text made by the leaver's own rule goes when it leaves", "N3"),
    "C27": ("measured", "a text another rule made, visible only to the leaver, stays", "L6"),
    "C28": ("derived", "an effect and an icon made by the leaver's own rule go", "pools E5d count, reading (a)"),
    "C29": ("derived", "an effect another rule made, visible only to the leaver, stays", "pools E5d count, reading (a)"),
    "C30": ("unknown", "beams, in-world texts and bars made by the leaver's own rule", "none"),
    "C31": ("unknown", "C26-C30 for a human leaving", "bots only"),
    "C32": ("unknown", "a left rule reads the leaver's player variables", "none"),
    "C33": ("unknown", "the leaver in its own left tick: exists, equals a stored reference", "none"),
    "C34": ("measured", "a tick after leaving, Entity Exists(player) is False", "F5e; U14"),
    "C35": ("measured", "a looping player rule stops when its bot leaves", "L5"),
    "T8": ("measured", "destroying a dummy bot fires Player Left Match", "verify/events.ovr T8, 2026-12-01"),
    "X1": ("assumed", "a leave removes nothing the leaver neither made nor alone sees", "none (E5d, L6 cover the other cases)"),
    "X2": ("assumed", "Create Dummy Bot sets Last Created Entity to the new bot", "Workshop documentation; found by the differential run"),
    "X3": ("assumed", "Entity Exists of a live entity reads True", "none in isolation (E5d's global effect read 1)"),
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
