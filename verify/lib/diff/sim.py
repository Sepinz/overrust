"""Run an emitted program in the simulator and decode its observations.

    overrust simulate PROGRAM --json --scenario bots --seconds N -q

`--scenario bots` is the simulate world in which `create_dummy_bot` adds
a player (the default world ignores it). The simulator runs with its
fixed seed; the run is deterministic.
"""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from diff import emit  # noqa: E402
from refmodel import pools as P  # noqa: E402
from refmodel.obs import Obs, Trace  # noqa: E402

DEFAULT_BINARIES = (
    Path("C:/Projects/OverRust-p3/target/release/overrust.exe"),
    Path(__file__).resolve().parents[3] / "target" / "release" / "overrust.exe",
)


def find_binary(given: str | None = None) -> Path:
    if given:
        return Path(given)
    env = os.environ.get("OVERRUST")
    if env:
        return Path(env)
    for b in DEFAULT_BINARIES:
        if b.exists():
            return b
    raise FileNotFoundError("no overrust binary: build one with `cargo build --release -p overrust-cli`")


@dataclass
class SimResult:
    trace: Trace | None
    finished: bool
    error: str | None
    reliance: list
    raw_obs: list


def decode(seq: P.Seq, values: list) -> list[Obs]:
    lay = emit.layout(seq)
    out, i, cp = [], 0, 0
    labels = [op.label for op in seq.ops if isinstance(op, P.Checkpoint)]

    def take():
        nonlocal i
        v = values[i]
        i += 1
        return int(round(v)) if isinstance(v, (int, float)) else v

    while i < len(values):
        mark = take()
        if mark != emit.MARK + cp:
            raise ValueError(f"checkpoint {cp}: marker {mark}, layout out of step")
        ec, tc = take(), take()
        handles = tuple((h, take()) for h in lay.handles)
        exists = tuple((v, take()) for v in lay.entity_vars)
        pools, pool_len = [], []
        for name in lay.pools:
            n = take()
            entries = tuple((take(), take()) for _ in range(n))
            pools.append((name, entries))
            pool_len.append((name, n))
        nums = [(f"n:{name}", take()) for name in lay.numbers]
        life = [("left_eq", take()), ("left_exists", take()), ("left_fired", take()), ("left_tag", take())]
        life += [(k, x) for k, x in nums if x != emit.NOT_MEASURED]
        out.append(Obs(label=labels[cp] if cp < len(labels) else f"?{cp}", entity_count=ec, text_count=tc,
                       handles=tuple(sorted(handles)), pool_len=tuple(pool_len), pools=tuple(pools),
                       exists=exists, lifecycle=tuple(sorted(life))))
        cp += 1
    return out


def run(seq: P.Seq, binary: Path, workdir: Path | None = None, keep: bool = False) -> SimResult:
    seq = P.lower(seq) if any(not isinstance(op, P.GAME_OPS) for op in seq.ops) else seq
    src = emit.ovr(seq)
    tmp = Path(workdir or tempfile.mkdtemp(prefix="libv-"))
    tmp.mkdir(parents=True, exist_ok=True)
    path = tmp / f"seq-{seq.seed}-{seq.layer}-{seq.kind}.ovr"
    path.write_text(src, encoding="utf-8")
    cmd = [str(binary), "simulate", str(path), "--json", "--scenario", "bots",
           "--seconds", str(emit.seconds(seq)), "-q"]
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=600)
    if not keep:
        try:
            path.unlink()
        except OSError:
            pass
    if p.returncode != 0:
        return SimResult(None, False, p.stderr.strip()[:2000], [], [])
    d = json.loads(p.stdout)
    g = {x["name"]: x["value"] for x in d["globals"]}
    values = []
    b = 0
    while f"obs{b}" in g:
        values += g[f"obs{b}"] or []
        b += 1
    try:
        obs = decode(seq, values)
    except (ValueError, IndexError) as e:
        return SimResult(None, False, f"decode: {e}", d.get("reliance", []), values)
    finished = g.get("stage") == 99 and d.get("stop") is None
    err = None if finished else f"stage {g.get('stage')}, stop {d.get('stop')}"
    return SimResult(Trace(obs=tuple(obs)), finished, err, d.get("reliance", []), values)
