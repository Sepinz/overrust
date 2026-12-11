#!/usr/bin/env python3
"""Write import check C, `verify/locale/settings-import/c-<lang>.ow`, for the
nine languages whose switch word is not proven to import
(`SWITCH_IMPORTED`). Python 3.10 or later.

Each is that language's import B paste, as the compiler wrote it for the
sitting of 2026-12-09 (evidence `settings-general-2026-12-09`,
`import/out/b-<lang>.txt`; not in the repository), with its three mode
switches given the table's `On`/`Off` word (the one text every setting the
copies showed `On`/`Off` has) and its percentage written `58%`. The
compiler itself refuses to write those switch words there (E0520), so
these are hand-made probes, not compiler output.

  python bench/settings_import_c.py EVIDENCE_IMPORT_DIR [OUT_DIR]

EVIDENCE_IMPORT_DIR is the evidence's `import` folder; OUT_DIR defaults to
`verify/locale/settings-import`.
"""
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
LANGS = ["de-DE", "es-ES", "es-MX", "ja-JP", "pt-BR", "th-TH", "tr-TR", "zh-CN", "zh-TW"]
SWITCHES = {"Kill Cam": "Off", "Skins": "Off", "Team Overlay": "On"}


def main() -> int:
    if len(sys.argv) not in (2, 3):
        print(__doc__)
        return 2
    src = Path(sys.argv[1])
    out = Path(sys.argv[2]) if len(sys.argv) == 3 else REPO / "verify/locale/settings-import"
    out.mkdir(parents=True, exist_ok=True)
    for lang in LANGS:
        table = (REPO / "catalog/locales/settings" / f"{lang}.tsv").read_text(encoding="utf-8")
        rows = [l.split("\t") for l in table.splitlines() if not l.startswith("#")]
        word = {}
        for en in ("On", "Off"):
            ws = {r[3] for r in rows if r[0] == "value" and r[2] == en}
            if len(ws) != 1:
                raise SystemExit(f"{lang}: {en} is not one word: {ws}")
            word[en] = ws.pop()
        keys = {r[2]: r[3] for r in rows if r[0] == "key" and r[1] == "modes/Skirmish"}
        pct = next(r[3] for r in rows if r[:3] == ["word", "-", "percent"])
        lines = []
        for line in (src / "out" / f"b-{lang}.txt").read_text(encoding="utf-8").split("\n"):
            s = line.strip()
            for en, v in SWITCHES.items():
                if s.startswith(keys[en] + ": "):
                    line = line[: line.index(s)] + f"{keys[en]}: {word[v]}"
            if pct != "n%" and s.endswith(pct.replace("n", "58")):
                line = line.replace(pct.replace("n", "58"), "58%")
            lines.append(line)
        text = "\n".join(lines).replace("import check B", "import check C")
        (out / f"c-{lang}.ow").write_text(text, encoding="utf-8", newline="\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
