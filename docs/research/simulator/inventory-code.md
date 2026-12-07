# OverRust simulator: architecture map and fidelity gap inventory

Checkout audited: main at `a1e7b8b` (1.0.0-rc.1, clean main).
Scope: `crates/overrust-workshop/src/sim/*.rs` (8,248 lines incl. tests), the
catalog (`catalog/values.def`, `catalog/actions.def` via `crates/overrust-catalog`),
`verify/*observed*.txt`, `crates/overrust-compiler/tests/conformance.rs`,
`docs/testing.md`, `docs/STATUS.md`. Not opened: `crates/overrust-compiler/src/overpy`,
`bench/competitors`.

All paths below are relative to `crates/overrust-workshop/src/sim/` unless given in full.
Line numbers are of the file at `a1e7b8b`.

Supporting data files written next to this one (same folder):
`values_cov.tsv` (section, ident, Workshop name, tags, Y/N modelled), `actions_class.tsv`
(section, ident, Workshop name, how the sim handles it), `values.txt`, `actions.txt`.

---

## 0. One-paragraph summary

The simulator is a deterministic, tick-stepped interpreter (62.5 Hz, `TICK = 0.016`,
`mod.rs:52`) over the compiler IR. It models control flow, variables, arithmetic,
arrays, vectors, strings, and a tiny world of players (slot, team, hero, alive, one health
pool, position). Everything else is either (a) an *oracle*: a hash of (value id,
arguments, event player, tick, seed) shaped by the return type (`eval.rs:1012-1054`),
or (b) for actions, a recorded *effect* with evaluated arguments and no state change
(`exec.rs:640-669`). It was built as the judge of the optimiser (two programs must
produce the same effect list and final variables), not as a game emulator, and that
shows everywhere: unknown behaviour is "pick a rule and apply it consistently"
(`mod.rs:21-22`, `value.rs:5-8`). There is no representation of uncertainty: oracle
values are ordinary `Num`/`Bool`/`Player`/`Vector`/`Opaque` values and no warning is
emitted when one is used.

Coverage headline: **152 of 266 catalog values (57%) have a dedicated evaluator; 114
(43%) are pure oracles.** Of those 152, ~33 still fall back to an oracle or a fixed
stand-in in some context. **Of 226 catalog actions, 92 change simulator state** (23 flow,
14 variables, 7 world, 36 entity bookkeeping, 12 more only in the scripted test world),
**132 are effect-only** (recorded, no state change), 2 are ignored.

---

## 1. Architecture

### 1.1 Entry points and configuration

| Item | Where | Notes |
|---|---|---|
| `simulate`, `simulate_on_change`, `simulate_unaccounted`, `simulate_until`, `profile`, `profile_on_change`, `envelope` | `mod.rs:521-673` | All build `Sim` then `run_ticks`. |
| `eval_expr`, `eval_with`, `Evaluator` (const folder / static analysis reference) | `mod.rs:759-835` | A "bare" sim (no rule code) at tick 0, default world, player 0 as event player. |
| `Config` | `mod.rs:71-92` | `ticks`, `players`, `seed`, `max_actions_per_tick`, `event_period`, `rare_event_period`, `death_period`, `scripted`. |
| `Config::default` | `mod.rs:94-121` | 625 ticks (10 s), 2v2, heroes 0..3, 200/200 HP, fixed positions `[10*team+3*slot, 0, 5*slot-7]`, seed `0x5eed`, **50,000 actions/tick**, event every 47 ticks, no random deaths, not scripted. |
| Scenarios | `scenario.rs:36-73` | skirmish 2v2 (event/47 ticks, death/625), duel 1v1, full 6v6, brawl 6v6 (event/8, death/313). Default PGO set `skirmish, full, brawl` (`scenario.rs:77`). Heroes `k % 12` (`scenario.rs:124,136`), all 200 HP, same position formula (`scenario.rs:140-144`). |
| Scripted test world | `script.rs:1-29`, `Config::scripted` `mod.rs:88-91`, `script_init` `script.rs:189-202` | Used by `overrust test`: nothing fires randomly; actions cause the events they cause in the game. |

### 1.2 Program loading

* `load_rules` (`mod.rs:953-975`): each enabled rule's statement tree is flattened by
  `exec::flatten` (`exec.rs:57-215`) into the Workshop's own action list (`If`, `Else If`,
  `Else`, `End`, `While`, `For` each one entry) so `Skip` counts entries as the game does.
  Disabled actions become `Ins::Disabled`, counted by `Skip` but costing nothing
  (`exec.rs:52-54, 96, 351-358`; check P1). Subroutines are indexed by slot (`mod.rs:967-973`).
* Disabled rules get no code and no instances (`mod.rs:957-960, 1000-1002`).

### 1.3 Rule instances and event dispatch

`instances()` (`mod.rs:987-1071`) creates, **in rule order, then player order**:

* `Ongoing - Global`: one instance (`mod.rs:1017`).
* `Ongoing - Each Player`: one instance per world player. With a team/slot/hero filter
  every player gets an instance and the filter is re-checked before the conditions on
  every check (`mod.rs:1040-1045`, `filter.rs:1-14`, check A22c: leaving the filter ends a
  running instance, `mod.rs:1094-1099`).
* Other player events (`Player Died`, `Took Damage`, ...): one instance per matching
  player, with a firing schedule:
  * default world: fires when `hash(event*7919 + k*104729 ^ seed ^ tick<<20) % period == 0`
    (`mod.rs:1134-1140`, `1028, 1050`); rare events (died, elimination, final blow,
    joined, left) use `rare_event_period` (`mod.rs:990-997, 1047-1049`).
  * `Player Died` in the default world fires only when the world killed the player that
    tick (`died`, `mod.rs:1051, 1186-1187`).
  * `Player Joined Match` fires once at tick 0 (`once`, `mod.rs:1052, 1188-1189`).
    Since 2026-12-07 (`s1-init-order`) the players present at the start join only
    after the global rules' first pass of tick 0 (`Sim::seat`): since `p2s/join-delay`
    the host joins `JOIN_DELAY_TICKS` (60) ticks after it and each further player one
    tick later (`Schedule::join`; `Join::SameTick` and `Join::NextTick` are options).
    A bot in a joining player's slot leaves first (`Sim::make_room`).
    Since 2026-12-07 (row 2j D4/D9) each player's join rules are scheduled
    before its other rules (`Sim::join_rules_first`).
  * `Player Left Match` instances are not created at all outside the scripted world
    (`mod.rs:1024-1027`).
  * If `event_period == 0`, non-death player events never fire (`mod.rs:1031-1037`).
  * Scripted world: the rule fires only on queued deliveries (`queued`,
    `mod.rs:1053-1062`, `script.rs:79-94, 226-233`).
* Subroutine "rules" have no instance; they run via `Call Subroutine` / `Start Rule`.
* Players created later (scripted bots) get instances appended at the end of the tick
  (`mod.rs:741-743`, `script.rs:462-500`).

