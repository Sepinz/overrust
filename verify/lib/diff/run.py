"""The differential runner: generated sequences through the model and the simulator.

    python -I verify/lib/diff/run.py --n 40 --seed 1000 [--overrust PATH] [--out report.json]
        [--save DIR] [--mutants]

For each sequence: the model runs under every hypothesis of the unknowns
the sequence touches; the hypothesis closest to the simulator's trace is
kept; each remaining difference is classified:

* `measured`  the simulator differs from a field every hypothesis agrees
              on, and every row behind it is measured: a simulator bug
              candidate (report to Session 1 as an evidence note);
* `derived` / `assumed`  the same, behind a weaker row;
* `unknown`   the field depends on an unknown and the simulator matches
              another hypothesis of it: expected, the parameter is listed;
* `unexplained`  no hypothesis gives the simulator's value: triage by hand
              (runner or model bug, or a simulator difference the field
              rows do not name);
* `runner`    the program did not compile, finish or decode.

With `--mutants`, each model mutant (gen/mutants.py) runs too, and is
killed when it agrees with the simulator less well than the model does
on some sequence.
"""

from __future__ import annotations

import argparse
import collections
import json
import os
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from diff import sim  # noqa: E402
from gen import mutants  # noqa: E402
from gen.generate import generate, touched_keys  # noqa: E402
from gen.ops import seq_hash, seq_to_json  # noqa: E402
from refmodel import contract  # noqa: E402
from refmodel import pools as P  # noqa: E402
from refmodel.obs import compare, field_rows, is_unknown  # noqa: E402
from refmodel.params import Params, hypotheses  # noqa: E402

MIX = (("game", "regression"), ("lib", "regression"), ("game", "probe"), ("lib", "probe"))


@dataclass
class Finding:
    cls: str
    label: str
    field: str
    model: object
    simulator: object
    rows: tuple
    params: tuple = ()

    def group(self) -> tuple:
        fam = self.field if self.field.startswith(("entity_count", "text_count", "life:")) else self.field.split(":")[0]
        return (self.cls, fam, self.rows if self.cls != "unknown" else self.params)


@dataclass
class SeqResult:
    seed: int
    layer: str
    kind: str
    hash: str
    ops: int
    checkpoints: int
    hypothesis: dict = field(default_factory=dict)
    compared: int = 0
    skipped: int = 0
    skipped_rows: tuple = ()
    findings: list = field(default_factory=list)
    best_diffs: int = 0
    seconds: float = 0.0


def _value(trace, label, name):
    for o in trace.obs:
        if o.label == label:
            if o.halted:
                return "halted"
            return dict(o.fields()).get(name, "absent")
    return "absent"


def best_hypothesis(seq: P.Seq, trace, base: Params | None = None):
    keys = touched_keys(seq)
    runs = []
    for assign, p in hypotheses(keys, base=base, limit=256):
        t = P.run(seq, p)
        runs.append((assign, t, compare(t, trace)))
    runs.sort(key=lambda r: (len(r[2].diffs), r[2].skipped))
    return runs


def classify(seq: P.Seq, trace) -> tuple[dict, object, list[Finding]]:
    runs = best_hypothesis(seq, trace)
    assign, t, cmp = runs[0]
    obs_rows = {o.label: o.rows for o in t.obs}
    notes = {(o.label, f): r for o in t.obs for f, r in o.notes}
    extra = {(o.label, f): r for o in t.obs for f, r in o.extra}
    findings = []
    for label, name, exp, act in cmp.diffs:
        values = {repr(_value(rt, label, name)) for _, rt, _ in runs} - {repr("halted")}
        if (label, name) in notes:
            rows = set(notes[(label, name)])
        else:
            rows = set(field_rows(name))
            if not name.startswith("life:"):
                rows |= set(obs_rows.get(label, ()))
            rows |= set(extra.get((label, name), ()))
        rows = tuple(sorted(rows))
        if len(values) == 1:
            cls = contract.worst_status(rows)
            if cls == "unknown":
                cls = "unexplained"
            findings.append(Finding(cls, label, name, exp, act, rows))
            continue
        matching = [a for a, rt, _ in runs if _value(rt, label, name) == act]
        if matching:
            varying = sorted(k for k in assign if len({a.get(k) for a, _, _ in runs}) > 1
                             and any(m.get(k) != assign.get(k) for m in matching))
            findings.append(Finding("unknown", label, name, exp, act, rows, tuple(varying)))
        else:
            # No value of any unknown gives the simulator's reading: the
            # field's known rows are what it contradicts.
            cls = contract.worst_status(rows)
            findings.append(Finding("unexplained" if cls == "unknown" else cls, label, name, exp, act, rows))
    return assign, cmp, findings


def sequences(n: int, seed: int):
    for i in range(n):
        layer, kind = MIX[i % len(MIX)]
        yield generate(seed + i, "sim", layer, kind)


