# Qualification: reading every language back (Phase II C2/C3)

_2026-12-08, branch `p2/locale-statistic`, after the tables
([phase2-C-tables.md](phase2-C-tables.md))._

The goal is a whole program, written in any of the 15 text languages,
read back to the same program; not only complete tables. The table
sitting found three programs that did not read back. All three are
fixed, and the check now covers every element in every language.

## The three defects

| Language | What happened | Why | Fix |
|---|---|---|---|
| ru-RU | `Hero(Ана)` and `Все герои` were not read | ru-RU writes the English keywords and event names, so the text tied with English and was read as English | among languages that tie on keywords, the one knowing more of the text's names is read (`read.rs`, `detect`) |
| es-ES | a copy kept the event filter `Todos` as written | the same tie: es-ES writes the English keywords and event names | the same |
| tr-TR | `Kahraman(...)` could not be read | tr-TR names both Hero and Hero Of `Kahraman` | the name is read by its arguments (below) |

Reading tr-TR whole found two more, fixed with them:

* tr-TR writes heroes as `<en>Ana<en>` (53 heroes, 13 maps and a mode;
  the game's own copy, `raw/tr-TR-v7-copy-settings.txt` of sitting
  2026-12-05), and two actions and two values start with a number
  (`1. Kabiliyeti Kullanıyor`). The reader
  only started a name on a word; it now starts one wherever the
  language knows a name.
* No table named `Modify Global Variable`: the game writes `x += 1` in
  its own probe rule. It writes the function form where the operation
  has no operator (`グローバル変数を変更(p0, 配列に追加, ..)` in the
  Operation rules), so the aligner now takes the name from there. Each
  table changes by that one line, plus its header, which no longer
  holds a local path.
* No table names `Number`: the game writes `Number(5)` as `5`, and so
  does every language now (English still writes `Number(5)`).

## Names two elements share

The tables hold 9 names that one language gives two elements of a
class (`Reader::collisions`). Until 2026-12-09 they held 63: the four
Balanced Overwatch modes also shared their base mode's name in 13 or 14
languages (54). The game accepts a Balanced Overwatch mode and reads it
back as its base mode (sitting 2026-12-06 row 2h), so the catalog marks
each as held as its base (`ControlBalancedOverwatch "Control Balanced
Overwatch" = Control` in `catalog/enums.def`; the catalog refuses an
`=` naming no variant of the enum, the variant itself, or one held as
another). Where the names are shared, the name reads as the base mode,
the base mode is written, and only the Balanced mode is refused (E0520,
which says to write the base mode instead), as it would read back as
the base mode (`a_mode_the_game_holds_as_another_reads_as_that_one`,
`de_de_writes_control_and_refuses_its_balanced_mode`). Where a language
names them apart (fr-FR Control, tr-TR Push) and in English, the
Balanced mode is written under its own name, which the game reads back
as the base mode, as the sitting showed in English. What `==` makes of
a Balanced mode and its base at run time is not known: the sitting
showed only the read-back, and the simulator treats them as two
constants.

* Told apart by the call, read by it: tr-TR Hero (a hero constant) and
  Hero Of (a player); de-DE Start Forcing Dummy Bot Name (two arguments)
  and Stop (one). Each element whose name is shared is read from the
  name on, with its diagnostics set aside and its effects undone; the
  ones that read with no error, and whose arguments are of the kinds
  their parameters take (a hero is not a player; a constant's slot
  takes only its constants), are kept; then those taking exactly the
  arguments written (`parse.rs`, `fitting`).
* Not told apart by anything written: refused when writing (E0520),
  never written to be read as the other. These are tr-TR Velocity Of
  and Speed Of, Sphere and Orb, th-TH Enable and Disable Game Mode
  In-World UI, Purple and Violet, Ring Explosion and Ring Explosion
  Sound, and ja-JP and pl-PL Sombra Hacking and Hacked Sound. The list
  is pinned in `tests/data/locale-refused.txt`: 7 pairs (14 element
  names) and the 54 Balanced Overwatch modes held as their base mode.

## Built in

The 14 tables are in the binary (`Lang::builtin`, `Lang::builtins`):
`compile --workshop-language de-DE` needs no file, and `decompile`
reads a copy in any of the 15 languages unless `--workshop-language`
names which. A table file (`.tsv`) still works for both.