### 1.4 How one tick runs (`run_ticks`, `mod.rs:700-753`)

1. Reset per-tick counters (`mod.rs:709-712`).
2. Scripted world: move queued events into this tick's delivery, at most one per
   (event, player) per tick (`mod.rs:713-715`, `script.rs:79-94`, checks T12/T17).
3. `world_deaths` (`mod.rs:1145-1170`): `died_now = death_pending` (action kills of last
   tick); respawn players whose timer expired (alive, health = max); start a
   `RESPAWN_TICKS = 125` (2 s) timer for dead players (`mod.rs:431, 1157`); random
   deaths when `death_period > 0`.
4. `step_chases` (`chase.rs:121-150`): every chased variable moves one tick
   **before any rule runs** (an unmeasured ordering choice, `chase.rs:10-11`).
5. In the first tick, every global instance first, with no player seated; then the
   players join (`Sim::seat`) and the player instances run. Later ticks: for each
   instance in creation order: `schedule(inst)` (`mod.rs:1079-1130`) or
   `schedule_event` (`mod.rs:1174-1220`), then run any `Start Rule` requests raised during
   that turn (`start_threads`, `mod.rs:1297-1305`).
6. Run the started-subroutine threads in order, each once, starting newly requested ones
   as they appear (`mod.rs:725-734`).
7. Record busiest-tick figures (`mod.rs:735-737`, `tick_peaks` `mod.rs:848-863`).
8. Add instances for players who joined (`mod.rs:741-743`).

`schedule` for an `Ongoing` instance (`mod.rs:1079-1130`):
* Conditions are evaluated **every tick for every instance** (`mod.rs:1093`, `conditions`
  `mod.rs:1307-1327`, all conditions ANDed with short-circuit via `.all()`).
* A thread waiting with `Abort When False` ends if the conditions are false
  (`mod.rs:1103-1105`); `Restart When True` restarts on a false-to-true edge
  (`mod.rs:1106`).
* No thread and conditions true and not latched: start a thread and latch
  (`mod.rs:1113-1118`). Latch clears only when no thread and conditions false
  (`mod.rs:1121-1123`): a rule re-runs only after its conditions go false then true.
* The (new or resumed) thread runs in the same call, in the instance's slot
  (`mod.rs:1124-1129`).

`schedule_event` (`mod.rs:1174-1220`): if the event fired and no thread is running,
the conditions are checked once and a thread starts; an already running thread **drops**
the event (check T13). A waiting thread is aborted only for `Abort When False`
(`mod.rs:1211`); **`Restart When True` is not handled for player-event rules**.

### 1.5 Threads, waits, loops, abort, skip, subroutines (`exec.rs`)

* `Thread` = stack of `(action list, pc)` frames (`exec.rs:233-267`), `wake` tick, `wait`
  kind (`exec.rs:219-230`), `prev_cond`, event data.
* `run_actions` (`exec.rs:338-409`) runs until a wait, end, or stop. Each executed entry
  (including `If`/`End`/loop heads) is one counted action (`exec.rs:365`,
  `mod.rs:1401-1412`).
* `Wait(t, behaviour)`: `wait_ticks = max(1, ceil(t/0.016 - 1e-6))` (`exec.rs:825-832`); so
  `Wait(0)` = 1 tick. Behaviour enum variant 1 = Abort When False, 2 = Restart When True
  (`exec.rs:552-561`).
* `Wait Until(cond, timeout)`: if cond false, the thread polls the condition at the start
  of its slot each tick until true or the deadline (`exec.rs:562-572`,
  `mod.rs:1281-1294`).
* `Abort`, `Abort If`, `Abort If Condition Is False/True` pop the current frame: in a
  subroutine it returns to the caller (check Q3, `exec.rs:402-406, 573-590`). Started
  subroutine threads have no rule, so their "condition" is always true (`exec.rs:423-425`).
* `Loop`, `Loop If`, `Loop If Condition Is ...`: restart the **current frame's** action
  list (so `Loop` in a subroutine restarts the subroutine, `exec.rs:396-401, 591-608`).
* `Skip`/`Skip If`: jump `n` entries; past the end ends the list (`exec.rs:609-618`).
* `If`/`Else If`/`Else`/`End`/`While`/`For`/`Break`/`Continue`: flattened jumps
  (`exec.rs:427-542`). `For` re-evaluates stop and step every iteration; step 0 counts up
  forever (check F1, `exec.rs:525-542`).
* `Call Subroutine`: push frame; depth cap `MAX_CALL_DEPTH = 10,000` (game measured
  >= 1,001, check C6) -> `Stop::CallDepth` (`exec.rs:278-281, 378-387`).
* `Start Rule(sub, behaviour)`: queued (`exec.rs:619-633`); variant 1 = do nothing if
  running, else restart (`exec.rs:630`, `mod.rs:1297-1305`). Keyed by (sub, event player).
* Variables: `assign` (`exec.rs:712-780`) handles Set/Modify Global/Player Variable
  (at index); player targets may be arrays; negative index ignored; growing an array pads
  with 0. `modify` maps the Operation enum variants 0..10 to Add..Max, Append, Remove By
  Value, Remove By Index (`exec.rs:782-813`).
* Stored arrays are cut to the first **1,000** elements (`ARRAY_LIMIT`, `mod.rs:232-243`,
  check L4; which elements the game keeps is unmeasured). Arrays > 65,536 stop the run
  (`MAX_ARRAY_LEN`, `mod.rs:228-230, 1456-1462`).

### 1.6 Action cap and stop reasons

* `max_actions_per_tick` default **50,000** executed action-list entries per tick
  (`mod.rs:76-78, 114`); exceeded -> `Stop::ActionLimit` and the run ends
  (`mod.rs:1401-1412`). This is the simulator's stand-in for the game's
  "too much Workshop work in one frame" crash; the real threshold (and the fact that
  the game measures server load, not an action count) is not modelled. Robustness tests
  use 5,000 (`crates/overrust-compiler/tests/robustness.rs:178`).
* `Stop` (`mod.rs:214-226`): `ActionLimit`, `CallDepth`, `ResourceLimit` (sim memory:
  array > 65,536, or > `MAX_EFFECTS = 2^20` effects, `mod.rs:245-246`, `exec.rs:650-653`),
  `Halted` (debugger).

### 1.7 Value representation and numbers (`value.rs`)

* `enum Value { Null, Num(f64), Bool, Vector([f64;3]), Str(Rc<str>), Player(u8),
  Enum(EnumId,u16), Array(Rc<Vec<Value>>), Opaque(u64) }` (`value.rs:15-29`).
* Numbers are stored as **f64 rounded to f32 on construction** (`Value::num`,
  `Value::vector`, `f32_num`: `value.rs:38-44, 193-196`, check I2). NaN, infinity and -0
  become 0. Arithmetic is done in f64 then rounded (`eval.rs:381-399, 498-509`), so f32
  double-rounding and f32 trig are not reproduced bit-for-bit.
