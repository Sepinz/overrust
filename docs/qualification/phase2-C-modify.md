# Qualification: the modifications with no operator (Phase II C)

_2026-12-08, branch `p2/locale-modify`, after
[phase2-C-reader.md](phase2-C-reader.md)._

## What changed

`Modify Player Variable`, `Modify Global Variable At Index` and
`Modify Player Variable At Index` had no name in any table: each table
held only the infix form the probe copy showed (`infix: Global.p0.p1 +=
Global.p3`). The game writes that form where the operation has an
operator, and the function form only where it has none (Append To
Array and the like). So each was refused in every language (E0520), and
42 refusals were pinned for them.

A sitting copied the four Modify actions with no operator in all 15
languages, and the aligner took the names from those copies:

| Language | Modify Player Variable | ... At Index |
|---|---|---|
| ja-JP | プレイヤー変数を変更 | インデックスのプレイヤー変数を変更 |
| fr-FR | Modifier une variable de joueur | Modifier une variable de joueur à l’index |
| tr-TR | Oyuncu Değişkeni'ni Değiştir | İndeksteki Oyuncu Değişkeni'ni Değiştir |

es-MX, pt-BR, th-TH and zh-CN translate them as well. de-DE, es-ES,
it-IT, ko-KR, pl-PL, ru-RU and zh-TW write all four in English.
`Modify Global Variable` was already in every table and came out the
same.

Each table changes by three lines and one comment naming the copy.
Nothing else in the tables changed.

* `tests/data/locale-refused.txt`: the 42 lines are gone (re-blessed).
* `modifications_with_no_operator_read_back_in_every_language` replaces
  the test that pinned the refusals. All four forms are written in each
  of the 14 languages with no refusal, read back with every table
  offered, and compared with the English program.

## The sitting

Evidence: `C:\OverRust-durable\evidence\locale-settings-2026-12-08`
(`MANIFEST`, `NOTES.md`).

* In an English client every settings page was changed from its
  default: lobby, modes, maps, all 50 heroes, and the Hero Roster.
  `observed/en-US.txt` is the Copy Settings output, 979 lines.
* The four Modify rules (`../locale-modify-2026-12-08/requests/modify-names.ow`)
  were pasted with the Workshop's Paste Rule. The result was saved as a
  preset, and copied again (`observed/en-US-preset.txt`); its settings
  match `en-US.txt` line for line.
* For each of the 14 other languages: Battle.net text language, a new
  Invite Only custom game, the preset, Copy Settings
  (`observed/<lang>.txt`). Each copy has 831 lines, as the English one
  does.

### The game does not import its own export

Import Settings refused the English copy with the Modify rules
(`requests/preset-paste.txt`):

* "Expected a game mode setting after '222%' on line 28": the error
  points at `Competitive Rules: Enabled` inside the Assault block.
  The general block writes the same setting as `On`.
* With that line removed (`requests/preset-paste-2.txt`): "Expected a
  game mode setting after 'Flag (' on line 43", which is
  `Blitz Flag Locations: Yes` in Capture the Flag.

No further lines were tried: the preset went in through Paste Rule
instead. A settings block OverRust copies through unchanged can
therefore fail to import even when the game wrote it.

## Not captured

* Extensions: Edit Extensions shows 0 points available, so none could
  be turned on.
* Not changed from their defaults:
  * the Weapons Enabled values other than one per hero;
  * the generic combat modifiers on every hero;
  * Control Point E, the 6v6 variants, and the Team 1/Team 2 hero
    groups;
  * dropdown values, Data Center, Max FFA Players, Bounty Target Count,
    Experimental Update and PC Players Only.

## Left

The settings names: the 15 copies hold them, but they are not aligned
yet. Settings are still kept as written when read (W0708) and refused
when written (E0520).
