"""The differential in library mode: the real std::entity against the model.

    python -I verify/lib/diff/librun.py --n 60 --seed 1000 --overrust LIB_ENTITY_BUILD
        [--out report.json] [--mutant-bins DIR] [--lib-checkout DIR]

Each `lib` sequence (regression and probe alternately) is adapted
(diff/libemit.adapt: glue E1/E2 fire with their events, the audit's clear
is E3) and run twice on the same build:

* the **library program** (diff/libemit.ovr), which calls std::entity;
* the **control**, the same sequence lowered by the RFC's reading
  (refmodel/libspec.py) and emitted as game operations (diff/emit.py).

Both are classified against the model (diff/run.classify). A difference
the library program shows and the control does not is the library's
(`library`): a library bug, or a model gap where the library's own
documented contract differs from the RFC's reading. A difference both
show is the simulator's or the model's, classed by its contract rows as
in diff/run.py.

With `--mutant-bins DIR`, every DIR/<name>.exe (gen/lib_mutants.py) runs
the library programs too, and the oracles below run on every build; a
mutant is killed by each oracle that passes on the unmutated build and
fails on the mutant:

* `differential`: the library programs' findings differ from the
  unmutated build's;
* `std-tests`: `overrust test` of the library's own tests
  (crates/overrust-compiler/std/tests/entity.ovr in --lib-checkout);
* `example-probe`: the example mode with E4 on the probe's load and the
  probe of crates/overrust-cli/tests/std_entity.rs;
* `throttle-bounds`: diff/throttle_bounds.ovr, the throttle at each edge
  of its documented thresholds (the library's own tests miss them);
* `p5`, `p7`: the P5 and P7 pastes (pastes/gen.py) in the simulator:
  every control row passes.
"""

from __future__ import annotations

import argparse
import collections
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

from diff import libemit, sim  # noqa: E402
from diff.run import classify  # noqa: E402
from gen.generate import generate  # noqa: E402
from gen.ops import seq_hash  # noqa: E402
from refmodel import pools as P  # noqa: E402

HERE = Path(__file__).resolve().parent.parent


def sequences(n: int, seed: int, lib: str = "entity"):
    for i in range(n):
        yield libemit.adapt(generate(seed + i, "sim", "lib", "regression" if i % 2 == 0 else "probe"), lib)


def _key(f) -> tuple:
    return (f.label, f.field, repr(f.simulator))


def run_lib(seq: P.Seq, binary, lib: str = "entity") -> tuple:
    """(findings, finished, error) of the library program."""
    low = P.lower(seq)
    r = sim.run(low, binary, src=libemit.ovr(seq, lib), seconds=libemit.seconds(seq))
    if r.trace is None:
        return [], False, r.error
    _, _, fs = classify(low, r.trace)
    return fs, r.finished, r.error


def run_control(seq: P.Seq, binary) -> tuple:
    low = P.lower(seq)
    r = sim.run(low, binary)
    if r.trace is None:
        return [], False, r.error
    _, _, fs = classify(low, r.trace)
    return fs, r.finished, r.error


def compare_one(seq: P.Seq, binary, lib_name: str = "entity") -> dict:
    t0 = time.time()
    lib, lib_ok, lib_err = run_lib(seq, binary, lib_name)
    ctl, ctl_ok, ctl_err = run_control(seq, binary)
    ctl_keys = {_key(f) for f in ctl}
    out = {"seed": seq.seed, "kind": seq.kind, "hash": seq_hash(seq)[:12], "ops": len(seq.ops),
           "lib_finished": lib_ok, "lib_error": lib_err, "control_finished": ctl_ok, "control_error": ctl_err,
           "library": [], "shared": [], "control_only": []}
    for f in lib:
        d = {"class": f.cls, "label": f.label, "field": f.field, "model": repr(f.model),
             "simulator": repr(f.simulator), "rows": list(f.rows), "params": list(f.params)}
        (out["shared"] if _key(f) in ctl_keys else out["library"]).append(d)
    lib_keys = {_key(f) for f in lib}
    out["control_only"] = [{"label": f.label, "field": f.field, "simulator": repr(f.simulator)}
                           for f in ctl if _key(f) not in lib_keys]
    out["seconds"] = round(time.time() - t0, 1)
    return out


