# Qualification: the settings block in other languages (Phase II C, in progress)

_2026-12-08, branch `p2/locale-settings`, after
[phase2-C-modify.md](phase2-C-modify.md)._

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
neither has another such partner in its block. Nothing is inferred
across blocks, and nothing is guessed: what is not proved is listed and
left out of the table. Blocks are paired by the element tables' mode
and hero names, the four sections by their order, and any other block
when it is the only one left.

With the one copy per language that the 2026-12-08 sitting took, this
proves 104 of the 474 English entries (ja-JP 103): those with a value no
other entry of their block has. The rest share a value (every ability
switch is `Disabled`; both Max Team Players are `6`; several General
modifiers are `212%`) and need more copies. `bench/settings_presets.py`
writes five presets from the English copy in which entry *k* of a block
is present in preset *i* when bit *i* of *k* is set. A setting left out
takes its default and is not copied, so each entry's presence across
the five copies is a number no other entry of its block has; the
largest block (General hero settings, 22 entries) needs five bits.

## Findings

* **Eight languages drop the decimal point.** de-DE, es-ES, fr-FR,
  it-IT, pl-PL, pt-BR, ru-RU and tr-TR copy `6.8` as `68` (all five
  decimal settings of Capture the Flag); the others keep `6.8`. The
  Workshop rules in the same copies write `12345.678` with a point. How
  those clients take a decimal on import is not known, so OverRust
  writes no decimal setting in them (E0520), and does not read back a
  setting the copies gave a decimal (W0708): its number may have lost
  the point.
* **Percentages differ.** fr-FR writes `222 %` (a no-break space),
  tr-TR `%222`; the others `222%`.
* **`disabled` before a mode** is translated in most languages, but
  es-ES, ko-KR and ru-RU write the English word.
* **Names hold `: `.** Hero ability settings (`Configuration: Artillery`,
  ru-RU `Прыжковый ранец: ускорение`), `Soldier: 76`, and the pl-PL and
  ru-RU names of Workshop Expanse (`Warsztat: Przestwór`). A line's value
  is what follows its last `: `, a string's after `: "`, and a line in a
  hero or map list is a name.
* **The game writes one setting with no value**: Vendetta's
  `Soaring Slice Distance:`. The presets leave it out.

## Tests

* `locale_settings` unit tests (catalog): a block goes out and comes
  back; one on one line too; a missing name refuses the whole block;
  decimals; a word value from another setting only when that English
  word has one translation everywhere; malformed rows.
* `probe::settings` unit tests: one copy matches only what it proves
  (`Max Spectators` alone, not the two `6` or the three words); the
  presence presets match all six; how lines split.
* `crates/overrust-compiler/tests/locale_settings.rs`: every built-in
  language has a table; every setting of each table goes out and comes
  back; a build in de-DE writes `Max. Anzahl Zuschauer: 3` and reads back
  as the English source with no W0708; an unknown setting is E0520; a
  decimal is E0520 in de-DE and written in ja-JP; an unreadable block is
  kept with W0708.

## Not yet done

* **The presets sitting**: in English, import each of the five presets,
  copy it and save it as a preset; in each of the 14 other languages,
  apply each and copy it. Then `settings_align` over all six pairs per
  language, and the tables are rebuilt.
* What no copy shows: the Team 1 and Team 2 hero groups, dropdown values
  other than those set, extensions (none could be turned on), Data Center
  and the other settings listed in the 2026-12-08 sitting's notes.
