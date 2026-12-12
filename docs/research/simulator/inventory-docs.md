# Simulator-fidelity evidence inventory: documents

Source checkout: main at `a1e7b8b` (1.0.0-rc.1).
Scope: documents only (`docs/STATUS.md`, `docs/optimisation.md`, `docs/testing.md`, `docs/debugging.md`,
`docs/ARCHITECTURE.md`, `docs/ROADMAP.md`, `docs/research/*`, `docs/design/*`, `docs/qualification/*.md`,
`verify/GUIDE.md`, `verify/README.md`, `verify/*observed.txt`). `verify/load/`, `verify/runtime/` and
`verify/calibration/` contain no prose documents of their own (only `.py` and `.ow`); their documentation is
`verify/README.md` ("Server-load sitting", "Server-load calibration", "Element-count calibration"), which is
covered. Nothing under `crates/overrust-compiler/src/overpy` or `bench/competitors` was opened.

Game build for all 2026-12-01 observations: Overwatch 2.25.1.0.155284, Europe.

Paths are relative to the checkout. `file:N-M` means lines N to M.

Evidence status values: **observed** (in game), **assumed** (simulator/compiler choice, or community/official
claim not checked in game), **unknown**, **contradicted** (the game showed otherwise, or documents disagree).

Area tags: numerics, rule scheduling, player state, dummy bots, movement, damage/healing, events,
reevaluating actions, persistent entities, condition evaluation, load model, other.

---

## A. Simulator approximations (does something differently or more simply than the game)

