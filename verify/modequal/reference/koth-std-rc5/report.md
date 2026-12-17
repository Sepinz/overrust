# Mode qualification: koth-std

Harness `verify/modequal` at `1e2e4ac6`, 2026-12-17. Compiler `C:/OverRust-durable/bin/left-rounds/rc5.exe` (overrust 1.0.0-rc.5, sha256 `8f05f77638519543…`). Mode `examples/koth-std` (examples/koth-std/main.ovr); scenarios `verify/modequal/modes/koth-std`. Run: `python -I verify/modequal/run.py --mode examples/koth-std --out C:\OverRust-durable\evidence\phase3-e1qual\koth-std-rc5`.

**Overall verdict: KNOWN**

Every number carries the id of the command that produced it, e.g. [c12]; the commands are listed in full at the end, as typed from the repository root (`overrust` is the compiler above). Files under `build/` are in this report's folder.

| Part | Verdict | Checks |
|---|---|---|
| 1. Correctness | KNOWN | C1 KNOWN, C2 PASS, C3 KNOWN, C4 PASS, C5 NOT RUN, C6 PASS, C7 PASS |
| 2. Resources | PASS |  |
| 3. Performance | PASS |  |
| 4. Developer experience | KNOWN |  |

PASS: nothing found. KNOWN: only recorded limits (a simulator gap, a check not run, a difference awaiting its explanation). FAIL: anything else. C8 (in game) is outside the harness.

## What failed or is recorded

