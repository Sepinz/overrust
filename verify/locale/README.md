# Locale probes (Phase II C1)

These pastes hold every element OverRust's catalog knows: each action,
value, constant and event, one per rule. Pasted in an English client and
copied back out in another text language, they show how that language
writes each element. Rule names are the author's text and are never
translated, so `rule("a:wait")` in the copy is still the action `wait`,
whatever the game calls it there.

| File | Rules | What it holds |
|---|---|---|
| `1-syntax.ow` | `k:*` | the blocks (`variables`, `subroutines`, `event`, `conditions`, `actions`), comparisons, `True`, `False`, `Null`, numbers such as 12345.678 and -0.25, `+=` and the other compound assignments, a comment, a `disabled` rule, a `disabled` action and a `disabled` condition |
| `2-events.ow` | `ev:*` | every event |
| `3-actions.ow` | `a:*` | every action; control flow inside the block it needs |
| `4-values.ow` | `v:*` | every value that does not read the event |
| `5-event-values.ow` | `v:*` | `Event Player`, `Attacker`, `Event Damage` and the other values that read the event, in `Ongoing - Global` |
| `6-constants.ow` | `c:*` | every constant (heroes, maps, modes, colors, buttons, game strings, effects, icons, ...) inside the first element that takes it; teams and slots in an event |
| `7-extension-constants.ow` | `c:*` | the constants that need a Workshop Extension, with a `settings` block turning those extensions on |

Every argument that can be a variable is a distinct one (`Global.p0`,
`Global.p1`, ...), so only element names change between languages.
Together the pastes are about 6,000 elements: one mode holds them all.

## Steps

1. In an **English** client, create a custom game, open the Workshop and
   paste the files in order, `1-syntax.ow` first. If one is refused, note
   which one and go on with the rest: each file stands alone.
2. Copy the whole mode back out once, still in English, and save it as
   `observed/en-US.txt`. This checks that the game kept every rule and
   shows how it writes them back (assignments, numbers, spacing).
3. For each other text language: change the game's text language, open
   the same custom game, copy it out, and save it as
   `observed/<language>.txt` (`de-DE`, `fr-FR`, `ja-JP`, ...).

4. In each language, English included, also paste
   [`../language-detect.ow`](../language-detect.ow) into a new custom
   game, start it, and note rows D1 to D8 on the left of the screen. They
   show whether a HUD text computes from the viewer's language (lengths
   and comparisons of the game's own strings), which is what showing each
   player their own translation (`tr!`) would rely on.

The copies are the evidence. They are aligned with the catalog by rule
name, which builds `catalog/locales/<language>.tsv`:

```
cargo run -p overrust-catalog --example locale_align --     verify/locale/observed/de-DE.txt catalog/locales/de-DE.tsv
```

It fails, naming each key, if the copy misses an element. A complete
table is what `overrust compile --workshop-language <table.tsv>` writes
in, and what `overrust decompile --workshop-language <table.tsv>` reads
besides English.

## Rebuilding

The pastes come from the catalog:

```
cargo run -p overrust-catalog --example locale_probe -- verify/locale
```

`crates/overrust-compiler/tests/locale_probes.rs` checks that they are
what this writes, that each parses, that all of them fit in one mode, and
that every element of the catalog has exactly one rule.

## Settings list names, import check C and tr-TR names (row 2m)

Three folders hold row 2m of [`../GUIDE.md`](../GUIDE.md). The scripts
need Python 3.10 or later.

* `lists/lists-0.txt` to `lists-4.txt`, from
  `bench/settings_list_presets.py`. `lists-1` to `lists-4` each disable a
  quarter of the catalog's heroes and, in twelve modes, a quarter of the
  mode's maps, so the four copies in a language name every hero and map
  the game keeps; the settings aligner matches the names through the
  element tables. Which maps a mode takes is not in the catalog:
  `lists-0` (step 0) tries the doubtful maps in Skirmish first, to learn
  whether the game drops a map a mode does not take or refuses the paste.
  `lists/keep.txt` (`MODE: MAP`) limits a mode to the maps listed for it;
  `lists/drops.txt` (`MAP` or `MODE: MAP`) holds every drop, read by
  every run, and `--drop` adds to it. Every run rewrites all five files,
  the committed ones included.
* `settings-import/c-<language>.ow`: import check C, from
  `bench/settings_import_c.py`: each language's import B paste (evidence
  `settings-general-2026-12-09`, `import/out/b-<lang>.txt`, which is not
  in the repository) with its three mode switches in the language's
  `On`/`Off` word, and `58%`. For the nine languages whose switch word
  is not yet proven to import (`SWITCH_IMPORTED`). Rebuilding them needs
  that evidence folder.
* `names/tr-TR.ovr` and `tr-TR.ow` (`bench/locale_name_probe.py`): which
  element the game reads tr-TR `Hız` and `Küre` as.
