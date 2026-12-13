"""Mutants of the real libraries: std::entity (crates/overrust-compiler/std/entity.ovr) and,
with `--lib ui`, std::ui (std/ui.ovr, phase3/lib-ui).

Each mutant is a list of (old, new) text replacements, each of which must
occur exactly once in the file. They are applied to a scratch checkout of
phase3/lib-entity only (std is compiled into the binary), never committed
there:

    python -I verify/lib/gen/lib_mutants.py --checkout SCRATCH --out DIR [--only NAME ...]

builds one binary per mutant, DIR/<name>.exe, restoring the file after
each build (a binary equal to the pristine build or an earlier mutant is
refused). diff/librun.py --mutant-bins DIR then runs every
mutant on the same sequences; a mutant is killed by an oracle that
passes on the unmutated build and fails (or finds more) on the mutant.
"""

from __future__ import annotations

import argparse
import hashlib
import shutil
import subprocess
import sys
from pathlib import Path

LIB = Path("crates/overrust-compiler/std/entity.ovr")
CARGO = r"C:\Users\jackn\.cargo\bin\cargo.exe"

RELEASE_GONE = """            if self.owners[j] != null && !entity_exists(self.owners[j]) {
                H::destroy_id(self.ids[j]);"""
RELEASE = """            if self.owners[j] == owner {
                H::destroy_id(self.ids[j]);"""

MUTANTS = {
    # release forgets its entries without destroying them.
    "release_no_destroy": [(RELEASE, "            if self.owners[j] == owner {")],
    # release_gone destroys with Destroy Effect only: icons and texts stay.
    "release_gone_misses_icons": [(RELEASE_GONE, RELEASE_GONE.replace("H::destroy_id(", "destroy_effect("))],
    # release_gone destroys effects and icons, not texts.
    "release_gone_misses_texts": [(RELEASE_GONE, RELEASE_GONE.replace(
        "H::destroy_id(self.ids[j]);", "destroy_effect(self.ids[j]);\n                destroy_icon(self.ids[j]);"))],
    # keep never checks the pool's limit.
    "keep_skips_budget": [("} else if self.owners.len() >= max {", "} else if false {")],
    # recycle_oldest destroys the newest entry.
    "recycle_newest": [("""            H::destroy_id(self.ids[0]);
            self.ids.remove_at(0);
            self.owners.remove_at(0);""", """            let last = self.owners.len() - 1;
            H::destroy_id(self.ids[last]);
            self.ids.remove_at(last);
            self.owners.remove_at(last);""")],
    # entities_free / entities_fit ignore the shared count of effects, beams and icons.
    "entities_free_ignores_shared": [("ENTITY_CAP - reserve - entity_count()", "ENTITY_CAP - reserve"),
                                     ("entity_count() + n <= ENTITY_CAP - reserve", "n <= ENTITY_CAP - reserve")],
    # texts_free / texts_fit forget the reserve.
    "texts_free_forgets_reserve": [("TEXT_CAP - reserve - text_count()", "TEXT_CAP - text_count()"),
                                   ("text_count() + n <= TEXT_CAP - reserve", "text_count() + n <= TEXT_CAP")],
    # clear destroys but leaves the pool's length unchanged.
    "clear_keeps_length": [("""        self.ids = [];
        self.owners = [];
    }""", "    }")],
    # drop destroys nothing.
    "drop_no_destroy": [("""pub fn drop<H: Handle>(h: H) {
    H::destroy_id(h.raw());
}""", """pub fn drop<H: Handle>(h: H) {
}""")],
    # Extras beyond the coordinator's list.
    # keep stores a none handle (a creation the game refused).
    "keep_keeps_none": [("if h.is_none() {} else if", "if false {} else if")],
    # Fx::destroy destroys but does not forget the id.
    # The throttle at its boundaries (task 4): each moves one threshold by
    # one comparison; is_calm and update as written in the docs.
    "throttle_over_strict": [("        if l >= over {", "        if l > over {")],
    "throttle_calm_inclusive": [("} else if l < busy - gap {", "} else if l <= busy - gap {")],
    "throttle_busy_strict": [("} else if l >= busy && self.level == 0 {", "} else if l > busy && self.level == 0 {")],
    "throttle_back_inclusive": [("} else if l < over - gap && self.level == 2 {",
                                 "} else if l <= over - gap && self.level == 2 {")],
    "is_calm_loose": [("    pub fn is_calm(&self) -> Bool {\n        self.level == 0",
                       "    pub fn is_calm(&self) -> Bool {\n        self.level <= 1")],
    "update_ignores_load": [("self.observe(server_load_average(), busy, over, gap);",
                             "self.observe(0, busy, over, gap);")],
    "fx_destroy_keeps_id": [("""    fn destroy(&mut self) {
        destroy_effect(self.id);
        self.id = null;
    }""", """    fn destroy(&mut self) {
        destroy_effect(self.id);
    }""")],
}