* Division/modulo by 0 = 0 (A5); any power of a negative base = 0, `0^-x` = 0 (A17)
  (`eval.rs:386-395`). Modulo is truncated (I1). `Round To Integer` uses Up/Down/To Nearest
  with halves away from zero (X8) (`eval.rs:605-613`). `sqrt` clamps negatives to 0
  (`eval.rs:198`, I3).
* Coercions (`value.rs:51-90`): null=0; bool=0/1; vector -> x; string -> 0;
  **Player p -> p+1** (unverified); enum -> variant index; array -> first element;
  Opaque h -> `h % 1000`. Truthiness: Opaque -> `h & 1`. `items()`: null and the number 0
  are the empty array ("unverified in game", `value.rs:79-82`).
* `==` (`loose_eq`, `value.rs:101-118`): bool vs number compares truthiness (A11); numbers
  compare **exactly** (the game has a tolerance, A16: `1 + 0.00001 == 1` is True,
  `docs/STATUS.md:545`).
* `same` (run comparison, `value.rs:124-156`): whole numbers exact, others within
  4 f32 epsilons relative; vectors within `1e-5 * scale`.
* Text display: integers without decimals, others two decimals (A8, I4)
  (`value.rs:201-207`); null shows as 0 in text (Q4, `eval.rs:425`).

### 1.8 Players, heroes, positions, health (`SimPlayer`, `mod.rs:54-68`; `world.rs`)

* `SimPlayer { slot, team (1|2), hero (Hero enum variant), alive, health, max_health,
  position }`. Indexed by `u8`, at most 255 (`mod.rs:898`).
* No facing, velocity, ultimate charge, abilities, ammo, statuses, armour/shields,
  stats, or per-hero health. Every hero has 200 HP (`mod.rs:102`, `scenario.rs:137`,
  `world.rs:67` `BASE_MAX_HEALTH`).
* World actions (`world.rs:28-48` table, `world.rs:75-144` apply):
  * `Damage(p, by, amount)`: health -= max(amount,0), floored at 0; 0 kills; death
    pending -> `Player Died` next tick (`world.rs:96-104`).
  * `Heal`: health += amount, capped at max, only if alive (`world.rs:105-107`).
  * `Kill`: dead, health 0 (`world.rs:108-114`).
  * `Resurrect`, `Respawn`: alive, full health (`world.rs:115-118`), regardless of
    previous state; the pending respawn timer is not cleared.
  * `Teleport`: only when the destination is a `Vector` (`world.rs:119-123`); a player
    destination is ignored.
  * `Set Max Health(p, pct)`: max = 200 * pct / 100, health clamped (`world.rs:124-128`).
* Values reading the world: `Position Of`, `Health`, `Max Health`, `Normalized Health`,
  `Is Alive`, `Is Dead`, `Team Of`, `Slot Of`, `Hero Of`, `All Players`, `All Living/Dead
  Players`, `Number Of ...`, `Players In Slot`, `Players On Hero`, `Number Of Heroes`
  (`eval.rs:846-958`). A player used as a vector is its position (`eval.rs:478-494`).
* `Is On Objective` and the three objective player lists: a pseudo-random bit per
  (player, tick), consistent across the four values (`eval.rs:981-995`, A26).

### 1.9 Movement, damage, healing, deaths, respawns

* **Movement: none.** Position changes only through `Teleport` (vector argument) and
  bot creation. All of `Apply Impulse`, `Set Move Speed`, `Set Gravity`, throttles,
  `Start Forcing Player Position`, `Start Accelerating`, `Attach Players`, facing actions
  are effect-only.
* **Damage/healing:** the action amount applied raw (no damage/healing modifications, no
  `Set Damage Dealt/Received`, no armour/shield/health pools, no statuses like
  Invincible/Phased Out, no DoT/HoT ticks).
* **Deaths:** default world: random per `death_period` (`mod.rs:1160-1168`) plus deaths
  actions cause; scripted world: only deaths actions cause (`script.rs:258-264`).
* **Respawn:** always after 125 ticks (`mod.rs:429-431, 1150-1158`), position unchanged;
  `Disable Built-In Game Mode Respawning` and `Set Respawn Max Time` are effect-only.
* **Scripted events** (`script.rs`): `Damage`/`Heal` with a source fire
  Took/Dealt Damage, Received/Dealt Healing with the actually dealt amount
  (`script.rs:239-253`; no source -> no event, A1); death fires `Player Died` (Attacker =
  killer or victim itself, T5) plus Final Blow and Elimination for another killer
  (`script.rs:258-264`). Events are delivered next tick (T12). Bots: create/destroy
  (`script.rs:285-317, 402-458`) with slots 0..11 (`MAX_SLOT`, `script.rs:98`), team 0 ->
  smaller team. Buttons: Start/Stop Holding (Press is a no-op, T9, `script.rs:318-331`).
  `Start Forcing Player To Be Hero` sets hero; `Move Player To Team` moves team/slot
  only (no respawn etc., `script.rs:372-398`). Scores (`script.rs:345-368`) always apply
  (game ignores them in Skirmish, T14). `Host Player` = first non-bot; `Is In Spawn
  Room` = false (`script.rs:526-530`).
* Default (non-scripted) world: `Attacker`/`Victim`/`Healer`/`Healee` are the event
  player in their own event, null outside events they belong to, else an oracle player
  (`eval.rs:561-570`); `Event Damage`, `Event Healing`, `Event Was Critical Hit` ... are
  oracles inside their events (numbers uniform in [-100, 100], so negative damage is
  possible) and typed zero elsewhere (`eval.rs:571-581`).

### 1.10 Re-evaluating actions

* **Chase** (`chase.rs`): real per-tick model. At rate: moves `rate*0.016` per tick
  towards the destination (straight line for vectors); over time: linear from the start
  value to reach the destination when the duration ends. Reevaluation variant 1 (`None`)
  evaluates destination and speed once; otherwise every tick (`exec.rs:695-699`,
  `chase.rs:91-101, 121-150`). A new chase replaces the old on the same variable
  (`chase.rs:91-93`). Chases step before rules (`mod.rs:717`). The chase action is also
  recorded as an effect.
* **Wait Until**: polled each tick (1.5 above).
* **HUD/effects/in-world texts/icons/beams/progress bars (`Create *` with a
  re-evaluation option): NOT re-evaluated over time.** Arguments are evaluated once at
  creation and recorded as an effect. For comparison only, the effect carries
  `seen = (param, mask)`: the parts of the option that can change (option parts minus
  parts whose argument expressions are constant per `CONST`/`CTX` catalog tags)
  (`reeval.rs:1-19, 46-113, 160-199`; `exec.rs:654-657`; `mod.rs:155-176`). Two creations
  compare on that mask, not on the option literal. What a player sees at tick t after
  creation is never computed.