| # | Statement | Sources | Evidence | Areas |
|---|---|---|---|---|
| A1 | The simulator's `==` compares exactly; the game's `==` has a tolerance of unknown size (`1 + 0.00001 == 1` is True). Only `test`/`simulate` predictions for nearly equal numbers differ; X9 (pending) measures the tolerance. | docs/STATUS.md:545-548, 615-617; docs/qualification/v1.0-audit.md:231-235, 262; verify/README.md:528-538; verify/GUIDE.md:44, 128-133; docs/qualification/v0.9.0.md:367-368 | contradicted (tolerance observed, size unknown). **Update 2026-12-12:** no longer exact; the simulator now uses an absolute band of 1/65536 (`sim/value.rs` `EQ_BAND`, ledger `num.eq`); X9 (2026-12-09) bounds the game's band to [1.0014e-5, 1e-4), with its exact size and large magnitudes unmeasured | numerics, condition evaluation |
| A2 | Conditions are evaluated every tick by default (the profiler's and cost model's basis). In game, A18 (condition on a never-written global: -0.2, no load) and A19s (written with the same value: +0.8, n.s.) vs A19n (new value every tick: +29.6) show the game re-checks on input change. An opt-in "on change" model exists but is unverified and not the default. | docs/STATUS.md:207-209, 620-621; docs/ARCHITECTURE.md:215-219; docs/design/v0.9-optimisation.md:93-116; docs/qualification/v0.9.0.md:211, 336, 475-477, 488-489; docs/research/workshop.md:263, 387, 477 | contradicted (game is on-change for variables) | condition evaluation, load model |
| A3 | Values the game samples (`Position Of` "every few ticks"; raycasts) are evaluated fresh every tick in the simulator. In game a condition on `Position Of` caught 0.24 of 330 rises, `Update Every Frame(Position Of)` 0.99, a raycast 0.20. | docs/qualification/v0.9.0.md:478; docs/research/workshop.md:263; verify/README.md:160; docs/design/v0.9-optimisation.md:95-111 | observed (game samples ~1 tick in 4); sim model not changed | condition evaluation, movement, rule scheduling |
| A4 | `And`/`Or` evaluate both operands in the simulator. Community reports short-circuit; A21 (inside values) has no paste. The O2 load experiment found `And` in a value costs the same in either order (+0.4, n.s.), weakly suggesting no value-level short-circuit. | docs/STATUS.md:619; docs/optimisation.md:47-52; docs/qualification/v0.9.0.md:219, 497, 512-513, 691-693; docs/research/workshop.md:279 | unknown (A21 unchecked; O2 null result) | condition evaluation, numerics, load model |
| A5 | A wait lasts at least one tick; wait durations presumably rounded to whole ticks of 62.5 Hz (community). C1 observed a 0.5 s wait hold the caller 0.51 s, consistent with rounding up. Practice Range runs at ~1/3 tick rate (not modelled). | docs/STATUS.md:617; docs/research/workshop.md:260-262, 437; verify/calls-observed.txt:8 | assumed (rounding consistent with C1; tick length not pinned in docs) | rule scheduling |
| A6 | `For` re-evaluates its stop and step every iteration. | docs/STATUS.md:617-618 | assumed | rule scheduling, numerics |
| A7 | Appending to a variable holding 0 gives a one-element array. | docs/STATUS.md:618-619 | assumed | numerics |
| A8 | String functions (`String Slice`, `Char In String`, `Index Of String Char`, `String Split`, `String Replace`) are computed only when their texts are known; otherwise the oracle answers. Edges were corrected after A13/I9 (rounding of start, length, index). | docs/STATUS.md:501-504, 621-622; docs/ARCHITECTURE.md:188-191; verify/observed.txt:39-49, 64; verify/README.md:491, 515 | observed for tested edges; other cases assumed | numerics |
| A9 | OverPy's string/number decompression code is not reproduced by the simulator (compression snippets compared by hand). | docs/qualification/v0.6.0.md:317-319 | contradicted (known divergence) | numerics |
| A10 | Damage ignores armour and damage/healing modifiers. | docs/STATUS.md:623-624 | assumed | damage/healing |
| A11 | Dummy bots: STATUS says bots "are recorded but not added to the world"; testing.md says `create_dummy_bot` adds a player, fires Player Joined Match and runs player rules. The two documents disagree (likely `simulate` vs the `test` world). | docs/STATUS.md:624-625; docs/testing.md:126-129 | contradicted (documents disagree) | dummy bots, player state, events |
| A12 | HUDs, texts and effects record their arguments once, at creation; re-evaluated arguments (Visible To, String, Position, ...) are not re-read over time, and entities are not shown over time. Roadmap items to model re-evaluating HUD text were never done. | docs/STATUS.md:625-626, 670-672, 687-689; docs/optimisation.md:226-230; docs/qualification/v0.7.0.md:158-170 | assumed (simplification; G2 re-evaluation check pending) | reevaluating actions, persistent entities |
| A13 | O8 model: a creation is recorded with the parts of its re-evaluation option that can change; part-to-parameter coverage table (`sim::reeval`) is OverRust's reading of vague game docs (an in-world text's scale taken under Position). `Color(Team 1)` treated as constant. | docs/optimisation.md:266-272; docs/qualification/v0.9.0.md:305, 323-325, 693-695 | assumed (A25 not checked by any row) | reevaluating actions, persistent entities |
| A14 | Scenarios (`duel`, `skirmish`, `full`, `brawl`) are stand-ins, not recordings: uniform per-player event rates, no movement, `skirmish` deliberately dense (an event per player every 0.75 s, a death every 10 s). Profiles rank hot/cold, not real rates. | docs/STATUS.md:186-194, 637-641; docs/ARCHITECTURE.md:228-232, 265-275 | assumed | events, load model, movement |
| A15 | `Is On Objective` is a pseudo-random choice per player and tick, shared by all four on-objective values. | docs/optimisation.md:299-302; docs/qualification/v0.9.0.md:732-735 | assumed (stand-in) | player state |
| A16 | Event filters of `Ongoing - Each Player` rules are modelled as a condition checked first that also ends a running instance when the player stops matching (`sim/filter.rs`); `Move Player To Team` is modelled in the test world. | docs/optimisation.md:90-106; verify/GUIDE.md:137-141 | observed (A22a, A22c basis) | rule scheduling, player state |
| A17 | `no-churn` model: an immediate same-arguments repeat of a state action is recorded once (`sim/churn.rs`); `Start Accelerating` and `Set Status` excluded (game stacks / not reproducible). | docs/optimisation.md:192-236; docs/qualification/v0.9.0.md:99-102, 528-559 | observed for the 8 remaining actions (same tick) | persistent entities, player state, other |
| A18 | Score actions are always applied in the simulator; the game ignores them in Skirmish (mode-dependent). | docs/testing.md:145-146, 186; verify/events-observed.txt:23-24; verify/GUIDE.md:45, 47 | contradicted (mode-dependent in game) | player state, events |
| A19 | `host_player()` is the first player who is not a bot; nobody is ever in a spawn room. In game, `Is In Spawn Room` is false during hero select and inside a Skirmish spawn room. | docs/testing.md:150-151; docs/STATUS.md:553-554; verify/observed.txt:102-104 | assumed (spawn: partly matches game in Skirmish) | player state |
| A20 | Multiple events of one kind for one player from one action (one `kill` of three players) reach rules one tick apart; an event reaches rules the tick after the causing action; a rule still running for that player drops the new event. | docs/testing.md:152-157, 187-191; verify/events-observed.txt:25, 34, 37 | observed (T12 one tick, T13, T17); the one-tick spacing of a multi-event burst is assumed | events, rule scheduling |
| A21 | Mixed-type comparisons use `Value::loose_eq`; a number compared with a boolean compares as a boolean (A11). Community reports asymmetric, non-transitive mixed comparisons (`"" == Null Entity` vs reverse) and that entities are falsy; docs do not say whether the simulator reproduces those. | docs/design/v0.4-static-analysis.md:119-125; docs/STATUS.md:505-508; docs/research/workshop.md:336-337, 439 | observed for number/bool; unknown for strings, entities | numerics, condition evaluation |
| A22 | Comparing two runs treats Null and 0 as equal (Number argument or final variable), a player and a one-player list as equal, and ignores a hidden outline's colour; ticks after both hit the action limit in the same tick are not compared. | docs/ARCHITECTURE.md:193-199 | assumed (oracle design) | other |
| A23 | Conditions on a chased variable do not update until the chase ends, and a `For` over a chased variable does not run (OW2 bugs); docs only say W0614 warns, not whether the simulator models either. | docs/research/workshop.md:291, 304, 422; docs/qualification/v0.4.0.md:128 | unknown (community bug; sim behaviour undocumented) | condition evaluation, rule scheduling |
| A24 | `Wait Until` may not treat non-zero numbers as truthy (community quirk); simulator behaviour undocumented. | docs/research/workshop.md:290, 423 | unknown | condition evaluation |
| A25 | Restart When True / Abort When False semantics and edge triggering are implemented from the in-game descriptions; the conditions test oracle is the unoptimised reference build, not the game. | docs/STATUS.md:352-360; docs/research/workshop.md:269-273, 283-287 | assumed (official description; not in a verify paste) | rule scheduling, condition evaluation |
| A26 | Rule order within a tick follows list order in the simulator (implied by O6 first-tick reasoning); the game's order is unverified except that a second global rule saw the first rule's initialised array (E9). | docs/research/workshop.md:278; docs/optimisation.md:165-170; docs/qualification/v0.9.0.md:84-92, 608-610 | assumed (E9 observed for global rules only) | rule scheduling |
| A27 | Arrays are values (copy on assignment, no aliasing). | docs/research/workshop.md:342 | assumed (no contradiction; X1-X3, X6 consistent) | numerics |
| A28 | `kill(p, null)`: the simulator sets `Attacker` to the victim; the game showed a non-null Attacker of unconfirmed identity. | docs/testing.md:121-125, 182; verify/events-observed.txt:19-20; verify/README.md:376 | assumed (pending re-run) | events, damage/healing |
| A29 | Number display: non-integers shown with two decimals, integers without decimals, halves round away from zero. | docs/STATUS.md:322-323; verify/observed.txt:22, 37; verify/audit-observed.txt:14 | observed (I4, A8, X8) | numerics |

## B. Unmodelled game values, actions and events (default, fixed or oracle value, or refused)

