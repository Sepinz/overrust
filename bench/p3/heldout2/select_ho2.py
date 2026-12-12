#!/usr/bin/env python3
"""Select the held-out corpus HO-2 by the rule in PREREG-HO2.md.

  python bench/p3/heldout2/select_ho2.py

HO-2 reuses HO-1's selection code (bench/p3/heldout/select_ho.py). It changes:
- the candidate source: GitHub code search for Workshop text (survey/code-workshop.json);
- the exclusion of every repository that was an HO-1 candidate;
- the evidence and clone folders;
- the manifest name;
- duplicate removal, which also runs against HO-1's programs, counted under the development
  corpus reason.

No program content is printed.
"""
from __future__ import annotations

import hashlib
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "heldout"))
import select_ho as S  # noqa: E402

HO1 = S.EVID
HO1_SURVEY = S.SURVEY
S.EVID = Path("C:/OverRust-durable/evidence/phase3-heldout2")
S.SURVEY = S.EVID / "survey"
S.CACHE = S.EVID / "gh-cache"
S.CLONES = Path("C:/OverRust-durable/heldout2/clones")
S.NAME = "HO-2"


def _name(x) -> str:
    r = x.get("repository") if isinstance(x, dict) else None
    if isinstance(r, dict):
        return r.get("nameWithOwner") or r.get("full_name") or ""
    return (x.get("repo") or x.get("fullName") or x.get("full_name") or "") if isinstance(x, dict) else ""


def ho1_candidates() -> set[str]:
    out = {_name(x) for x in json.loads((HO1_SURVEY / "code-extension-opy.json").read_text(encoding="utf-8"))}
    rs = json.loads((HO1_SURVEY / "repo-search.json").read_text(encoding="utf-8"))["queries"]
    out |= {_name(x) for v in rs.values() for x in v}
    out.discard("")
    return out


def candidates() -> set[str]:
    rows = json.loads((S.SURVEY / "code-workshop.json").read_text(encoding="utf-8"))["rows"]
    seen = {r["repo"] for r in rows}
    return seen - ho1_candidates()


_dev_texts = S.dev_texts


def dev_texts():
    """The development corpus, plus HO-1's selected programs (HO-2 must not repeat them)."""
    hashes, sets = _dev_texts()
    m = json.loads((HO1 / "manifest.json").read_text(encoding="utf-8"))
    clones = Path("C:/OverRust-durable/heldout/clones")
    for p in m["programs"]:
        f = clones / p["repo"].replace("/", "__") / p["path"]
        t = f.read_text(encoding="utf-8", errors="replace")
        h, s = S.text_key(t)
        hashes.add(h)
        sets.append(s)
    return hashes, sets


S.candidates = candidates
S.dev_texts = dev_texts

if __name__ == "__main__":
    S.EVID.mkdir(parents=True, exist_ok=True)
    rc = S.main()
    mp = S.EVID / "manifest.json"
    print("HO-2 manifest sha256:", hashlib.sha256(mp.read_bytes()).hexdigest())
    sys.exit(rc)