def signature(seqs, binary, lib: str = "entity") -> tuple:
    """What the library programs show on `binary`: (finished, finding keys) per sequence."""
    sig = []
    for s in seqs:
        fs, ok, _ = run_lib(s, binary, lib)
        sig.append((ok, tuple(sorted(_key(f) for f in fs))))
    return tuple(sig)


# ------------------------------------------------------------ other oracles


def _test(binary, src: str, name: str) -> bool:
    with tempfile.TemporaryDirectory(prefix="libq-") as d:
        p = Path(d) / name
        p.write_text(src, encoding="utf-8", newline="\n")
        r = subprocess.run([str(binary), "test", str(p)], capture_output=True, text=True, timeout=900)
    return r.returncode == 0 and " 0 failed" in r.stdout


def _base(lib: str) -> str:
    """The library's file name: `entity@0fb6ad6` is std::entity's fix round."""
    return lib.split("@")[0]


def oracle_std_tests(binary, checkout: Path, lib: str = "entity") -> bool:
    lib = _base(lib)
    src = (checkout / f"crates/overrust-compiler/std/tests/{lib}.ovr").read_text(encoding="utf-8")
    return _test(binary, src, f"std-{lib}-tests.ovr")


def oracle_example_probe(binary, checkout: Path, lib: str = "entity", edits=()) -> bool:
    lib = _base(lib)
    rs = (checkout / f"crates/overrust-cli/tests/std_{lib}.rs").read_text(encoding="utf-8")
    probe = re.search(r'const PROBE: &str = r#"(.*?)"#;', rs, re.S).group(1)
    example = (checkout / f"examples/{lib}/main.ovr").read_text(encoding="utf-8").replace("\r\n", "\n")
    for old, new in edits:
        if example.count(old) != 1:
            raise ValueError(f"example edit does not apply once: {old[:60]!r}")
        example = example.replace(old, new)
    if lib == "entity":
        example = example.replace("load.update(180, 240, 20);", "load.observe(probe_load, 180, 240, 20);")
    return _test(binary, example + probe, f"std-{lib}-probe.ovr")


# Mutants of the ui example's own rules (lib-ui-3 067ce5c), the library
# unchanged: scored by the example probe of std_ui.rs (`--example-mutants`).
UI_EXAMPLE_MUTANTS = {
    # The Panels rule makes a panel and does not keep it in the pool.
    "example_panel_not_kept": [
        ("                personal.keep(\n                    panel_left_for(", "                let _ = (\n"
         "                    panel_left_for("),
        ("                    ),\n                    p,\n                    PANELS_MAX,\n                );",
         "                    ),\n                );")],
    # U2 does not clear the pool of per-player texts.
    "example_u2_clears_nothing": [("    hud_made = false;\n    personal.clear();\n", "    hud_made = false;\n")],
    # U1 sweeps nothing.
    "example_u1_sweeps_nothing": [("    wait(1);\n    personal.release_gone();\n", "    wait(1);\n")],
}


def example_mutants(binary, checkout: Path) -> dict:
    """Whether the ui example probe passes with each example mutant (False: killed)."""
    return {name: oracle_example_probe(binary, checkout, "ui", edits) for name, edits in UI_EXAMPLE_MUTANTS.items()}


def oracle_throttle_bounds(binary, lib: str = "entity") -> bool:
    """diff/throttle_bounds.ovr: observe, level, is_calm and allows at each edge."""
    return _test(binary, (HERE / "diff" / "throttle_bounds.ovr").read_text(encoding="utf-8"), "throttle-bounds.ovr")


