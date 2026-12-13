"""The one comment of the glue rules that the 2026-12-13 sitting outdated.

The glue blocks in diff/libemit.py, p5.py and p5ui.py are the docs' blocks
at the commit each names. Those said it was not measured whether a `left`
rule can use the leaver's variables. It is now (P4 V6, P8, P9: they read 0
and writes are lost), so the blocks carry the corrected comment.

The pastes run in game, p5-entity.ovr and p5-ui.ovr, keep the old comment:
they and their hashes are the record of the run. `as_written` turns a block
or a generated source back into what the docs and those files hold, so the
tests still compare everything else to the letter, and gen.py writes the
pastes through it. A comment does not reach
the .ow.
"""

_FACT = """It cannot use the leaver's
// own variables: in a `left` rule they read 0 and writes to them are
// lost (P4 V6, P8 and P9, 2026-12-13).
"""

# (corrected, as the docs had it)
NOTES = (
    ("// pool, not the `left` rule. " + _FACT,
     "// pool, so the sweep's loop counters are global variables, not the\n"
     "// leaver's own (whether a `left` rule can use the leaver's variables is\n"
     "// not measured).\n"),
    ("// pools, not the `left` rule. " + _FACT,
     "// pools, so the sweep's loop counters are global variables, not the\n"
     "// leaver's own (whether a `left` rule can use the leaver's variables is\n"
     "// not measured).\n"),
    ("// pool of per-player texts, not the `left` rule. " + _FACT,
     "// pool of per-player texts, so the sweep's loop counters are global\n"
     "// variables, not the leaver's own (whether a `left` rule can use the\n"
     "// leaver's variables is not measured).\n"),
)


def as_written(text: str) -> str:
    """`text` with the comment as the docs had it before the sitting."""
    for new, old in NOTES:
        text = text.replace(new, old)
    return text