# The fix round, lib-entity 0fb6ad6: the pool, budget and throttle-order
# mutants carry over unchanged; drop is discard, the handles skip a none
# destroy, the levels are named, and texts are made through checked_text.
_CARRY = ("release_no_destroy", "release_gone_misses_icons", "release_gone_misses_texts", "keep_skips_budget",
          "recycle_newest", "entities_free_ignores_shared", "texts_free_forgets_reserve", "clear_keeps_length",
          "keep_keeps_none", "throttle_over_strict", "throttle_calm_inclusive", "update_ignores_load")
MUTANTS_FIX = {name: MUTANTS[name] for name in _CARRY}
MUTANTS_FIX.update({
    "throttle_busy_strict": [("} else if l >= busy && self.level == CALM {", "} else if l > busy && self.level == CALM {")],
    "throttle_back_inclusive": [("} else if l < over - gap && self.level == OVERLOADED {",
                                 "} else if l <= over - gap && self.level == OVERLOADED {")],
    "is_calm_loose": [("    pub fn is_calm(&self) -> Bool {\n        self.level == CALM",
                       "    pub fn is_calm(&self) -> Bool {\n        self.level <= BUSY")],
    "fx_destroy_keeps_id": [("""            destroy_effect(self.id);
            self.id = null;""", """            destroy_effect(self.id);""")],
    # discard destroys nothing (it still returns none).
    "discard_no_destroy": [("""    if !h.is_none() {
        H::destroy_id(h.raw());
    }
    H::none()""", """    H::none()""")],
    # discard returns the handle it was given, not none.
    "discard_keeps_handle": [("""        H::destroy_id(h.raw());
    }
    H::none()""", """        H::destroy_id(h.raw());
    }
    h""")],
    # holds ignores the owner (E1's aura gate in the example).
    "holds_always": [("        self.owners.contains(owner)", "        true")],
    # The coordinator's: checked_text names Last Text ID without the count-rise check.
    "checked_text_no_rise_check": [("        if text_count() == before + 1 {", "        if true {")],
    # checked_text accepts any rise (two texts would be named as one).
    "checked_text_any_rise": [("        if text_count() == before + 1 {", "        if text_count() > before {")],
    # checked_text runs the creation at the cap too (expected equivalent in
    # the simulator: a refused creation does not raise the count).
    "checked_text_no_cap_gate": [("    if before < TEXT_CAP {", "    if true {")],
    # Hud::create reads Last Text ID itself, the 435897f adopt() behind create.
    "hud_create_unchecked": [("        Hud { id: checked_text(make) }", "        make();\n        Hud { id: last_text_id() }")],
})

sys.path.insert(0, str(Path(__file__).resolve().parent))
from ui_mutants import UI2_MUTANTS, UI_LIB, UI_MUTANTS  # noqa: E402

LIBS = {"entity": (LIB, MUTANTS), "entity@0fb6ad6": (LIB, MUTANTS_FIX), "ui": (UI_LIB, UI_MUTANTS),
        "ui@067ce5c": (UI_LIB, UI2_MUTANTS)}


def apply(text: str, edits) -> str:
    for old, new in edits:
        n = text.count(old)
        if n != 1:
            raise ValueError(f"{old[:50]!r} occurs {n} times")
        text = text.replace(old, new)
    return text


def build(checkout: Path, out: Path, names, pristine: Path | None = None, lib: str = "entity") -> None:
    rel, mutants = LIBS[lib]
    path = checkout / rel
    original = path.read_bytes()
    out.mkdir(parents=True, exist_ok=True)
    seen = {}
    if pristine is not None:
        seen[hashlib.sha256(pristine.read_bytes()).hexdigest()] = "the pristine build"
    try:
        for name in names:
            text = original.decode("utf-8").replace("\r\n", "\n")
            path.write_text(apply(text, mutants[name]), encoding="utf-8", newline="\n")
            r = subprocess.run([CARGO, "build", "--release", "-j", "6", "--bin", "overrust"], cwd=checkout,
                               capture_output=True, text=True)
            if r.returncode != 0:
                print(f"{name}: build failed\n{r.stderr[-2000:]}", flush=True)
                continue
            exe = checkout / "target/release/overrust.exe"
            digest = hashlib.sha256(exe.read_bytes()).hexdigest()
            if digest in seen:
                # Not rebuilt (or another build raced this checkout): never keep it.
                print(f"{name}: SAME BINARY as {seen[digest]}: not kept", flush=True)
                continue
            seen[digest] = name
            shutil.copy2(exe, out / f"{name}.exe")
            print(f"{name}: built {digest[:12]}", flush=True)
    finally:
        path.write_bytes(original)


def main(argv=None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--checkout", required=True, help="a scratch checkout of the library's branch")
    ap.add_argument("--out", required=True)
    ap.add_argument("--only", nargs="*")
    ap.add_argument("--lib", choices=sorted(LIBS), default="entity")
    ap.add_argument("--pristine", help="the unmutated build, so a mutant equal to it is refused")
    a = ap.parse_args(argv)
    build(Path(a.checkout), Path(a.out), a.only or list(LIBS[a.lib][1]), Path(a.pristine) if a.pristine else None,
          a.lib)
    return 0


if __name__ == "__main__":
    sys.exit(main())