* `Evaluate Once`, `Update Every Frame` return their argument (`eval.rs:238-239`).
* `Start *` actions (Start Facing, Start Forcing Throttle, Start Damage Modification,
  Start Damage Over Time, Start Heal Over Time, Start Accelerating, Start Camera, ...):
  recorded as effects only; the modification/DoT/HoT/assist ones also bump a handle
  counter (1.11). No per-tick effect on the world.
* **No-churn dedupe** (`churn.rs:28-37, 64-66`): an immediate identical repeat of 8
  idempotent `Start *` actions in the same tick, with nothing in between, is not recorded
  (A24, promo-o7). `Start Accelerating` and `Set Status` are permanently excluded
  (`churn.rs:39-43`) because the game stacks them.

### 1.11 Entities and their limits (`entities.rs`, `eval.rs:28-69, 591-598`)

* Handles: 8 handle kinds (`Last Created Entity`, `Last Text ID`, `Last Damage/Healing
  Modification ID`, `Last Heal/Damage Over Time ID`, `Last Created Health Pool`, `Last
  Assist ID`) (`eval.rs:28-62`). Each creation bumps a counter; reading gives
  `Opaque(hash(kind, n))`, or 0 before the first creation (`eval.rs:591-598`).
  `Last Created Entity` is bumped by effects, beams, icons, all three projectile actions
  and `Create Dummy Bot` (whether projectiles set it is unmeasured, `eval.rs:26-27`).
* Live sets (`KINDS`, `entities.rs:48-157`): HUD text, in-world text, progress bar HUD,
  progress bar in-world (all count as Text), effect + beam effect, icon (Entity), damage
  modification, healing modification, health pool, assist. Destroy one removes the given
  `Opaque` handle; destroy-all clears the kind (`entities.rs:259-267`).
* Limits: **only texts are capped: 128 across all text kinds** (`TEXT_LIMIT`,
  `entities.rs:46`; check L1). Over the cap a creation makes nothing and leaves `Last
  Text ID` unchanged (`entities.rs:246-253`). Effects, icons, beams, modifications have
  `limit: None`.
* Not tracked: DoT/HoT (have a duration, skipped entirely, so their `Stop` actions do
  nothing: `entities.rs:122-137, 189-191`), projectiles, dummy bots (except in the
  scripted world as players). No expiry of timed things. Entities made for a player who
  leaves stay (L6).
* Counts answered from the live sets: `Text Count`, `Entity Count`, `Damage Modification
  Count`, `Healing Modification Count` (`eval.rs:369-376, 953-954`). `Entity Exists`,
  `Damage Over Time Count`, `Heal Over Time Count`, `Assist Count` are oracles.

### 1.12 Condition evaluation

* Behaviour: every instance's full condition list every tick (`mod.rs:1093, 1307-1327`),
  for ongoing rules; for player-event rules at firing and during `Abort When False`
  waits.
* Accounting only: the "on change" model (`onchange.rs:1-21`, `work.rs:143-155`)
  decides which checks the game would have made if it re-evaluated only on input change
  (variable writes, event-driven state, volatile values). Every oracle value that is not
  `CONST`/`CTX` is "volatile" (`onchange.rs:52-88`). It never changes behaviour
  (`tests/accounting_neutral.rs`). Which model the game uses is open (A18-A20).
* Profiling evaluates every condition (later ones "quietly", RNG restored) to get
  per-condition statistics and true/false patterns (`mod.rs:1348-1391`).

### 1.13 Work and cost (`work.rs`, `prices.rs`, `mod.rs:248-313, 1401-1438`)

* Generic classes: `action` (every executed entry), `value` (every `eval` call,
  literals and variable refs included), `condition_check`, `condition_value`
  (`work.rs:21-56`).
* Surcharge classes: `custom_string` (`eval.rs:935`), `call_subroutine`, `start_rule`,
  `entity_create`, `entity_destroy` (`work.rs:178-225`), `raycast`, `nearest_walkable`
  (oracle values, `work.rs:228-243`), `array_element` (per element visited/compared,
  `eval.rs:700-707, 736, 797`; `exec.rs:800`).
* Totals, busiest-tick peaks per class, per-rule work (subroutine work charged to the
  calling rule, `exec.rs:359-360`).
* Prices: a TOML subset written by `verify/load/decode.py` from in-game sessions; load =
  sum(rate/1000 * price), interval = sums of lows/highs (`prices.rs:1-99`). No prices
  file -> no load estimate.

### 1.14 Comparison and differential use (`compare.rs`, `mod.rs:123-212`)

* `Effect { tick, action, args, at, seen }` (`mod.rs:123-135`). `Effect::same` compares
  tick, action, and each argument with parameter-type-aware leniency: numbers vs bools
  vs null for number/bool params, player vs one-element list for player params, hidden
  outline colour ignored (`mod.rs:145-212`).
* `difference` (`compare.rs:35-122`): first differing effect; same-tick
  `ActionLimit`/`CallDepth` cut both runs at that tick (`compare.rs:39-47`); then stop
  reasons; then final named globals/player variables (null == 0, compiler temporaries
  `_hoist`/`_tmp`/`_outline` skipped, `compare.rs:24-32, 125-130`).
* `compare` runs both programs in each scenario (`compare.rs:134-147`).

---

## 2. Gap list

Legend: **O** oracle (hash stand-in), **C** fixed constant standing for game data,
**A** approximation/assumption, **N** not modelled (effect only / ignored),
**U** behaviour explicitly unmeasured/unverified in a comment, **B** probable bug.

### 2.1 Every approximation / fallback / constant in the sim source

