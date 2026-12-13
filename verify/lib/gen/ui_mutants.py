"""Mutants of std::ui (crates/overrust-compiler/std/ui.ovr, phase3/lib-ui 2344486).

Each is a list of (old, new) replacements on the file with LF line endings,
each anchored on text that occurs once. gen/lib_mutants.py --lib ui builds
them; diff/librun.py --lib ui scores them.
"""

from __future__ import annotations

from pathlib import Path

UI_LIB = Path("crates/overrust-compiler/std/ui.ovr")

_ADOPT = "        );\n        if text_count() == before + 1 {"
_REEVAL = "            reevaluation: HudReevaluation::VisibleToSortOrderAndString,\n"
_TOP = ("        create_hud_text(\n            visible_to: to(),\n            header: text(),\n"
        "            location: HudLocation::Top,")
_LEFT = ("        create_hud_text(\n            visible_to: to(),\n            header: null,\n"
         "            subheader: text(),")
_RIGHT = "            location: HudLocation::Right,\n            sort_order: sort,\n            text_color: color,\n"
_PANEL = ("            text: line2(),\n            location: HudLocation::Left,\n            sort_order: sort,\n"
          "            header_color: color,\n")
_BAR_TOP = "            reevaluation: ProgressBarHudReevaluation::VisibleToValuesAndColor,\n"
_BAR_AT = "            reevaluation: ProgressBarInWorldReevaluation::VisibleToPositionValuesAndColor,\n"

UI_MUTANTS = {
    # top_for creates without the Text Count gate. Expected equivalent: at
    # the cap the game refuses the text and the rose-by-one check still
    # gives none.
    "ui_top_no_gate": [("    if before < TEXT_CAP {\n" + _TOP, "    if true {\n" + _TOP)],
    # left_for's gate one slot early: refuses at 127.
    "ui_left_gate_127": [("    if before < TEXT_CAP {\n" + _LEFT, "    if before < TEXT_CAP - 1 {\n" + _LEFT)],
    # right_for adopts without the rose-by-one check (design finding 1 back).
    "ui_right_adopts_unchecked": [(_RIGHT + _REEVAL + _ADOPT, _RIGHT + _REEVAL + "        );\n        if true {")],
    # label_at adopts without the check.
    "ui_label_adopts_unchecked": [("            text_color: color,\n" + _ADOPT,
                                   "            text_color: color,\n        );\n        if true {")],
    # bar_top adopts without the check.
    "ui_bar_top_adopts_unchecked": [(_BAR_TOP + _ADOPT, _BAR_TOP + "        );\n        if true {")],
    # bar_at accepts a rise of any size.
    "ui_bar_at_any_rise": [(_BAR_AT + _ADOPT, _BAR_AT + "        );\n        if text_count() > before {")],
    # The panel adopts without the check: a refused panel hands back another text.
    "ui_panel_adopts_unchecked": [(_PANEL + _REEVAL + _ADOPT, _PANEL + _REEVAL + "        );\n        if true {")],
    "ui_texts_free_forgets_reserve": [("    TEXT_CAP - reserve - text_count()", "    TEXT_CAP - text_count()")],
    "ui_texts_fit_strict": [("    text_count() + n <= TEXT_CAP - reserve", "    text_count() + n < TEXT_CAP - reserve")],
}
