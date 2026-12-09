# Qualification: the settings block in other languages (Phase II C, in progress)

_2026-12-08, branch `p2/locale-settings`, after
[phase2-C-modify.md](phase2-C-modify.md); tables rebuilt 2026-12-09 from
the presets sitting._

## What changed

The settings block was the last part of a program with no names in the
language tables: a build in another language refused it (E0520), and
text in another language kept it as written (W0708). Now:

* `catalog/locales/settings/<lang>.tsv`, one per built-in language: the
  blocks (`head`), settings (`key`), word values (`value`), hero and map
  names (`name`), the settings seen with a decimal (`dec`), and three
  words: what precedes a disabled mode, whether the decimal point is
  kept, and how a percentage is written. Format:
  `overrust_catalog::locale_settings`.
* Writing (`--workshop-language`): the block is translated whole. A
  block, setting or value the table lacks is E0520, naming it.
* Reading: the block is translated back into English whole; otherwise
  it is kept as written and W0708 says the first name it could not read.
* `overrust_catalog::probe::settings` and the `settings_align` example
  build a table from pairs of copies (an English copy and the language's
  copy of the same preset).

A settings table holds only what the copies showed, so unlike the
element tables it is not complete, and a translation is all or nothing.

## How the copies are aligned

The game writes a copied block's entries sorted by their translated
names, so neither order nor position pairs a translated line with an
English one. The aligner pairs an English entry with a translated one
only when, in every copy, both are absent or both are present with
values that fit (the same number, the same string, or both words), and
neither has another such partner in its block. Every pair is direct:
taking one out changes no other entry's candidates, so nothing is proved
by elimination. Each pair rests on one assumption: the English copy and
the translated copy of a preset list the same entries. The aligner
checks what it can of that: a block is not matched at all when any
copy's two sides hold different numbers of entries (no block of the
2026-12-09 copies does), and a name written twice in one block (it-IT
`Propulsori` for both of Pharah's jets) names two settings and could not
be read back as either, so it is set aside with whatever it would pair
with. A name the language gives two settings that never share a copy
merges into one entry present wherever either is; it pairs with nothing
unless another entry is present in exactly those copies and that
entry's own name is missing, which the count check refuses. Nothing is
inferred across blocks, and nothing is guessed: what is not proved is
listed and left out of the table. Blocks are paired by the element
tables' mode and hero names, the four sections by their order (when
both copies have four), and any other block when it is the only one
left unpaired on both sides.

A word value is translated only for the setting the copies showed it
on; one setting's word is not taken as another's.

The 2026-12-08 sitting took one copy per language, which proved 104 of
the 474 English entries (ja-JP 103): those with a value no other entry
of their block has. The rest share a value (every ability switch is
`Disabled`; both Max Team Players are `6`), so
`bench/settings_presets.py` writes five presets from the English copy in
which entry *k* of a block is present in preset *i* when bit *i* of *k*
is set. A setting left out takes its default and is not copied, so each
entry's presence across the five copies is a number no other entry of
its block has; the largest block (General hero settings, 22 entries)
needs five bits. The 2026-12-09 sitting imported the five presets in
English and copied each in all 14 languages (evidence
`settings-presets-2026-12-09`); every copy had the line count of its
English copy.

The six pairs per language show 472 English settings. The tables now
hold 469 of them in ten languages; it-IT and ru-RU 467, ja-JP and
tr-TR 468 (see the findings). The three left out everywhere are
Vendetta's settings the game writes with no value. Each table
has 73 block headers, 300 word values (299 in ja-JP, ru-RU and tr-TR,
298 in it-IT) and still two list names (Ana, Workshop Expanse), so a hero or
map list naming anything else is refused (E0520) or kept (W0708). What
each language leaves out is in the evidence's `aligned/*.problems.txt`.

## Findings

* **Eight languages drop the decimal point.** de-DE, es-ES, fr-FR,
  it-IT, pl-PL, pt-BR, ru-RU and tr-TR copy `6.8` as `68` (all five
  decimal settings of Capture the Flag); the others keep `6.8`. The
  Workshop rules in the same copies write `12345.678` with a point. How
  those clients take a decimal on import is not known, so OverRust
  writes no decimal setting in them (E0520). It reads back no number
  from them at all (W0708): any number may have lost its point (`15`
  for 1.5, `1255%` for 125.5%), and no setting is yet proven to take
  whole numbers only. The same holds for a language whose copies are not
  known to keep the point. Words and strings still read back.
* **Percentages differ.** fr-FR writes `222 %` (a no-break space),
  tr-TR `%222`; the others `222%`.
* **`disabled` before a mode** is translated in most languages, but
  es-ES, ko-KR and ru-RU write the English word.
* **Names hold `: `.** Hero ability settings (`Configuration: Artillery`,
  ru-RU `Прыжковый ранец: ускорение`), `Soldier: 76`, and the pl-PL and
  ru-RU names of Workshop Expanse (`Warsztat: Przestwór`). A line's value
  is what follows its last `: `, a string's after `: "`, and a line in a
  hero or map list is a name.
* **The game writes three settings with no value**: Vendetta's
  `Soaring Slice Distance:`, `Warding Stance Regen Scalar:` and
  `Whirlwind Dash Distance:`. With nothing to tell them apart, none is
  in a table.