## Checks

`crates/overrust-compiler/tests/locale_roundtrip.rs`:

* `every_element_reads_back_in_every_language`: the seven probe pastes
  (every action, value, constant and event; about 6,000 elements),
  written in each of the 15 languages, read with all 14 tables at once
  and compared whole with the English program, event filters included.
  The rules a language refuses are left out and must be exactly the
  pinned list. The language read must be the one written, or one that
  ties with it (W0710), or English where the language writes that text
  word for word as English does (ru-RU writes the event values in
  English).
* `every_collision_is_read_by_context_or_refused`: the 9 collisions
  (63 before the Balanced Overwatch aliases), two of them read by
  context; the elements of the other 7 are exactly the pinned refusals
  other than the 54 held Balanced Overwatch modes.
* English is never read as another language; a stray foreign name in
  English text (a subroutine called `Ана`) leaves it English, the reader
  trying the next language when the one with more names fails
  (`a_stray_foreign_name_does_not_change_the_language`).
* `no_bare_team_is_named_like_a_value`: the game writes teams bare
  (`Team 1`), so no team may share a value's name in any language.
* `nested_shared_names_read_quickly`: `Kahraman` nested 40 deep reads
  in well under a second (each name's candidates are tried once per
  place, not once per way to read the whole).
* `the_examples_read_back_in_every_language`,
  `heroes_and_filters_read_back_in_every_language`: compiled programs,
  with hero constants, Hero Of, team and slot filters, in every
  language.
* `a_shared_name_is_read_by_its_arguments`,
  `a_name_that_cannot_be_read_back_is_refused`: the cases above.
* `every_table_is_built_in`;
  `modifications_with_no_operator_read_back_in_every_language`
  ([phase2-C-modify.md](phase2-C-modify.md)).

`locale_tables.rs` now compares the whole every-statistic program (both
a hero constant and Hero Of, in every language, no workarounds), names
the statistics de-DE and it-IT translate, and checks that no probe rule
name is a key. `locale_read.rs`: a clash where one element takes no
arguments is read by the arguments written.

## Left

* ~~`Modify Player Variable`, `Modify Global Variable At Index` and
  `Modify Player Variable At Index` with no operator~~: taken in the
  sitting of 2026-12-08 ([phase2-C-modify.md](phase2-C-modify.md)).
* The settings block: kept as written when read (W0708), refused when
  written (E0520). Its names need a settings probe in a sitting.
* The language server and the playground do not offer the languages
  yet.

## Review

An independent review found the memo of what fits keyed by place alone:
an action and a value reading the same name at one place could share
it. It is now keyed by class too, and a candidate's errors are counted
afresh, so one past the cap on errors reported still counts. Left, as
low: what fits is memoised regardless of how deep the place is nested
(differs only past 200 levels); a name of a literal slot and one of an
`Any` slot with the same arity would be written and then fail to read
("cannot say which"), loudly, and no table has such a pair (the
collision check would show it); a paste that fails in the language it
fits best but reads cleanly in another is read in that one, with no
warning.

## Session 1 review (da6a918)

* `Statistic::MeleeFinalBlows`, in 1.0.0-rc.2 and removed by the
  statistic sitting, is still known by name: a program using it gets
  E0412 saying it was removed and why (`enum_constants.rs`,
  `a_removed_statistic_says_why`). CHANGELOG lists it under Changed.
* The names a text gives its own variables and subroutines, and every
  use of them, no longer count towards a language. So English text
  naming a subroutine or variable `Todos` (es-ES for All) or `Ана`
  (ru-RU for Ana) is read as English.
* English is never replaced by a later language. Where no language
  reads the text, the reading with the fewest errors is reported,
  English on a tie, so English with a mistake is told of it in English.
* `english_reads_as_with_english_alone` reads English text with all 15
  languages offered and compares it with English alone, which is how
  `decompile` read it on abd11b0 (no `--workshop-language`: no
  readers). The program and the diagnostics must be the same. The
  texts are the probe pastes, both examples, `Todos` and `Ана` as
  subroutine, global and player variable names, a mistake, and an
  unknown `Todos`.
* No event name is shared in any table (asserted). Block keywords are
  not checked against element names: the reader takes them only where
  a block opens.
* The nesting test's bound is 60 s. Linear takes milliseconds; the
  exponential reading it guards against would not finish.
