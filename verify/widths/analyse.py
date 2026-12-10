"""Reads character widths off screenshots of verify/widths.ow (Phase II D4).

    python verify/widths/analyse.py SHOT.png [SHOT.png ...] [--out DIR]

Each screenshot shows one page: two columns (Left and Right HUD) of
magenta rows `| ` + a character repeated + ` |` against the sky. For each
row the distance from the left edge of the first bar to the right edge of
the last bar is measured to a fraction of a pixel; the row's character
width is that distance less the page's baseline row `|  |`, divided by the
repeats. The page is named by its marker row (as many bars as the page
number), so the screenshots may come in any order.

Widths are written in units of 1/512 of the text font's em space (U+2003),
the unit of OverPy's width functions, to DIR/widths.tsv (text font) and
DIR/report.json (every page, both columns, the size checks and anything
that did not read). Nothing is guessed: a column whose row count does not
match the layout is reported and left out.
"""
import argparse
import json
import pathlib
import statistics
import sys

import numpy as np
from PIL import Image

HERE = pathlib.Path(__file__).resolve().parent
ALPHA_ON = 0.35  # a pixel at least this magenta belongs to a row
EDGE = 0.5  # an edge is where the coverage crosses one half


def magenta(img):
    """Coverage of the magenta text per pixel, 0 to 1, against the band's sky."""
    a = np.asarray(img.convert("RGB"), dtype=np.float64)
    r, g, b = a[..., 0], a[..., 1], a[..., 2]
    # Magenta has red and blue high and green low; skies have green at or
    # above red. Use min(R, B) - G, scaled against the sky's own value.
    return np.minimum(r, b) - g


def bands(mask_rows, gap=2):
    """Runs of rows (start, end) that hold magenta, joining gaps of `gap` rows."""
    out = []
    start = None
    last = None
    for y, on in enumerate(mask_rows):
        if on:
            if start is None:
                start = y
            elif y - last > gap + 1:
                out.append((start, last + 1))
                start = y
            last = y
    if start is not None:
        out.append((start, last + 1))
    return out


def clusters(profile, gap=1):
    """Runs of columns over ALPHA_ON in a coverage profile."""
    xs = np.flatnonzero(profile >= ALPHA_ON)
    if xs.size == 0:
        return []
    out = []
    s = p = xs[0]
    for x in xs[1:]:
        if x - p > gap + 1:
            out.append((s, p + 1))
            s = x
        p = x
    out.append((s, p + 1))
    return out


def crossing(profile, x_in, step):
    """Sub-pixel position where coverage falls below EDGE, walking from x_in by step."""
    x = x_in
    while 0 <= x + step < profile.size and profile[x + step] >= EDGE:
        x += step
    nxt = x + step
    if not 0 <= nxt < profile.size:
        return float(x) + (0.5 if step > 0 else -0.5)
    hi, lo = profile[x], profile[nxt]
    frac = (hi - EDGE) / (hi - lo) if hi != lo else 0.5
    # Pixel centres are at x + 0.5.
    return x + 0.5 + step * frac


def read_column(cov):
    """Every row of one column: (cluster count, extent in pixels) per band."""
    rows = []
    on_rows = (cov >= ALPHA_ON).any(axis=1)
    for y0, y1 in bands(on_rows):
        if y1 - y0 < 4:  # specks, not text
            continue
        prof = cov[y0:y1].max(axis=0)
        cl = clusters(prof)
        if not cl:
            continue
        left = crossing(prof, cl[0][0], -1)
        right = crossing(prof, cl[-1][1] - 1, +1)
        rows.append({"y": [int(y0), int(y1)], "clusters": len(cl), "extent": right - left})
    return rows


def coverage(img):
    raw = magenta(img)
    # The sky's own min(R, B) - G is negative or small; full magenta is 255.
    sky = np.percentile(raw, 50)
    return np.clip((raw - sky) / (255.0 - sky), 0.0, 1.0)


def read_page(path, layout):
    img = Image.open(path)
    cov = coverage(img)
    w = cov.shape[1]
    halves = [cov[:, : w // 2], cov[:, w // 2:]]
    cols = [read_column(h) for h in halves]
    problems = []
    markers = [c[0]["clusters"] if c else 0 for c in cols]
    if markers[0] != markers[1] or not 1 <= markers[0] <= len(layout["pages"]):
        return None, [f"{path}: page markers read {markers}, not one page number"]
    page = layout["pages"][markers[0] - 1]
    readings = {}
    for side, (rows, chars) in enumerate(zip(cols, page["columns"])):
        expect = 2 + len(chars)
        if len(rows) != expect:
            problems.append(f"{path}: page {page['page']} column {side + 1}: "
                            f"{len(rows)} rows read, {expect} expected; column left out")
            continue
        base = rows[1]["extent"]
        for ch, row in zip(chars, rows[2:]):
            readings[ch] = (row["extent"] - base) / page["repeats"]
    return {"page": page["page"], "field": page["field"], "image": str(path),
            "size": [int(img.width), int(img.height)], "px": readings}, problems


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("shots", nargs="+")
    ap.add_argument("--out", default=str(HERE / "observed"))
    ap.add_argument("--layout", default=str(HERE / "layout.json"))
    args = ap.parse_args(argv)
    layout = json.loads(pathlib.Path(args.layout).read_text(encoding="utf-8"))
    pages, problems = [], []
    for s in args.shots:
        p, probs = read_page(s, layout)
        problems += probs
        if p:
            pages.append(p)
    sizes = {tuple(p["size"]) for p in pages}
    if len(sizes) > 1:
        problems.append(f"screenshots of different sizes {sorted(sizes)}: widths are in pixels per shot")
    by_field = {}
    for p in pages:
        for ch, px in p["px"].items():
            by_field.setdefault(p["field"], {}).setdefault(ch, []).append(px)
    text = {ch: statistics.mean(v) for ch, v in by_field.get("text", {}).items()}
    em = text.get("U+2003")
    report = {"pages": sorted(p["page"] for p in pages), "problems": problems, "em_px": em}
    want = {c for pg in layout["pages"] if pg["field"] == "text" for col in pg["columns"] for c in col}
    report["missing"] = sorted(want - set(text))
    out = pathlib.Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    if em:
        units = {ch: px * 512.0 / em for ch, px in text.items()}
        report["units"] = units
        # Whether the larger fonts scale every width alike.
        for field in ("subheader", "header"):
            ratios = [statistics.mean(v) / text[ch] for ch, v in by_field.get(field, {}).items()
                      if ch in text and text[ch] > em / 32]
            if ratios:
                m = statistics.mean(ratios)
                report[f"{field}_scale"] = {"mean": m, "min": min(ratios), "max": max(ratios),
                                            "spread_pct": 100 * (max(ratios) - min(ratios)) / m}
        lines = ["# char\tunits (1/512 em of the HUD text font)\tpixels"]
        for ch in sorted(units, key=lambda c: int(c[2:], 16)):
            lines.append(f"{ch}\t{units[ch]:.1f}\t{text[ch]:.3f}")
        (out / "widths.tsv").write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    else:
        problems.append("no em space (U+2003) read on a text page: no units")
    (out / "report.json").write_text(json.dumps(report, indent=1) + "\n", encoding="utf-8", newline="\n")
    print(f"pages read: {report['pages']}; characters: {len(text)} of {len(want)}")
    for p in problems:
        print("PROBLEM", p)
    for f in ("subheader", "header"):
        if f"{f}_scale" in report:
            s = report[f"{f}_scale"]
            print(f"{f}: {s['mean']:.3f} x text, spread {s['spread_pct']:.1f}%")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
