"""Parameters for every fact the model does not take as measured.

Each field below has the design's default (section 2.3) and the status of
its evidence. Per-kind fields are tuples of (kind, value) pairs so that
`Params` stays frozen and hashable; read them with `p.get("field.kind")`.

| field | default | row | status |
|---|---|---|---|
| entity_cap | 128 | C1 | measured |
| text_cap | 128 | C2 | measured |
| bars_share_text_cap | yes | C3 | measured (P1 T4) |
| text_refused_lti | keep | C11 | measured on 2.25.1 (L1) and 2.26 (P1 T1) |
| entity_refused_lce | null | C10 | measured (`keep` exists only for mutants) |
| text_slot_same_tick | yes | C9 | measured for HUD texts (P1 T5); C9b assumed for the others |
| destroy_effect_removes_beam | yes | C22 | measured (P3 D4); C22b, Destroy All Effects, assumed |
| id_reuse | unknown | C13 | unknown (none seen in P2's cycles: bounded evidence) |
| lce_after_wait | global_last | C16 | measured (P6 A1) |
| exists_after_destroy.effect | yes | C17 | measured (U14, P3 D0) |
| exists_after_destroy.icon/.beam | no / yes | C18 | measured (P3 D4) |
| exists_after_leave.icon | no | C19 | measured (E5d) |
| exists_after_leave.effect/.beam | unknown | C19b | unknown (E5d's effect digit carries no information) |
| destroy_null | noop | C20 | measured (P3 D1) |
| destroy_dead | noop | C20 | measured (P3 D2, P6 W4, W5) |
| destroy_wrong_kind | noop | C21 | measured for three pairs (P3 D3); C21b assumed for the others |
| leave_removes_own.hud | yes | C26 | measured (N3) |
| leave_removes_own.effect/.icon | yes | C28 | measured (P4 V1, V2) |
| leave_removes_own.beam/.world/.hud_bar | yes | C30 | measured (P4 V3, V4; P6 W5) |
| leave_removes_own.world_bar | unknown | C30b | unknown |
| leave_removes_viewer_only.hud | no | C27 | measured (L6) |
| leave_removes_viewer_only.effect/.icon | no | C29 | measured (P4 V5) |
| leave_removes_viewer_only.others | unknown | C27b | unknown |
| left_event_on_bot_leave | yes | T8 | measured (events T8) |
| left_rule_reads_leaver | no | C32 | measured (P4 V6, P8, P9) |
| leaver_exists_in_left_tick | no | C33 | measured (P4 V6, P7 A) |
| leaver_equals_stored | yes | C33 | measured (P4 V6, P7 A) |
| burst_limit | None | C23 | assumed (~20); the generator enforces 8 for the game, 20 for the simulator |

`Params.measured()` is the default. `hypotheses(keys)` enumerates the
concrete values of the unknown keys a run touched.
"""

from __future__ import annotations

import itertools
from dataclasses import dataclass, fields, replace

KINDS = ("beam", "effect", "hud", "hud_bar", "icon", "world", "world_bar")


def _per_kind(**given: str) -> tuple[tuple[str, str], ...]:
    return tuple((k, given.get(k, "unknown")) for k in KINDS)


