# Pool probes E1 to E5 (`pools.ow`)

In-game probes for the planned `entity` and `ui` libraries. They answer
open questions 1, 2, 3 and 5 of the limits review
(`C:/OverRust-durable/evidence/phase3-bench/research/2026-12-12-review-workshop-limits.md`):

* per-viewer text accounting (E1);
* whether effects, icons and beams share one pool (E2);
* slot reuse and how a refused creation shows (E3);
* cleanup when a bot dies, respawns and leaves (E5).

These rows do not repeat L1 to L6 (`verify/limits.ovr`) or N1 to N6
(`verify/entities.ovr`). They reuse the same style: the `report()` and
`info()` rows, differences from a baseline, and a top line with
`N passed  N failed`, the report code and the stage. There is no E4: the
Play More Effects question (review question 4) needs a workshop extension
and is left for another paste.

| File | What it is |
|---|---|
| `pools.ovr` | The source: one mode with 7 rules (1,219 elements, 86 globals, about 19 KB in all). |
| `pools.ow` | The compiled paste, with a settings block. |

## How to run it

1. Use a custom game with no other players. Pick any hero except Ana,
   Zenyatta or Mercy, because the mode creates Ana bots.
2. Open `pools.ow` in a text editor, press `Ctrl+A` and then `Ctrl+C`. In
   the lobby, open **Settings**, click the **clipboard icon** and confirm,
   then press **Start**. Skirmish starts immediately.
3. Walk out of the spawn room and stand still on open ground. The bot in
   E5 is created 4 m from you, and you should see it.
4. Wait. The mode starts 1 s after you spawn. There is no text on screen
   while the probes run, on purpose: any text would use one of the 128
   slots being measured. A small message marks the start of each stage.

### Timeline

Times are from T, the first small message, which comes about 1 s after
you spawn. They come from the simulator's trace; the waits are the same
in game.

| Time | Stage | What happens | What to do |
|---|---|---|---|
| T+0 | E1 | An Ana bot joins the other team in slot 4. About 1.5 s later the mode creates 300 empty HUD texts: 100 for the host, then 100 for the bot, then 100 for the host. It destroys them, then creates one text for everyone and 200 texts for nobody. At about T+5 the bot leaves. | Nothing (the texts are empty). |
| T+6 | E2 | 100 effects, 100 icons and 100 beams, all visible to nobody. Then 128 effects and 128 texts together. | Nothing. |
| T+10 | E3 | The effect pool is filled (140 creations), then the slot-reuse steps. | Nothing. |
| T+14 | E5 | An Ana bot joins in slot 5. A yellow ring and a yellow skull appear on it, and the text "E5 the bot's own text" appears on the right. | Watch the bot. |
| T+16.5 | E5 | The bot is killed. | **Screenshot 1** at about T+17: the ring and skull on the dead bot, or their absence. |
| T+17.5 | E5 | The bot is respawned. | **Screenshot 2** at about T+18.5 if you can see the bot or the spawn room. This one is optional. |
| T+19 | E5 | The bot leaves (Destroy Dummy Bot). | Note whether the ring and skull vanish with it. |
| T+20.6 | report | All texts and entities are destroyed, then the report rows are created. The top line ends with `stage 99`. | **Screenshot 3**: the whole screen, with both the left and right columns. |

If the server closes, note the stage of the last small message you saw.
The mode creates at most 8 texts or entities per tick, with a wait after
each 8, so a closure would itself be a finding.

## Reading the report

* INFO rows (blue) are on the right, and PASS or FAIL rows are on the
  left.
* Each row gives the measured values, with the prediction in
  parentheses:
  * `sim` means `overrust simulate` produced the number (rc.4, 60 s run).
  * `model` means the simulator ignores `Create Dummy Bot`
    (`contradicted ignored:create_dummy_bot`), so E5 cannot run there. The
    value is derived by hand from the fidelity rows the simulator applies
    to bots: `entity.after-leave`, `entity.exists-destroyed`, L6, and
    nothing removed on a death.
* Report code bits: 1 for E1b and 2 for E2b.
* "New ids" counts the creations that changed `Last Text ID` or
  `Last Created Entity` to a new value that is not Null, so it counts
  accepted creations. N4 showed that a refused effect leaves Null.
* For E3, an id kind is 0 for the same id as before, 1 for Null and 2 for
  a new id.

## Rows