def oracle_checked_text(binary) -> bool:
    """diff/checked_text.ovr (0fb6ad6): `checked_text` and `Hud::create` at
    the cap and when the closure makes no text."""
    return _test(binary, (HERE / "diff" / "checked_text.ovr").read_text(encoding="utf-8"), "checked-text.ovr")


def oracle_update_reads_load(binary, checkout: Path) -> bool:
    """The compiled example reads `Server Load Average` (E4's update). The
    simulator's load is a stand-in, so no run can check this: the text can."""
    with tempfile.TemporaryDirectory(prefix="libq-") as d:
        out = Path(d) / "example.ow"
        r = subprocess.run([str(binary), "compile", str(checkout / "examples/entity/main.ovr"), "-o", str(out)],
                           capture_output=True, text=True, timeout=300)
        return r.returncode == 0 and "Server Load Average" in out.read_text(encoding="utf-8", errors="replace")


def oracle_ui_text(binary) -> bool:
    """diff/ui_text.ovr compiles to diff/ui_text.expected.ow exactly (lib-ui-3 067ce5c): every
    creating function's action, arguments and Text Count check as the docs describe them."""
    with tempfile.TemporaryDirectory(prefix="libq-") as d:
        out = Path(d) / "ui_text.ow"
        r = subprocess.run([str(binary), "compile", str(HERE / "diff" / "ui_text.ovr"), "-o", str(out)],
                           capture_output=True, text=True, timeout=300)
        return r.returncode == 0 and out.read_bytes() == (HERE / "diff" / "ui_text.expected.ow").read_bytes()


def oracle_paste(binary, name: str) -> bool:
    """Whether every control row of lib paste `name` passes in the simulator."""
    sys.path.insert(0, str(HERE))
    from pastes import gen  # noqa: E402
    return gen.simulate_controls(name, binary)


def oracles(binary, checkout: Path | None, lib: str = "entity") -> dict:
    out = {}
    if checkout is not None:
        out["std-tests"] = oracle_std_tests(binary, checkout, lib)
        out["example-probe"] = oracle_example_probe(binary, checkout, lib)
    if _base(lib) == "entity":
        if checkout is not None:
            out["update-reads-load"] = oracle_update_reads_load(binary, checkout)
        out["throttle-bounds"] = oracle_throttle_bounds(binary, lib)
        if lib == "entity":
            out["p5"] = oracle_paste(binary, "p5-entity@435897f")
            out["p7"] = oracle_paste(binary, "p7-entity-facts")
        else:
            out["p5"] = oracle_paste(binary, "p5-entity")
            out["checked-text"] = oracle_checked_text(binary)
    elif lib == "ui":
        out["p5-ui"] = oracle_paste(binary, "p5-ui@2344486")
    else:
        out["ui-text"] = oracle_ui_text(binary)
        out["p5-ui"] = oracle_paste(binary, "p5-ui")
    return out


