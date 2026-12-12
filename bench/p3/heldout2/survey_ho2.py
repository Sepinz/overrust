"""HO-2 feasibility survey: repository names only (no file contents), from GitHub code search
for Workshop-text files. Writes OUT/code-workshop.json. Usage: python -I survey_ho2.py OUT_DIR"""
import json
import subprocess
import sys
import time
from pathlib import Path

OUT = Path(sys.argv[1])
QUERIES = ['"Ongoing - Global" extension:txt', '"Ongoing - Each Player" extension:txt',
           '"Ongoing - Global" extension:ow', '"Ongoing - Each Player" extension:ow',
           '"Ongoing - Global" extension:workshop', '"Ongoing - Global" extension:owc',
           '"Ongoing - Global" extension:md', '"Ongoing - Global"']
RANGES = ["<1000", "1000..4000", "4000..10000", "10000..30000", "30000..100000", ">100000"]


def page(q: str, n: int) -> dict:
    for attempt in range(8):
        p = subprocess.run(["gh", "api", "-X", "GET", "search/code", "-f", f"q={q}", "-f", "per_page=100",
                            "-f", f"page={n}"], capture_output=True, text=True, encoding="utf-8")
        if p.returncode == 0:
            return json.loads(p.stdout)
        time.sleep(15 * (attempt + 1))
    raise RuntimeError(p.stderr[:300])


rows, totals = [], {}
for q in QUERIES:
    for r in RANGES:
        full = f"{q} size:{r}"
        n, seen = 1, 0
        while True:
            d = page(full, n)
            totals[full] = d["total_count"]
            items = d.get("items", [])
            for it in items:
                rows.append({"query": full, "repo": it["repository"]["full_name"], "path": it["path"],
                             "fork": it["repository"].get("fork")})
            seen += len(items)
            time.sleep(7)
            if not items or seen >= min(d["total_count"], 1000) or n >= 10:
                break
            n += 1
        print(full, totals[full], seen, flush=True)
OUT.mkdir(parents=True, exist_ok=True)
(OUT / "code-workshop.json").write_text(json.dumps({"queries": QUERIES, "ranges": RANGES, "totals": totals,
                                                    "rows": rows}, indent=1), encoding="utf-8")
print("repos", len({r["repo"] for r in rows}))