| # | Kind | Where | What |
|---|---|---|---|
| 1 | O | `eval.rs:349, 514-520` | Every catalog value without an entry in `ops()` is `Op::Oracle`: 114 values (list in 2.3). |
| 2 | O | `eval.rs:1012-1054` | Oracle shape: Number uniform in [-100, 100] step 0.1; Bool 50/50; Vector 3 such numbers; Player uniform; Players/Array<Player> a random subset; enums uniform over variants; String `"<hhhh>"`; any other array or handle type `Opaque`. |
| 3 | O/A | `eval.rs:1016-1017` | Oracle hashes the **tick** and event player: even values tagged `const` (e.g. `angle_difference`, `direction_from_angles`, `all_heroes`) change every tick and per event player. `onchange.rs:55` treats them as stable for accounting, the evaluator does not. |
| 4 | O | `eval.rs:1030-1036` | Array-returning oracles that are not player lists (e.g. `all_heroes`, `allowed_heroes`, `spawn_points`) return a single `Opaque`, so `Count Of` sees 1 element. |
| 5 | O | `eval.rs:521-528`, `script.rs:175-182` | `Is Button Held`, `Score Of`, `Team Score`, `Is Dummy Bot`, `Host Player`, `Is In Spawn Room` are oracles outside the scripted world. |
| 6 | O | `eval.rs:561-570` | `Attacker`/`Victim`/`Healer`/`Healee` (default world): oracle player for the "other" role of an event (e.g. `Attacker` in `Player Took Damage`). |
| 7 | O | `eval.rs:571-581` | `Event Damage`, `Event Healing`, `Event Was Critical Hit/Health Pack/Environment`, `Event Ability`, `Event Direction` (default world): oracles inside their events, typed zero/false/null elsewhere. |
| 8 | C/O | `eval.rs:543-560` | Scripted world: `Event Was Critical Hit/Health Pack/Environment` always False; `Event Ability`, `Event Direction` still oracles. |
| 9 | O | `eval.rs:582-588`, `strings.rs:1-14, 63-119` | String functions compute only on known texts; anything else (game strings, oracle values) returns an oracle. |
| 10 | C | `eval.rs:315-316` | `Has Spawned` and `Is Game In Progress` are always True (no setup / assemble / between-rounds phases, freshly-joined bots counted as spawned). |
| 11 | C | `eval.rs:343-347, 590` | Workshop settings always return their default (argument 2). |
| 12 | A | `eval.rs:981-995` | `Is On Objective` & 3 objective player values: per-player per-tick coin flip (no map). |
| 13 | A | `eval.rs:963-979` | `Custom Color`: only White/Black/Yellow at alpha 255 become named colours; others an `Opaque` hash. |
| 14 | A | `eval.rs:952` | `Total Time Elapsed` = tick * 0.016 from simulation start (no pre-match time). |
| 15 | A | `eval.rs:415-437` | `Custom String`/`String` formatting: no 128-character truncation (A15 passed: the game keeps 128); `{0}`..`{2}` only. |
| 16 | A | `eval.rs:813-816` | `Sorted Array` uses a stable `total_cmp` sort on `to_num` of the rank; game stability/tie order unmeasured. |
| 17 | A | `eval.rs:619-629` | `Random Integer`: inclusive range after ceil/floor of bounds; distribution and bounds handling are sim choices (seeded xorshift, `mod.rs:1440-1446`). |
| 18 | A | `eval.rs:924-933` | `Global Var`/`Player Var` value with a non-literal variable argument returns 0. |
| 19 | A/U | `value.rs:58` | A player converts to the number index+1. |
| 20 | A/U | `value.rs:61, 75` | Opaque converts to `h % 1000` and is truthy on `h & 1`. |
| 21 | A/U | `value.rs:79-90` | `items()`: the number 0 is the empty array ("unverified in game"). |
| 22 | A | `value.rs:101-118` | `==` compares numbers exactly; game has a tolerance (A16; size measured by X9, not yet used). Arrays vs number compare first element. |
| 23 | A | `value.rs:38-44`, `eval.rs:381-399` | f64 compute then f32 round (double rounding; trig/pow/sqrt in f64). |
| 24 | C | `mod.rs:52` | `TICK = 0.016` (62.5 Hz) everywhere: waits, chases, total time. |
| 25 | C/A | `exec.rs:825-832` | A wait lasts `max(1, ceil(secs/0.016))` ticks; `Wait(0)` = one tick. |
| 26 | C | `mod.rs:114` | 50,000 actions per tick before `ActionLimit` (sim constant, game threshold unmeasured; game criterion is load, not count). |
| 27 | C | `exec.rs:278-281` | Call depth 10,000 (game >= 1,001, C6). |
| 28 | C/U | `mod.rs:232-243` | Arrays keep the first 1,000 elements ("which ones the game keeps past that is not measured"). |
| 29 | C | `mod.rs:228-230, 245-246` | Sim memory bounds 65,536 array elements, 2^20 effects (`ResourceLimit`): not game behaviour. |
| 30 | C | `mod.rs:429-431` | Respawn after 125 ticks (2 s) always ("depends on the mode and settings and is not modelled further"). |
| 31 | B | `world.rs:115-118` vs `mod.rs:1150-1158` | `Resurrect`/`Respawn` do not clear `respawn_at`; the earlier timer later resets health to max even if the player took damage after being resurrected. |
| 32 | A | `world.rs:115-118` | Resurrect/Respawn on a living player resets health to max. |
| 33 | C | `mod.rs:102`, `scenario.rs:137-138`, `world.rs:67` | 200 max health for every hero. |
| 34 | A | `world.rs:124-128` | `Set Max Health` percent of a fixed 200; current health clamped only (no proportional scaling). |
| 35 | N | `world.rs:119-123` | `Teleport` to a player (not a vector) does nothing. |
| 36 | N | `world.rs:1-12` | Armour, damage modifiers, statuses, movement "not modelled; values that depend on it stay oracles". |
| 37 | N | `world.rs:28-48` | `Set Player Health` is not in the world table: health ignores it. |
| 38 | C | `scenario.rs:124, 136` | Players spread over hero variants 0..11 (`HEROES = 12`). |
| 39 | C | `mod.rs:104-108`, `scenario.rs:140-144` | Fixed spawn positions, all y = 0. |
| 40 | A | `mod.rs:1134-1140, 1028, 1050` | Player events fire on a hash schedule with per-scenario periods; deaths independent from damage events in the default world. |
| 41 | A | `mod.rs:1024-1027` | `Player Left Match` never fires outside the scripted world; nobody leaves. |
| 42 | A | `mod.rs:1031-1037` | With `event_period = 0`, `Player Joined Match` etc. never fire (only deaths). |
| 43 | A | `mod.rs:1052, 1188-1189` | `Player Joined Match` fires exactly once per player at tick 0. |
| 44 | A | `mod.rs:999-1069, 718-734` | Rule execution order: rule-major, then player index; started-subroutine threads after the requesting instance; game order between global/player rules and across players unmeasured. |
| 45 | U | `chase.rs:10-11`, `mod.rs:717` | Chases update before rules each tick ("not measured"). |
| 46 | N | `mod.rs:1209-1216` | Player-event threads: `Restart When True` waits are never restarted. |
| 47 | A | `exec.rs:396-401` | `Loop` in a subroutine restarts the subroutine's list (not the rule's). |
| 48 | A | `exec.rs:423-425` | `Abort/Loop If Condition Is ...` inside a `Start Rule` thread treat the condition as true. |
| 49 | U | `eval.rs:23-27` | Whether projectile actions set `Last Created Entity` is unmeasured (counted). |
| 50 | U/A | `entities.rs:6-13` | What `Text Count`/`Entity Count` count is "partly unmeasured" (L2, L3); player-leave keeps entities (L6). |
| 51 | C | `entities.rs:46, 48-157` | Only texts capped (128 combined); effects/icons/beams/modifications unlimited. |
| 52 | N | `entities.rs:122-137, 189-191` | DoT/HoT not tracked; their stop actions do nothing; no durations/expiry for anything. |
| 53 | O | values | `Entity Exists`, `Damage Over Time Count`, `Heal Over Time Count`, `Assist Count` are oracles although the sim could answer them. |
| 54 | N | `reeval.rs:1-19`, `exec.rs:654-657` | HUD/effect re-evaluation is not simulated over time; only a comparison mask. Visibility (`Visible To`), per-player view, sort order, colours over time are never computed. |
| 55 | A | `reeval.rs:15-19, 160-172` | A part is "constant" if all its argument expressions are literals or `const`, non-`ctx` values; a `Position` part conservatively covers scale too. |
| 56 | A | `churn.rs:28-37, 64-66` | Immediate identical repeats of 8 `Start *` actions are dropped from the effect list (A24/promo-o7 measured). |
| 57 | A | `mod.rs:157-166` | A hidden outline's colour is not compared. |
| 58 | A | `mod.rs:185-212` | Action argument equivalences (bool vs number, null vs 0, player vs [player]). |
| 59 | A | `filter.rs:1-14` | Event filters: `Ongoing - Each Player` re-checked every tick; other events keep players matching at start/join. |
| 60 | A/C | `script.rs:97-98, 400-451` | Bots: slots 0..11, team 0 -> smaller team, 255 players max, position from argument or origin, 200 HP. |
| 61 | N | `script.rs:372-375` | `Move Player To Team`: no respawn or other side effects ("not modelled"). |
| 62 | A | `script.rs:345-368` | Score actions always apply (game mode dependent, T14). |
| 63 | C | `script.rs:526-530` | `Host Player` = first non-bot; `Is In Spawn Room` = false. |
| 64 | A | `script.rs:79-94` | One delivery per (event, player) per tick; later ones queued (T17 verified). |
| 65 | A | `work.rs:143-155`, `onchange.rs` | On-change condition model "unverified"; accounting only. |
| 66 | A | `onchange.rs:52-88` | Volatility classification (every non-const oracle volatile; `Is Button Held` volatile; bot/host event-driven). |
| 67 | N | `exec.rs:834-847` | Inspector recording switches ignored (not effects). |
| 68 | A | `eval.rs:861-862` | `Is Dead` = `Not(Is Alive)` for every value including null (A9 verified). (Comment sits above `Health`, misplaced.) |
| 69 | A | `eval.rs:880-883, 884-891` | `Team Of` non-player -> null; `Opposite Team Of(All Teams)` = All Teams. |
| 70 | A | `eval.rs:895-908` | `Players In Slot` returns an array for All Teams, a single player (or null) for one team. |

