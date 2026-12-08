# Qualification: the language tables (Phase II C1, statistics)

_2026-12-08, branch `p2/locale-statistic` from `abd11b0`._

## What it adds

* `catalog/locales/<lang>.tsv` for the 14 text languages besides
  English: every key of sitting 2026-12-05 (row 2h) and, from the
  statistic sitting of 2026-12-08, the 33 statistics Player Hero Stat
  takes. Each table is the `locale_align` output for one copy, unchanged.
* `crates/overrust-compiler/tests/locale_tables.rs`, 4 tests: every table
  loads whole; each has 33 statistics, no two with the same name; the
  number each language writes in English is what the game wrote; a
  program reading every statistic, written with each table, reads back
  to the English program.
* The `--workshop-language` error now points at `catalog/locales/`.

## The statistic sitting

Build 2.25.1.0 - 155284.1, Invite Only lobbies, one client restart per
language. Evidence: `C:\OverRust-durable\evidence\statistic-2026-12-08\`.

* The row-2h copies named 20 statistics with Player Stat, which refuses
  the hero statistics, so 34 statistic keys were missing in every
  language (the problems files listed 20 of them twice).
* The editor's Stat list for Player Hero Stat has 33 options. Melee Final
  Blows is not one of them and a paste using it is refused; it is left
  out of the catalog (commit `08e3bb3`). It is the only statistic the
  game does not offer: every copy, in every language, has all 33.
* Player Hero Stat was read in game for every statistic (Widowmaker
  shooting a bot): shots, accuracy, scoped, damage and kill figures agree.
* One preset ("OR STAT V1", 33 rules) was saved in English and copied out
  in each language: one restart, one load, one Copy Settings per
  language. The game's text filter refuses the rule name
  `c:Statistic:ShotsHit`; the probe writes it as `c:Statistic:ShotsThatHit`.

## What the game writes

* All 33 statistics in English: es-ES, ko-KR, pl-PL, ru-RU, zh-TW.
* de-DE: English but Scoped Critical Hit Kills and Scoped Critical Hits.
* it-IT: English but Multikill Best (`Multikill - Best`).
* es-MX, fr-FR, ja-JP, pt-BR, th-TH, tr-TR, zh-CN: all 33 translated.

These are the game's names, not gaps: the 20 statistics both sittings
read have the same name under Player Stat (2026-12-05) and Player Hero
Stat (2026-12-08) in every language.

## Checks

* `scripts/check.py` (evidence): the same 1,274 keys in all 14 tables, 33
  statistics each, no shared names, the 20-name cross-check.
* Round trip (evidence `roundtrip/`): the every-statistic program
  compiled with each table writes every name and decompiles and
  recompiles to the English output; each game copy decompiles with its
  table to the same rules as the English copy.

## Found on the way (not statistics)

* ru-RU: the reader does not read its own `Hero(Ана)` or `Все герои`.
* tr-TR: `Kahraman` is the name of both Hero and Hero Of, so a program
  written in Turkish with either cannot be read back.
* es-ES: a copy reads as English (its names are the English ones) and
  keeps the event filter `Todos` as written.

The round-trip test uses Hero Of for ru-RU and First Of(All Heroes) for
tr-TR, and compares the actions only, so these stay visible as follow-ups
rather than in this check.