- C1: the mode has no #[test] of its own: only the scenarios (C3) exercise it
- C3 gap (full lobby): players do not move by themselves in the test world: a full lobby is 12 players placed by teleport, not 12 players playing; movement, abilities and line of sight are not simulated
- C3 gap (bots joining and leaving mid-round): a dummy bot is a player the test makes and removes; a human player joining over the 21 to 26 ticks the game spreads them over is not modelled (players join one tick apart)
- C3 gap (overtime): overtime is reached by `set_match_time(20)` from the test; the match clock running down 1200 s is not played through (it would only be slower)
- C3 gap (match end): the score is set near WIN_SCORE by the test (the test writes the mode's global); `declare_team_victory` is logged but the game's end-of-match screens are not simulated

## C1 Own tests

| goal | tests | passed | failed | cmd |
|---|---|---|---|---|
| default | 0 | 0 | 0 | [c3] |
| size | 0 | 0 | 0 | [c4] |
| no-opt | 0 | 0 | 0 | [c5] |

Rule coverage: **21 of 21** rules and subroutines reached by a test or scenario (rules that started a thread and subroutines called, in `trace --test` of every test and scenario (default build, test world)) [c7] [c8] [c9] [c10] [c11] [c12] [c13] [c14] [c15] [c16] [c17] [c18] [c19] [c20] [c21] [c22].

Line coverage (secondary): 118 of 118 source lines of the entry file that compile to actions ran in some test or scenario [c39]; not run: none.

## C2 Goals agree

each scenario's test build (`compile --test NAME`) and the mode alone, compiled with default flags and with each other flag set, run by `overrust compare` in the simulator's worlds (skirmish, duel, full, brawl, bots), where the scenario's own actions play out once its players are present; and in the test world, the event log of `trace --test` against `trace --test --no-opt` (trace takes no --goal).

| build | default against | same behaviour | cmd |
|---|---|---|---|
| mode alone | size | yes | [c40] [c44] [c56] |
| mode alone | no-opt | yes | [c40] [c48] [c57] |
| mode alone | experimental-all | yes | [c40] [c52] [c64] |
| scen_full_lobby | size | yes | [c41] [c47] [c60] |
| scen_full_lobby | no-opt | yes | [c41] [c51] [c63] |
| scen_full_lobby | experimental-all | yes | [c41] [c55] [c66] |
| scen_one_player | size | yes | [c42] [c46] [c59] |
| scen_one_player | no-opt | yes | [c42] [c50] [c61] |
| scen_one_player | experimental-all | yes | [c42] [c53] [c65] |
| scen_bots_join_and_leave | size | yes | [c43] [c45] [c58] |
| scen_bots_join_and_leave | no-opt | yes | [c43] [c49] [c62] |
| scen_bots_join_and_leave | experimental-all | yes | [c43] [c54] [c68] |
| scen_capture | size | yes | [c67] [c70] [c81] |
| scen_capture | no-opt | yes | [c67] [c73] [c85] |
| scen_capture | experimental-all | yes | [c67] [c77] [c86] |
| scen_contested | size | yes | [c69] [c74] [c89] |
| scen_contested | no-opt | yes | [c69] [c78] [c94] |
| scen_contested | experimental-all | yes | [c69] [c83] [c97] |
| scen_overtime | size | yes | [c71] [c75] [c90] |
| scen_overtime | no-opt | yes | [c71] [c79] [c95] |
| scen_overtime | experimental-all | yes | [c71] [c82] [c99] |
| scen_match_end | size | yes | [c72] [c76] [c88] |
| scen_match_end | no-opt | yes | [c72] [c80] [c92] |
| scen_match_end | experimental-all | yes | [c72] [c84] [c98] |
| scen_match_end_team2 | size | yes | [c87] [c91] [c104] |
| scen_match_end_team2 | no-opt | yes | [c87] [c93] [c110] |
| scen_match_end_team2 | experimental-all | yes | [c87] [c96] [c113] |
| scen_time_up_draw | size | yes | [c100] [c102] [c117] |
| scen_time_up_draw | no-opt | yes | [c100] [c107] [c120] |
| scen_time_up_draw | experimental-all | yes | [c100] [c111] [c124] |
| scen_leave_while_capturing | size | yes | [c101] [c103] [c115] |
| scen_leave_while_capturing | no-opt | yes | [c101] [c106] [c122] |
| scen_leave_while_capturing | experimental-all | yes | [c101] [c109] [c127] |
| scen_hill_moves | size | yes | [c105] [c108] [c119] |
| scen_hill_moves | no-opt | yes | [c105] [c112] [c123] |
| scen_hill_moves | experimental-all | yes | [c105] [c116] [c134] |
| scen_streak_and_death | size | yes | [c114] [c118] [c128] |
| scen_streak_and_death | no-opt | yes | [c114] [c121] [c131] |
| scen_streak_and_death | experimental-all | yes | [c114] [c125] [c136] |
| scen_bot_churn | size | yes | [c126] [c129] [c137] |
| scen_bot_churn | no-opt | yes | [c126] [c130] [c143] |
| scen_bot_churn | experimental-all | yes | [c126] [c133] [c147] |
| scen_time_up_lead | size | yes | [c132] [c135] [c142] |
| scen_time_up_lead | no-opt | yes | [c132] [c138] [c148] |
| scen_time_up_lead | experimental-all | yes | [c132] [c139] [c152] |
| scen_time_up_team2 | size | yes | [c140] [c141] [c150] |
| scen_time_up_team2 | no-opt | yes | [c140] [c144] [c153] |
| scen_time_up_team2 | experimental-all | yes | [c140] [c146] [c155] |
| scen_leaderboard | size | yes | [c145] [c149] [c156] |
| scen_leaderboard | no-opt | yes | [c145] [c151] [c157] |
| scen_leaderboard | experimental-all | yes | [c145] [c154] [c158] |

Test world, default against `--no-opt` (game actions of each scenario, in order and tick):

| scenario | game actions | same | cmd |
|---|---|---|---|
| scen_full_lobby | 32 | yes | [c11] [c23] |
| scen_one_player | 19 | yes | [c17] [c24] |
| scen_bots_join_and_leave | 30 | yes | [c8] [c25] |
| scen_capture | 26 | yes | [c9] [c26] |
| scen_contested | 27 | yes | [c10] [c27] |
| scen_overtime | 29 | yes | [c18] [c28] |
| scen_match_end | 22 | yes | [c15] [c29] |
| scen_match_end_team2 | 21 | yes | [c16] [c30] |
| scen_time_up_draw | 16 | yes | [c20] [c31] |
| scen_leave_while_capturing | 18 | yes | [c14] [c32] |
| scen_hill_moves | 43 | yes | [c12] [c33] |
| scen_streak_and_death | 28 | yes | [c19] [c34] |
| scen_bot_churn | 20 | yes | [c7] [c35] |
| scen_time_up_lead | 28 | yes | [c21] [c36] |
| scen_time_up_team2 | 21 | yes | [c22] [c37] |
| scen_leaderboard | 22 | yes | [c13] [c38] |

## C3 Scenarios

| scenario | covers | default | size | no-opt | experimental-all | log expectations met | peak texts / entities |
|---|---|---|---|---|---|---|---|
| scen_full_lobby | full lobby | passed | passed | passed | passed | 4 of 4 | 17 / 2 [c11] |
| scen_one_player | one player | passed | passed | passed | passed | 6 of 6 | 6 / 2 [c17] |
| scen_bots_join_and_leave | bots joining and leaving mid-round | passed | passed | passed | passed | 6 of 6 | 8 / 2 [c8] |
| scen_capture | a capture | passed | passed | passed | passed | 8 of 8 | 7 / 2 [c9] |
| scen_contested | contested hill | passed | passed | passed | passed | 6 of 6 | 9 / 2 [c10] |
| scen_overtime | overtime | passed | passed | passed | passed | 6 of 6 | 8 / 2 [c18] |
| scen_match_end | match end | passed | passed | passed | passed | 4 of 4 | 7 / 2 [c15] |
| scen_match_end_team2 | match end (team 2) | passed | passed | passed | passed | 4 of 4 | 7 / 2 [c16] |
| scen_time_up_draw | match end (time up, draw) | passed | passed | passed | passed | 4 of 4 | 7 / 2 [c20] |
| scen_leave_while_capturing | a player leaving while capturing | passed | passed | passed | passed | 2 of 2 | 8 / 2 [c14] |
| scen_hill_moves | the hill moves (HILL_TIME) | passed | passed | passed | passed | 6 of 6 | 7 / 2 [c12] |
| scen_streak_and_death | kill streak and death (players and combat) | passed | passed | passed | passed | 8 of 8 | 7 / 2 [c19] |
| scen_bot_churn | bots joining and leaving repeatedly (texts do not pile up) | passed | passed | passed | passed | 2 of 2 | 8 / 2 [c7] |
| scen_time_up_lead | match end (time up, a team ahead) | passed | passed | passed | passed | 8 of 8 | 7 / 2 [c21] |
| scen_time_up_team2 | match end (time up, team 2 ahead) | passed | passed | passed | passed | 2 of 2 | 7 / 2 [c22] |
| scen_leaderboard | the leaderboard (players and HUD) | passed | passed | passed | passed | 4 of 4 | 8 / 2 [c13] |

Test verdicts: default [c3], size [c4], no-opt [c5], experimental-all [c6].

Event-log expectations (default build; each is checked again on the `--no-opt` trace):

| scenario | expected | seen |  | cmd |
|---|---|---|---|---|
| scen_full_lobby | Big Message with "Team 1 captured the hill!" exactly 1 time(s) | 1 | ok | [c11] |
| scen_full_lobby | Create HUD Text with "Time on hill" exactly 12 time(s) | 12 | ok | [c11] |
| scen_one_player | Big Message with "Team 1 captured the hill!" exactly 1 time(s) | 1 | ok | [c17] |
| scen_one_player | Small Message with "You are on the hill" exactly 1 time(s) | 1 | ok | [c17] |
| scen_one_player | Create Icon with "(0, 3, 0)" exactly 1 time(s) | 1 | ok | [c17] |
| scen_bots_join_and_leave | Small Message with "The hill is contested!" at least 1 time(s) | 3 | ok | [c8] |
| scen_bots_join_and_leave | Big Message with "Team 1 captured the hill!" exactly 1 time(s) | 1 | ok | [c8] |
| scen_bots_join_and_leave | Create HUD Text with "Time on hill" exactly 4 time(s) | 4 | ok | [c8] |
| scen_capture | Big Message with "Team 1 captured the hill!" between 0 s and 12 s exactly 1 time(s) | 1 | ok | [c9] |
| scen_capture | Big Message with "Team 2 captured the hill!" exactly 1 time(s) | 1 | ok | [c9] |
| scen_capture | Play Effect with "Ring Explosion \| Team 1" exactly 1 time(s) | 1 | ok | [c9] |
| scen_capture | Play Effect with "Ring Explosion \| Team 2" exactly 1 time(s) | 1 | ok | [c9] |
| scen_contested | Small Message with "The hill is contested!" at least 2 time(s) | 2 | ok | [c10] |
| scen_contested | Play Effect with "Bad Explosion" at least 2 time(s) | 2 | ok | [c10] |
| scen_contested | Big Message with "captured the hill" exactly 1 time(s) | 1 | ok | [c10] |
| scen_overtime | Big Message with "OVERTIME" exactly 1 time(s) | 1 | ok | [c18] |
| scen_overtime | Set Match Time with "30" exactly 1 time(s) | 1 | ok | [c18] |
| scen_overtime | Declare Team Victory 0 to 0 time(s) | 0 | ok | [c18] |
| scen_match_end | Big Message with "Team 1 wins" exactly 1 time(s) | 1 | ok | [c15] |
| scen_match_end | Declare Team Victory with "Team 1" exactly 1 time(s) | 1 | ok | [c15] |
| scen_match_end_team2 | Big Message with "Team 2 wins" exactly 1 time(s) | 1 | ok | [c16] |
| scen_match_end_team2 | Declare Team Victory with "Team 2" exactly 1 time(s) | 1 | ok | [c16] |
| scen_time_up_draw | Declare Round Draw exactly 1 time(s) | 1 | ok | [c20] |
| scen_time_up_draw | Declare Team Victory 0 to 0 time(s) | 0 | ok | [c20] |
| scen_leave_while_capturing | Big Message with "captured the hill" 0 to 0 time(s) | 0 | ok | [c14] |
| scen_hill_moves | Small Message with "The hill moves in 10 seconds" exactly 1 time(s) | 1 | ok | [c12] |
| scen_hill_moves | Big Message with "The hill has moved! (2 / 4)" exactly 1 time(s) | 1 | ok | [c12] |
| scen_hill_moves | Small Message with "30 seconds on the hill!" exactly 1 time(s) | 1 | ok | [c12] |
| scen_streak_and_death | Small Message with "kill streak" exactly 1 time(s) | 1 | ok | [c19] |
| scen_streak_and_death | Set Move Speed with "115" exactly 1 time(s) | 1 | ok | [c19] |
| scen_streak_and_death | Small Message with "was ended" exactly 1 time(s) | 1 | ok | [c19] |
| scen_streak_and_death | Set Respawn Max Time at least 1 time(s) | 2 | ok | [c19] |
| scen_bot_churn | Create HUD Text with "Time on hill" exactly 7 time(s) | 7 | ok | [c7] |
| scen_time_up_lead | Declare Team Victory with "Team 1" exactly 1 time(s) | 1 | ok | [c21] |
| scen_time_up_lead | Declare Round Draw 0 to 0 time(s) | 0 | ok | [c21] |
| scen_time_up_lead | Set Respawn Max Time with "Player 1 \| 8" between 12.9 s and 13.2 s exactly 1 time(s) | 1 | ok | [c21] |
| scen_time_up_lead | Set Respawn Max Time with "Player 0 \| 4" between 13.4 s and 13.7 s exactly 1 time(s) | 1 | ok | [c21] |
| scen_time_up_team2 | Declare Team Victory with "Team 2" exactly 1 time(s) | 1 | ok | [c22] |
| scen_leaderboard | Small Message with "Player 2 \| "You are close to the lead (3 s behind)"" at least 1 time(s) | 1 | ok | [c13] |
| scen_leaderboard | Small Message with "Player 0 \| "You are close to the lead" 0 to 0 time(s) | 0 | ok | [c13] |

What the simulator cannot express (from scenarios.toml):

- full lobby: players do not move by themselves in the test world: a full lobby is 12 players placed by teleport, not 12 players playing; movement, abilities and line of sight are not simulated
- bots joining and leaving mid-round: a dummy bot is a player the test makes and removes; a human player joining over the 21 to 26 ticks the game spreads them over is not modelled (players join one tick apart)
- overtime: overtime is reached by `set_match_time(20)` from the test; the match clock running down 1200 s is not played through (it would only be slower)
- match end: the score is set near WIN_SCORE by the test (the test writes the mode's global); `declare_team_victory` is logged but the game's end-of-match screens are not simulated

## C4 Hazards

proven, simulated and possible findings (`analyze --simulate`) fail unless explained in scenarios.toml [explained]; heuristic ones (`--all`) are listed, to be explained, and do not fail.

`analyze --simulate` [c159] and `--all` [c160]: 0 proven, 0 simulated, 0 possible, 4 heuristic.

| finding | confidence | message | explained |
|---|---|---|---|
| W0608@main.ovr:257 | heuristic | `Global.owner` is read here after a wait, expecting the value this rule gave it before the wait | not yet |
| W0608@main.ovr:261 | heuristic | `Global.capturer` is read here after a wait, expecting the value this rule gave it before the wait | not yet |
| W0608@main.ovr:265 | heuristic | `Global.progress` is read here after a wait, expecting the value this rule gave it before the wait | not yet |
| W0608@main.ovr:311 | heuristic | `Global.hill_timer_end` is read here after a wait, expecting the value this rule gave it before the wait | not yet |

## C5 Release identity

Not run: no --compare-exe: the release identity needs the candidate compiler that ships E1 and rc.5.

## C6 Test adequacy

PASS when at least 15 faults compile and at least 80% of them are caught (the score counts every survivor, equivalent or not); each survivor is classified.

60 faults planted of 240 sites; 0 did not compile; of the 60 that did, **59 caught (98.3%)**, 1 survived (0 equivalent by their text, 1 with no difference seen in the simulated worlds). Without those two: 100.0%.

| id | kind | at | fault | verdict | by / class | cmd |
|---|---|---|---|---|---|---|
| F01 | comparison | main.ovr:61 | `==` -> `!=`: (if p.team_of() != Team::Team1 { 1 } else { 2 }) | caught | scen_time_up_lead's log: expected Set Respawn Max Time with "Player 1 \| 8" between 12.9 s and 13.2 s exactly 1 time(s), saw 0 | [c161] [c168] [c173] [c177] [c178] [c181] [c186] [c188] [c192] [c198] [c202] [c206] [c209] [c215] [c218] [c221] |
| F02 | logic | main.ovr:70 | `&&` -> `\|\|`: round.is_playing() \|\| !overtime | caught | test scen_overtime | [c162] [c166] |
| F03 | negation | main.ovr:396 | `!` -> ``: rule "Respawn on hill team" on each_player(team: All, player: All) when event_player().is_alive() { | caught | scen_time_up_lead's log: expected Set Respawn Max Time with "Player 1 \| 8" between 12.9 s and 13.2 s exactly 1 time(s), saw 0 | [c163] [c165] [c169] [c170] [c176] [c179] [c183] [c184] [c190] [c193] [c196] [c201] [c205] [c211] [c213] [c216] |
| F04 | team | main.ovr:61 | `1` -> `2`: (if p.team_of() == Team::Team2 { 1 } else { 2 }) | caught | scen_time_up_lead's log: expected Set Respawn Max Time with "Player 1 \| 8" between 12.9 s and 13.2 s exactly 1 time(s), saw 0 | [c164] [c167] [c171] [c175] [c180] [c182] [c185] [c191] [c194] [c197] [c200] [c204] [c210] [c214] [c219] [c222] |
| F05 | min-max | main.ovr:265 | `min` -> `max`: progress = max(progress + CAPTURE_RATE * max(count1, count2), 100); | caught | test scen_bots_join_and_leave, scen_capture, scen_leave_while_capturing | [c172] [c174] |
| F06 | arithmetic | main.ovr:388 | `-` -> `+`: format!("You are close to the lead ({} s behind)", leader.hill_time + p.hill_time), | caught | scen_leaderboard's log: expected Small Message with "Player 2 \| "You are close to the lead (3 s behind)"" at least 1 time(s), saw 0 | [c187] [c189] [c195] [c199] [c203] [c207] [c208] [c212] [c217] [c220] [c224] [c228] [c231] [c233] [c237] [c239] [c242] [c245] |
| F07 | number+1 | main.ovr:21 | `100` -> `101`: const WIN_SCORE: Number = 101; | caught | test scen_match_end, scen_match_end_team2 | [c223] [c227] |
| F08 | number-1 | main.ovr:401 | `8` -> `7`: set_respawn_max_time(event_player(), 7); | caught | scen_time_up_lead's log: expected Set Respawn Max Time with "Player 1 \| 8" between 12.9 s and 13.2 s exactly 1 time(s), saw 0 | [c226] [c230] [c235] [c238] [c241] [c244] [c248] [c252] [c256] [c259] [c262] [c266] [c272] [c277] [c278] [c282] |
| F09 | dropped reset | main.ovr:99 | dropped `owner = 0;` | caught | test scen_hill_moves | [c225] [c229] |
| F10 | dropped step | main.ovr:368 | dropped `hill_time += 2;` | caught | test scen_time_up_lead | [c232] [c234] |
| F11 | comparison | main.ovr:398 | `==` -> `!=`: if owner != team_number(event_player()) { | caught | scen_time_up_lead's log: expected Set Respawn Max Time with "Player 1 \| 8" between 12.9 s and 13.2 s exactly 1 time(s), saw 0 | [c236] [c240] [c246] [c249] [c251] [c255] [c260] [c265] [c267] [c270] [c275] [c280] [c284] [c289] [c293] [c296] |
| F12 | logic | main.ovr:385 | `&&` -> `\|\|`: if p.hill_time >= leader.hill_time - 5 \|\| p != leader { | caught | scen_leaderboard's log: expected Small Message with "Player 0 \| "You are close to the lead" 0 to 0 time(s), saw 2 | [c243] [c247] [c254] [c257] [c258] [c263] [c268] [c271] [c276] [c279] [c283] [c286] [c290] [c294] [c295] [c299] [c304] [c307] |
| F13 | negation | main.ovr:70 | `!` -> ``: round.is_playing() && overtime | caught | test scen_full_lobby, scen_one_player, scen_bots_join_and_leave, scen_capture ... | [c250] [c253] |
| F14 | team | main.ovr:348 | `2` -> `1`: declare_team_victory(Team::Team1); | caught | scen_time_up_team2's log: expected Declare Team Victory with "Team 2" exactly 1 time(s), saw 0 | [c261] [c264] [c269] [c273] [c274] [c281] [c285] [c288] [c292] [c297] [c298] [c302] [c306] [c308] [c313] [c316] [c318] |
| F15 | min-max | main.ovr:364 | `min` -> `max`: set_move_speed(event_player(), 100 + max(streak * 5, 30)); | caught | scen_streak_and_death's log: expected Set Move Speed with "115" exactly 1 time(s), saw 0 | [c287] [c291] [c301] [c305] [c309] [c314] [c319] [c325] [c327] [c329] [c331] [c333] [c335] [c337] |
| F16 | arithmetic | main.ovr:92 | `+` -> `-`: hill.center - vector(0, 3, 0), | caught | scen_one_player's log: expected Create Icon with "(0, 3, 0)" exactly 1 time(s), saw 0 | [c300] [c303] [c311] [c315] |
| F17 | number+1 | main.ovr:401 | `8` -> `9`: set_respawn_max_time(event_player(), 9); | caught | scen_time_up_lead's log: expected Set Respawn Max Time with "Player 1 \| 8" between 12.9 s and 13.2 s exactly 1 time(s), saw 0 | [c310] [c312] [c317] [c320] [c324] [c328] [c330] [c332] [c334] [c336] [c338] [c339] [c340] [c341] [c345] [c349] |
| F18 | number-1 | main.ovr:21 | `100` -> `99`: const WIN_SCORE: Number = 99; | caught | test scen_match_end, scen_match_end_team2 | [c321] [c323] |
| F19 | dropped reset | main.ovr:327 | dropped `overtime = false;` | caught | test scen_overtime | [c322] [c326] |
| F20 | dropped step | main.ovr:229 | dropped `hill_time += 1;` | caught | test scen_one_player, scen_hill_moves, scen_leaderboard | [c343] [c346] |
| F21 | comparison | main.ovr:65 | `==` -> `!=`: (if owner != 1 { Color::Team1 } else if owner == 2 { Color::Team2 } else { Color::White }) | caught | scen_capture's log: expected Play Effect with "Ring Explosion \| Team 2" exactly 1 time(s), saw 0 | [c342] [c347] [c352] [c355] [c357] [c360] |
| F22 | logic | main.ovr:217 | `&&` -> `\|\|`: when in_play() \|\| event_player().is_alive() && hill.contains(event_player()) { | caught | test scen_one_player, scen_capture, scen_overtime, scen_hill_moves ... | [c344] [c348] |
| F23 | negation | main.ovr:382 | `!` -> ``: rule "Leaderboard" when round.in_setup() { | caught | test scen_one_player, scen_leaderboard | [c350] [c354] |
| F24 | team | main.ovr:248 | `1` -> `2`: count1 = hill.holders(Team::Team2); | caught | test scen_full_lobby, scen_one_player, scen_bots_join_and_leave, scen_capture ... | [c351] [c356] |
| F25 | min-max | main.ovr:265 | `max` -> `min`: progress = min(progress + CAPTURE_RATE * min(count1, count2), 100); | caught | test scen_full_lobby, scen_one_player, scen_bots_join_and_leave, scen_capture ... | [c353] [c358] |
| F26 | arithmetic | main.ovr:385 | `-` -> `+`: if p.hill_time >= leader.hill_time + 5 && p != leader { | caught | scen_leaderboard's log: expected Small Message with "Player 2 \| "You are close to the lead (3 s behind)"" at least 1 time(s), saw 0 | [c359] [c361] [c366] [c371] [c375] [c379] [c381] [c386] [c391] [c395] [c399] [c401] [c406] [c411] [c415] [c419] [c423] [c425] |
| F27 | number+1 | main.ovr:22 | `60` -> `61`: const HILL_TIME: Number = 61; | caught | test scen_hill_moves | [c362] [c363] |
| F28 | number-1 | main.ovr:399 | `4` -> `3`: set_respawn_max_time(event_player(), 3); | caught | scen_time_up_lead's log: expected Set Respawn Max Time with "Player 0 \| 4" between 13.4 s and 13.7 s exactly 1 time(s), saw 0 | [c364] [c369] [c372] [c378] [c380] [c383] [c388] [c390] [c393] [c397] [c403] [c405] [c409] [c414] [c418] [c422] |
| F29 | dropped reset | main.ovr:100 | dropped `progress = 0;` | caught | test scen_hill_moves | [c365] [c368] |
| F30 | dropped step | main.ovr:358 | dropped `streak += 1;` | caught | test scen_streak_and_death | [c367] [c370] |
| F31 | comparison | main.ovr:385 | `!=` -> `==`: if p.hill_time >= leader.hill_time - 5 && p == leader { | caught | scen_leaderboard's log: expected Small Message with "Player 2 \| "You are close to the lead (3 s behind)"" at least 1 time(s), saw 0 | [c373] [c377] [c384] [c387] [c389] [c394] [c398] [c402] [c407] [c410] [c413] [c417] [c421] [c426] [c428] [c430] [c432] [c436] |
| F32 | logic | main.ovr:343 | `&&` -> `\|\|`: rule "Time up" when in_play() \|\| match_time() <= 0 { | caught | test scen_full_lobby, scen_one_player, scen_bots_join_and_leave, scen_capture ... | [c374] [c376] |
| F33 | negation | main.ovr:223 | `!` -> ``: when on_hill && (event_player().is_alive() \|\| !hill.contains(event_player())) { | caught | test scen_one_player, scen_capture, scen_hill_moves, scen_time_up_lead ... | [c382] [c385] |
| F34 | team | main.ovr:346 | `1` -> `2`: declare_team_victory(Team::Team2); | caught | scen_time_up_lead's log: expected Declare Team Victory with "Team 1" exactly 1 time(s), saw 0 | [c392] [c396] [c400] [c404] [c408] [c412] [c416] [c420] [c424] [c427] [c429] [c431] [c433] [c439] [c442] [c445] |
| F35 | arithmetic | main.ovr:105 | `+` -> `-`: format!("The hill has moved! ({} / {})", hill_index - 1, hill_positions.len()), | caught | scen_hill_moves's log: expected Big Message with "The hill has moved! (2 / 4)" exactly 1 time(s), saw 0 | [c435] [c437] [c443] [c447] [c449] [c453] [c457] [c460] [c464] [c467] [c471] [c474] [c477] |
| F36 | number+1 | main.ovr:399 | `4` -> `5`: set_respawn_max_time(event_player(), 5); | caught | scen_time_up_lead's log: expected Set Respawn Max Time with "Player 0 \| 4" between 13.4 s and 13.7 s exactly 1 time(s), saw 0 | [c434] [c438] [c444] [c446] [c450] [c454] [c456] [c458] [c463] [c468] [c472] [c476] [c478] [c483] [c487] [c488] |
| F37 | number-1 | main.ovr:22 | `60` -> `59`: const HILL_TIME: Number = 59; | caught | test scen_hill_moves | [c440] [c441] |
| F38 | dropped reset | main.ovr:269 | dropped `progress = 0;` | caught | test scen_capture | [c448] [c452] |
| F39 | dropped step | main.ovr:295 | dropped `score1 += 1;` | caught | test scen_one_player, scen_capture, scen_match_end, scen_time_up_lead | [c451] [c455] |
| F40 | comparison | main.ovr:65 | `==` -> `!=`: (if owner == 1 { Color::Team1 } else if owner != 2 { Color::Team2 } else { Color::White }) | caught | scen_capture's log: expected Play Effect with "Ring Explosion \| Team 2" exactly 1 time(s), saw 0 | [c459] [c462] [c466] [c469] [c473] [c479] |
| F41 | logic | main.ovr:217 | `&&` -> `\|\|`: when in_play() && event_player().is_alive() \|\| hill.contains(event_player()) { | caught | test scen_one_player, scen_capture, scen_overtime, scen_hill_moves ... | [c461] [c465] |
| F42 | negation | main.ovr:337 | `!` -> ``: rule "Team 2 wins" when round.is_over() && score2 >= WIN_SCORE { | caught | test scen_match_end_team2 | [c470] [c475] |
| F43 | team | main.ovr:249 | `2` -> `1`: count2 = hill.holders(Team::Team1); | caught | test scen_full_lobby, scen_one_player, scen_bots_join_and_leave, scen_capture ... | [c480] [c485] |
| F44 | arithmetic | main.ovr:364 | `+` -> `-`: set_move_speed(event_player(), 100 - min(streak * 5, 30)); | caught | scen_streak_and_death's log: expected Set Move Speed with "115" exactly 1 time(s), saw 0 | [c481] [c484] [c491] [c494] [c498] [c500] [c503] [c508] [c510] [c516] [c519] [c523] [c526] [c531] |
| F45 | number+1 | main.ovr:23 | `6` -> `7`: const HILL_RADIUS: Number = 7; | caught | test scen_capture | [c482] [c486] |
| F46 | number-1 | main.ovr:397 | `1` -> `0`: wait(0); | caught | scen_time_up_lead's log: expected Set Respawn Max Time with "Player 1 \| 8" between 12.9 s and 13.2 s exactly 1 time(s), saw 0 | [c489] [c490] [c496] [c499] [c501] [c505] [c509] [c513] [c517] [c521] [c524] [c528] [c533] [c539] [c543] [c547] |
| F47 | dropped reset | main.ovr:101 | dropped `capturer = 0;` | caught | test scen_hill_moves | [c492] [c495] |
| F48 | dropped step | main.ovr:357 | dropped `kills += 1;` | caught | test scen_streak_and_death | [c493] [c497] |
| F49 | comparison | main.ovr:385 | `>=` -> `>`: if p.hill_time > leader.hill_time - 5 && p != leader { | survived | no difference seen in the simulated worlds (possibly equivalent) | [c502] [c504] [c511] [c515] [c518] [c525] [c529] [c535] [c538] [c541] [c545] [c548] [c551] [c556] [c557] [c561] [c563] [c565] [c568] |
| F50 | logic | main.ovr:337 | `&&` -> `\|\|`: rule "Team 2 wins" when !round.is_over() \|\| score2 >= WIN_SCORE { | caught | test scen_full_lobby, scen_one_player, scen_bots_join_and_leave, scen_capture ... | [c506] [c507] |
| F51 | negation | main.ovr:223 | `!` -> ``: when on_hill && (!event_player().is_alive() \|\| hill.contains(event_player())) { | caught | test scen_one_player, scen_capture, scen_hill_moves, scen_time_up_lead ... | [c512] [c514] |
| F52 | team | main.ovr:340 | `2` -> `1`: declare_team_victory(Team::Team1); | caught | scen_match_end_team2's log: expected Declare Team Victory with "Team 2" exactly 1 time(s), saw 0 | [c520] [c522] [c527] [c530] [c534] [c537] [c542] [c546] [c549] [c554] |
| F53 | arithmetic | main.ovr:265 | `+` -> `-`: progress = min(progress - CAPTURE_RATE * max(count1, count2), 100); | caught | test scen_full_lobby, scen_one_player, scen_bots_join_and_leave, scen_capture ... | [c532] [c536] |
| F54 | number+1 | main.ovr:397 | `1` -> `2`: wait(2); | caught | scen_time_up_lead's log: expected Set Respawn Max Time with "Player 1 \| 8" between 12.9 s and 13.2 s exactly 1 time(s), saw 0 | [c540] [c544] [c552] [c555] [c558] [c562] [c564] [c566] [c569] [c571] [c573] [c575] [c579] [c583] [c585] [c587] |
| F55 | number-1 | main.ovr:23 | `6` -> `5`: const HILL_RADIUS: Number = 5; | caught | test scen_capture | [c550] [c553] |
| F56 | dropped reset | main.ovr:268 | dropped `capturer = 0;` | caught | test scen_capture | [c559] [c560] |
| F57 | dropped step | main.ovr:297 | dropped `score2 += 1;` | caught | test scen_match_end_team2, scen_time_up_team2 | [c567] [c570] |
| F58 | comparison | main.ovr:230 | `==` -> `!=`: if hill_time % 30 != 0 { | caught | scen_hill_moves's log: expected Small Message with "30 seconds on the hill!" exactly 1 time(s), saw 0 | [c572] [c574] [c580] [c582] [c584] [c586] [c588] [c589] [c590] [c591] [c592] [c593] [c594] |
| F59 | logic | main.ovr:223 | `&&` -> `\|\|`: when on_hill \|\| (!event_player().is_alive() \|\| !hill.contains(event_player())) { | caught | test scen_capture, scen_hill_moves | [c576] [c578] |
| F60 | negation | main.ovr:331 | `!` -> ``: rule "Team 1 wins" when round.is_over() && score1 >= WIN_SCORE { | caught | test scen_match_end | [c577] [c581] |

## C7 Qualification oracles

verify/qual's run.py takes a compiler, not a program (its checks generate their own programs), so its per-program oracles are applied here: frozen, determinism, budgets (E0476 and the limits, see Resources) and termination (every command of this run ended within its time limit, judged at the end of the run).

| oracle | case | what | holds | cmd |
|---|---|---|---|---|
| frozen | default | the mode compiles to the same bytes with and without its tests and scenarios | yes | [c595] [c596] |
| frozen | size | the mode compiles to the same bytes with and without its tests and scenarios | yes | [c597] [c598] |
| frozen | no-opt | the mode compiles to the same bytes with and without its tests and scenarios | yes | [c599] [c600] |
| frozen | experimental-all | the mode compiles to the same bytes with and without its tests and scenarios | yes | [c601] [c602] |
| determinism | again | the same bytes | yes | [c603] [c604] |
| determinism | another working folder, absolute path | the same bytes | yes | [c603] [c605] |
| determinism | a copy in another folder | the same bytes | yes | [c603] [c606] |
| determinism | tests again | the same verdicts | yes | [c3] [c607] |
| budgets | all | every test's build fits in the variables and subroutines the mode leaves (E0476) | yes | [c3] [c4] [c5] [c6] |

Termination: 665 commands, none ran out of time.

## 2. Resources

Verdict: PASS. Limits: {'elements': 32768, 'global': 128, 'player': 128, 'subroutines': 128, 'rule_kb': 98.0, 'texts': 128}.

| flags | elements | rules | conditions | actions | globals (shared tmp, hoisted) | player vars (shared tmp, hoisted) | subroutines | heaviest rule (elements) | largest rule (KB, model) | cmd |
|---|---|---|---|---|---|---|---|---|---|---|
| default | 838 (2.6%; 31930 left) | 21 | 33 | 145 | 25 (2, 1); 103 left | 6 (0, 0); 122 left | 2; 126 left | Capture progress (122) | Setup: hills and global HUD 2.99 (94.86 KB left) | [c608] [c609] |
| size | 835 (2.5%; 31933 left) | 23 | 33 | 145 | 25 (2, 1); 103 left | 6 (0, 0); 122 left | 2; 126 left | Capture progress (119) | Setup: hills and global HUD 2.99 (94.86 KB left) | [c610] [c611] |
| no-opt | 887 (2.7%; 31881 left) | 21 | 27 | 144 | 24 (2, 0); 104 left | 6 (0, 0); 122 left | 2; 126 left | Capture progress (126) | Setup: hills and global HUD 2.99 (94.86 KB left) | [c612] [c613] |
| experimental-all | 877 (2.7%; 31891 left) | 23 | 33 | 146 | 22 (2, 1); 106 left | 6 (0, 0); 122 left | 2; 126 left | Capture progress (122) | Setup: hills and global HUD 2.97 (94.88 KB left) | [c614] [c615] |

Rule size: W0503's model (rule_size.rs coefficients) applied to `compile --verbose-syntax` text by verify/modequal/rulesize.py; headroom is 98 KB less 1.05 x the estimate (the warning's margin); provisional, as the model is. W0503 at the default lint level: 0 [c616].

Peak texts and entities in the scenarios (rebuilt from each scenario's `trace --values` (creates less destroys of real ids, a destroyed bot's own texts and entities removed); `text_count()` asserted in a scenario is the exact figure):

| scenario | texts (of 128) | entities | cmd |
|---|---|---|---|
| scen_full_lobby | 17 | 2 | [c11] |
| scen_one_player | 6 | 2 | [c17] |
| scen_bots_join_and_leave | 8 | 2 | [c8] |
| scen_capture | 7 | 2 | [c9] |
| scen_contested | 9 | 2 | [c10] |
| scen_overtime | 8 | 2 | [c18] |
| scen_match_end | 7 | 2 | [c15] |
| scen_match_end_team2 | 7 | 2 | [c16] |
| scen_time_up_draw | 7 | 2 | [c20] |
| scen_leave_while_capturing | 8 | 2 | [c14] |
| scen_hill_moves | 7 | 2 | [c12] |
| scen_streak_and_death | 7 | 2 | [c19] |
| scen_bot_churn | 8 | 2 | [c7] |
| scen_time_up_lead | 7 | 2 | [c21] |
| scen_time_up_team2 | 7 | 2 | [c22] |
| scen_leaderboard | 8 | 2 | [c13] |

Elements per library call (default goal, `stats --by-function`; own = the function's own elements over all its calls; one-expression functions count in their caller, see docs/std-costs.md):

| function | calls | own | total | cmd |
|---|---|---|---|---|
| std::round::Round::end | 3 | 9 | 9 | [c608] |
| std::timer::Countdown::start | 2 | 8 | 8 | [c608] |
| std::round::Round::begin | 1 | 3 | 3 | [c608] |
| std::round::Round::in_setup | 1 | 0 | 0 | [c608] |
| std::round::Round::is_over | 2 | 0 | 0 | [c608] |
| std::round::Round::is_playing | 8 | 0 | 0 | [c608] |
| std::round::Round::new | 1 | 0 | 0 | [c608] |
| std::timer::Countdown::remaining | 3 | 0 | 0 | [c608] |
| std::timer::Countdown::seconds_left | 2 | 0 | 0 | [c608] |
| std::zone::Circle::at | 1 | 0 | 0 | [c608] |
| std::zone::Circle::contains | 2 | 0 | 0 | [c608] |
| std::zone::Circle::holders | 2 | 0 | 0 | [c608] |

Against other programs (default goal):

| program | elements | rules | conditions | actions | globals | player vars | subroutines | cmd |
|---|---|---|---|---|---|---|---|---|
| bench/modes/koth/koth.ovr | 777 | 20 | 27 | 137 | 20 | 6 | 2 | [c617] |

## 3. Performance

Verdict: PASS. registered work units (T1): actions + 0.25 x (values + condition values) per second, conditions on-change-strict, from `cost --json` in the simulator's worlds; reevaluation is shown apart (the provisional budget leaves it out until priced). The peak tick is a bound: each class's busiest tick, added. The fitted table (fitted-2026-12-13, NOT validated) is a secondary column only. The C3 scenarios run in the test world, where `trace` counts actions (not values): actions per scenario, the busiest tick and the thread that did the most.

| goal | world | players | work units/s | units in run | actions/s | reevaluation/s | peak tick (bound) | costliest rule (units/s) | fitted load (secondary, NOT validated) | cmd |
|---|---|---|---|---|---|---|---|---|---|---|
| default | skirmish | 4 | 2139.9 | 21398.8 | 59.6 | 8361.6 | 205.2 | Enter hill (1268.8) | 2.30 [1.17, 3.44] | [c618] [c619] |
| default | duel | 2 | 1247.5 | 12475.2 | 27.2 | 6489.6 | 162.8 | Enter hill (612.5) | 1.40 [0.70, 2.10] | [c618] [c619] |
| default | full | 12 | 5263.1 | 52630.8 | 45.6 | 15849.6 | 383.5 | Enter hill (3718.8) | 5.71 [2.91, 8.52] | [c618] [c619] |
| default | brawl | 12 | 5302.6 | 53025.5 | 71.9 | 15849.6 | 370.2 | Enter hill (3712.6) | 5.71 [2.91, 8.51] | [c618] [c619] |
| default | bots | 4 | 2139.9 | 21398.8 | 59.6 | 8361.6 | 205.2 | Enter hill (1268.8) | 2.30 [1.17, 3.44] | [c618] [c619] |
| size | skirmish | 4 | 2140.0 | 21399.8 | 59.7 | 8361.6 | 206.2 | Enter hill (1268.8) | 2.30 [1.17, 3.44] | [c620] [c621] |
| size | duel | 2 | 1247.6 | 12476.2 | 27.3 | 6489.6 | 163.8 | Enter hill (612.5) | 1.40 [0.70, 2.10] | [c620] [c621] |
| size | full | 12 | 5263.2 | 52631.8 | 45.7 | 15849.6 | 384.5 | Enter hill (3718.8) | 5.71 [2.91, 8.52] | [c620] [c621] |
| size | brawl | 12 | 5302.7 | 53026.5 | 72 | 15849.6 | 371.2 | Enter hill (3712.6) | 5.71 [2.91, 8.51] | [c620] [c621] |
| size | bots | 4 | 2140.0 | 21399.8 | 59.7 | 8361.6 | 206.2 | Enter hill (1268.8) | 2.30 [1.17, 3.44] | [c620] [c621] |

C3 scenarios in the test world (actions only; `trace`):

| scenario | actions | actions/s | busiest tick (s, actions) | most actions in | cmd |
|---|---|---|---|---|---|
| scen_full_lobby | 389 | 58.2 | 0, 37 | rule "Count players on hill" (134) | [c11] |
| scen_one_player | 643 | 37.8 | 0, 37 | rule "Count players on hill" (334) | [c17] |
| scen_bots_join_and_leave | 776 | 38.7 | 0, 37 | rule "Count players on hill" (394) | [c8] |
| scen_capture | 1008 | 40.1 | 0, 37 | rule "Count players on hill" (494) | [c9] |
| scen_contested | 693 | 38.4 | 0, 37 | rule "Count players on hill" (354) | [c10] |
| scen_overtime | 760 | 37.9 | 0, 37 | rule "Count players on hill" (394) | [c18] |
| scen_match_end | 546 | 28.7 | 0, 37 | rule "Count players on hill" (260) | [c15] |
| scen_match_end_team2 | 485 | 32.3 | 0, 37 | rule "Count players on hill" (240) | [c16] |
| scen_time_up_draw | 145 | 24.1 | 0, 37 | rule "Count players on hill" (80) | [c20] |
| scen_leave_while_capturing | 443 | 29.5 | 0, 37 | rule "Count players on hill" (294) | [c14] |
| scen_hill_moves | 2789 | 38.7 | 0, 37 | rule "Count players on hill" (1409) | [c12] |
| scen_streak_and_death | 219 | 59.5 | 0, 37 | rule "Count players on hill" (74) | [c19] |
| scen_bot_churn | 242 | 33.9 | 0, 37 | rule "Count players on hill" (139) | [c7] |
| scen_time_up_lead | 636 | 36.3 | 0, 37 | rule "Count players on hill" (305) | [c21] |
| scen_time_up_team2 | 584 | 34.3 | 0, 37 | rule "Count players on hill" (295) | [c22] |
| scen_leaderboard | 550 | 42.2 | 0, 37 | rule "Count players on hill" (254) | [c13] |

## 4. Developer experience

Verdict: KNOWN. Timings from a busy machine: not a reference (other builds may share it; give --quiet-machine on a quiet one).

| command | median s | min s | max s | runs | cmd (first, last) |
|---|---|---|---|---|---|
| compile | 0.1667 | 0.0305 | 2.2252 | 20 | [c622] [c641] |
| check | 0.0914 | 0.0276 | 3.7585 | 20 | [c642] [c661] |

Warnings at the default lint level: 0 [c662].

`overrust fmt` idempotent: yes; the source already formatted: yes [c663] [c664] (formatted through standard input; the source is never written).

Debugger (CLI, `debug --test scen_full_lobby`, breakpoint at line 248): stops, steps and shows variables (3 stops) [c665].

```text
break main.ovr:248
continue
step
locals
globals
continue
quit
```

Editor latency (edit_latency): NOT RUN. needs a release build of the repository's edit_latency example; run with --lsp-latency PATH to measure the --exe build's language server Command: `cargo build --release -j 4 -p overrust-cli -p overrust-lsp --examples; target/release/examples/edit_latency target/release/overrust examples/koth-std/main.ovr 20`.

Not automated: the debugger in a real editor (DAP, isolated profile): the CLI debugger is checked here instead; the friction log review (Session 1's): each item a defect, a limit or a change; the newcomer path: the tutorial built on E1 compiled step by step.

## Plan items not implemented by the harness

- C8 in game (paste, Script Diagnostics against `stats`, a played round): needs the owner's approval for a sitting; outside the harness by design
- C2 `--goal size` and `--experimental all` in the test world: `overrust trace` takes `--no-opt` but no `--goal` or `--experimental`, so those builds are compared in the simulator's worlds (`compare`) and by their test verdicts, and only `--no-opt` by its test-world event log
- C3 event-log expectations under `--goal size` and `--experimental all`: for the same reason the log is read from the default and `--no-opt` traces; the final-state assertions run under every flag set
- Performance per C3 scenario in work units: `cost` runs the simulator's own worlds and `trace` counts actions, not values; the scenarios' work is given in actions, the work units per world
- Rule size against 98 KB: the compiler exposes W0503 only as a warning, not the figure; the harness ports the model to the compiled text (rulesize.py), and the in-game reading needs a sitting
- C5 release identity: needs `--compare-exe` (the candidate that ships E1, or rc.5 when --exe is the candidate)
- C7: verify/qual's run.py takes a compiler, not a program; its frozen, determinism, termination and budget oracles are re-implemented on the mode here
- Developer experience: the editor's debugger (DAP, real editor), the friction log review and the tutorial path are not automatable; the editor latency needs a release build of edit_latency (`--lsp-latency`)
- Compile time is a median of `--dx-runs` (default 20) wall-clock runs including process start; a reference needs `--quiet-machine` on a quiet machine

## Commands

| id | command | exit | s |
|---|---|---|---|
| c1 | `overrust --version` | 0 | 0.18 |
| c2 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode.ow -q` | 0 | 0.131 |
| c3 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust test main.ovr --message-format json -q` | 0 | 0.436 |
| c4 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust test main.ovr --message-format json -q --goal size` | 0 | 0.298 |
| c5 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust test main.ovr --message-format json -q --no-opt` | 0 | 0.364 |
| c6 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust test main.ovr --message-format json -q --experimental all` | 0 | 4.266 |
| c7 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.224 |
| c8 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.201 |
| c9 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.189 |
| c10 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.236 |
| c11 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.187 |
| c12 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.199 |
| c13 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_leaderboard --values --message-format json --limit 2000000` | 0 | 0.15 |
| c14 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.207 |
| c15 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.166 |
| c16 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.224 |
| c17 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.225 |
| c18 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.321 |
| c19 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.229 |
| c20 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.155 |
| c21 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.141 |
| c22 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_time_up_team2 --values --message-format json --limit 2000000` | 0 | 0.19 |
| c23 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000 --no-opt` | 0 | 0.18 |
| c24 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000 --no-opt` | 0 | 0.187 |
| c25 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000 --no-opt` | 0 | 0.189 |
| c26 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000 --no-opt` | 0 | 0.176 |
| c27 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000 --no-opt` | 0 | 0.152 |
| c28 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000 --no-opt` | 0 | 0.18 |
| c29 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000 --no-opt` | 0 | 0.174 |
| c30 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000 --no-opt` | 0 | 0.091 |
| c31 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000 --no-opt` | 0 | 0.118 |
| c32 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000 --no-opt` | 0 | 0.36 |
| c33 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000 --no-opt` | 0 | 0.439 |
| c34 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000 --no-opt` | 0 | 0.268 |
| c35 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000 --no-opt` | 0 | 0.474 |
| c36 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000 --no-opt` | 0 | 0.265 |
| c37 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_time_up_team2 --values --message-format json --limit 2000000 --no-opt` | 0 | 0.182 |
| c38 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust trace main.ovr --test scen_leaderboard --values --message-format json --limit 2000000 --no-opt` | 0 | 0.459 |
| c39 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c1/mode.ow --source-map C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c1/map.json -q` | 0 | 3.862 |
| c40 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/mode_alone.default.ow -q` | 0 | 0.255 |
| c41 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_full_lobby.default.ow -q --test scen_full_lobby` | 0 | 0.359 |
| c42 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_one_player.default.ow -q --test scen_one_player` | 0 | 0.278 |
| c43 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bots_join_and_leave.default.ow -q --test scen_bots_join_and_leave` | 0 | 0.256 |
| c44 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/mode_alone.size.ow -q --goal size` | 0 | 0.226 |
| c45 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bots_join_and_leave.size.ow -q --test scen_bots_join_and_leave --goal size` | 0 | 0.636 |
| c46 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_one_player.size.ow -q --test scen_one_player --goal size` | 0 | 0.635 |
| c47 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_full_lobby.size.ow -q --test scen_full_lobby --goal size` | 0 | 0.593 |
| c48 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/mode_alone.no-opt.ow -q --no-opt` | 0 | 0.184 |
| c49 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bots_join_and_leave.no-opt.ow -q --test scen_bots_join_and_leave --no-opt` | 0 | 0.171 |
| c50 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_one_player.no-opt.ow -q --test scen_one_player --no-opt` | 0 | 0.171 |
| c51 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_full_lobby.no-opt.ow -q --test scen_full_lobby --no-opt` | 0 | 0.49 |
| c52 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/mode_alone.experimental-all.ow -q --experimental all` | 0 | 0.772 |
| c53 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_one_player.experimental-all.ow -q --test scen_one_player --experimental all` | 0 | 1.602 |
| c54 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bots_join_and_leave.experimental-all.ow -q --test scen_bots_join_and_leave --experimental all` | 0 | 1.6 |
| c55 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_full_lobby.experimental-all.ow -q --test scen_full_lobby --experimental all` | 0 | 1.262 |
| c56 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/mode_alone.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/mode_alone.size.ow --scenario all,bots --seconds 30` | 0 | 0.965 |
| c57 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/mode_alone.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/mode_alone.no-opt.ow --scenario all,bots --seconds 30` | 0 | 0.693 |
| c58 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bots_join_and_leave.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bots_join_and_leave.size.ow --scenario all,bots --seconds 35` | 0 | 0.689 |
| c59 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_one_player.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_one_player.size.ow --scenario all,bots --seconds 35` | 0 | 0.659 |
| c60 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_full_lobby.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_full_lobby.size.ow --scenario all,bots --seconds 25` | 0 | 0.69 |
| c61 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_one_player.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_one_player.no-opt.ow --scenario all,bots --seconds 35` | 0 | 0.296 |
| c62 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bots_join_and_leave.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bots_join_and_leave.no-opt.ow --scenario all,bots --seconds 35` | 0 | 0.409 |
| c63 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_full_lobby.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_full_lobby.no-opt.ow --scenario all,bots --seconds 25` | 0 | 0.357 |
| c64 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/mode_alone.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/mode_alone.experimental-all.ow --scenario all,bots --seconds 30` | 0 | 0.358 |
| c65 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_one_player.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_one_player.experimental-all.ow --scenario all,bots --seconds 35` | 0 | 0.274 |
| c66 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_full_lobby.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_full_lobby.experimental-all.ow --scenario all,bots --seconds 25` | 0 | 7.969 |
| c67 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_capture.default.ow -q --test scen_capture` | 0 | 0.191 |
| c68 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bots_join_and_leave.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bots_join_and_leave.experimental-all.ow --scenario all,bots --seconds 35` | 0 | 7.934 |
| c69 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_contested.default.ow -q --test scen_contested` | 0 | 8.582 |
| c70 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_capture.size.ow -q --test scen_capture --goal size` | 0 | 7.901 |
| c71 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_overtime.default.ow -q --test scen_overtime` | 0 | 1.149 |
| c72 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end.default.ow -q --test scen_match_end` | 0 | 1.183 |
| c73 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_capture.no-opt.ow -q --test scen_capture --no-opt` | 0 | 1.074 |
| c74 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_contested.size.ow -q --test scen_contested --goal size` | 0 | 0.563 |
| c75 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_overtime.size.ow -q --test scen_overtime --goal size` | 0 | 0.257 |
| c76 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end.size.ow -q --test scen_match_end --goal size` | 0 | 0.47 |
| c77 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_capture.experimental-all.ow -q --test scen_capture --experimental all` | 0 | 0.49 |
| c78 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_contested.no-opt.ow -q --test scen_contested --no-opt` | 0 | 0.437 |
| c79 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_overtime.no-opt.ow -q --test scen_overtime --no-opt` | 0 | 0.313 |
| c80 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end.no-opt.ow -q --test scen_match_end --no-opt` | 0 | 0.13 |
| c81 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_capture.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_capture.size.ow --scenario all,bots --seconds 35` | 0 | 0.184 |
| c82 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_overtime.experimental-all.ow -q --test scen_overtime --experimental all` | 0 | 1.257 |
| c83 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_contested.experimental-all.ow -q --test scen_contested --experimental all` | 0 | 1.181 |
| c84 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end.experimental-all.ow -q --test scen_match_end --experimental all` | 0 | 1.141 |
| c85 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_capture.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_capture.no-opt.ow --scenario all,bots --seconds 35` | 0 | 0.421 |
| c86 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_capture.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_capture.experimental-all.ow --scenario all,bots --seconds 35` | 0 | 0.213 |
| c87 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end_team2.default.ow -q --test scen_match_end_team2` | 0 | 0.179 |
| c88 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end.size.ow --scenario all,bots --seconds 35` | 0 | 0.275 |
| c89 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_contested.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_contested.size.ow --scenario all,bots --seconds 35` | 0 | 0.239 |
| c90 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_overtime.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_overtime.size.ow --scenario all,bots --seconds 65` | 0 | 0.429 |
| c91 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end_team2.size.ow -q --test scen_match_end_team2 --goal size` | 0 | 0.147 |
| c92 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end.no-opt.ow --scenario all,bots --seconds 35` | 0 | 0.613 |
| c93 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end_team2.no-opt.ow -q --test scen_match_end_team2 --no-opt` | 0 | 0.267 |
| c94 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_contested.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_contested.no-opt.ow --scenario all,bots --seconds 35` | 0 | 0.576 |
| c95 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_overtime.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_overtime.no-opt.ow --scenario all,bots --seconds 65` | 0 | 0.558 |
| c96 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end_team2.experimental-all.ow -q --test scen_match_end_team2 --experimental all` | 0 | 0.692 |
| c97 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_contested.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_contested.experimental-all.ow --scenario all,bots --seconds 35` | 0 | 0.251 |
| c98 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end.experimental-all.ow --scenario all,bots --seconds 35` | 0 | 0.25 |
| c99 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_overtime.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_overtime.experimental-all.ow --scenario all,bots --seconds 65` | 0 | 0.323 |
| c100 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_draw.default.ow -q --test scen_time_up_draw` | 0 | 0.104 |
| c101 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leave_while_capturing.default.ow -q --test scen_leave_while_capturing` | 0 | 0.079 |
| c102 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_draw.size.ow -q --test scen_time_up_draw --goal size` | 0 | 0.195 |
| c103 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leave_while_capturing.size.ow -q --test scen_leave_while_capturing --goal size` | 0 | 0.131 |
| c104 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end_team2.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end_team2.size.ow --scenario all,bots --seconds 35` | 0 | 0.27 |
| c105 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_hill_moves.default.ow -q --test scen_hill_moves` | 0 | 0.114 |
| c106 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leave_while_capturing.no-opt.ow -q --test scen_leave_while_capturing --no-opt` | 0 | 0.132 |
| c107 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_draw.no-opt.ow -q --test scen_time_up_draw --no-opt` | 0 | 0.152 |
| c108 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_hill_moves.size.ow -q --test scen_hill_moves --goal size` | 0 | 0.117 |
| c109 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leave_while_capturing.experimental-all.ow -q --test scen_leave_while_capturing --experimental all` | 0 | 12.217 |
| c110 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end_team2.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end_team2.no-opt.ow --scenario all,bots --seconds 35` | 0 | 0.185 |
| c111 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_draw.experimental-all.ow -q --test scen_time_up_draw --experimental all` | 0 | 12.143 |
| c112 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_hill_moves.no-opt.ow -q --test scen_hill_moves --no-opt` | 0 | 12.118 |
| c113 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end_team2.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_match_end_team2.experimental-all.ow --scenario all,bots --seconds 35` | 0 | 0.161 |
| c114 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_streak_and_death.default.ow -q --test scen_streak_and_death` | 0 | 0.451 |
| c115 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leave_while_capturing.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leave_while_capturing.size.ow --scenario all,bots --seconds 35` | 0 | 0.228 |
| c116 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_hill_moves.experimental-all.ow -q --test scen_hill_moves --experimental all` | 0 | 0.168 |
| c117 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_draw.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_draw.size.ow --scenario all,bots --seconds 25` | 0 | 0.186 |
| c118 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_streak_and_death.size.ow -q --test scen_streak_and_death --goal size` | 0 | 0.043 |
| c119 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_hill_moves.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_hill_moves.size.ow --scenario all,bots --seconds 95` | 0 | 0.208 |
| c120 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_draw.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_draw.no-opt.ow --scenario all,bots --seconds 25` | 0 | 0.205 |
| c121 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_streak_and_death.no-opt.ow -q --test scen_streak_and_death --no-opt` | 0 | 0.213 |
| c122 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leave_while_capturing.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leave_while_capturing.no-opt.ow --scenario all,bots --seconds 35` | 0 | 0.256 |
| c123 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_hill_moves.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_hill_moves.no-opt.ow --scenario all,bots --seconds 95` | 0 | 0.244 |
| c124 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_draw.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_draw.experimental-all.ow --scenario all,bots --seconds 25` | 0 | 0.086 |
| c125 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_streak_and_death.experimental-all.ow -q --test scen_streak_and_death --experimental all` | 0 | 0.085 |
| c126 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bot_churn.default.ow -q --test scen_bot_churn` | 0 | 0.044 |
| c127 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leave_while_capturing.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leave_while_capturing.experimental-all.ow --scenario all,bots --seconds 35` | 0 | 0.105 |
| c128 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_streak_and_death.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_streak_and_death.size.ow --scenario all,bots --seconds 25` | 0 | 0.089 |
| c129 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bot_churn.size.ow -q --test scen_bot_churn --goal size` | 0 | 0.046 |
| c130 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bot_churn.no-opt.ow -q --test scen_bot_churn --no-opt` | 0 | 0.039 |
| c131 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_streak_and_death.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_streak_and_death.no-opt.ow --scenario all,bots --seconds 25` | 0 | 0.073 |
| c132 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_lead.default.ow -q --test scen_time_up_lead` | 0 | 0.041 |
| c133 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bot_churn.experimental-all.ow -q --test scen_bot_churn --experimental all` | 0 | 0.06 |
| c134 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_hill_moves.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_hill_moves.experimental-all.ow --scenario all,bots --seconds 95` | 0 | 0.225 |
| c135 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_lead.size.ow -q --test scen_time_up_lead --goal size` | 0 | 0.045 |
| c136 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_streak_and_death.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_streak_and_death.experimental-all.ow --scenario all,bots --seconds 25` | 0 | 0.078 |
| c137 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bot_churn.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bot_churn.size.ow --scenario all,bots --seconds 35` | 0 | 0.119 |
| c138 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_lead.no-opt.ow -q --test scen_time_up_lead --no-opt` | 0 | 0.039 |
| c139 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_lead.experimental-all.ow -q --test scen_time_up_lead --experimental all` | 0 | 0.063 |
| c140 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_team2.default.ow -q --test scen_time_up_team2` | 0 | 0.035 |
| c141 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_team2.size.ow -q --test scen_time_up_team2 --goal size` | 0 | 0.043 |
| c142 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_lead.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_lead.size.ow --scenario all,bots --seconds 35` | 0 | 0.201 |
| c143 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bot_churn.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bot_churn.no-opt.ow --scenario all,bots --seconds 35` | 0 | 0.19 |
| c144 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_team2.no-opt.ow -q --test scen_time_up_team2 --no-opt` | 0 | 0.044 |
| c145 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leaderboard.default.ow -q --test scen_leaderboard` | 0 | 0.178 |
| c146 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_team2.experimental-all.ow -q --test scen_time_up_team2 --experimental all` | 0 | 0.661 |
| c147 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bot_churn.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_bot_churn.experimental-all.ow --scenario all,bots --seconds 35` | 0 | 0.681 |
| c148 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_lead.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_lead.no-opt.ow --scenario all,bots --seconds 35` | 0 | 0.681 |
| c149 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leaderboard.size.ow -q --test scen_leaderboard --goal size` | 0 | 0.52 |
| c150 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_team2.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_team2.size.ow --scenario all,bots --seconds 35` | 0 | 0.142 |
| c151 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leaderboard.no-opt.ow -q --test scen_leaderboard --no-opt` | 0 | 0.19 |
| c152 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_lead.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_lead.experimental-all.ow --scenario all,bots --seconds 35` | 0 | 0.155 |
| c153 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_team2.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_team2.no-opt.ow --scenario all,bots --seconds 35` | 0 | 0.161 |
| c154 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leaderboard.experimental-all.ow -q --test scen_leaderboard --experimental all` | 0 | 0.091 |
| c155 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_team2.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_time_up_team2.experimental-all.ow --scenario all,bots --seconds 35` | 0 | 0.101 |
| c156 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leaderboard.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leaderboard.size.ow --scenario all,bots --seconds 35` | 0 | 0.169 |
| c157 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leaderboard.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leaderboard.no-opt.ow --scenario all,bots --seconds 35` | 0 | 0.165 |
| c158 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leaderboard.default.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c2/scen_leaderboard.experimental-all.ow --scenario all,bots --seconds 35` | 0 | 0.168 |
| c159 | `overrust analyze examples/koth-std/main.ovr --simulate --message-format json` | 0 | 0.178 |
| c160 | `overrust analyze examples/koth-std/main.ovr --simulate --all --message-format json` | 0 | 0.071 |
| c161 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001/mode.ow -q` | 0 | 0.14 |
| c162 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f002) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f002/mode.ow -q` | 0 | 0.135 |
| c163 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003/mode.ow -q` | 0 | 0.106 |
| c164 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004/mode.ow -q` | 0 | 0.134 |
| c165 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust test main.ovr --message-format json -q` | 0 | 0.26 |
| c166 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f002) overrust test main.ovr --message-format json -q` | 1 | 0.294 |
| c167 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust test main.ovr --message-format json -q` | 0 | 0.298 |
| c168 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust test main.ovr --message-format json -q` | 0 | 0.304 |
| c169 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.063 |
| c170 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.143 |
| c171 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.139 |
| c172 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f005) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f005/mode.ow -q` | 0 | 0.125 |
| c173 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.141 |
| c174 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f005) overrust test main.ovr --message-format json -q` | 1 | 0.262 |
| c175 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.109 |
| c176 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.102 |
| c177 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.093 |
| c178 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.055 |
| c179 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.055 |
| c180 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.052 |
| c181 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.065 |
| c182 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.06 |
| c183 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.053 |
| c184 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.056 |
| c185 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.06 |
| c186 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.044 |
| c187 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006/mode.ow -q` | 0 | 0.03 |
| c188 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.049 |
| c189 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust test main.ovr --message-format json -q` | 0 | 0.246 |
| c190 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.049 |
| c191 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.048 |
| c192 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.663 |
| c193 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.658 |
| c194 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.65 |
| c195 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.482 |
| c196 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.479 |
| c197 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.473 |
| c198 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.477 |
| c199 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.47 |
| c200 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.04 |
| c201 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.041 |
| c202 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.044 |
| c203 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.047 |
| c204 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.656 |
| c205 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.652 |
| c206 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.643 |
| c207 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.633 |
| c208 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 5.746 |
| c209 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 5.785 |
| c210 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 5.769 |
| c211 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 5.738 |
| c212 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.091 |
| c213 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.083 |
| c214 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.087 |
| c215 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.076 |
| c216 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f003) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.166 |
| c217 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.16 |
| c218 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.133 |
| c219 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.13 |
| c220 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 2.485 |
| c221 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f001) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 2.477 |
| c222 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f004) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 2.473 |
| c223 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f007) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f007/mode.ow -q` | 0 | 0.2 |
| c224 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.262 |
| c225 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f009) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f009/mode.ow -q` | 0 | 0.304 |
| c226 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008/mode.ow -q` | 0 | 0.305 |
| c227 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f007) overrust test main.ovr --message-format json -q` | 1 | 0.397 |
| c228 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.102 |
| c229 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f009) overrust test main.ovr --message-format json -q` | 1 | 0.231 |
| c230 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust test main.ovr --message-format json -q` | 0 | 0.235 |
| c231 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.116 |
| c232 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f010) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f010/mode.ow -q` | 0 | 0.127 |
| c233 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.246 |
| c234 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f010) overrust test main.ovr --message-format json -q` | 1 | 0.445 |
| c235 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.251 |
| c236 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011/mode.ow -q` | 0 | 0.222 |
| c237 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.055 |
| c238 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.147 |
| c239 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.145 |
| c240 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust test main.ovr --message-format json -q` | 0 | 0.293 |
| c241 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.115 |
| c242 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_time_up_team2 --values --message-format json --limit 2000000` | 0 | 0.112 |
| c243 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012/mode.ow -q` | 0 | 0.194 |
| c244 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.194 |
| c245 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f006) overrust trace main.ovr --test scen_leaderboard --values --message-format json --limit 2000000` | 0 | 0.186 |
| c246 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.167 |
| c247 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust test main.ovr --message-format json -q` | 0 | 0.259 |
| c248 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.112 |
| c249 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.11 |
| c250 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f013) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f013/mode.ow -q` | 0 | 0.094 |
| c251 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.121 |
| c252 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.136 |
| c253 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f013) overrust test main.ovr --message-format json -q` | 1 | 0.314 |
| c254 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.066 |
| c255 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.165 |
| c256 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.142 |
| c257 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.117 |
| c258 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.165 |
| c259 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.158 |
| c260 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.159 |
| c261 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014/mode.ow -q` | 0 | 0.124 |
| c262 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.479 |
| c263 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.491 |
| c264 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust test main.ovr --message-format json -q` | 0 | 0.607 |
| c265 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.477 |
| c266 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.264 |
| c267 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.252 |
| c268 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.243 |
| c269 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.136 |
| c270 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 6.691 |
| c271 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 6.691 |
| c272 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 6.689 |
| c273 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 6.651 |
| c274 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.216 |
| c275 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.181 |
| c276 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.174 |
| c277 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.162 |
| c278 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.183 |
| c279 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.181 |
| c280 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.183 |
| c281 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.187 |
| c282 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f008) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.079 |
| c283 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.07 |
| c284 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.101 |
| c285 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.086 |
| c286 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.116 |
| c287 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015/mode.ow -q` | 0 | 0.187 |
| c288 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.215 |
| c289 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.208 |
| c290 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.18 |
| c291 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust test main.ovr --message-format json -q` | 0 | 2.663 |
| c292 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.209 |
| c293 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.204 |
| c294 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.145 |
| c295 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.066 |
| c296 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f011) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.065 |
| c297 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.056 |
| c298 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 2.382 |
| c299 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 2.384 |
| c300 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f016) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f016/mode.ow -q` | 0 | 0.116 |
| c301 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.151 |
| c302 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.115 |
| c303 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f016) overrust test main.ovr --message-format json -q` | 0 | 0.366 |
| c304 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_time_up_team2 --values --message-format json --limit 2000000` | 0 | 0.137 |
| c305 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.235 |
| c306 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.177 |
| c307 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f012) overrust trace main.ovr --test scen_leaderboard --values --message-format json --limit 2000000` | 0 | 0.206 |
| c308 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.153 |
| c309 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.18 |
| c310 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017/mode.ow -q` | 0 | 0.097 |
| c311 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f016) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.165 |
| c312 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust test main.ovr --message-format json -q` | 0 | 0.328 |
| c313 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.159 |
| c314 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.343 |
| c315 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f016) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.336 |
| c316 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.254 |
| c317 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.106 |
| c318 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f014) overrust trace main.ovr --test scen_time_up_team2 --values --message-format json --limit 2000000` | 0 | 0.185 |
| c319 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.306 |
| c320 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.201 |
| c321 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f018) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f018/mode.ow -q` | 0 | 0.163 |
| c322 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f019) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f019/mode.ow -q` | 0 | 0.191 |
| c323 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f018) overrust test main.ovr --message-format json -q` | 1 | 0.915 |
| c324 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.215 |
| c325 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.118 |
| c326 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f019) overrust test main.ovr --message-format json -q` | 1 | 0.945 |
| c327 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.706 |
| c328 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.709 |
| c329 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.057 |
| c330 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.054 |
| c331 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.055 |
| c332 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.057 |
| c333 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.058 |
| c334 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.058 |
| c335 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.079 |
| c336 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.063 |
| c337 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f015) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.056 |
| c338 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.05 |
| c339 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.054 |
| c340 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.072 |
| c341 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 3.918 |
| c342 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f021) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f021/mode.ow -q` | 0 | 4.055 |
| c343 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f020) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f020/mode.ow -q` | 0 | 4.055 |
| c344 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f022) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f022/mode.ow -q` | 0 | 4.055 |
| c345 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.444 |
| c346 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f020) overrust test main.ovr --message-format json -q` | 1 | 0.498 |
| c347 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f021) overrust test main.ovr --message-format json -q` | 0 | 0.545 |
| c348 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f022) overrust test main.ovr --message-format json -q` | 1 | 0.42 |
| c349 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f017) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.324 |
| c350 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f023) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f023/mode.ow -q` | 0 | 0.508 |
| c351 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f024) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f024/mode.ow -q` | 0 | 0.514 |
| c352 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f021) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.415 |
| c353 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f025) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f025/mode.ow -q` | 0 | 0.329 |
| c354 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f023) overrust test main.ovr --message-format json -q` | 1 | 0.446 |
| c355 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f021) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.278 |
| c356 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f024) overrust test main.ovr --message-format json -q` | 1 | 0.595 |
| c357 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f021) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.366 |
| c358 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f025) overrust test main.ovr --message-format json -q` | 1 | 0.475 |
| c359 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026/mode.ow -q` | 0 | 0.124 |
| c360 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f021) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.134 |
| c361 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust test main.ovr --message-format json -q` | 0 | 0.878 |
| c362 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f027) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f027/mode.ow -q` | 0 | 0.111 |
| c363 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f027) overrust test main.ovr --message-format json -q` | 1 | 0.765 |
| c364 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028/mode.ow -q` | 0 | 0.803 |
| c365 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f029) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f029/mode.ow -q` | 0 | 0.766 |
| c366 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.088 |
| c367 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f030) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f030/mode.ow -q` | 0 | 0.055 |
| c368 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f029) overrust test main.ovr --message-format json -q` | 1 | 15.844 |
| c369 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust test main.ovr --message-format json -q` | 0 | 15.829 |
| c370 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f030) overrust test main.ovr --message-format json -q` | 1 | 15.813 |
| c371 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 16.235 |
| c372 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.519 |
| c373 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031/mode.ow -q` | 0 | 0.384 |
| c374 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f032) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f032/mode.ow -q` | 0 | 0.383 |
| c375 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.182 |
| c376 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f032) overrust test main.ovr --message-format json -q` | 1 | 0.297 |
| c377 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust test main.ovr --message-format json -q` | 0 | 0.324 |
| c378 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.163 |
| c379 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.152 |
| c380 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.152 |
| c381 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.095 |
| c382 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f033) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f033/mode.ow -q` | 0 | 0.057 |
| c383 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.064 |
| c384 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.055 |
| c385 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f033) overrust test main.ovr --message-format json -q` | 1 | 0.236 |
| c386 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.206 |
| c387 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.166 |
| c388 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.158 |
| c389 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 1.52 |
| c390 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 1.515 |
| c391 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 2.366 |
| c392 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034/mode.ow -q` | 0 | 2.445 |
| c393 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 5.297 |
| c394 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 5.301 |
| c395 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 4.423 |
| c396 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust test main.ovr --message-format json -q` | 0 | 4.459 |
| c397 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.256 |
| c398 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.199 |
| c399 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.196 |
| c400 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.751 |
| c401 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.702 |
| c402 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.708 |
| c403 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.655 |
| c404 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.038 |
| c405 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.043 |
| c406 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.054 |
| c407 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.036 |
| c408 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.039 |
| c409 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.047 |
| c410 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.035 |
| c411 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.035 |
| c412 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.033 |
| c413 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.036 |
| c414 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.03 |
| c415 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.029 |
| c416 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.032 |
| c417 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.036 |
| c418 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.031 |
| c419 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.031 |
| c420 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.032 |
| c421 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.047 |
| c422 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f028) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.031 |
| c423 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_time_up_team2 --values --message-format json --limit 2000000` | 0 | 0.032 |
| c424 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.031 |
| c425 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f026) overrust trace main.ovr --test scen_leaderboard --values --message-format json --limit 2000000` | 0 | 0.032 |
| c426 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.027 |
| c427 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.028 |
| c428 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.029 |
| c429 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.027 |
| c430 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.029 |
| c431 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.031 |
| c432 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_time_up_team2 --values --message-format json --limit 2000000` | 0 | 0.036 |
| c433 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.065 |
| c434 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036/mode.ow -q` | 0 | 0.033 |
| c435 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035/mode.ow -q` | 0 | 0.031 |
| c436 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f031) overrust trace main.ovr --test scen_leaderboard --values --message-format json --limit 2000000` | 0 | 0.047 |
| c437 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust test main.ovr --message-format json -q` | 0 | 0.259 |
| c438 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust test main.ovr --message-format json -q` | 0 | 0.258 |
| c439 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.151 |
| c440 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f037) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f037/mode.ow -q` | 0 | 0.127 |
| c441 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f037) overrust test main.ovr --message-format json -q` | 1 | 0.692 |
| c442 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.496 |
| c443 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.452 |
| c444 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.45 |
| c445 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f034) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.075 |
| c446 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.117 |
| c447 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.112 |
| c448 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f038) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f038/mode.ow -q` | 0 | 0.224 |
| c449 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.762 |
| c450 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.813 |
| c451 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f039) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f039/mode.ow -q` | 0 | 0.983 |
| c452 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f038) overrust test main.ovr --message-format json -q` | 1 | 1.631 |
| c453 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.946 |
| c454 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.883 |
| c455 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f039) overrust test main.ovr --message-format json -q` | 1 | 0.797 |
| c456 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.079 |
| c457 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.149 |
| c458 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.285 |
| c459 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f040) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f040/mode.ow -q` | 0 | 0.265 |
| c460 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.211 |
| c461 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f041) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f041/mode.ow -q` | 0 | 0.04 |
| c462 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f040) overrust test main.ovr --message-format json -q` | 0 | 0.173 |
| c463 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.395 |
| c464 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.387 |
| c465 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f041) overrust test main.ovr --message-format json -q` | 1 | 0.554 |
| c466 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f040) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.251 |
| c467 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.252 |
| c468 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.25 |
| c469 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f040) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 8.983 |
| c470 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f042) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f042/mode.ow -q` | 0 | 8.829 |
| c471 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 8.745 |
| c472 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 8.747 |
| c473 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f040) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.145 |
| c474 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.071 |
| c475 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f042) overrust test main.ovr --message-format json -q` | 1 | 0.25 |
| c476 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.117 |
| c477 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f035) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.16 |
| c478 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.132 |
| c479 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f040) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.081 |
| c480 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f043) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f043/mode.ow -q` | 0 | 0.035 |
| c481 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044/mode.ow -q` | 0 | 0.033 |
| c482 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f045) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f045/mode.ow -q` | 0 | 0.039 |
| c483 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.039 |
| c484 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust test main.ovr --message-format json -q` | 0 | 0.187 |
| c485 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f043) overrust test main.ovr --message-format json -q` | 1 | 0.188 |
| c486 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f045) overrust test main.ovr --message-format json -q` | 1 | 0.198 |
| c487 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.036 |
| c488 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f036) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.046 |
| c489 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046/mode.ow -q` | 0 | 0.029 |
| c490 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust test main.ovr --message-format json -q` | 0 | 0.181 |
| c491 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.083 |
| c492 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f047) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f047/mode.ow -q` | 0 | 0.087 |
| c493 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f048) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f048/mode.ow -q` | 0 | 0.112 |
| c494 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.113 |
| c495 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f047) overrust test main.ovr --message-format json -q` | 1 | 0.22 |
| c496 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.104 |
| c497 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f048) overrust test main.ovr --message-format json -q` | 1 | 0.275 |
| c498 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.077 |
| c499 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.061 |
| c500 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.057 |
| c501 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.047 |
| c502 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049/mode.ow -q` | 0 | 0.034 |
| c503 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.135 |
| c504 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust test main.ovr --message-format json -q` | 0 | 0.259 |
| c505 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.13 |
| c506 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f050) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f050/mode.ow -q` | 0 | 0.057 |
| c507 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f050) overrust test main.ovr --message-format json -q` | 1 | 0.135 |
| c508 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.126 |
| c509 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.174 |
| c510 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.23 |
| c511 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.227 |
| c512 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f051) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f051/mode.ow -q` | 0 | 0.219 |
| c513 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.179 |
| c514 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f051) overrust test main.ovr --message-format json -q` | 1 | 0.168 |
| c515 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.193 |
| c516 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.191 |
| c517 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.228 |
| c518 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.145 |
| c519 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.136 |
| c520 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f052) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f052/mode.ow -q` | 0 | 0.114 |
| c521 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.096 |
| c522 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f052) overrust test main.ovr --message-format json -q` | 0 | 0.188 |
| c523 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.14 |
| c524 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.191 |
| c525 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.2 |
| c526 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.111 |
| c527 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f052) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.04 |
| c528 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.158 |
| c529 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.145 |
| c530 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f052) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.134 |
| c531 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f044) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.089 |
| c532 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f053) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f053/mode.ow -q` | 0 | 0.034 |
| c533 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.165 |
| c534 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f052) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.158 |
| c535 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.154 |
| c536 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f053) overrust test main.ovr --message-format json -q` | 1 | 0.281 |
| c537 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f052) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.542 |
| c538 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.535 |
| c539 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.625 |
| c540 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054/mode.ow -q` | 0 | 0.358 |
| c541 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.123 |
| c542 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f052) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.12 |
| c543 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.053 |
| c544 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust test main.ovr --message-format json -q` | 0 | 0.202 |
| c545 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.111 |
| c546 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f052) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.13 |
| c547 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f046) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.113 |
| c548 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.042 |
| c549 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f052) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.118 |
| c550 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f055) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f055/mode.ow -q` | 0 | 0.095 |
| c551 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.129 |
| c552 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.087 |
| c553 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f055) overrust test main.ovr --message-format json -q` | 1 | 0.273 |
| c554 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f052) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.081 |
| c555 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.076 |
| c556 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.046 |
| c557 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.045 |
| c558 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.05 |
| c559 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f056) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f056/mode.ow -q` | 0 | 0.034 |
| c560 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f056) overrust test main.ovr --message-format json -q` | 1 | 0.236 |
| c561 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.044 |
| c562 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.052 |
| c563 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_time_up_team2 --values --message-format json --limit 2000000` | 0 | 0.046 |
| c564 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.05 |
| c565 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049) overrust trace main.ovr --test scen_leaderboard --values --message-format json --limit 2000000` | 0 | 0.043 |
| c566 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.043 |
| c567 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f057) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f057/mode.ow -q` | 0 | 0.035 |
| c568 | `overrust compare C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/original.ow C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f049/mode.ow --scenario all,bots --seconds 120` | 0 | 0.281 |
| c569 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 0.049 |
| c570 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f057) overrust test main.ovr --message-format json -q` | 1 | 0.209 |
| c571 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.04 |
| c572 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058/mode.ow -q` | 0 | 0.033 |
| c573 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.11 |
| c574 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust test main.ovr --message-format json -q` | 0 | 0.262 |
| c575 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.157 |
| c576 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f059) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f059/mode.ow -q` | 0 | 0.07 |
| c577 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f060) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f060/mode.ow -q` | 0 | 0.104 |
| c578 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f059) overrust test main.ovr --message-format json -q` | 1 | 0.246 |
| c579 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.067 |
| c580 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust trace main.ovr --test scen_full_lobby --values --message-format json --limit 2000000` | 0 | 0.044 |
| c581 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f060) overrust test main.ovr --message-format json -q` | 1 | 0.18 |
| c582 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust trace main.ovr --test scen_one_player --values --message-format json --limit 2000000` | 0 | 0.099 |
| c583 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_streak_and_death --values --message-format json --limit 2000000` | 0 | 0.096 |
| c584 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust trace main.ovr --test scen_bots_join_and_leave --values --message-format json --limit 2000000` | 0 | 0.037 |
| c585 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_bot_churn --values --message-format json --limit 2000000` | 0 | 0.039 |
| c586 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust trace main.ovr --test scen_capture --values --message-format json --limit 2000000` | 0 | 0.05 |
| c587 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f054) overrust trace main.ovr --test scen_time_up_lead --values --message-format json --limit 2000000` | 0 | 0.042 |
| c588 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust trace main.ovr --test scen_contested --values --message-format json --limit 2000000` | 0 | 0.12 |
| c589 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust trace main.ovr --test scen_overtime --values --message-format json --limit 2000000` | 0 | 0.038 |
| c590 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust trace main.ovr --test scen_match_end --values --message-format json --limit 2000000` | 0 | 16.142 |
| c591 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust trace main.ovr --test scen_match_end_team2 --values --message-format json --limit 2000000` | 0 | 0.176 |
| c592 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust trace main.ovr --test scen_time_up_draw --values --message-format json --limit 2000000` | 0 | 0.369 |
| c593 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust trace main.ovr --test scen_leave_while_capturing --values --message-format json --limit 2000000` | 0 | 0.197 |
| c594 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c6/f058) overrust trace main.ovr --test scen_hill_moves --values --message-format json --limit 2000000` | 0 | 0.092 |
| c595 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/mode.default.ow -q` | 0 | 0.041 |
| c596 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/with-tests.default.ow -q` | 0 | 0.037 |
| c597 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/mode.size.ow -q --goal size` | 0 | 0.037 |
| c598 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/with-tests.size.ow -q --goal size` | 0 | 0.038 |
| c599 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/mode.no-opt.ow -q --no-opt` | 0 | 0.032 |
| c600 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/with-tests.no-opt.ow -q --no-opt` | 0 | 0.594 |
| c601 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/mode.experimental-all.ow -q --experimental all` | 0 | 0.027 |
| c602 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/with-tests.experimental-all.ow -q --experimental all` | 0 | 0.028 |
| c603 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/det.0.ow -q` | 0 | 0.023 |
| c604 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/det.1.ow -q` | 0 | 0.021 |
| c605 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7) overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/det.2.ow -q` | 0 | 0.024 |
| c606 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/copy) overrust compile main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/c7/det.3.ow -q` | 0 | 0.023 |
| c607 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust test main.ovr --message-format json -q` | 0 | 0.151 |
| c608 | `overrust stats examples/koth-std/main.ovr --json --variables --by-function --top 0 -q` | 0 | 0.028 |
| c609 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/res/verbose.default.ow -q --verbose-syntax` | 0 | 0.108 |
| c610 | `overrust stats examples/koth-std/main.ovr --json --variables --by-function --top 0 -q --goal size` | 0 | 0.024 |
| c611 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/res/verbose.size.ow -q --goal size --verbose-syntax` | 0 | 0.028 |
| c612 | `overrust stats examples/koth-std/main.ovr --json --variables --by-function --top 0 -q --no-opt` | 0 | 0.037 |
| c613 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/res/verbose.no-opt.ow -q --no-opt --verbose-syntax` | 0 | 0.033 |
| c614 | `overrust stats examples/koth-std/main.ovr --json --variables --by-function --top 0 -q --experimental all` | 0 | 0.332 |
| c615 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/res/verbose.experimental-all.ow -q --experimental all --verbose-syntax` | 0 | 5.391 |
| c616 | `overrust check examples/koth-std/main.ovr --message-format json --all-diagnostics` | 0 | 0.364 |
| c617 | `overrust stats bench/modes/koth/koth.ovr --json --variables --by-function --top 0 -q` | 0 | 0.135 |
| c618 | `overrust cost examples/koth-std/main.ovr --json --scenario all,bots -q` | 0 | 0.139 |
| c619 | `overrust cost examples/koth-std/main.ovr --json --scenario all,bots -q --prices fitted-2026-12-13` | 0 | 0.122 |
| c620 | `overrust cost examples/koth-std/main.ovr --json --scenario all,bots -q --goal size` | 0 | 0.089 |
| c621 | `overrust cost examples/koth-std/main.ovr --json --scenario all,bots -q --prices fitted-2026-12-13 --goal size` | 0 | 0.114 |
| c622 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.12 |
| c623 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.219 |
| c624 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.271 |
| c625 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.486 |
| c626 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 1.442 |
| c627 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.082 |
| c628 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.031 |
| c629 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.282 |
| c630 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.973 |
| c631 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.119 |
| c632 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.346 |
| c633 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.163 |
| c634 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.163 |
| c635 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.037 |
| c636 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.17 |
| c637 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 2.225 |
| c638 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 1.538 |
| c639 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.067 |
| c640 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.04 |
| c641 | `overrust compile examples/koth-std/main.ovr -o C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/dx/time.ow -q` | 0 | 0.041 |
| c642 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.044 |
| c643 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.093 |
| c644 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.241 |
| c645 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.189 |
| c646 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.061 |
| c647 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.06 |
| c648 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.09 |
| c649 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.183 |
| c650 | `overrust check examples/koth-std/main.ovr -q` | 0 | 3.759 |
| c651 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.028 |
| c652 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.131 |
| c653 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.034 |
| c654 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.364 |
| c655 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.125 |
| c656 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.241 |
| c657 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.094 |
| c658 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.036 |
| c659 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.078 |
| c660 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.042 |
| c661 | `overrust check examples/koth-std/main.ovr -q` | 0 | 0.044 |
| c662 | `overrust check examples/koth-std/main.ovr --message-format json --all-diagnostics` | 0 | 0.166 |
| c663 | `overrust fmt - < examples/koth-std/main.ovr` | 0 | 0.116 |
| c664 | `overrust fmt - < (output of c663)` | 0 | 0.039 |
| c665 | `(in C:/OverRust-durable/evidence/phase3-e1qual/koth-std-rc5/build/mode) overrust debug main.ovr --test scen_full_lobby --commands - < (the commands below)` | 0 | 0.031 |