| Row | Question | What is read | Simulator prediction | If the shared or simulator model holds | If it does not |
|---|---|---|---|---|---|
| E1a | Does the 128-text limit count per viewer? | New ids, then Text Count, after 100 host-only, 100 bot-only and 100 more host-only HUD texts. | New ids 100, 28, 0; Text Count 100, 128, 128. | **One pool for the server.** `ui` keeps one global budget of 128: a per-player HUD costs one slot for each player, as W0606 assumes. The text in `std-and-packages.md` that labels the per-player rule "measured (L1)" must be corrected. | If the result is 100, 100, 28 (Text Count of 200 or 228), the budget is **per viewer**. `ui` then budgets per player: a viewer-scoped text costs one slot only in that viewer's 128. W0606 and the simulator's TEXT_LIMIT need a per-viewer count. Bots cannot rule out "texts only bots see are free": if 100, 100, 28 is seen, confirm with two human clients before relying on it. |
| E1b | Does a text visible to everyone count 1 in Text Count? | Text Count +n after one all-players text. | 1. PASS if 1. | Text Count is a count of texts, not of viewers. | A FAIL with 2 (host and bot) means Text Count counts viewers. Re-read E1a with that in mind. |
| E1c | Does a text visible to everyone cost 1 slot in the pool? | Null-visible texts that fit beside it, out of 200, and the total Text Count. | 127, 128. | A broadcast text costs 1. `ui` should prefer one all-players text over N per-player texts when the content is the same. | 126 means it costs one slot per viewer. The `ui` budget would then charge broadcasts N times, and per-player texts would carry no extra penalty. |
| E2a | Do effects, icons and beams share 128? | New ids, then Entity Count, after 100 effects, 100 icons and 100 beams; also the count of Null ids. | 100, 28, 0; Entity Count 100, 128, 128; Null ids 172. | **One entity pool** (the `entity.cap` row becomes measured). `entity` keeps one budget of 128 across all three handle kinds. | 100, 100, 100 (Entity Count 300) means **a pool for each kind**. `entity` keeps three budgets of 128, and the simulator's ENTITY_LIMIT applies per kind. Other values, for example 100, 28, 100, mean a partial share; record them as they are. |
| E2b | Are texts and effects separate pools? | New ids and counts for 128 effects and then 128 texts. | 128, 128; counts 128, 128. PASS if all are 128. | Separate pools. The `entity` and `ui` budgets are independent. | A FAIL with fewer texts than 128 means texts share the entity pool. The two libraries would need one combined budget. |
| E3a | Is a slot freed in the same tick? | At the cap, destroy one effect and create one with no wait between. Reads: id kind, count right after the destroy, count after, and the cap. | Kind 2; counts 127, 128, cap 128. | Kind 2 with 128 means the slot is free in the same tick, so `entity` can recycle a handle (destroy then create) inside one action list. | Kind 1 with 127 means the slot frees later. `entity` must then destroy a tick ahead, keeping one slot of headroom, or queue the creation. A count of 128 right after the destroy means Entity Count lags the destroy. |
| E3b | Is a slot free one tick after the destroy? | The same steps with `wait(0.016)` between the destroy and the create. Also the top-up's new ids, from the 4 creations made to return to the cap first. | Kind 2; counts 127, 128; top-up 0. | A one-tick delay is enough. | Kind 1 means more than one tick is needed: measure longer delays in a later paste. A top-up above 0 means E3a's refused slot was freed later, which confirms the lag. |
| E3c | What does Last Created Entity hold after a refusal? | At the cap, right after an accepted creation, two creations are made. Reads: the kind for each, and the count before and after. | 1, 1; counts 128, 128. | It becomes Null and stays Null. `entity` detects a refusal by `Last Created Entity == Null`, which needs no count read. | Kind 0 (the previous id) means a refusal is invisible in the id. `entity` must then compare with the id before the creation, or read Entity Count. Kind 2 at a count of 128 would mean a phantom id: never trust the id, only the count. |
| E5a | Starting state | Entities and texts after the bot joins: its own rule's effect, icon and text, plus a global effect and a global text that only the bot sees. Also how many times the bot's rule ran. | Model: 3, 2, 1. | Baseline for the next rows. | Fewer means a creation on join was lost, so check whether the rule ran 1 time. |
| E5b | Does a death clean anything up? | The same counts 1 s after `Kill`, and whether the bot is dead. | Model: 3, 2, dead 1. | Nothing is cleaned on death. `entity` cleanup on death must be explicit, by a Player Died rule. | Lower counts mean the game removes entities on death. `entity` must not destroy those itself, or it will act on stale handles. |
| E5c | Does a respawn clean anything up, or re-run the rule? | Counts after `Respawn`, and whether the bot is alive. | Model: 3, 2, alive 1. | No change. A handle survives a respawn. | Higher counts mean the bot's rule ran again, so per-player creation must be guarded. Lower counts mean the respawn cleaned up. |
| E5d | What goes when the bot leaves? | Counts after Destroy Dummy Bot, and Entity Exists for the bot's effect, its icon and the global effect, as three digits. | Model: 1, 1, 111. | The bot's own effect, icon and text go with it (`entity.after-leave` extended from N3 to effects and icons). The global effect and the global text it alone saw stay: both leak, as L6 found for texts. `entity` and `ui` must destroy globally created, player-scoped handles on Player Left Match. Entity Exists cannot tell the difference (U14). | Entities 3 means the bot's own entities stay too: `entity` must also clean up after the owner's rules. Entities 0 or texts 0 means the game cleans global creations visible only to the leaver, so the cleanup in the libraries is redundant but harmless. |

## Reproduce

```
C:/OverRust-durable/bench-tools/overrust-rc4.exe check    pools.ovr
C:/OverRust-durable/bench-tools/overrust-rc4.exe compile  pools.ovr -o pools.ow
C:/OverRust-durable/bench-tools/overrust-rc4.exe simulate pools.ovr --seconds 60
C:/OverRust-durable/bench-tools/overrust-rc4.exe trace    pools.ovr --var stage --no-actions
```

Compiler `overrust-rc4.exe` sha256:
`27112256c8a936544d6853d512d57e57089dd66b13c47708a87bfaa95cf34c5f`.

The output was checked as follows:

* `check` reports no diagnostics.
* Each creation batch compiles to a `While` loop in its own subroutine
  (`make_texts`, `make_effects`, `make_icons`, `make_beams`). The loop
  waits 0.016 s after every 8 creations, and the loops are not unrolled.
* The simulator's busiest tick is 87 actions.
* `analyze` lists "unbounded" heaviest work for the main rule. This is
  because the loop bound is a subroutine parameter. Each loop waits after
  every 8 creations.
* The simulator does not apply Create Dummy Bot, so in its run E1's bot
  batch goes to nobody. The shared-pool prediction does not depend on the
  viewer, so this is the right prediction.
