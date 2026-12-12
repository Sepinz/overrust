# Outline probes (`outline.ow`)

One self-checking mode for the subroutine questions behind `outline`
(`docs/research/phase3/size-study.md` section 9, G1 to G10; G4, the
recursion depth, is check C6 of `verify/calls.ow` and is not repeated).
Source `outline.ovr`, compiled with `--no-opt` so that every
`Call Subroutine` under test is in the paste exactly as written (14
subroutines, 26 `Call Subroutine` actions). 32 rules, 2,898 elements,
101 global variables, largest rule 26 KB. English only. G5 is in the
mode itself (OverRust emits `Abort If Condition Is False` and
`Loop If Condition Is True` as catalog calls), so there is no `g5.ow`.

## Running it in game (about 1 minute)

1. Copy all of `outline.ow`, create a custom game, open **Settings** and
   use the clipboard icon (it has a settings block: **Skirmish**, start
   immediately). Scores are not used, so Skirmish is enough.
2. Start and pick any hero **except Ana, Zenyatta or Mercy**. Do not
   shoot or use abilities during the run (the damage rows filter on the
   mode's own damage, but stay clean).
3. A yellow line asks you to **step out of the spawn room and press
   Interact**. Walk onto open ground, then press Interact.
4. Three bots of the other team appear about 3 m away: **Roadhog** (bot 1:
   damaged twice, then killed), **Mei** (bot 2: rule A of G2, then G10) and
   **Junkrat** (bot 3: rule B of G2, the player caller of G8a). Stand still.
5. About 10 seconds after Interact the G10 lines appear on the right and two
   texts float over Mei, all showing **11**. Three seconds later the mode
   sets Mei's variable to **4242** and moves her 4 m. **Watch the four
   texts**: each must change to 4242, and the two floating texts must
   move with Mei.
6. When the top line says **stage 99** (about 14 s after Interact) and
   the right column ends with `INFO done`, take **one screenshot of the
   whole screen**, with both columns and Mei's texts in view. Note in
   writing what the four G10 texts did (see G10 below).

The top line shows `N passed  N failed`, `report code` (the sum of the
bits of the failed rows) and the stage. Left: PASS (green), FAIL (red),
`??` (yellow, the row's event never fired, so nothing was judged). Right:
INFO rows and the G10 lines. Each grey detail line shows the measured
value with the simulator's prediction in parentheses.

## Rows

Simulator: `overrust simulate outline.ow --seconds 40` (rc.4): **19
passed, 0 failed, report code 0, stage 99**. The simulator creates no
bots; the mode then stands in other players of its four-player world (a
fallback that does nothing in game). Its damage numbers in G3/G7 are
deterministic stand-ins (Event Damage and Attacker are not modelled), so
there only "subroutine equals rule" is predicted, not the amount.

| Row | Bit | Q | Observed | Simulator | PASS would | FAIL would |
|---|---:|---|---|---|---|---|
| G1a | 1 | G1 | global rule makes an effect, calls a subroutine that makes one; after the call the rule's Last Created Entity is the callee's | callee's 1, own 0 (PASS) | lift the G1 touch rule (`outline/touch.rs`, 443 corpus elements) for effects | confirm it, and the simulator (handles treated as global) is wrong |
| G1b | 2 | G1 | global rule makes an effect, then the subroutine reads Last Created Entity: the caller's | caller's 1 (PASS) | as G1a, the other direction | as G1a |
| G6a | 4 | G6 | G1a with a HUD text and Last Text ID | callee's 1, own 0 (PASS) | lift the G1 rule for texts | confirm it |
| G6b | 8 | G6 | G1b with a HUD text and Last Text ID | caller's 1 (PASS) | as G6a | as G6a |
| G1c | 16 | G1/G6 | G1a and G6a from the host's player rule | effect 1/0, text 1/0 (PASS) | lift the G1 rule for player rules (most outlined sequences) | confirm it |
| G1d | 32 | G1/G6 | G1b and G6b from the host's player rule | effect 1, text 1 (PASS) | as G1c | as G1c |
| G2 | 64 | G2 | rule A (Mei) calls O, O calls S, S waits 1 s; rule B (Junkrat) calls O 0.3 s later. Event Player in S after the wait and in O after S returns | A: Mei, Mei; B: Junkrat, Junkrat (PASS) | lift the waiting-callee refusal (+0.08% corpus) | confirm it |
| G3a | 128 | G3 | one `Damage(Roadhog, host, 20)`: the host's Dealt Damage rule calls a subroutine reading Event Player, Victim, Attacker, Event Damage | equal to the rule's reads: host, Roadhog, host, 20 (PASS) | with G3b, lift the G3 same-event restriction for `Victim`-like values (55 elements) | confirm it (and even `Event Player` sharing would be suspect) |
| G3b | 256 | G3 | the same damage: Roadhog's Took Damage rule calls the same subroutine | equal to the rule's reads (Roadhog, Roadhog, host) (PASS) | as G3a | as G3a |
| G9a | 8192 | G9 | Took Damage (17) rule -> L1 -> L2 -> L3: Event Player, Victim, Event Damage in L3 | Roadhog, Roadhog, 17 (PASS) | with G9b, lift the depth cap to three levels (3,908 corpus elements, 0.67 points; T1 then 3.67%) | confirm the cap at two |
| G9b | 16384 | G9 | the rule makes a text, L3 reads Last Text ID (the rule's) and makes one; the rule reads it after the call | 1, 1 (PASS) | as G9a | as G9a |
| G8a | 2048 | G8 | Junkrat's player rule calls a subroutine reading Event Player, then an Ongoing - Global rule calls it | global call: null (shown `0`), player call: Junkrat (PASS) | confirm outline's refusal to share an `Event Player` sequence with a global rule (the value differs by caller) | show the game gives a global call some player: the refusal stays, and the simulator changes |
| G8b | 4096 | G8 | the host's player rule waits 1 s, the global rule calls meanwhile, then the player rule calls | host, 2 global calls (PASS) | confirm `Event Player` shared freely between player rules, also after waits | `Event Player` sequences must not be shared after a wait |
| G5a | 32768 | G5 | `Abort If Condition Is False` in a subroutine, the calling global rule's condition false by then | entered 1, past it 0, caller went on 1 (PASS) | confirm M2's premise (the action tests the calling rule's conditions; it returns one level) | show what it tests instead (read with G5b) |
| G5b | 65536 | G5 | the same, the caller's condition still true | 1, 1, 1 (PASS) | with G5a: the caller's conditions | G5a and G5b both 0 past it: it always aborts; both 1: it tests nothing |
| G5c | 131072 | G5 | control: the same action in the rule itself | entered 1, past it 0 (PASS) | the control holds | the probe is broken, read nothing from G5 |
| G5d | 262144 | G5 | `Loop If Condition Is True` in a subroutine; the caller's condition turns false on the 3rd pass, the 8th pass returns regardless | passes 3, rule entered 1, past the loop 1, caller went on 1 (PASS) | the loop restarts the subroutine and tests the caller's conditions (M2's premise) | passes 8: it ignores the conditions; rule entered > 1: it restarts the calling rule; passes 1: it never loops |
| G7a | 512 | G7 | `Kill(Roadhog, host)`: Roadhog's Died rule calls the G3 subroutine | equal to the rule's reads (Roadhog, Roadhog, host) (PASS) | with G7b and G3, lift the same-event restriction | confirm it |
| G7b | 1024 | G7 | the same kill: the host's Elimination rule calls it | equal to the rule's reads (host, Roadhog, host) (PASS) | as G7a | as G7a |
| G10 | INFO | G10 | a HUD text (orange, "made in the subroutine") and an in-world text ("subroutine N", orange) made inside a subroutine called from Mei's player rule; the same pair made inline (lime green, "made in the rule", "rule N") as the control | not shown by the simulator: it assumes re-evaluation in the creator's context, i.e. both pairs show Mei and change from 11 to 4242, and both floating texts follow her | (all four change and follow) confirm moving re-evaluating creations into outlined subroutines, which outline already does | (the subroutine pair stays at 11, shows another player or stops following while the control changes) a new refusal: re-evaluating `Create ...` actions stay in their rule; the simulator changes |

G5 is probed one level down only, from global rules. M2's refusal to
move the actions themselves stays whatever the result (`Abort` in a
callee returns one level, C2); a G5 PASS only says a *call* to such a
subroutine could move one level deeper if the same holds there.

If a row is `??`, its event did not fire (usually: the host was still in
the spawn room, or a bot was not created). Note it and run again.

## Rebuilding

```
C:/OverRust-durable/bench-tools/overrust-rc4.exe compile outline.ovr --no-opt -o outline.ow
C:/OverRust-durable/bench-tools/overrust-rc4.exe simulate outline.ow --seconds 40
```

Compiler `overrust 1.0.0-rc.4`, sha256
`27112256c8a936544d6853d512d57e57089dd66b13c47708a87bfaa95cf34c5f`.
`outline.ow` sha256
`ba023a93dc524dc7cffd002b9966aa6477f3567796ac7f367daba44b4bb06d39`.
It compiles with four warnings (W0605 three times, W0607 once): the
probes create texts and effects and append to a log on purpose, once
each.

In G8 the global rule calls `call_subroutine(g8_read)`, the catalog form:
the direct call `g8_read()` is refused (E0504, Event Player followed into
the subroutine). The Workshop text is the same `Call Subroutine(g8_read)`.