| # | Statement | Sources | Evidence | Areas |
|---|---|---|---|---|
| B1 | Values the world does not model come from a hash oracle (value, arguments, event player, tick; numbers rounded), shaped by return type: facing, ultimate charge, line of sight / raycasts, hero stats and others. Equal computations see equal values; a read moved across a wait changes. | docs/ARCHITECTURE.md:184-191; docs/STATUS.md:622-623; docs/testing.md:161-163; docs/qualification/v0.2.0.md:250-254 | assumed (stand-in by design) | other, movement, player state |
| B2 | No movement, abilities, line of sight, objectives or hero stats; heroes do not move or fight unless the program does it. | docs/testing.md:109-110, 192; docs/debugging.md:195-197; docs/qualification/v0.5.0.md:234-236 | assumed | movement, player state, damage/healing |
| B3 | Positions change only through `Teleport` (and respawn/resurrect); radius/zone queries are answered from static positions. | docs/STATUS.md:316-321; docs/qualification/v0.7.0.md:191-193 | assumed | movement |
| B4 | Speed, size and other state actions (`Start Accelerating`, `Start Scaling Player/Barriers`, `Start Facing`, `Start Forcing Throttle/Position/Outlines/Spawn Room/Dummy Bot Name`, `Set Status`) are recorded only; their effects on the world are not modelled. | verify/README.md:288-290; docs/optimisation.md:206-236 | assumed | player state, movement |
| B5 | A player who has not spawned cannot be represented. | docs/qualification/v0.9.0.md:732-735 | assumed | player state |
| B6 | Entities that end by themselves (damage/heal over time, timed effects) are not tracked in the live-entity table. | docs/design/v0.4-static-analysis.md:140-141 | assumed | persistent entities, damage/healing |
| B7 | Event values beyond the modelled ones (`Event Was Critical Hit`, `Event Direction`, `Event Ability`, `Event Was Environment`, `Event Was Health Pack`) and `Player Dealt Knockback` are not documented as modelled; only damage, healing, death, elimination, final blow, join and leave are. | docs/testing.md:112-129; docs/STATUS.md:186-190, 687-689; docs/research/workshop.md:106, 276 | unknown | events |
| B8 | Hero-specific ability, ammo and cooldown actions (some silently no-op in game) are not modelled. | docs/research/workshop.md:435; docs/testing.md:192 | unknown (community) | player state |
| B9 | `Disable/Enable Inspector Recording` and `Log To Inspector` are not counted as effects; Inspector recording cost is not modelled. | docs/optimisation.md:318-321; docs/qualification/v0.9.0.md:289-293 | assumed | load model, other |
| B10 | What `Players In Slot` returns for an empty slot is not known. | docs/qualification/v0.9.0.md:699-700 | unknown | player state |
| B11 | Server Load / Average / Peak values: docs say the simulator never produces a load figure; what the oracle returns for these values is undocumented. | docs/qualification/v0.9.0.md:246-249, 268 | unknown | load model |
| B12 | `Create Projectile` with an owner who leaves leaves a ghost entity that consumes the entity limit; not modelled. | docs/research/workshop.md:431 | unknown (community) | persistent entities |
| B13 | Second human player states (only host plus bots) were never exercised, so the simulator's model of multiple humans is unanchored. | docs/qualification/v0.9.0.md:586-588, 716-717 | unknown | player state |

## C. Deferred or experimental optimisations, and the evidence each waits on

| # | Statement | Sources | Evidence | Areas |
|---|---|---|---|---|
| C1 | `condition-order` (S12) stays experimental. S12 is now observed (+6.9 [+6.1,+7.7]; probe T0=T1 load 4 vs sum alone 57-64), but its saving is priced on the every-tick condition model, which A18/A19 contradict. Waits: a measured saving under the right condition model, and the user's decision. | docs/STATUS.md:236-244, 663-667; docs/ARCHITECTURE.md:131-133; docs/qualification/v0.9.0.md:405-413, 479; verify/GUIDE.md:96-99 | observed premise; saving unmeasured | condition evaluation, load model |
| C2 | `outline` (A10 server cost): the price of a call is 0.25 elements per call per second, unmeasured; `P:call_subroutine` +0.5 [-0.3,+1.2] and `P:start_rule` -0.3 are below the noise. | docs/STATUS.md:269-280, 533-536; docs/ARCHITECTURE.md:221-232; docs/qualification/v0.9.0.md:467-468; docs/qualification/v0.1.0.md:137-139 | unknown | load model |
| C3 | `long-strings`: A15 passed (128 characters kept); default waits only for the release after the v1.0 freeze. | docs/STATUS.md:217-225; verify/GUIDE.md:128-130 | observed | numerics, other |
| C4 | `f32-fold`: A16 failed (`==` tolerance); stays experimental; optimiser folds comparisons of constants only when at least 1 (or 1 %) apart; X9 decides whether that margin is enough. | docs/STATUS.md:226-235; verify/README.md:528-538; docs/qualification/v1.0-audit.md:262 | contradicted | numerics |
| C5 | `operand-order` (O2): behaviour needs nothing; saving rests on A21 (no paste) and load O2 (no saving shown, smallest detectable 1.5). | docs/optimisation.md:33-52; docs/qualification/v0.9.0.md:219, 497, 691-693 | unknown (null result) | condition evaluation, load model |
| C6 | `event-filter` (O3): A22c failed (filter ends a running instance, condition does not), so it rewrites only rules that cannot be running then; load O3 no saving shown (smallest detectable 3.8), despite community "event filter is much cheaper". | docs/optimisation.md:54-106; docs/qualification/v0.9.0.md:303, 358, 498; docs/research/workshop.md:275, 386 | observed (A22a-c); saving unmeasured | rule scheduling, load model |
| C7 | `global-rules` (O4) is a no-op: no case proven safe (N instances, late joiners, zero players; A23 first-player timing unknown). Load O4 shows a global rule is cheaper (-9.6 / -6.8). | docs/optimisation.md:108-126; docs/qualification/v0.9.0.md:221, 499, 722 | observed (cost); A23 unknown | rule scheduling, load model |
| C8 | `loop-builtins` (O6) default in conservative form; the experimental form assumes the first rule runs before any other in the first tick (seen for global rules E9, not for Each Player). Saving measured on synthetic loops only (-3.8 / -4.3); changes no corpus program. | docs/optimisation.md:128-190; docs/STATUS.md:249-257; docs/qualification/v0.9.0.md:84-92, 500, 590-623 | observed (behaviour, synthetic saving); first-tick order unknown | rule scheduling, load model |
| C9 | `no-churn` (O7) experimental: no measured saving in its own form (same-tick repeat; harness measured re-issues on later ticks, -91.8 / -108.8), O7 at every tick still to measure; destroy-then-create merge not done because the simulator cannot show entities over time. | docs/optimisation.md:192-236; docs/STATUS.md:424, 426-433; docs/qualification/v0.9.0.md:501, 632-633, 672, 718-719 | observed (behaviour); saving unknown | persistent entities, reevaluating actions, load model |
| C10 | `reevaluation` (O8) experimental: A25 unchecked by any row; load O8 no saving shown; risk if team colours resolve per viewer. | docs/optimisation.md:238-272; docs/qualification/v0.9.0.md:323-325, 502, 693-695 | unknown | reevaluating actions, load model |
| C11 | `inspector-off` (O10): load O10 no saving shown (despite in-game help text); debug builds lose Inspector recording with the flag. | docs/optimisation.md:304-325; docs/qualification/v0.9.0.md:318-319, 504; docs/research/workshop.md:385 | observed null | load model |
| C12 | `living-players` (O9) default: synthetic saving -17.4 / -18.2; real-mode saving not measured (corpus estimate 0.44/tick, below detection 1.5). | docs/optimisation.md:17-23, 274-302; docs/qualification/v0.9.0.md:182-195, 637-650 | observed (behaviour, synthetic saving) | player state, load model |
| C13 | O5 `#[sample]` and O12 `#[spread]` (timing-changing) deferred until measured prices show which are worth it. | docs/ROADMAP.md:116; docs/qualification/v0.9.0.md:250-253, 736; docs/design/v0.9-optimisation.md:141, 148-161 | unknown | load model, rule scheduling |
| C14 | Dropping a `null` initialiser is an `--experimental` candidate (never-set variable and Null agreed on every row). | verify/README.md:401 | observed (Q4) | numerics |
| C15 | `True`/`False` for 1/0 where only numbers are read (A11) and a faster outline search remain roadmap items. | docs/STATUS.md:673-680 | observed premise (A11) | numerics |
| C16 | Deleting empty endless loops (OverPy does it) is not planned because it changes behaviour; OverRust keeps them and warns W0601. | docs/design/v0.9-optimisation.md:193-195; docs/qualification/v0.6.0.md:300-305 | n/a (policy) | rule scheduling |
| C17 | Profile-guided decisions (hoist, outline, condition-order, `speed` goal) are priced on simulated work in stand-in scenarios, so they inherit A2, A14 and the unpriced work classes. | docs/STATUS.md:169-194; docs/ARCHITECTURE.md:245-254 | assumed | load model |

