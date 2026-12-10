"""Writes verify/widths.ovr and verify/widths/layout.json (Phase II D4).

The readings measure how wide the game's HUD font draws each character, for
OverPy's `strVisualLength`, `spacesForLength`, `spacesForString` and
`createCasedProgressBarIwt`. Each row is `| ` + one character repeated +
` |`; the distance between the two bars, less the same distance in the
page's baseline row `|  |`, divided by the repeats, is the character's
width. `analyse.py` reads it off screenshots.

Every page has two columns (Left and Right HUD). Each column starts with a
marker row of `page + 1` bars, spaced (so a screenshot names its page) and the
baseline row. The rows are drawn in one colour that the game's skies do
not have (magenta), while the camera looks straight up from high above the
map.

Run from the repository root: python verify/widths/gen.py
"""
import json
import pathlib

ROWS_PER_COLUMN = 20  # marker, baseline, then 18 characters
CHARS_PER_COLUMN = ROWS_PER_COLUMN - 2

# The characters measured in the HUD's text font.
MAIN = (
    [chr(c) for c in range(0x20, 0x7F)]  # ASCII
    + [chr(c) for c in range(0xA0, 0x180)]  # Latin-1 Supplement, Latin Extended-A
    + [chr(c) for c in range(0x2000, 0x2010)]  # the Unicode spaces and zero widths
    + [" ", " ", "　", "ㅤ", "฀", "⠀", "ᅟ", "ᅠ", "ﾠ"]
    + ["中", "あ", "ア", "가", "Ａ", "Α", "α", "А",
       "а", "א", "ا", "ก", "←", "■", "★", "•",
       "…", "—", "–", "‘", "’", "“", "”", "€"]
)
# A mixed subset read again in the header and subheader fonts: whether a
# larger font scales every width alike (then one table serves all sizes).
SUBSET = [" ", "i", "l", "a", "e", "m", "n", "o", "A", "M", "W", "0", "1", "7", ".", ",",
          "|", "#", "@", "-", "_", "(", "é", "É", " ", " ", " ",
          "　", "ㅤ", "฀", "⠀", "中", "가", "—", "■", "f"]
REPEATS = {"text": 30, "subheader": 30, "header": 15}


def escape(s):
    return s.replace("\\", "\\\\").replace('"', '\\"')


def pages_for(chars, field):
    per_page = 2 * CHARS_PER_COLUMN
    out = []
    for start in range(0, len(chars), per_page):
        chunk = chars[start:start + per_page]
        out.append({"field": field, "repeats": REPEATS[field],
                    "columns": [chunk[:CHARS_PER_COLUMN], chunk[CHARS_PER_COLUMN:]]})
    return out


def main():
    root = pathlib.Path(__file__).resolve().parent.parent
    assert len(set(MAIN)) == len(MAIN) and len(SUBSET) <= 2 * CHARS_PER_COLUMN
    pages = pages_for(MAIN, "text") + pages_for(SUBSET, "subheader") + pages_for(SUBSET, "header")
    rows = []  # one flat list: page, column, row
    for p, page in enumerate(pages):
        n = page["repeats"]
        for col in page["columns"]:
            rows.append(" ".join("|" * (p + 1)))
            rows.append("|  |")
            for ch in col:
                rows.append("| " + ch * n + " |")
            rows.extend([""] * (CHARS_PER_COLUMN - len(col)))
    assert len(rows) == len(pages) * 2 * ROWS_PER_COLUMN
    assert max(len(r) for r in rows) <= 128
    fields = [pg["field"] for pg in pages]
    first_sub = fields.index("subheader")
    first_head = fields.index("header")
    layout = {"rows_per_column": ROWS_PER_COLUMN, "pages": [
        {"page": p + 1, "field": pg["field"], "repeats": pg["repeats"],
         "columns": [[f"U+{ord(c):04X}" for c in col] for col in pg["columns"]]}
        for p, pg in enumerate(pages)]}
    (root / "widths" / "layout.json").write_text(json.dumps(layout, indent=1) + "\n", encoding="utf-8", newline="\n")

    lines = ",\n".join('    "' + escape(r) + '"' for r in rows)
    src = TEMPLATE.format(
        pages=len(pages), first_sub=first_sub, first_head=first_head,
        rows_per_column=ROWS_PER_COLUMN, rows=lines,
        calls="\n".join(f"    row({i}, HudLocation::Left, 0);\n    row({i}, HudLocation::Right, 1);"
                        for i in range(ROWS_PER_COLUMN)))
    (root / "widths.ovr").write_text(src, encoding="utf-8", newline="\n")
    print(f"{len(pages)} pages ({first_sub} text, {first_head - first_sub} subheader, "
          f"{len(pages) - first_head} header), {len(MAIN)} characters")