@dataclass(frozen=True)
class Params:
    """See the module docstring for each field's row and evidence status."""

    entity_cap: int = 128
    text_cap: int = 128
    bars_share_text_cap: str = "yes"
    text_refused_lti: str = "keep"
    entity_refused_lce: str = "null"
    text_slot_same_tick: str = "yes"
    destroy_effect_removes_beam: str = "yes"
    id_reuse: str = "unknown"
    lce_after_wait: str = "global_last"
    exists_after_destroy: tuple = _per_kind(effect="yes", icon="no", beam="yes", hud="n/a", hud_bar="n/a", world="n/a", world_bar="n/a")
    exists_after_leave: tuple = _per_kind(icon="no", hud="n/a", hud_bar="n/a", world="n/a", world_bar="n/a")
    destroy_null: str = "noop"
    destroy_dead: str = "noop"
    destroy_wrong_kind: str = "noop"
    leave_removes_own: tuple = _per_kind(hud="yes", effect="yes", icon="yes", beam="yes", world="yes", hud_bar="yes")
    leave_removes_viewer_only: tuple = _per_kind(hud="no", effect="no", icon="no")
    left_event_on_bot_leave: str = "yes"
    left_rule_reads_leaver: str = "no"
    leaver_exists_in_left_tick: str = "no"
    leaver_equals_stored: str = "yes"
    burst_limit: int | None = None

    @staticmethod
    def measured() -> "Params":
        return Params()

    def get(self, key: str):
        """`field` or `field.kind`."""
        name, _, kind = key.partition(".")
        value = getattr(self, name)
        if kind:
            return dict(value)[kind]
        return value

    def with_value(self, key: str, value) -> "Params":
        name, _, kind = key.partition(".")
        if kind:
            pairs = tuple((k, value if k == kind else v) for k, v in getattr(self, name))
            return replace(self, **{name: pairs})
        return replace(self, **{name: value})

    def unknown_keys(self) -> list[str]:
        out = []
        for f in fields(self):
            v = getattr(self, f.name)
            if isinstance(v, tuple):
                out += [f"{f.name}.{k}" for k, x in v if x == "unknown"]
            elif v == "unknown":
                out.append(f.name)
        return out


# The concrete values a hypothesis may give each unknown key.
VALUES: dict[str, tuple[str, ...]] = {
    "bars_share_text_cap": ("yes", "no"),
    "text_refused_lti": ("keep", "null"),
    "text_slot_same_tick": ("yes", "no"),
    "destroy_effect_removes_beam": ("yes", "no"),
    "id_reuse": ("never", "possible"),
    "lce_after_wait": ("global_last", "own_last"),
    "exists_after_destroy": ("yes", "no"),
    "exists_after_leave": ("yes", "no"),
    "destroy_null": ("noop", "fault"),
    "destroy_dead": ("noop", "fault"),
    "destroy_wrong_kind": ("noop", "destroys"),
    "leave_removes_own": ("yes", "no"),
    "leave_removes_viewer_only": ("yes", "no"),
    "left_event_on_bot_leave": ("yes", "no"),
    "left_rule_reads_leaver": ("yes", "no"),
    "leaver_exists_in_left_tick": ("yes", "no"),
    "leaver_equals_stored": ("yes", "no"),
}

# The contract row behind each parameter (for reports).
ROW_OF: dict[str, str] = {
    "entity_cap": "C1", "text_cap": "C2", "bars_share_text_cap": "C3",
    "text_refused_lti": "C11", "entity_refused_lce": "C10", "text_slot_same_tick": "C9",
    "destroy_effect_removes_beam": "C22", "id_reuse": "C13", "lce_after_wait": "C16",
    "exists_after_destroy": "C18", "exists_after_leave": "C19b", "destroy_null": "C20",
    "destroy_dead": "C20", "destroy_wrong_kind": "C21", "leave_removes_own": "C30b",
    "leave_removes_viewer_only": "C27b", "left_event_on_bot_leave": "T8",
    "left_rule_reads_leaver": "C32", "leaver_exists_in_left_tick": "C33",
    "leaver_equals_stored": "C33", "burst_limit": "C23",
}


def values_of(key: str) -> tuple[str, ...]:
    return VALUES[key.partition(".")[0]]


def hypotheses(keys, base: Params | None = None, limit: int = 256) -> list[tuple[dict, Params]]:
    """Every combination of concrete values for `keys` (sorted), on `base`.

    Returns (assignment, params) pairs; at most `limit` (the rest stay unknown)."""
    base = base or Params.measured()
    keys = sorted(k for k in keys if base.get(k) == "unknown")
    out = []
    for combo in itertools.product(*(values_of(k) for k in keys)):
        p = base
        for k, v in zip(keys, combo):
            p = p.with_value(k, v)
        out.append((dict(zip(keys, combo)), p))
        if len(out) >= limit:
            break
    return out
