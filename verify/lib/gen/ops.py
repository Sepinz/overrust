"""Sequence JSON (design 3.1): canonical form, hash, and back.

    {"schema": 1, "seed": 4127, "layer": "game|lib", "target": "sim|game",
     "kind": "regression|probe", "params_touched": [...],
     "players": ["host", "b1"], "vars": {"h0": "effect"},
     "pools": {"P0": {"kind": "effect", "max": 6}},
     "ops": [{"op": "Create", "kind": "effect", "var": "h0", ...}, ...]}

Canonical JSON: sorted keys, separators (",", ":"); its sha256 names the
sequence and the files emitted from it.
"""

from __future__ import annotations

import dataclasses
import hashlib
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from refmodel import libspec, pools  # noqa: E402

OP_TYPES = {c.__name__: c for c in pools.GAME_OPS + libspec.LIB_OPS}


def op_to_dict(op) -> dict:
    d = {"op": type(op).__name__}
    d.update(dataclasses.asdict(op))
    return d


def op_from_dict(d: dict):
    d = dict(d)
    cls = OP_TYPES[d.pop("op")]
    return cls(**d)


def seq_to_obj(seq: pools.Seq, touched=()) -> dict:
    return {
        "schema": 1,
        "seed": seq.seed,
        "layer": seq.layer,
        "target": seq.target,
        "kind": seq.kind,
        "params_touched": sorted(touched),
        "players": list(seq.players),
        "vars": dict(seq.vars),
        "pools": {n: {"kind": k, "max": m} for n, k, m in seq.pools},
        "ops": [op_to_dict(o) for o in seq.ops],
    }


def canonical(obj: dict) -> str:
    return json.dumps(obj, sort_keys=True, separators=(",", ":"))


def seq_to_json(seq: pools.Seq, touched=()) -> str:
    return canonical(seq_to_obj(seq, touched))


def seq_from_obj(obj: dict) -> pools.Seq:
    if obj.get("schema") != 1:
        raise ValueError("unknown sequence schema")
    return pools.Seq(
        ops=tuple(op_from_dict(d) for d in obj["ops"]),
        players=tuple(obj["players"]),
        vars=tuple(sorted(obj["vars"].items())),
        pools=tuple(sorted((n, v["kind"], v["max"]) for n, v in obj["pools"].items())),
        seed=obj["seed"],
        layer=obj["layer"],
        target=obj["target"],
        kind=obj["kind"],
    )


def seq_from_json(text: str) -> pools.Seq:
    return seq_from_obj(json.loads(text))


def seq_hash(seq: pools.Seq) -> str:
    return hashlib.sha256(seq_to_json(seq).encode()).hexdigest()