`grep` notes: no `TODO`, `FIXME`, `todo!`, `unimplemented!`, or `unreachable!` in the sim.
`panic!` and `expect` occur only in tests and catalog-integrity asserts
(`eval.rs:363`, `reeval.rs:212, 217`). The sim never refuses a construct: an
unknown value becomes an oracle, an unknown action becomes a recorded effect.

### 2.2 Value coverage

266 catalog values. 152 have a dedicated `Op` (`eval.rs:190-379`); 114 are pure oracles.

| Catalog section | Modelled / total |
|---|---|
| Math | 28 / 28 |
| Logic and literals | 10 / 10 |
| Arrays | 18 / 18 |
| Variables | 2 / 2 |
| Event context | 7 / 7 (oracle-valued in the default world; see 2.1 #7-8) |
| Workshop settings | 5 / 5 (defaults only) |
| Strings | 9 / 13 |
| Constant wrappers | 7 / 11 |
| Players: selection | 18 / 21 |
| Created-object handles and counts | 12 / 16 |
| Vectors and geometry | 17 / 37 |
| Players: state | 14 / 54 |
| Match / game state | 4 / 19 |
| Player position / motion | 1 / 12 |
| Objectives | 0 / 13 |
| **Total** | **152 / 266** |

Quality tiers within the 152:
* Exact pure computation (~105): math, logic, arrays, vectors, variables, string
  functions on known texts, wrappers, `Custom String`, `String`.
* Read from the world model (~20): position, health x3, alive/dead, team, slot, hero,
  player lists and counts, handles, the four counts.
* Context-dependent fallback to oracle or constant (~27): 6 scripted-only queries, 4
  roles, 7 event values, 5 string functions (unknown text), 4 objective values
  (pseudo-random), `has_spawned`, `is_game_in_progress` (constant True), 5 settings
  (defaults), `custom_color` (partial). (These overlap the categories above.)

### 2.3 Unhandled values (pure oracles), by theme

**Player state (25)**: `is_on_ground`, `is_in_air`, `is_on_wall`, `is_standing`,
`is_crouching`, `is_jumping`, `is_moving`, `is_meleeing`, `is_reloading`,
`is_firing_primary`, `is_firing_secondary`, `is_communicating`, `is_communicating_any`,
`is_communicating_any_emote`, `is_communicating_any_spray`,
`is_communicating_any_voice_line`, `is_portrait_on_fire`, `has_status`,
`health_of_type`, `max_health_of_type`, `number_of_deaths`, `number_of_eliminations`,
`number_of_final_blows`, `player_stat`, `player_hero_stat`.

**Hero / abilities / weapons (19)**: `is_using_ability_1`, `is_using_ability_2`,
`is_using_ultimate`, `is_in_alternate_form`, `is_hero_being_played`, `is_duplicating`,
`hero_being_duplicated`, `ultimate_charge_percent`, `ability_cooldown`,
`ability_charge`, `ability_resource`, `ammo`, `max_ammo`, `weapon`, `allowed_heroes`,
`all_heroes`, `all_tank_heroes`, `all_damage_heroes`, `all_support_heroes`.

**Movement / physics / facing (11)**: `eye_position`, `facing_direction_of`,
`horizontal_facing_angle_of`, `vertical_facing_angle_of`, `throttle_of`, `velocity_of`,
`speed_of`, `speed_of_in_direction`, `horizontal_speed_of`, `vertical_speed_of`,
`altitude_of`.

**Geometry, pure math that could be computed exactly (5, all `const`)**:
`direction_from_angles`, `angle_between_vectors`, `angle_difference`,
`horizontal_angle_from_direction`, `vertical_angle_from_direction`.

**Geometry needing facing (4)**: `horizontal_angle_towards`, `vertical_angle_towards`,
`world_vector_of`, `local_vector_of`.

**Geometry needing positions only, computable from the world (3)**:
`closest_player_to`, `farthest_player_from`, `players_within_radius`.

**Map / line of sight / view (8)**: `nearest_walkable_position`,
`ray_cast_hit_position`, `ray_cast_hit_normal`, `ray_cast_hit_player`,
`is_in_line_of_sight`, `players_in_view_angle`, `is_in_view_angle`,
`player_closest_to_reticle`.

**Game mode / match (15)**: `current_map`, `current_game_mode`, `is_in_setup`,
`is_assembling_heroes`, `is_waiting_for_players`, `is_match_complete`,
`is_between_rounds`, `match_round`, `match_time`, `is_team_on_offense`,
`is_team_on_defense`, `spawn_points`, `server_load`, `server_load_average`,
`server_load_peak`.

**Objectives (13)**: `is_control_mode_point_locked`, `control_mode_scoring_team`,
`control_mode_scoring_percentage`, `objective_index`, `objective_position`,
`is_objective_complete`, `payload_position`, `payload_progress_percentage`,
`point_capture_percentage`, `flag_position`, `is_flag_at_base`,
`is_flag_being_carried`, `is_ctf_mode_in_sudden_death`, plus `player_carrying_flag`.

**Players / lobby (2)**: `local_player`, `number_of_slots`.

**Strings (4)**: `input_binding_string`, `hero_icon_string`, `ability_icon_string`,
`icon_string`.

**Entities (4)**: `entity_exists`, `damage_over_time_count`, `heal_over_time_count`,
`assist_count`.

### 2.4 Action coverage

226 catalog actions (`catalog/actions.def`). Classification (`actions_class.tsv`):

| How handled | Count | Where |
|---|---|---|
| Control flow, fully interpreted | 23 | `exec.rs:427-633`, flatten `exec.rs:57-215` |
| Variables incl. chase, fully interpreted | 14 | `exec.rs:673-813`, `chase.rs` |
| World state (health/alive/position) | 7 | `world.rs:28-48` |
| Entity/handle bookkeeping | 40 (36 with an effect on state; 4 DoT/HoT stops do nothing) | `entities.rs`, `eval.rs:28-62` |
| Scripted world only (else effect-only) | 12 | `script.rs:116-141` |
| Effect-only, deduped when repeated (no-churn) | 8 | `churn.rs:28-37` |
| Ignored entirely | 2 (inspector recording) | `exec.rs:834-847` |
| Effect-only (recorded with arguments, no state change) | 120 | `exec.rs:640-669` |

So **92 actions change sim state (80 outside the scripted world), 132 only record an
effect, 2 are ignored.**

Effect-only actions by theme (the gap list for actions):

* **Damage / health / status (11)**: `set_player_health`, `set_status`, `clear_status`,
  `set_environment_credit_player`, `set_damage_dealt`, `set_damage_received`,
  `set_healing_dealt`, `set_healing_received`, `set_knockback_dealt`,
  `set_knockback_received`, `set_invisible`; plus DoT/HoT/damage-mod/heal-mod/health-pool
  starts that only bump handles (no damage, heal, modifier or extra health applied).
* **Movement / physics / camera (33 of 34; 5 marked * get no-churn dedupe)**: `apply_impulse`,
  `set_move_speed`, `set_gravity`, `set_jump_vertical_speed`, `set_aim_speed`,
  `set_projectile_speed`, `set_projectile_gravity`, `set_facing`, `start_facing`*,
  `stop_facing`, `start_accelerating`, `stop_accelerating`,
  `start_forcing_player_position`*, `stop_forcing_player_position`,
  `start_throttle_in_direction`, `stop_throttle_in_direction`, `start_forcing_throttle`*,
  `stop_forcing_throttle`, `start_transforming_throttle`, `stop_transforming_throttle`,
  `start_camera`, `stop_camera`, `attach_players`, `detach_players`,
  `start_scaling_player`*, `stop_scaling_player`, `start_scaling_barriers`*,
  `stop_scaling_barriers`, `set_slow_motion`, `disable/enable_movement_collision_with_environment`,
  `disable/enable_movement_collision_with_players` (* = no-churn dedupe).
* **Buttons / abilities / weapons (19)**: `allow_button`, `disallow_button`,
  `cancel_primary_action`, `set_ability_cooldown`, `set_ability_charge`,
  `set_ability_resource`, `set_ability_1_enabled`, `set_ability_2_enabled`,
  `set_primary_fire_enabled`, `set_secondary_fire_enabled`,
  `set_ultimate_ability_enabled`, `set_melee_enabled`, `set_jump_enabled`,
  `set_crouch_enabled`, `set_reload_enabled`, `set_ultimate_charge`, `set_ammo`,
  `set_max_ammo`, `set_weapon`; and `press_button` / `start/stop_holding_button` outside
  the scripted world.
* **Heroes / players / bots / teams (14 effect-only + 3 no-churn + 5 scripted-only)**:
  `start_forcing_dummy_bot_name`*, `stop_forcing_dummy_bot_name`, `preload_hero`,
  `stop_forcing_player_to_be_hero`, `set_player_allowed_heroes`,
  `reset_player_hero_availability`, `remove_player`, `set_respawn_max_time`,
  `start_forcing_spawn_room`*, `stop_forcing_spawn_room`,
  `start_forcing_player_outlines`*, `stop_forcing_player_outlines`,
  `start/stop_modifying_hero_voice_lines`, `stop_modifying_voice_lines`,
  `disable/enable_nameplates`; scripted-only outside `overrust test`: `create_dummy_bot`
  (only bumps `Last Created Entity`), `destroy_dummy_bot`, `destroy_all_dummy_bots`,
  `start_forcing_player_to_be_hero`, `move_player_to_team`.
* **Game mode / match / scoring (22 + 4 scripted-only)**: all `disable/enable_built_in_game_mode_*`
  (announcer, completion, music, respawning, scoring), `declare_match_draw`,
  `declare_player_victory`, `declare_round_draw`, `declare_round_victory`,
  `declare_team_victory`, `go_to_assemble_heroes`, `start_game_mode`, `restart_match`,
  `return_to_lobby`, `pause_match_time`, `unpause_match_time`, `set_match_time`; score
  actions only in the scripted world.
* **Per-player UI / chat toggles (20)**: all `disable/enable_*` HUD, kill feed, messages,
  scoreboard, chat, spectate.
* **HUD / text / messages (6)**: `big_message`, `small_message`, `set_objective_description`,
  `log_to_inspector`, `communicate` (and texts are recorded once, not shown over time).
* **Effects (1 + 3)**: `play_effect`; projectiles only bump `Last Created Entity`
  (no projectile flight, no hits).

---

## 3. Uncertainty representation and comparison against the game

### 3.1 How uncertainty is represented today

* **No uncertainty type.** `Value` has no "unknown"/"approximate" variant
  (`value.rs:15-29`). `Opaque(u64)` is the closest thing, but it is a concrete,
  comparable, convertible value (`to_num = h % 1000`, truthy on the low bit) produced by
  the oracle for non-scalar types and by handles; scalar oracle results are ordinary
  `Num`/`Bool`/`Vector`/`Player`/`Enum`/`Str`.
* **No provenance or warning at run time.** `Outcome` (`mod.rs:315-329`) has effects,
  final variables, stop reason, cost; it records nothing about which oracle values or
  effect-only actions were reached. Nothing outside the sim reads oracle use (only
  comments: `analysis/facts.rs:13`, `overrust-cli/tests/load_harness.rs:7`).
* **Static knowledge exists but is not surfaced.** Whether a value is modelled is a
  static fact (`eval::ops()[id] == Op::Oracle`), and `onchange.rs:52-88` already
  classifies oracle values as volatile for accounting; `work.rs:228-243` prices four
  oracle values. A per-run "oracle reads" counter would be a small change.
* **Stop reasons** distinguish game-like limits (`ActionLimit`, `CallDepth`) from sim
  memory bounds (`ResourceLimit`) (`mod.rs:214-226`).
* **Comment discipline is the uncertainty record.** Assumptions are tagged in comments
  with check IDs (A1..A27, C1..C6, L1..L6, T1..T17, P1, F1, Q1..Q5, I1..I9, X1..X9) that map
  to `verify/*.ovr` rows; open ones say "unmeasured"/"unverified". `docs/testing.md:165-192`
  has the confirmation table and states plainly: "Movement, abilities, line of sight,
  objectives, hero stats: not simulated: test these in game"; "Values the world does
  not model ... answer the simulator's usual stand-in values; a test should not rely on
  them" (`docs/testing.md:161-163`).
* Prices carry 95% intervals and unpriced classes (`prices.rs:25-54, 81-99`); the PGO
  envelope takes max/min over scenarios (`mod.rs:641-673`): the only quantitative
  uncertainty handling, and it is about cost, not behaviour.

### 3.2 How results are compared against the game

* In-game verification modes in `verify/` (`verify.ovr`/`.ow`, `events`, `calls`,
  `limits`, `audit`, `strings-numbers`, `hud-std`, `v09`, `promo-*`, `alpha`), each showing
  PASS/FAIL/INFO rows on screen. Results are transcribed by hand from screenshots into
  `verify/observed.txt` (33 rows), `events-observed.txt` (12), `calls-observed.txt` (5),
  `limits-observed.txt` (4), `audit-observed.txt` (8).
* `crates/overrust-compiler/tests/conformance.rs` compiles each mode, simulates it
  (`Config { ticks: 2500, ..default }` or scripted), extracts the `(status, label,
  detail)` rows from the recorded HUD effects, and requires every row the game showed to
  match (`conformance.rs:1-85, 166-300`); `audit_mode.rs` does the same for
  `audit-observed.txt`. Details marked `*` are not compared. The start button press is
  replaced by `true` (`conformance.rs:27-35`).
* Load: `verify/load/` harness measures Server Load Average per construct class;
  `decode.py` writes the prices file the cost model reads (`prices.rs:1-20`).
* Within the project, `compare.rs` (program vs program in the sim) is the oracle for the
  optimiser; it is not a game comparison.
* What the game comparison does **not** cover: anything involving movement, abilities,
  map, objectives, timing of re-evaluated entities, rule ordering across players, action
  cap, respawn time, real event value distributions; the conformance rows are
  pass/fail checks of specific Workshop semantics, not traces.

---

## 4. Ten most consequential fidelity gaps

1. **43% of values are hash oracles that re-roll every tick** (`eval.rs:349, 1012-1054`,
   tick in the hash at `eval.rs:1017`). Facing, velocity, on-ground, abilities, ultimate
   charge, ray casts, line of sight, objectives, match time, current map all return
   uniform random numbers/bools/enums; `Current Map` can change every tick. Programs
   gated on them get a random walk, not game behaviour, and nothing marks the result as
   unknown.
2. **Const pure-math and position-only values are oracles too** (`direction_from_angles`,
   `angle_between_vectors`, `angle_difference`, `horizontal/vertical_angle_from_direction`,
   `closest_player_to`, `farthest_player_from`, `players_within_radius`, `number_of_slots`,
   `all_*_heroes`) — and because the oracle hashes the tick, const values vary over time
   (`eval.rs:1016-1017`; arrays become one `Opaque`, `eval.rs:1030-1036`). Cheap, exact
   wins.
3. **No movement or physics** (`world.rs:1-12, 119-123`): positions change only by
   `Teleport` to a vector; impulses, throttles, forced positions, move speed, gravity,
   attach, respawn position are all effect-only. Every distance/proximity-driven rule
   sees a frozen world.
4. **Health is one 200-HP pool for every hero** (`mod.rs:102`, `world.rs:67, 75-144`):
   `Set Player Health` is ignored (not in `world.rs:28-48`), no armour/shields/health
   pools, damage/healing modifications, `Set Damage Dealt/Received`, statuses
   (Invincible, Phased Out), or DoT/HoT ticks; `Set Max Health` is a percent of 200
   (`world.rs:124-128`).
5. **Default-world events are synthetic** (`mod.rs:1028-1065, 1134-1140`;
   `eval.rs:561-581`): player events fire on a hash schedule, `Event Damage`/`Healing` are
   oracle numbers in [-100,100] (negative possible), `Attacker` in `Took Damage` is a random
   player, deaths are independent of damage, `Player Left Match` never fires
   (`mod.rs:1024-1027`), and knockback/ability events are not tied to anything. Profiles
   and PGO decisions rest on this.
6. **Re-evaluated entities are not simulated over time** (`reeval.rs:1-19`,
   `exec.rs:654-657`): HUD/in-world texts, effects, icons, progress bars are recorded once
   at creation; what a player sees afterwards (updating strings, followed positions,
   visibility, sort order) is never computed. Only texts have a limit (128,
   `entities.rs:46`); effects/icons/beams are unlimited, DoT/HoT/projectiles/bots untracked
   (`entities.rs:122-137, 189-191`), and four entity values are oracles.
7. **Equality and arithmetic precision differ from the game** (`value.rs:101-118`,
   `value.rs:38-44`, `eval.rs:381-399`): the game's `==` has a tolerance (A16,
   `docs/STATUS.md:545`) but the sim compares exactly; arithmetic is f64 rounded to f32,
   not f32 throughout. Branches on near-equal values can diverge.