## D. Pricing, cost and server-load model limitations

| # | Statement | Sources | Evidence | Areas |
|---|---|---|---|---|
| D1 | No usable prices file: derived prices come out negative for `action`, `condition_check` and `start_rule`, so the model's split into generic work plus class surcharges does not fit the game. `overrust cost --prices` has nothing to read; cost ranks by simulated work. | docs/STATUS.md:419-423; docs/qualification/v0.9.0.md:26, 483-489, 652-663, 720-721 | contradicted (model does not fit data) | load model |
| D2 | Simulated work is a count of what the simulator does, not server load; with no prices `overrust cost` says "simulated work, not a load estimate". | docs/qualification/v1.0.0-rc.1.md:120-122; docs/qualification/v0.9.0.md:246-249; docs/STATUS.md:202-216 | assumed | load model |
| D3 | Goal exchange rates (0.25 elements per action per second; a value worth 0.25 actions, `VALUE_WEIGHT`) are first estimates. Measured P:value (+12.6 per test unit) vs P:action (+2.4) suggests the ratio is not 0.25 for those workloads. | docs/STATUS.md:179-185, 468-470; docs/ARCHITECTURE.md:234-243; docs/design/v0.9-optimisation.md:120-127; docs/qualification/v0.9.0.md:464-465 | assumed (calibration contradicts but unusable) | load model |
| D4 | Measured per-construct differences (one session, 4 pairs): action +2.4, value +12.6, custom_string +5.5, raycast +9.8, array_element +30.5 (noisy), entity_pair +22.6 (n=9), condition_check +34.2, condition_value +31.7; call_subroutine and start_rule inconclusive. Raw A/B only, not prices. | docs/qualification/v0.9.0.md:458-481; docs/qualification/v0.9.0.md:414-419 (earlier partial) | observed (raw differences) | load model |
| D5 | Effect sizes move between games (baseline 6.3 vs 4.0; O7 intervals do not overlap); within-session intervals understate between-game spread. | docs/qualification/v0.9.0.md:506-511, 656-658 | observed | load model |
| D6 | Harness detection floor about 1.5 load units; real-mode savings estimated by linear per-site scaling (an assumption) are below it. Real-mode A/B via `wrap.py` includes server-to-server noise and is expected to be inconclusive. | docs/qualification/v0.9.0.md:186-192, 635-650, 706-712; verify/README.md:253-262; docs/optimisation.md:20-23 | assumed (scaling) | load model |
| D7 | Classes the passes target are not priced by the simulator: re-evaluated arguments, per-player rule checks, Inspector recording; the simulated work of changed corpus programs moves -0.02%. Erratum: v0.9's simulator did price `living-players` on two corpus programs; see [errata](../../qualification/errata-stats-as-written.md#work-in-load_corpuspy). | docs/qualification/v0.9.0.md:289-293, 191-192 | assumed | load model, reevaluating actions |
| D8 | `Nearest Walkable Position` is unpriced: `P:nearest_walkable` was dropped because one call takes about a whole tick (peak 255). | docs/qualification/v0.9.0.md:437-443 | observed (cost huge), unpriced | load model |
| D9 | W0602's budget (2,000 work units; action 1, value 0.25, player loops 12 trips) is four times the heaviest stretch run in game, not a measured server limit. | docs/qualification/v0.4.0.md:116, 210-224; docs/STATUS.md:570-574 | assumed | load model |
| D10 | `overrust load` (per-tick load with worst ticks and margin) was never built; it waits for usable prices. | docs/STATUS.md:582-584; docs/ROADMAP.md:92; docs/design/v0.4-static-analysis.md:158-160 | n/a | load model |
| D11 | A recorded profile of a real game (instrumented build counting rule runs) to replace stand-in scenarios was planned, not built. | docs/STATUS.md:681-686 | n/a | load model, events |
| D12 | The game's load scale and baseline are not reconciled: help text says "percentage", community says 0-255 (readouts hit 255); base game cost can be 50+ with no Workshop logic (harness baselines 4-18 on Workshop Expanse). | docs/research/workshop.md:354-361; docs/qualification/v0.9.0.md:399, 439, 507; docs/design/v0.9-optimisation.md (Phase 1) | contradicted/unknown | load model |
| D13 | Per-instance rule cost: S14 (+30.4 for 200 Ana rule instances), S13 (+4.5, four bots), first-run four Ana bots +33. Each Player rules cost per instance, and a global rule doing the same is cheaper (O4). | docs/qualification/v0.9.0.md:480-481, 499; docs/STATUS.md:529-533; verify/observed.txt:73-77 | observed | load model, rule scheduling, dummy bots |
| D14 | Community/official cost claims not priced: dummy bot creation/destruction "very costly", raycasts "very expensive", variable writes cheap, `Event Player` nearly free, `Start Scaling Player` large players costly, `Update Every Frame` adds load, nested arrays expensive. | docs/research/workshop.md:263, 341, 374-379 | assumed (community/official) | load model, dummy bots |
| D15 | First runtime calibration (`runtime/runtime.ow`, 2026-11-29) was ±4 noise; only Custom String (+13.9) and four Ana bots (+33) read. Superseded by harness v2. | docs/STATUS.md:529-536; verify/observed.txt:73-77; verify/README.md:41-47, 617-637 | observed (superseded) | load model |