TEMPLATE = """//! OverRust font width readings (Phase II D4). Written by
//! verify/widths/gen.py; do not edit by hand.
//!
//! OverPy's `strVisualLength`, `spacesForLength`, `spacesForString` and
//! `createCasedProgressBarIwt` compute from the widths of the game font's
//! characters, a table OverRust does not have (E0977). Each row here is
//! `| ` + one character repeated + ` |`, drawn in magenta against the sky;
//! verify/widths/analyse.py measures the rows on screenshots. Nothing
//! passes or fails. See verify/README.md.
//!
//! Press Interact for the next page. Pages 1 to {first_sub} use the HUD's
//! text font, then the subheader font, then the header font. Each column
//! starts with a row of as many bars as the page number and the baseline
//! row `|  |`.

settings {{
    main {{
        Description: "OverRust font width readings. Press Interact for the next page; take a screenshot of each."
    }}
    modes {{
        Skirmish {{
        }}
        General {{
            Game Mode Start: Immediately
        }}
    }}
}}

global page: Number = 0;
global rows: Array<String> = [
{rows}
];

/// One measured row (a literal row index, since a re-evaluated string
/// reads variables anew): the page's string for this column and row, in the
/// field the page reads, in magenta; the other fields empty.
fn row(i: Number, location, column: Number) {{
    let at = column * {rows_per_column} + i;
    create_hud_text(
        visible_to: all_players(),
        header: if page >= {first_head} {{ rows[page * {rows_per_column} * 2 + at] }} else {{ "" }},
        subheader: if page >= {first_sub} && page < {first_head} {{ rows[page * {rows_per_column} * 2 + at] }} else {{ "" }},
        text: if page < {first_sub} {{ rows[page * {rows_per_column} * 2 + at] }} else {{ "" }},
        location: location,
        sort_order: i,
        header_color: custom_color(255, 0, 255, 255),
        subheader_color: custom_color(255, 0, 255, 255),
        text_color: custom_color(255, 0, 255, 255),
        reevaluation: HudReevaluation::VisibleToAndString,
    );
}}

rule "OverRust font width readings" {{
    disable_built_in_game_mode_completion();
    create_hud_text(
        visible_to: all_players(),
        header: format!("Widths: page {{}} of {pages}. Press Interact for the next page", page + 1),
        location: HudLocation::Top,
        sort_order: -1,
        header_color: Color::White,
    );
{calls}
}}

rule "camera" on each_player(team: All, player: All) when is_alive(event_player()) {{
    disable_hero_hud(event_player());
    disable_game_mode_hud(event_player());
    disable_kill_feed(event_player());
    disable_game_mode_in_world_ui(event_player());
    set_status(event_player(), null, Status::PhasedOut, 9999);
    start_camera(
        event_player(),
        eye_position(event_player()) + vector(0, 300, 0),
        eye_position(event_player()) + vector(0, 400, 0.01),
        0,
    );
}}

rule "next page" on each_player(team: All, player: All) when is_button_held(event_player(), Button::Interact) {{
    page = (page + 1) % {pages};
    wait(0.25);
}}
"""

if __name__ == "__main__":
    main()