8. **Scheduling order and limits are sim choices** (`mod.rs:999-1069, 700-753`;
   `chase.rs:10-11`; `mod.rs:114, 1401-1412`): rule-major/player-minor execution, chases
   before rules, Start Rule threads after the requester, a 50,000-entry action cap that
   stands for the game's load-based kill; player-event rules ignore `Restart When True`
   (`mod.rs:1209-1216`). Intra-tick races and "server crash" predictions are unvalidated.
9. **Deaths/respawn timing is a constant and slightly buggy** (`mod.rs:429-431,
   1145-1170`; `world.rs:115-118`): 2 s respawn always (mode, `Set Respawn Max Time`,
   `Disable Built-In Game Mode Respawning` ignored); resurrect leaves the pending respawn
   timer, which later resets health to max.
10. **Match/game-mode state is absent** (`eval.rs:315-316, 590`; `script.rs:345-368`):
    no setup/assemble/between-rounds phases (`Has Spawned`, `Is Game In Progress` always
    True), workshop settings always default, `Declare * Victory`, `Restart Match`, `Set
    Match Time`, `Pause Match Time`, built-in mode toggles are effect-only, scores exist
    only in the scripted world and always apply (game ignores them in Skirmish, T14), and
    `Total Time Elapsed` starts at 0 with the sim.
