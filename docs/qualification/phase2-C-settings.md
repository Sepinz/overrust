# Qualification: the settings block in other languages (Phase II C, in progress)

_2026-12-08, branch `p2/locale-settings`, after
[phase2-C-modify.md](phase2-C-modify.md); tables rebuilt 2026-12-09 from
the presets sitting; `modes/General`, every mode and the import results
added 2026-12-09 on `p2/locale-general` (second presets sitting)._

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
left unpaired on both sides. A block no copy pairs that way is then
paired by a header another copy already showed it has, or else, like an
entry, by the copies it is in: an English and a translated block both
present in exactly the same copies, and left unpaired in each, with no
other block on either side present in just those. That pairs the eight
modes the element tables do not name. The game copies a mode with no
settings as a bare line (`Assault`, no braces); directly in a section
(where no list sits) such a line is read as the empty block it is.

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

Those presets set every mode setting inside one mode (Skirmish), so no
copy showed the `General` block of `modes`, which sets them for every
mode and which every program of `verify/` uses. The second sitting
(evidence `settings-general-2026-12-09`) did the same for it:
`bench/settings_general_presets.py` writes four presets of the 15
General settings (only Skirmish on, so the game writes them as the
`General` block) and five of the 22 modes (each turned on with no
settings), entry *k* again in preset *i* when bit *i* of *k* is set.
They were imported in English, saved, and copied in all 15 languages;
every copy had the line count of its English copy.