## E. Server stability (limits, crashes, overload, caps, wait/loop hazards)

| # | Statement | Sources | Evidence | Areas |
|---|---|---|---|---|
| E1 | The simulator stops a tick at an action-count limit (W0650; debugger "too many actions in one tick"; tests fail); the game closes a server on work inside single ticks, not on an action count or on the average readout. The limit's value is not stated in the docs. A scenario can reach states real players would not. | docs/ARCHITECTURE.md:197-199; docs/testing.md:224-226; docs/debugging.md:45-47; docs/qualification/v0.4.0.md:129; docs/STATUS.md:415-418; docs/qualification/v0.9.0.md:137, 437-453 | contradicted (criterion differs) | load model, rule scheduling |
| E2 | Call depth: the simulator stops at 10,000 nested calls (was 64); the game nests at least 1,001 (C6); true maximum unknown. | docs/STATUS.md:585-589; verify/calls-observed.txt:6-7; verify/README.md:348; docs/design/v0.3-calling-convention-and-structs.md:19, 95-96 | observed lower bound; max unknown | rule scheduling |
| E3 | Text cap: 128 HUD/in-world/progress texts; a creation beyond makes nothing and keeps `Last Text ID`. Simulator models it. | verify/limits-observed.txt:5-8; docs/testing.md:136-140; verify/README.md:318 | observed | persistent entities |
| E4 | Array cap: an array keeps 1,000 elements of 1,100 appended. Simulator models it. | verify/limits-observed.txt:7-8; docs/STATUS.md:549-552 | observed | numerics, persistent entities |
| E5 | Effects, beams and icons cap is unknown (reports 32, 64, 128); W0651 flags only "kept growing" (>= 64 alive and 1.5x growth). No in-game check. | docs/research/workshop.md:187; docs/design/v0.4-static-analysis.md:142-148 | unknown | persistent entities |
| E6 | Start-up load grows with rule count, even rules that never fire: 300 rules ran (start-up peak 255), 600 and 900 were closed in hero select; 474 gated `Ongoing - Global` rules closed the server within 30 s. | verify/README.md:71-76; docs/qualification/v0.9.0.md:390-399, 435-436 | observed | load model, condition evaluation |
| E7 | One `Nearest Walkable Position` takes about a whole tick (peak 255); 1/s averaged 143, 4/s held 255 for 90 s and ran; bursts of 8 or 16 in one tick closed the server. | docs/qualification/v0.9.0.md:437-443 | observed | load model |
| E8 | Re-issuing `Start Scaling Player` and `Start Accelerating` on 4 bots every tick closed the server at an average of about 125 (below the 180 guard). | docs/qualification/v0.9.0.md:444-448 | observed | load model, player state |
| E9 | The 180 guard is a guess; it caught a gradual overload (`P:entity_pair` n=96, average 222) but not single-tick saturation. Two mid-session closures after 16-22 minutes at readouts 15-28 remain unexplained. | docs/qualification/v0.9.0.md:397-404, 449-453, 697-699; verify/README.md:127-135 | unknown | load model |
| E10 | Waitless loops shut the server down (community/official); not verified in game for the `owware` empty loop the simulator stops at the action limit. | docs/research/workshop.md:297, 365; docs/qualification/v0.9.0.md:727-731; docs/qualification/v0.6.0.md:300-305 | assumed | rule scheduling |
| E11 | More than about 20 heavy actions in one tick of one rule crash servers (crash guide); W0654 uses 20; whether those bursts crash is not known (32 corpus hits). | docs/research/workshop.md:368; docs/qualification/v0.9.0.md:238, 341-342; docs/design/v0.9-optimisation.md:171-172 | assumed | load model, persistent entities, dummy bots |
| E12 | 400-500+ conditions evaluated at start-up crash servers (community); W0613's 400 is not measured. | docs/research/workshop.md:369; docs/qualification/v0.4.0.md:127 | assumed | condition evaluation, load model |
| E13 | Repeated `Start Rule(..., Restart Rule)` on a waiting subroutine crashes after ~465 accumulated restarts (W0612). | docs/research/workshop.md:319, 424; docs/qualification/v0.9.0.md:235 | assumed (community) | rule scheduling |
| E14 | Other community crash causes not modelled: many expensive rules on one tick, editing large arrays conditions depend on (re-checks every referencing condition), replay/kill-cam snapshots (spikes for ~1.5 h), Inspector recording array changes. | docs/research/workshop.md:370-373 | assumed (community) | load model, condition evaluation |
| E15 | Runtime string total of 511 bytes (status unverified; OverPy comment says removed); 128 characters per literal observed (A15). | docs/research/workshop.md:183-184, 427 | unknown (511); observed (128) | numerics |
| E16 | Number literal magnitude on import: "weird" above 10M/100M (OverPy), OSTW clamps; unverified. | docs/research/workshop.md:191 | unknown | numerics |
| E17 | A `For` with step 0 loops forever (F1; W0107). Simulator now does. | docs/STATUS.md:549-552; verify/GUIDE.md:153-155 | observed | rule scheduling |
| E18 | Damage/heal-event rules that wait drop events meanwhile (one instance per player). | docs/research/workshop.md:277, 436; verify/events-observed.txt:34 | observed (T13) | events |