def mutant_kills(seqs, binary, bins: Path, checkout: Path | None, lib: str = "entity") -> dict:
    base_sig = signature(seqs, binary, lib)
    base_or = oracles(binary, checkout, lib)
    out = {"_unmutated_oracles": base_or}
    for exe in sorted(bins.glob("*.exe")):
        sig = signature(seqs, exe, lib)
        diff_seeds = [s.seed for s, a, b in zip(seqs, sig, base_sig) if a != b]
        mo = oracles(exe, checkout, lib)
        killed_by = (["differential"] if diff_seeds else []) + \
            [k for k, v in mo.items() if base_or.get(k) is True and v is False]
        out[exe.stem] = {"killed_by": killed_by, "differential_seeds": diff_seeds, "oracles": mo}
        print(f"mutant {exe.stem:30} killed by {', '.join(killed_by) or 'NOTHING (survives)'}", flush=True)
    return out


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--n", type=int, default=60)
    ap.add_argument("--seed", type=int, default=1000)
    ap.add_argument("--overrust", help="a lib-entity build (else $OVERRUST)")
    ap.add_argument("--out")
    ap.add_argument("--mutant-bins")
    ap.add_argument("--lib-checkout", help="a checkout of the library's branch, for the std tests and the example probe")
    ap.add_argument("--lib", choices=libemit.LIBS, default="entity",
                    help="entity: lib-entity 435897f; entity@0fb6ad6: its fix round (E1-E3 at 0fb6ad6, text "
                         "handles by create); ui: std::ui lines, U1 and std::ui's budget checks (phase3/lib-ui); "
                         "ui@067ce5c: std::ui on the fix round, E3 and U2 each with its own flag")
    ap.add_argument("--glue-mutant", choices=("u1_sweeps_nothing", "e2_sweeps_nothing", "u2_clears_nothing",
                                              "panel_not_kept"),
                    help="run a mutated glue rule (the library unchanged): it should give library findings")
    ap.add_argument("--example-mutants", action="store_true",
                    help="with --lib ui@067ce5c and --lib-checkout: score the ui example's mutants by its probe")
    a = ap.parse_args(argv)
    if a.glue_mutant == "u1_sweeps_nothing":
        libemit.U1 = libemit.U1.replace("    personal.release_gone();\n", "")
        libemit.U1_UI2 = libemit.U1_UI2.replace("    personal.release_gone();\n", "")
    elif a.glue_mutant == "u2_clears_nothing":
        libemit.U2_UI2 = libemit.U2_UI2.replace("    personal.clear();\n", "")
    elif a.glue_mutant == "panel_not_kept":
        libemit.GLUE_MUTANT = "panel_not_kept"
    elif a.glue_mutant == "e2_sweeps_nothing":
        libemit.E2 = libemit.E2.replace("    trails.release_gone();\n", "")
    binary = sim.find_binary(a.overrust)
    build = sim.identify(binary)
    print(f"binary {build['path']}  sha256 {build['sha256']}", flush=True)
    seqs = list(sequences(a.n, a.seed, a.lib))
    results = []
    for s in seqs:
        r = compare_one(s, binary, a.lib)
        results.append(r)
        print(f"seed {r['seed']:>6} {r['kind']:10} ops {r['ops']:>3} lib {'ok' if r['lib_finished'] else 'FAIL'} "
              f"control {'ok' if r['control_finished'] else 'FAIL'} library {len(r['library']):>3} "
              f"shared {len(r['shared']):>3} control-only {len(r['control_only']):>3}", flush=True)
    by = collections.Counter()
    for r in results:
        by["library"] += len(r["library"])
        for f in r["shared"]:
            by[f"shared:{f['class']}"] += 1
        by["control_only"] += len(r["control_only"])
        by["lib_not_finished"] += not r["lib_finished"]
        by["control_not_finished"] += not r["control_finished"]
    summary = {"sequences": len(results), "agree": sum(1 for r in results if not r["library"] and not r["shared"]),
               "counts": dict(by)}
    report = {"binary": build, "lib": a.lib, "n": a.n, "seed": a.seed, "summary": summary, "results": results}
    print(json.dumps(summary, indent=1), flush=True)
    if a.mutant_bins:
        report["library_mutants"] = mutant_kills(seqs, binary, Path(a.mutant_bins),
                                                 Path(a.lib_checkout) if a.lib_checkout else None, a.lib)
    if a.example_mutants and a.lib_checkout:
        base = oracle_example_probe(binary, Path(a.lib_checkout), "ui")
        report["example_mutants"] = {"_unmutated": base, **example_mutants(binary, Path(a.lib_checkout))}
        print("example mutants (probe passes?):", report["example_mutants"], flush=True)
    if a.out:
        Path(a.out).write_text(json.dumps(report, indent=1, default=repr), encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
