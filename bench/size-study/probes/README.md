# Outline probe programs (size study §9)

Small programs written fresh by the reviewer of P1b step 1 (2026-12-12), to
check the soundness rules of `outline` under `--goal size`. They are not
corpus programs. The in-game questions they serve are G1 to G10 in
[docs/research/phase3/size-study.md](../../../docs/research/phase3/size-study.md),
§9, "In-game questions".

They are the shapes in question, **not finished in-game pastes**. None
has a settings block, so the game does not offer them for import through
Settings. None shows its answer on screen either. Before a sitting, each
probe needs a settings block and a HUD readout, as the `verify/` modes
have.

| File | Question | What it holds |
|---|---|---|
| `cond.ow` | **G5** | A subroutine `guard` that starts with `Abort If Condition Is False`, called from two global rules with a condition. Does the abort test the calling rule's condition? |
| `cal.ow`, `cal.ovr` | **G6** (part of G1) | A subroutine `mk` creates a HUD text. The death rule and the took-damage rule call it, then read `Last Text ID` after the call. `cal.ovr` is the same program in OverRust. |
| `g3.ow` | **G7** (part of G3) | A subroutine that shows `Victim`, called from a death rule and from a took-damage rule. Does each call see its own caller's `Victim`? |
| `ep.ow`, `ep.ovr` | **G8** | `Event Player` after a `Wait` in a global rule, in an each-player rule, and in a damage rule with a condition. `ep.ow` writes it by hand. `ep.ovr` is refused on purpose (E0504: OverRust, like the game, has no `Event Player` in a global rule). |
| `g1.ovr` | **G1** | Two each-player rules that create an effect and read `Last Created Entity` after three messages. These are the sequences outline could share. |
| `big.ovr` | G2, G3, G7 (mixed) | A program that exercises several rules at once. The waiting callee is `via` calling `slow`, which waits (the G2 shape, two levels). An `abort` inside a callee (`quick`). `Victim`, `Attacker` and `Event Damage` read in death and took-damage rules (G3/G7). Repeated message runs that outline would share. |

There is no probe yet for G2 at three levels, G4 (nesting depth beyond
1,001), G9 (three call levels) or G10 (a re-evaluating entity created in
an outlined subroutine).

The reviewer's compiled outputs (`*_def.ow`, `*_size.ow`, `c1.ow`,
`c2.ow`) are left out. They came from earlier builds: `c2.ow` still moves
`guard`'s call into `_outline0`, and M2 now forbids that. To regenerate
them with the current build:

```sh
overrust compile cond.ow -o cond_def.ow
overrust compile cond.ow --goal size -o cond_size.ow
```