## F. In-game checks still pending, inconclusive or failed

| # | Statement | Sources | Evidence | Areas |
|---|---|---|---|---|
| F1 | X9: size of the `==` tolerance (`1` vs `1+0.0001/0.001/0.01/0.1`, `1000` vs `+0.01/0.1`, one `<`). | verify/GUIDE.md:44, 164; verify/audit-observed.txt:6; docs/STATUS.md:545-548 | unknown (pending) | numerics |
| F2 | `verify.ow` re-run with the Interact start; element count 2706 predicted. | verify/GUIDE.md:43 | pending | other |
| F3 | `events.ow` re-run in Team Deathmatch: T3 (Event Healing = what was healed), T5 (`Kill(bot, null)` Attacker), T9 (Press Button does not start Is Button Held rule), T14 (score actions) changed after the 2026-12-01 run and await confirmation. | verify/GUIDE.md:45; verify/events-observed.txt:9-25; docs/testing.md:180-186 | pending (first run: 12 pass, 4 changed) | events, damage/healing, player state |
| F4 | `hud-std.ow` G2: scores change 0-0 to 3-1 while the HUD shows (re-evaluated HUD values, Team Deathmatch). | verify/GUIDE.md:47; docs/qualification/v0.7.0.md:158-170 | pending | reevaluating actions, persistent entities |
| F5 | W0914: does a HUD whose texts are all Null show an empty line? | verify/GUIDE.md:46; verify/README.md:552-554; docs/qualification/v1.0-audit.md:273-274 | pending | persistent entities |
| F6 | A1 Kill: the death event from `Kill` has not fired in three runs (inconclusive `??`); an earlier report also saw `kill(p, null)` fire no death event on one of two runs while the test world always fires it. | verify/GUIDE.md:100-102; verify/observed.txt:55-57, 97-98; docs/STATUS.md:518-519; docs/qualification/v0.2.0.md:249-251 | unknown/contradicted (sim always fires) | events, damage/healing |
| F7 | Prices that fit the cost model (new calibration design needed). | docs/STATUS.md:423; docs/qualification/v0.9.0.md:60-61 | pending | load model |
| F8 | O7 measured at every tick (only every 4 ticks ran). | docs/STATUS.md:424; docs/qualification/v0.9.0.md:61, 501 | pending | load model |
| F9 | In-game A/B of a real mode for the two defaults (O6, O9); five heavy corpus programs prepared but not run. | docs/STATUS.md:424; docs/qualification/v0.9.0.md:643-645, 706-712 | pending | load model |
| F10 | A21: whether `And`/`Or` inside values short-circuit (no paste). | docs/qualification/v0.9.0.md:691-693; docs/optimisation.md:50-52 | unknown | condition evaluation |
| F11 | A25: whether a constant argument shows the same without re-evaluation (no automatic row). | docs/qualification/v0.9.0.md:693-695; docs/optimisation.md:266-272 | unknown | reevaluating actions |
| F12 | A23 / first tick: when the first player is present relative to global rules' first tick; whether an Each Player rule can run before the first rule in tick 1; rule order within a tick generally. | docs/optimisation.md:118-120, 165-170; docs/qualification/v0.9.0.md:84-92, 608-610, 696; docs/research/workshop.md:278 | unknown | rule scheduling |
| F13 | Harness assumptions only the game confirms: load scale and crash level, HUD lines that fit, `Players In Slot` on an empty slot. | docs/qualification/v0.9.0.md:696-700 | unknown | load model, player state |
| F14 | Whether an empty `while true` (owware) actually stops the server. | docs/qualification/v0.9.0.md:727-731 | unknown | rule scheduling |
| F15 | Whether W0654-style creation bursts (> 20 per tick per rule) crash a server. | docs/qualification/v0.9.0.md:341-342 | unknown | persistent entities, dummy bots |
| F16 | Cause of mid-session closures (16-22 min) not found. | docs/qualification/v0.9.0.md:397-404 | unknown | load model |
| F17 | Not yet in a paste: `\r` as carriage return; names regardless of case beyond Q5; the game's own operator precedence. String literals the game lacks are caught only on paste. | docs/STATUS.md:556-566 | unknown (Q5 observed for case) | other |
| F18 | Second human player states for O9 lists (only host plus bots tested). | docs/qualification/v0.9.0.md:586-588, 716-717 | unknown | player state |
| F19 | Effects/beams/icons cap (no check exists). | docs/research/workshop.md:187; **update 2026-12-12:** verify/entities-observed.txt N4-N6 | unknown at rc.1. **Update 2026-12-12:** observed, 128 for each kind created alone (N4-N6, 2026-12-09). Whether the three kinds share one 128 is assumed (`entity.cap`, derived), never tested with them together | persistent entities |
| F20 | Optional: a debugger breakpoint line against the Workshop Inspector's action on a small program. | docs/qualification/v0.5.0.md:185-189 | pending (optional) | other |
| F21 | Catalog inputs from the game: Hudson's Workshop name (due 2026-12-08), the game-strings list, settings keys/values. | docs/ROADMAP.md:122-128 | pending | other |
| F22 | Re-run all verification modes after a major game update. | verify/README.md:499-501 | standing | other |

---

## Document inconsistencies found (stale text)

* docs/STATUS.md:77-78, 570-574 and docs/qualification/v0.4.0.md:395 still call the 128-text and 1,000-element
  limits community figures; L1 and L4 measured both on 2026-12-01 (verify/limits-observed.txt:5-8).
