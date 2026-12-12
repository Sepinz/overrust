# Consolidated in-game sheet (Phase III, draft of 2026-12-12)

The open in-game items, in one sitting order. The inventory behind it is
`evidence/phase3-bench/research/2026-12-12-review-ingame-inventory.md`.

The game is not to be launched without the owner's approval. This sheet only prepares the sitting.

**Process.** Every sitting rule from that inventory applies:
- English client and an Invite Only lobby. Check Invite Only by hand.
- No credentials. Close the game with taskkill.
- Load each paste with `Get-Content -Raw -Encoding utf8 X | Set-Clipboard`.

**Pastes.** Every paste comes from one named commit of `phase3/bench`, recorded in `pastes/FROM.txt` with hashes.

**Predictions.** Each paste's predictions come from rc.4's simulator (sha `27112256…cf34c5f`) and are in its README. NOTES.md is written as "game (predicted)".

## Order and why

The probes that gate shipped soundness or a registered target come first. Load comes last, on a quiet machine, after messaging Session 1.

| # | Item | Paste | Est. | Unblocks |
|---|---|---|---|---|
| 0 | Setup: lobby, Invite Only, English, region noted | — | 5 min | — |
| 1 | **Outline G-series**. Session 1's probes are the base (`bench/size-study/probes/` on phase3/main, once landed): cal, g3, cond, ep, big, c1, c2. `outline/outline.ow` only supplements the rows theirs do not cover, to be reconciled. Below: G10 (visual) first, then the scripted G1/G6, G2, G3/G7, G5, G8, G9 | `outline/outline.ow` | 8 min | The soundness of shipped `--goal size` outlining (G10, G3/G7). The T1 depth cap (G9, +0.67%). Lifting the refusals G1/G6, G2, G5 and G8. |
| 2 | **Q1/Q2, size facts F1, F2, F4, F5, N3/N4/R4** | `facts/*.ow` (see its README) | 20 min | The T2 const-forms (F1/F4) and pack-strings (F2) rewrites, skip-if (F5), the McCree and Nearest aliases, and three simulator corrections |
| 3 | **Entity/UI pools E1–E3, E5** | `limits/pools.ow` | 6 min | Per-viewer text accounting, the shared 128 pool, slot reuse and bot cleanup, all for the planned `entity` and `ui` libraries |
| 4 | **R1 re-pastes** of the 13 P2/P3 pastes, reading Script Diagnostics' largest rule size (KB) on each | From Session 1's merge commit (verify/) | 35 min | Confirms P2/P3 before main, and gives the rule-size check |
| 5 | Baseline items (a) and (d) | Optional; not written | 4 min | Low value |
| 6 | 2p translations, two clients | `verify/translations.ow` | 10 min | `--per-player-language`. Only if a second client is available. |
| 7 | **Load controls**, quiet machine: F3-AA (null), P:value (positive) | `load/F3-AA.ow`, `verify/load/calibration/P-value.ow` | 2 × 4 min | This sitting's controls. The F3 dose pastes were withdrawn: `P:call_subroutine` already bounds the call price below what they could resolve. |
| 8 | **Load, cross-compiler pilot** (XC): a merged paste per program; see below | `load/XC-*.ow` (to be generated at the sitting's commit) | 2–3 × 4 min | Whether whole-program runtime differences between compilers can be resolved in game at all |
| — | Q3/Q4 (OverPy size mode, tick-0) | Not prepared | — | Waits for the owner to decide whether corpus outputs may be pasted |

Total: about 1 h 40 min, of which load is about 20 min.

## Items still missing

- **G4** (call nesting beyond 1,001): not written. It would extend `verify/calls.ow` C6, which is in Session 1's area.
- **Baseline (a)/(d):** not written (low value).
- **XC pastes:** generated only at the sitting's commit, from the outputs then in force. The tool is `load/xc.py`.

## Reading rules per kind

- **Self-checking pastes** (outline, facts, pools): take one full-screen screenshot at `stage 99`. Each README lists the INFO rows that need human eyes (G10, E5).
- **Load pastes:**
  - Transcribe the HUD lines as `verify/load/parse.py` expects.
  - Note the region and the server's closure, if any.
  - Decode with `python verify/load/decode.py`.
  - **F3-AA** is a null control. If its interval excludes 0, the sitting's load results are flagged.
  - **P:value** is the positive control. Judge it against the spread between sessions (O7's two sessions were disjoint), not against its single earlier interval.
- **XC:**
  - B−A is the load of build B's output minus build A's, at K copies, with ticked waits.
  - It is a comparison of runtime efficiency on that program only.
  - It is not a load model. It is not comparable across programs unless the copies and ticks match.

## Cross-compiler pilot (XC): design

- **Goal.** Find out whether in-game load can separate two compilers' outputs of the same program, which no wall-clock or simulator measure can.
- **Programs.** p05 (arrays: filters and sorts over players) and c01 (identities). In both, the outputs of the competing tools differ in their expressions.
- **Pairs.**
  - OverRust rc.4 against OverPy, from the same `.opy` source.
  - Optional, if time allows: OverRust M1 against rc.4.
- **Settings.**
  - `--tick`: waits of 0.25 s or more become 0.016 s, and the count must match between builds.
  - `--copies K`: the A level stays under about 60 by the simulator's `cost`.
- **Before the sitting.**
  - `overrust compare` the un-merged outputs (they must agree).
  - `overrust check` the merged paste.
  - Run an A/A version, merging build A with itself under two labels. It is the null control.
- **Limits.**
  - Gating adds one condition to every rule of both builds, the same for each.
  - Copies multiply rule-condition work as well as actions.
  - Programs with entities, bots or event-driven rules are not suitable.

## Fixes before the sitting (from the independent review)

1. **One import procedure for every paste.** Load the paste with `Get-Content -Raw -Encoding utf8 X | Set-Clipboard`, then import through Settings and the clipboard icon. This replaces the instructions in the READMEs (Ctrl+A/C, "Workshop > Paste"). Where a README says "press Interact", hold the button.
2. **F1/F4 risky lines.** Lines whose import is uncertain (Bool or Null in a Number slot) are to be pre-split into single-line pastes, so that a refusal costs one paste and not the whole sheet. `overrust check` accepting them says nothing about import. **To do before the sitting.**
3. **F4i (`Set Player Score`) and F4j (`Set Match Time`)** need TDM: Skirmish ignores score actions. Move them to a TDM paste. **To do.**
4. **`f2-split` and `n-ledger`:** pick a hero before reading. The HUD cannot be read at hero select.
5. **XC:** generate only for a pair whose `--emit-parts` outputs:
   - compare "same";
   - differ in simulated work enough to resolve at the chosen K.

   p05 (rc.4 against OverPy) does not differ (2,995 actions a second each), so it is not a pilot pair. If no pair qualifies, skip row 8.