The fifteen pairs per language show 486 English settings. The tables now
hold 483 of them in ten languages; it-IT and ru-RU 481, ja-JP and
tr-TR 482 (see the findings). The three left out everywhere are
Vendetta's settings the game writes with no value; `Health Pack Respawn
Time Scalar` is in no copy (see the findings). Each table has 84 block
headers (`modes/General` and all 22 modes), 312 word values (311 in
ja-JP, ru-RU and tr-TR, 310 in it-IT) and still two list names (Ana,
Workshop Expanse), so a hero or map list naming anything else is refused
(E0520) or kept (W0708). The second sitting added 37 rows to each table
and changed none. What each language leaves out is in the evidence's
`aligned/*.problems.txt` (the same lists as after the first sitting).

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
* **Percentages differ in copies, not in import.** fr-FR copies write
  `222 %` (a no-break space), tr-TR `%222`; the others `222%`. The game
  imports only `222%`, in every language (see *import*), so OverRust now
  writes that in all of them. Read back, either form gives `222%`, but
  only in the six languages whose copies keep the decimal point (es-MX,
  ja-JP, ko-KR, th-TH, zh-CN, zh-TW); in the eight that drop it no
  number is read back (above), fr-FR and tr-TR among them.
* **The game leaves out `Health Pack Respawn Time Scalar`** when `Spawn
  Health Packs` is `Disabled`: OR GENERAL 3 set both, and its copy has
  neither the setting nor a line for it in any language. It is in no
  table.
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
  is refused; they import only as `On` and `Off` (in a language whose
  copies write the two alike, the copied word imports: see *import*). `Spawn Health Packs`
  is a list of choices (`Enabled`, `Disabled`, `Determined By Mode`),
  not a switch, and keeps its words. `settings_presets.py` writes the
  presets that way.

## What is and is not proven to import

The tables hold what the game writes when it copies a lobby's settings.
The second sitting pasted settings written from them back into each
language's client (Import Settings, Invite Only lobby; results and the
game's error text in the evidence's `import/results.txt`). Two programs
were compiled in every language with the tables of `p2/locale-settings`:

* **A**: `lobby` (Max Spectators, Max Team 1 Players), a disabled
  Capture the Flag with two numbers, and Skirmish with six settings that
  are no switch (`Game Mode Start: Immediately`, `Respawn Time Scalar:
  58%`, two lists, a number, `Tank Role Passive Health Bonus`).
* **B**: A with three mode switches as a copy writes them (`Kill Cam:
  Disabled`, `Skins: Disabled`, `Team Overlay: Enabled`).

| Language | A | B |
|---|---|---|
| en-US, de-DE, es-ES, es-MX, ja-JP, pt-BR, th-TH, zh-CN, zh-TW | imported | refused at the first switch |
| it-IT, ko-KR, pl-PL, ru-RU | imported | imported |
| fr-FR | refused at `58 %`; imported with `58%` | refused at `58 %` |
| tr-TR | refused at `%58`; imported with `58%` | with `58%`: refused at the first switch |

So:

* **A percentage imports only as `n%`**, in every language: fr-FR and
  tr-TR refuse the form their own copies write. OverRust now writes
  `n%` everywhere (and reads back either form). With that, the settings
  block OverRust writes for A is, in each of the 14 languages,
  byte-for-byte a text the game imported (fr-FR and tr-TR: the `58%`
  probes; the others: the pastes above, unchanged by the new tables).
  The game's own fr-FR copy of OR GENERAL 1 is refused too (at
  `Changement de personnage: Non`), so a fr-FR copy does not paste back
  as it is.
* **A mode switch imports with the language's `On`/`Off` word.** B
  imported exactly where the copies write `Disabled` and `Off` (and
  `Enabled` and `On`) with one word (it-IT `Off`, ko-KR `비활성화`, pl-PL
  `Wył.`, ru-RU `Откл.`; fr-FR `Désactivé` too, whose B stopped at the
  percentage first) and was refused at the first switch everywhere the
  two words differ, as in English. So in those five languages (fr-FR,
  it-IT, ko-KR, pl-PL, ru-RU: `SWITCH_IMPORTED`), and only there,
  OverRust writes a mode or hero switch given as `On` or `Off` (a setting
  the copies showed `Enabled`, `Disabled`, `Yes`, `No`, `On` or `Off`,
  other than `Spawn Health Packs`, a list) with the language's
  `On`/`Off` word: the one text every setting its copies showed `On` (or
  `Off`) has, which there is also the copied word. Read back, that word
  is the copied `Disabled` (or `Enabled`) wherever the copies showed the
  setting so, which the game takes as the same switch. fr-FR is among
  the five by inference: its B was refused at the percentage, after the
  three switch lines (17-19) it had read. Before, such a switch was E0520
  in every other language, as no copy showed it `On` or `Off`. A switch
  given as `Enabled` or `Disabled` is still written with the copied
  word, as in English, where it is refused all the same.
* **Not proven, so not written**: in the nine languages where the
  `On`/`Off` word differs from the copied word (de-DE, es-ES, es-MX,
  ja-JP, pt-BR, th-TH, tr-TR, zh-CN, zh-TW), a switch given as `On` or
  `Off` is E0520, saying that the switch word is not proven to import
  there, and text with it is not read back. That holds for every mode
  and hero switch, the seven settings below included, whose own copies
  showed them `On` or `Off`: a copy proves what the game writes, not what
  it imports. The word those copies use for `On`/`Off` is known (de-DE
  `Ein`/`Aus`, ja-JP `ON`/`OFF`, tr-TR `Açık`/`Kapalı`), but every one of
  them comes from the same seven settings (`No Ammunition Requirement`,
  Escort's `Competitive Rules`, Team Deathmatch's `Enable Perks` and
  `Imbalanced Team Score To Win` for `On`; Assault's `Enable Perks`,
  Team Deathmatch's `Mercy Resurrect Counteracts Kills` and `Self
  Initiated Respawn` for `Off`), the game's copies of the `General`
  switches use other words, and es-MX's `Off` is `No`, its word for
  `No` too. No paste with them has imported. The evidence holds
  `import/import-c.ovr` (B with its switches `On`/`Off`), compiled in the
  five languages, and hand-made probes of it for the nine
  (`import/probe/c-<lang>.txt`).
* What A and B do not cover: hero switches, lists of heroes and maps,
  the `General` block, and any other setting or value. Only A's and
  B's lines are proven to import.
* **Seen once, in English (2027-01-01)**: with Deathmatch the only mode,
  the game's own copy wrote `Game Length In Minutes` and `Score To Win`
  in the `General` block of `modes`. Pasted from there, the game dropped
  both without a message; in the `Deathmatch` block it kept both.
  OverRust copies a `settings` block as written, so it keeps the lines
  where the copy has them, and does not warn.

## Tests

* `locale_settings` unit tests (catalog): a block goes out and comes
  back, partial and on one line too; a missing name refuses the whole
  block; a decimal is not written, and no number is read back, where the
  point is dropped or not known kept; a number has at most one point; a
  word value is not taken from another setting; malformed text is
  refused, not guessed; malformed rows; a percentage goes out as `n%`
  and comes back from it or the copies' form; where a paste of the
  switch word imported, a mode switch given `Off` is written with the
  language's `Off` and reads back as `Off`, and where none has it is
  refused, saying so, and not read back, and so is a switch its copies
  showed `Off`, which goes out and back where the word is proven; its
  copied `Disabled` still
  goes out and back as it was; a list (`Spawn Health Packs`), a setting
  never shown as a switch and the lobby take no `On`/`Off`; `On`/`Off`
  is the language's only when every copy agrees.
* `probe::settings` unit tests: one copy matches only what it proves
  (`Max Spectators` alone, not the two `6` or the three words); the
  presence presets match all six; a name given to two settings is left
  out (this test fails without the set-aside), and so is one shared by
  settings never in one copy; a block whose copies list different
  entries is not matched (fails without the check); how lines split; a
  bare mode line in a section is an empty block, while a list keeps its
  names; blocks the tables do not name pair by the copies they are in
  (and by a header another copy showed), but one copy holding two such
  blocks pairs neither.
* `crates/overrust-compiler/tests/locale_settings.rs`: every built-in
  language has a table; every setting of each table goes out and comes
  back (numbers only where the point is kept; elsewhere they go out and
  are refused on the way back), except, in the nine languages outside
  `SWITCH_IMPORTED`, the mode switches the copies showed `On` or `Off`,
  which are refused as not proven to import and only they (the `heroes`
  block is not in this walk); a build in de-DE writes
  `Max. Anzahl Zuschauer: 3` and reads it back as written with W0708; in
  ja-JP the same build reads back as the English source with no W0708;
  de-DE `1255%` is not read back; English output is byte-identical with
  and without the English language set; ko-KR, es-ES and ru-RU write
  `disabled` in English and read it back; an unknown setting is E0520; a
  decimal is E0520 in de-DE and written in ja-JP; an unreadable block is
  kept with W0708; the `General` block of `modes` (as `verify/` writes
  it) is written in all 14 languages with `58%`; with `Kill Cam: Off` it
  is written with the language's `Off` in the five languages of
  `SWITCH_IMPORTED` (it-IT `Off`) and is E0520, saying the switch word is
  not proven to import, in the nine others (de-DE among them); in ko-KR
  it reads back with no W0708 (its `Off` is its copied `Disabled`, and
  reads back as that); Assault's `Enable Perks: Off` and the heroes'
  `No Ammunition Requirement: On`, which every language's copies showed
  so, are E0520 in de-DE and written in it-IT (read back there with no
  W0708), and de-DE text with `Boni aktivieren: Aus` is not read back
  (W0708, not proven to import).

## Evidence

**`p2/locale-general`** (this update): qualification
`p2-locgen3-2026-12-09` (`C:\OverRust-durable\qual`, SHA256SUMS) at
`23cb5a3`, against `phase2/main` `eb7a04f` (its compiler is that of
`0cbb0cd`; `BASE.txt`). Review: approved at `23cb5a3` after three rounds
(the On/Off switch words were first written silently in all 14
languages, then still through the seven settings whose copies hold
`On`/`Off`; both closed). Runs at `093b1bf` and `86b3176` were stopped
when the branch moved (`p2-locgen-…`, `p2-locgen2-…`, SUPERSEDED.txt).

| Check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 106 suites, 1212 passed, 0 failed |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| Compiled output in English, four modes, 460 inputs | 0 differ |
| Decompile 117 inputs, OverPy corpus 121 programs | 0 differ |
| Behaviour | 0 changed |
| Every `.ovr` of the tree in all 14 languages, 1862 compilations | 262 differ, all programs with a `settings` block the base refuses (E0520) and this branch writes; each of the 262 pastes reads back (`decompile` in that language) with exit 0 and no W0708. 0 differ without a `settings` block |
| Size and work | 0 programs with more work |

The 20 `verify/*.ovr` programs with a `settings` block, compiled in each
of the 14 languages: **262 of 280 compile** (base: 0). The 18 refused:
`promo-o9` in all 14, whose Control block lists a map
(`enabled maps`: `Lijiang Tower`) no table names yet (and which also
hit element names the language gave two elements, Control and Escort,
until the Balanced Overwatch aliases of 2026-12-09 made those names read
as the base mode; see [phase2-C-reader.md](phase2-C-reader.md)); and in tr-TR only, `entities`, `limits`, `nulls` and `v09`,
for the tr-TR element names `Küre` (Sphere and Orb) and `Hız` (Speed Of
and Velocity Of), which have nothing to do with settings. Both element
clashes fail the same way on the base (`eb7a04f`): this branch changes
neither the element tables (`catalog/locales/*.tsv`) nor the Workshop
writer, and the review confirmed these programs are E0520 for the same
element names in the same languages there. No `verify/` program
writes a switch `On` or `Off`, so the switch rule does not change the
count.

**`p2/locale-settings`**: qualification `p2-locset-2026-12-09` (`C:\OverRust-durable\qual`,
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
language with both compilers (the base: no settings names; that branch:
`modes/General` was in no table, since added, above). The tables are
exercised by `locale_settings.rs` and the catalog tests.

## Not yet done

* **Switches `On`/`Off` in nine languages** (de-DE, es-ES, es-MX, ja-JP,
  pt-BR, th-TH, tr-TR, zh-CN, zh-TW): E0520 until a paste with the
  language's `On`/`Off` word imports there. Pasting import check C
  (`verify/locale/settings-import/`, row 2m of `verify/GUIDE.md`) in each and adding the
  languages it imports in to `SWITCH_IMPORTED` lifts it. Hero switches,
  lists and the `General` block are not yet pasted in any language.
* Hero and map list names: the tables have two. The presets of their
  own are row 2m of `verify/GUIDE.md` (`verify/locale/lists/`);
  `verify/promo-o9.ovr` (a Control map list) waits on them.
* `Health Pack Respawn Time Scalar`: no copy shows it (the game left it
  out when `Spawn Health Packs` was `Disabled`); a preset with health
  packs on would.
* What no copy shows: the Team 1 and Team 2 hero groups, dropdown values
  other than those set, extensions (none could be turned on), Data Center
  and the other settings listed in the 2026-12-08 sitting's notes.

## Sitting of 2026-12-09 (row 2m): lists, switches, map lists, tr-TR names

Evidence: `C:\OverRust-durable\evidence\sitting-2026-12-09` (`NOTES.md`
row 2m; `lists/`, `import-c/`). Each language's four list presets
(lists-1..4, after the drops of `Grímsvötn` and `Blizzard World Winter`,
which the game refused as names) were applied in that language and
copied out, beside the same presets copied in English.

* **Names.** `settings_align` matched every language's copies with the
  English ones: 124 names (54 heroes and 70 maps) and 28 block headers
  in each of the 14 languages, 0 unmatched. 133 new lines per table
  (`catalog/locales/settings/<language>.tsv`: 122 names, 11 headers);
  the other 2 names, 17 headers and 1 key agreed with lines already
  there; 0 contradicted one.
* **Switches.** Import check C (`verify/locale/settings-import/c-<language>.ow`)
  imported with no message in the nine languages not yet proven
  (de-DE, es-ES, es-MX, ja-JP, pt-BR, th-TH, tr-TR, zh-CN, zh-TW), so
  `SWITCH_IMPORTED` now holds all 14: a switch `On` or `Off` is written
  in the copied word everywhere, and no longer refused (E0520) or left
  unread (W0708).
* **Map lists.** Each language's copies write one word for `disabled
  maps` under every mode that showed it, and `enabled maps` was shown
  only under Skirmish. A mode's map list the copies did not show takes
  that one word (refused, as before, if the copies wrote more than one).
  Inferred from the copies, not from a paste: the first paste with such
  a block in a language other than English is still to be imported.
  Written and read back alike for every mode, either list, in all 14
  (`a_map_list_takes_the_word_its_language_writes_for_every_mode`).
* **Decimals.** The flag pickup time `2` was copied as `20` in de-DE,
  es-ES, pt-BR and tr-TR and as `2.0` in the other five checked: the
  same split as the tables' `decimal_point` (no in the first four), so
  nothing changes. A number from those four is still not read back.
* **tr-TR names.** The names probe (`names/tr-TR.ow`) imported, and its
  copy in English writes `Hız` as `Speed Of` and `Küre` as `Orb`. Those
  two are now written and read back so; `Velocity Of` and `Sphere`,
  which share the names, are refused (E0520), the message saying that
  the game reads the name as the other (`READ_AS` in
  `crates/overrust-catalog/src/locale.rs`). Shared names: 9 to 7. Read
  back, `Hız` and `Küre` are Speed Of and Orb: that is what the game
  makes of them when the text is pasted, whatever it copied them from.
  Whether a copy writes Velocity Of or Sphere as these names is not
  known; such a copy reads (and pastes) as Speed Of or Orb.

The 21 `verify/*.ovr` programs with a `settings` block in the 14
languages: **291 of 294 compile** (before: 276 of 294). The 3 refused
are `entities`, `limits` and `nulls` in tr-TR, which create a Sphere
effect. `promo-o9` now compiles in all 14.

**`p2/locale-sitting`**: qualification `p2-locs-2026-12-09`
(`C:\OverRust-durable\qual`, SHA256SUMS) at `457fbef`, against
`phase2/main` `db4dd82` (`BASE.txt`). Review: one HIGH finding (a
`disabled maps` block under a mode the copies did not show was written
but not read back) and three MEDIUM findings, fixed in `2bb6938` (the
map-list caveat; the tests; the counts), except the reading of `Hız` and
`Küre`, kept and explained above.

| Check | Result |
|---|---|
| fmt, clippy, MSRV 1.88 | ok |
| Tests (release) | 108 suites, 1233 passed, 0 failed |
| Generators (2000 programs each), fuzz (200000 iterations) | ok |
| Compiled output in English, four modes, 463 inputs | 0 differ |
| Simulate 463 inputs, corpus 121, cost 463 | 0 differ |
| Behaviour | 0 changed |
| Decompile 128 inputs | 10 differ: the tr-TR names probe now reads (was E0700 for `Hız`), and the nine import check C pastes read their switches (the block is still kept as written, W0708, now for a lobby number of a language that drops the decimal point) |
| Every `.ovr` in all 14 languages | 15 differ, all from exit 1 to exit 0: `promo-o9` in all 14 and `v09` in tr-TR, each reading back with no W0708 |
| Size and work | 0 programs with more work |