* docs/STATUS.md:463-470 and docs/ARCHITECTURE.md:215-219 still describe S12-S14 as unsettled; v0.9 measured S12
  (stop at first false) and A18/A19 (on-change), docs/qualification/v0.9.0.md:405-413, 475-481.
* docs/STATUS.md:615-626 lists "a rule's conditions are checked every tick and stop at the first false one" as
  an unmeasured choice: the second half is now observed, the first half is contradicted by A18/A19.
* docs/STATUS.md:624-625 ("dummy bots are recorded but not added to the world") vs docs/testing.md:126-129
  (bots are added and run player rules).
* verify/README.md:288-290 says the simulator does not model hero changes of filtered rules; docs/optimisation.md:102-106
  says `sim/filter.rs` models it after A22c.
* docs/design/v0.3-calling-convention-and-structs.md:19, 95-96 and docs/qualification/v0.4.0.md:132 still say the simulator stops at
  64 calls (now 10,000).
* docs/ARCHITECTURE.md:130-133 lists `long-strings` and `f32-fold` as waiting on A15/A16, both answered.

---

## In-game facts already established (ground truth for the simulator)

All on Overwatch 2.25.1.0.155284 (2026-12-01) unless dated 2026-11-28/29.

**Execution and scheduling**
* No action other than wait-like ones runs another rule's actions synchronously: Damage, Heal, Kill, a condition becoming true and `Start Rule` do not interrupt the rule; conditions are not re-checked mid-rule (A1). verify/observed.txt:12-16; docs/ARCHITECTURE.md:95-98
* Damage/Heal with a player source fire their events after the rule waits; with no source they change health and fire no event (A1). docs/STATUS.md:480-482
* An event reaches the rules one tick later (0.02 s shown) (T12). verify/events-observed.txt:25
* A rule busy with a Wait does not start again for a second event in the same tick (T13); a rule with no wait runs twice for two damages in one tick (T17). verify/events-observed.txt:34, 37
* `Call Subroutine` runs to completion before the next action (E6); a waiting subroutine holds its caller (0.51 s for a 0.5 s wait) (C1); `Abort` in a called subroutine returns one level (Q3, C2); recursion 10 and 50 levels works (C3, C4); a second rule's call during a wait overwrites the parameter (C5); at least 1,001 nested calls (C6). verify/calls-observed.txt:5-12; verify/README.md:400
* A called subroutine sees the caller's event values, also one level down (A10); `Victim`, `Attacker`, `Healer`, `Healee` are the event player in their events. docs/STATUS.md:520-523
* Calling a subroutine with no rule does nothing (Q2); a stray `End` is skipped (Q1); names are read in any case (Q5); a lone `Else If`/`Else` jumps to its `End` (A14); a rule whose last `If` has no `End` is accepted (A7). verify/README.md:396-402, 586-596; docs/STATUS.md:511-512
* The Workshop `Continue` hangs/aborts inside an `If` (E4b, 2026-11-28). docs/STATUS.md:283-285; verify/README.md:493-495
* `Skip` counts disabled actions (P1). verify/README.md:549-551
* A `For` with step 0 loops forever (F1). verify/GUIDE.md:153-155
* `10..=0` counting down runs 11 times (X7); a loop over a global array ignores changes made during its waits (X6, compiler's copy). verify/audit-observed.txt:12-13
* A `For` variable ends at its stop value (10; 0 for an empty array) (promo O6 raw rows). docs/qualification/v0.9.0.md:605-606
* A second global rule saw a global array initialised by the first rule already set on its first run (E9). docs/qualification/v0.9.0.md:608-610
* A hero filter starts a rule when the player changes to that hero, like a condition (A22a); with Wait and `Loop If Condition Is True` both forms stop and resume alike (A22b); a filter ends a running instance when its player stops matching, a condition does not (A22c: 0 vs 13 loop passes, reproduced twice). docs/qualification/v0.9.0.md:356-358, 376-377
* A rule stops evaluating its conditions at the first false one (probe T0=T1 average 4 vs the sum alone 57-64; S12 +6.9). docs/qualification/v0.9.0.md:405-413, 479
* A condition on a global never written costs no load (A18); written with the same value, no significant load (A19s); with a new value every tick it is re-checked (+29.6, A19n). docs/qualification/v0.9.0.md:475-477
* A condition on `Position Of` caught 0.24 of 330 rises; with `Update Every Frame` 0.99; on a raycast 0.20 (A20). docs/qualification/v0.9.0.md:478
* A leaving bot's looping rule stops (L5); a text only a leaving bot saw stays (L6). verify/limits-observed.txt:11-12

**Numbers, strings, values**
* `-7 % 3` is -1 (truncated) (I1); `16777216 + 1 == 16777216` (32-bit) (I2, A16); `0.5 / 0.7 == 0.71428573` (A16); `sqrt(-4)` is 0 (I3); `0.1 * 3` shows `0.30` (I4); integers show without decimals (A8). verify/observed.txt:22, 34-37; verify/README.md:528-538
* `==` has a tolerance: `1 + 0.00001 == 1` is True (A16). verify/README.md:535-538
* Every power of a negative base is 0, even `(-2)^2`; `0^(-1)` is 0 (A17). verify/README.md:540-548
* Halves round away from zero (2.5→3, -2.5→-3, 0.5→1, -0.5→-1, 1.5→2) (X8). verify/audit-observed.txt:14
* `x / 0` and `x % 0` are 0 (A5); out-of-range index is 0 (A6); `First Of(x) == x[0]`, also empty (A4); vector constants equal their documented vectors (A3); never-set globals are 0 (A2). verify/observed.txt:17-21
* `True`/`False`/`Null` act as 1/0/0 in arithmetic and `+= True`; a number compared with a boolean compares as a boolean (`7 == True`, `2 == True`) (A11). verify/observed.txt:52-55
* `False * 1` shows 0 (I6). verify/observed.txt:50
* A never-set variable `== Null` True, `== False` True, `== ""` False, shows `[0]`; Null substituted in a Custom String shows `0`; `""` shows nothing (Q4). verify/observed.txt:83-85
* A literal `Null` as HUD text shows nothing; a variable holding Null shows `0` (I7). docs/STATUS.md:509-510
* `Custom Color(255,255,255,255)` equals `Color(White)` (I8). docs/STATUS.md:499-500
* String edges (A13, I9): `Char In String` out of range is empty; `String Slice` rounds start and length and ends at start+length before clamping (`(-1,2)` one character); `Index Of String Char` missing is -1; splitting on `""` or replacing `""` leaves text whole; a Null separator splits on `"0"`; game output `[] bc de a cd   index 2 -1   split 1 2   [abcde]`, `bc ab c`. verify/observed.txt:49, 64; verify/README.md:491
* A literal `{0}` passed as a Custom String argument shows as text (X4); a random value drawn once and shown twice shows the same value (X5). verify/audit-observed.txt:10-11
* `Append To Array` of `Array(row)` adds one row; `Remove From Array By Value` removes one row; `with`/`without` take one row (X1-X3). verify/audit-observed.txt:7-9
* Appending Null adds an element (A27). docs/qualification/v0.9.0.md:364
* `If` and `Filtered Array` take the same truth from non-Boolean values (0, 0.5, -1, 2, Null, True, False, zero and non-zero vector, 0.0001: 6 of 10 truthy). docs/qualification/v0.9.0.md:602-604
* 128-character custom strings are kept (A15). verify/GUIDE.md:128-130
* An array keeps 1,000 of 1,100 appended elements (L4). verify/limits-observed.txt:7-8

**Players, bots, events**
* A reused bot slot starts with variables at 0 (P1); setting a variable of a player stored in a variable works (E1). verify/observed.txt:23-24
* `Is Dead(p) == Not(Is Alive(p))` (A9); `Count Of` a player list equals the `Number Of` value, and `Number Of Heroes` counts players on the hero (A12). verify/observed.txt:46-48; docs/STATUS.md:522-523
* `All Living/Dead Players`, `All Players On/Not On Objective`, `Players On Hero` equal their `Filtered Array(All Players)` forms in members and order, with dead players, on the objective, in reverse slot order and in the tick of create/kill/resurrect/force hero/destroy, in Skirmish, Control, Escort and Deathmatch (A26, promo O9). docs/qualification/v0.9.0.md:561-583
* Damage fires Took Damage and Dealt Damage with Event Damage, Attacker, Victim (T1, T2); `Kill` with a killer credits Final Blow and Elimination (T4); lethal Damage: Died with the damager, credited (T6); a new bot fires Player Joined Match (T7); a destroyed bot fires Player Left Match and Number Of Players drops (T8); holding/releasing a button (T10); a forced hero is the bot's hero (T11); overkill reports the health left (250) (T15); healing at full health fires no event (T16). verify/events-observed.txt:26-37
* Event Healing is what was healed (T3: 14, not 20); `Kill(p, null)` has a non-null Attacker and no credit (T5); `Press Button` does not start an `Is Button Held` rule (T9); Skirmish ignores score actions (T14). verify/events-observed.txt:16-24
* `Is In Spawn Room` is false during hero select and inside a Skirmish spawn room; spawn protection still blocks damage. verify/events-observed.txt:9-13; docs/STATUS.md:553-554

**Entities and state actions**
* `Text Count` counts HUD, in-world and both progress-bar texts (L2); `Entity Count` counts effects, beams and icons, not texts (L3); 128 texts at most, a creation beyond makes nothing and keeps `Last Text ID` (L1). verify/limits-observed.txt:5-10
* A re-issued `Set Status` with a duration restarts it (A24a); a long `Set Status` twice then one `Clear Status` differed in one of two sittings. docs/qualification/v0.9.0.md:359, 544
* `Start Accelerating` twice in one tick stacks (3.85 m vs 1.33 m in 0.5 s) and one `Stop Accelerating` leaves the player rising; re-issued every tick it gives the same speed as once (4.59 vs 4.49 m/s) (A24c). docs/qualification/v0.9.0.md:376-378, 545
* `Start Scaling Player` (same eye height 2.33/2.48), `Start Scaling Barriers`, `Start Facing`, `Start Forcing Throttle`, `Start Forcing Player Outlines`, `Start Forcing Player Position`, `Start Forcing Dummy Bot Name`, `Start Forcing Spawn Room`: issued twice in a tick and stopped once behave as issued once. docs/qualification/v0.9.0.md:533-542
* Dummy bots barely move under `Start Accelerating` (0.16 m/s). docs/qualification/v0.9.0.md:361

**Element counting (ground truth for the counter, not the simulator)**
* Disabled rules, conditions and actions count in full; a game `String(..)` costs one more; one more element for every second hero constant in an action (53, not 43); six calibration pastes matched exactly (2, 2214, 770, 2124, 2313, 5). docs/STATUS.md:486-489, 524-528, 541-544; verify/observed.txt:66-72, 87-94

**Server load and stability**
* The game closes a server ("The server closed due to excessive Workshop script load.") on work inside single ticks, not on the average readout; one `Nearest Walkable Position` takes about a tick; bursts of 8-16 closed; 4 bots re-issued state actions every tick closed at ~125 average. docs/qualification/v0.9.0.md:391, 432-448
* Start-up load grows with rule count: 300 rules ran (peak 255), 600 and 900 closed in hero select. verify/README.md:71-76
* Load A/B (one session, 4 pairs): P:action +2.4, P:value +12.6, P:custom_string +5.5, P:raycast +9.8, P:array_element +30.5, P:entity_pair +22.6 (n=9), P:condition_check +34.2, P:condition_value +31.7, X:team -0.5, S13 +4.5, S14 +30.4; noise (s.d. of a block mean) 0.54. docs/qualification/v0.9.0.md:458-481
* Pass savings (two sessions): O6 -3.8/-4.3, O7 (re-issue every 4 ticks) -91.8/-108.8, O9 -17.4/-18.2, O4 global rule cheaper -9.6/-6.8; O2, O3, O8, O10 no saving shown. docs/qualification/v0.9.0.md:495-505
* The `enabled maps` setting pins Workshop Expanse. docs/qualification/v0.9.0.md:388-389