def run_one(seq: P.Seq, binary, save: Path | None = None) -> SeqResult:
    t0 = time.time()
    low = P.lower(seq)
    res = SeqResult(seq.seed, seq.layer, seq.kind, seq_hash(seq)[:12], len(low.ops),
                    sum(1 for op in low.ops if isinstance(op, P.Checkpoint)))
    r = sim.run(low, binary)
    if r.trace is None or not r.finished:
        res.findings.append(Finding("runner", "-", "run", "finished", r.error, ()))
    if r.trace is not None:
        assign, cmp, fs = classify(low, r.trace)
        res.hypothesis = assign
        res.compared, res.skipped = cmp.compared, cmp.skipped
        res.skipped_rows = tuple(sorted(cmp.skipped_rows))
        res.findings += fs
        res.best_diffs = len(cmp.diffs)
    res.seconds = round(time.time() - t0, 2)
    if save is not None and res.findings:
        save.mkdir(parents=True, exist_ok=True)
        (save / f"{res.hash}.json").write_text(seq_to_json(seq), encoding="utf-8")
    return res, r


def mutant_kills(seqs_and_traces) -> dict:
    """Model mutant -> the seeds on which it agrees with the simulator less
    well than the unmutated model (empty: the mutant survives)."""
    out = {}
    allm = dict(mutants.MODEL_MUTANTS)
    allm.update(mutants.EXTRA_MODEL_MUTANTS)
    for name, mp in allm.items():
        killed = []
        for seq, trace in seqs_and_traces:
            base = best_hypothesis(seq, trace)[0][2]
            mut = best_hypothesis(seq, trace, base=mp)[0][2]
            if len(mut.diffs) > len(base.diffs):
                killed.append(seq.seed)
        out[name] = killed
    return out


def summarise(results: list[SeqResult]) -> dict:
    groups = collections.OrderedDict()
    for r in results:
        for f in r.findings:
            g = groups.setdefault(f.group(), {"count": 0, "seeds": [], "first": None})
            g["count"] += 1
            if r.seed not in g["seeds"]:
                g["seeds"].append(r.seed)
            if g["first"] is None:
                g["first"] = {"seed": r.seed, "label": f.label, "field": f.field,
                              "model": repr(f.model), "simulator": repr(f.simulator)}
    by_cls = collections.Counter(f.cls for r in results for f in r.findings)
    hyp = collections.Counter()
    for r in results:
        for k, v in r.hypothesis.items():
            hyp[f"{k}={v}"] += 1
    return {
        "sequences": len(results),
        "agree": sum(1 for r in results if not r.findings),
        "compared": sum(r.compared for r in results),
        "skipped": sum(r.skipped for r in results),
        "skipped_rows": sorted({x for r in results for x in r.skipped_rows}),
        "findings_by_class": dict(by_cls),
        "groups": [{"class": k[0], "field": k[1], "rows_or_params": list(k[2]), **v} for k, v in groups.items()],
        "simulator_hypotheses": dict(sorted(hyp.items())),
    }


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--n", type=int, default=20)
    ap.add_argument("--seed", type=int, default=1000)
    ap.add_argument("--overrust", help="the overrust binary (else $OVERRUST; there is no default)")
    ap.add_argument("--out")
    ap.add_argument("--save")
    ap.add_argument("--mutants", action="store_true")
    a = ap.parse_args(argv)
    binary = sim.find_binary(a.overrust)
    build = sim.identify(binary)
    print(f"binary {build['path']}  sha256 {build['sha256']}  git {build['git_describe']}", flush=True)
    results, pairs = [], []
    for seq in sequences(a.n, a.seed):
        res, r = run_one(seq, binary, Path(a.save) if a.save else None)
        results.append(res)
        if r.trace is not None:
            pairs.append((P.lower(seq), r.trace))
        print(f"seed {res.seed:>6} {res.layer:4} {res.kind:10} ops {res.ops:>3} cps {res.checkpoints:>2} "
              f"compared {res.compared:>4} skipped {res.skipped:>3} findings {len(res.findings):>3} "
              f"{','.join(sorted({f.cls for f in res.findings}))}", flush=True)
    report = {"binary": build, "n": a.n, "seed": a.seed, "summary": summarise(results),
              "results": [{**{k: v for k, v in r.__dict__.items() if k != "findings"},
                           "findings": [{**f.__dict__, "model": repr(f.model), "simulator": repr(f.simulator)}
                                        for f in r.findings]} for r in results]}
    if a.mutants:
        report["model_mutants"] = mutant_kills(pairs)
    print(json.dumps(report["summary"], indent=1))
    if a.mutants:
        print(json.dumps(report["model_mutants"], indent=1))
    if a.out:
        Path(a.out).write_text(json.dumps(report, indent=1, default=repr), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
