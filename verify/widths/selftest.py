"""Checks analyse.py on synthetic screenshots (Phase II D4).

    python verify/widths/selftest.py

Draws every page of layout.json as the game would lay it out (magenta rows
on a sky gradient, Left and Right columns, the page marker and the
baseline first), with a Windows font whose advance widths are known, then
runs analyse.py on the pictures and compares each width it reads with the
font's own. Exits 1 if any character is off by more than TOLERANCE units.
"""
import json
import pathlib
import sys
import tempfile

import numpy as np
from PIL import Image, ImageDraw, ImageFont

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import analyse  # noqa: E402

FONT = "C:/Windows/Fonts/arial.ttf"
SIZES = {"text": 22, "subheader": 26, "header": 34}
W, H = 2560, 1440
TOLERANCE = 4.0  # units of 1/512 em


def sky():
    y = np.linspace(0, 1, H)[:, None]
    r = 90 + 40 * y
    g = 140 + 50 * y
    b = 220 + 20 * y
    a = np.stack([np.broadcast_to(r, (H, W)), np.broadcast_to(g, (H, W)),
                  np.broadcast_to(b, (H, W))], axis=-1)
    return Image.fromarray(a.astype(np.uint8), "RGB")


def rows_of(page, p, col):
    n = page["repeats"]
    chars = [chr(int(c[2:], 16)) for c in page["columns"][col]]
    return [" ".join("|" * p), "|  |"] + ["| " + c * n + " |" for c in chars]


def draw(layout, p, path):
    page = layout["pages"][p - 1]
    font = ImageFont.truetype(FONT, SIZES[page["field"]])
    img = sky()
    d = ImageDraw.Draw(img)
    step = SIZES[page["field"]] + 14
    for col in (0, 1):
        for i, s in enumerate(rows_of(page, p, col)):
            y = 120 + i * step
            if col == 0:
                x = 40
            else:
                x = W - 40 - d.textlength(s, font=font)
            d.text((x, y), s, font=font, fill=(255, 0, 255))
    img.save(path)


def main():
    layout = json.loads((HERE / "layout.json").read_text(encoding="utf-8"))
    font = ImageFont.truetype(FONT, SIZES["text"])
    em = font.getlength("\u2003")
    with tempfile.TemporaryDirectory() as tmp:
        shots = []
        for p in range(len(layout["pages"]), 0, -1):  # any order
            path = pathlib.Path(tmp) / f"page{p}.png"
            draw(layout, p, path)
            shots.append(str(path))
        rc = analyse.main(shots + ["--out", tmp])
        report = json.loads((pathlib.Path(tmp) / "report.json").read_text(encoding="utf-8"))
    bad = []
    for ch, got in report.get("units", {}).items():
        want = font.getlength(chr(int(ch[2:], 16))) * 512 / em
        if abs(got - want) > TOLERANCE:
            bad.append((ch, round(got, 1), round(want, 1)))
    worst = max((abs(report["units"][c] - font.getlength(chr(int(c[2:], 16))) * 512 / em)
                 for c in report.get("units", {})), default=None)
    print(f"analyse exit {rc}; {len(report.get('units', {}))} widths; worst error "
          f"{worst:.2f} units; {len(bad)} over {TOLERANCE}")
    for b in bad[:20]:
        print("  off", b)
    return 1 if bad or rc else 0


if __name__ == "__main__":
    sys.exit(main())