* **Two settings share a name** in it-IT (Pharah's Hover Jets and Jump
  Jet are both `Propulsori`) and ru-RU (Juno's Glide Boost and Glide
  Boost Duration Scalar are both `Усиление планирования`). Both settings
  of each pair are left out of its table; the ru-RU table of 2026-12-08
  had Glide Boost Duration Scalar from a copy that could not show the
  clash.
* **tr-TR writes markup into a name**: Junker Queen's `Jagged Blade
  Gracie` is `Dişli Bıçak <en>Gracie<en>` in the new copies and
  `Dişli Bıçak Gracie` in the old one, so it is left out.
* **ja-JP writes a dropdown value as a number**: Control's
  `Limit Valid Control Points: Second` is `コントロール・ポイント制限: 2`,
  which does not fit a word, so it is left out.
* **The game exports what it will not import.** A copy writes mode and
  hero switches as `Enabled`, `Disabled` or `Yes`, but pasting them back
  is refused; they import only as `On` and `Off`. `Spawn Health Packs`
  is a list of choices (`Enabled`, `Disabled`, `Determined By Mode`),
  not a switch, and keeps its words. `settings_presets.py` writes the
  presets that way.

## What is and is not proven to import

The tables hold what the game writes when it copies a lobby's settings.
That the game takes the same text back when pasted is not proven for any
language: no paste written from a table has been imported. It is known
not to for mode and hero switches: a copy writes them `Enabled`,
`Disabled` or `Yes`, and pasting those back is refused; they import only
as `On` and `Off` (`Spawn Health Packs` is a list and keeps its words).
The tables map the copied words (de-DE: 236 `Disabled` and 36 `Enabled`
values, 4 `On` and 3 `Off`), so a paste written from them with such a
switch would be refused, and a switch written `On` or `Off` is E0520 in
another language because no copy showed it. The same holds for an
English settings block written with `Enabled` or `Disabled`.

## Tests

* `locale_settings` unit tests (catalog): a block goes out and comes
  back, partial and on one line too; a missing name refuses the whole
  block; a decimal is not written, and no number is read back, where the
  point is dropped or not known kept; a number has at most one point; a
  word value is not taken from another setting; malformed text is
  refused, not guessed; malformed rows.
* `probe::settings` unit tests: one copy matches only what it proves
  (`Max Spectators` alone, not the two `6` or the three words); the
  presence presets match all six; a name given to two settings is left
  out (this test fails without the set-aside), and so is one shared by
  settings never in one copy; a block whose copies list different
  entries is not matched (fails without the check); how lines split.
* `crates/overrust-compiler/tests/locale_settings.rs`: every built-in
  language has a table; every setting of each table goes out and comes
  back (numbers only where the point is kept; elsewhere they go out and
  are refused on the way back); a build in de-DE writes
  `Max. Anzahl Zuschauer: 3` and reads it back as written with W0708; in
  ja-JP the same build reads back as the English source with no W0708;
  de-DE `1255%` is not read back; English output is byte-identical with
  and without the English language set; ko-KR, es-ES and ru-RU write
  `disabled` in English and read it back; an unknown setting is E0520; a
  decimal is E0520 in de-DE and written in ja-JP; an unreadable block is
  kept with W0708.

## Evidence

Qualification `p2-locset-2026-12-09` (`C:\OverRust-durable\qual`,
SHA256SUMS) at `0cbb0cd` (this branch with `phase2/main` `bb5f26e`
merged), against `phase2/main` `bb5f26e` (its compiler is that of
`1a2007c`; `BASE.txt`). Review: approved at `38dcc80` after two rounds
(H1, M1–M5 and the duplicate-name findings fixed; the reviewer's own
checker found every row of the 14 tables proved by the copies).

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 106 suites, 1204 passed, 0 failed |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| Compiled output in English, four modes, 460 inputs | 0 differ |
| Decompile 117 inputs, OverPy corpus 121 programs (compile, migrate, simulate), cost 460 | 0 differ |
| Behaviour | 0 changed |
| Every `.ovr` of the tree in all 14 languages, 133 × 14 = 1862 compilations | 0 differ |
| Size and work | 0 programs with more work |

What the 14-language check shows: no program without a `settings` block
is written differently in any language. It does not exercise the new
tables: the 20 programs with a `settings` block are E0520 in every
language with both compilers (the base: no settings names; this branch:
`modes/General` is in no table, see *Not yet done*). The tables are
exercised by `locale_settings.rs` and the catalog tests.

## Not yet done

* **The `General` block of `modes`** (`Game Mode Start`, `Game Mode Length
  Scalar` and the other settings for every mode) is in no table: the
  presets set those settings inside one mode (`modes/Skirmish`), so no
  copy showed `modes/General`. Every program in this repository with a
  `settings` block uses it (`verify/*.ovr`, 20 programs), so none of them
  is written in another language: each is E0520 (`the block General is
  not in the table`), in all 14. The base refused them too (no settings
  tables at all), so this is not a regression; a presets sitting with the
  `General` mode settings would cover them.
* **Import**: paste a settings block written from each table back into
  that language's client and confirm it imports, with mode and hero
  switches as `On`/`Off` (which the tables would need for every switch,
  from copies or from the import itself).
* Hero and map list names: the tables have two. They need presets of
  their own, as the settings had.
* What no copy shows: the Team 1 and Team 2 hero groups, dropdown values
  other than those set, extensions (none could be turned on), Data Center
  and the other settings listed in the 2026-12-08 sitting's notes.
