# Errata to the Phase III baseline (2026-12-12-phase3-baseline.md, commit 2cccb6b)

The baseline document is immutable. Corrections are recorded here, each with its date, the
section it affects and the corrected statement. The evidence for each is in
[2026-12-12-phase3-followups.md](2026-12-12-phase3-followups.md) and under
`C:/OverRust-durable/evidence/phase3-bench/`.

**Process note.** Between 2026-12-12 and the restoring commit, some of these corrections were
briefly made in the baseline file itself, in commits 53c41cf and c48e39e (pushed). The file was
then restored, unchanged, to its 2cccb6b text by a forward commit, and the corrections moved
here. No history was rewritten.

## E1. E0944 on `cbd4e009b` is a correct refusal, not an unsupported construct

- **Date:** 2026-12-12.
- **Sections:** 2.4 (compatibility) and 5 (lead 6).
- **Baseline said:** "`cbd4e009b` uses a construct OverRust does not support (E0944)".
- **Corrected:**
  - `cbd4e009b` uses OverPy's `__removed_from_ow2__` placeholder. OverRust deliberately refuses
    it, because OverPy compiles it to `Game Mode(  removed from ow2  )`, which is not a Workshop
    value. WrightKit refuses it too.
  - The compatibility count (46 of 48) is unchanged.
  - Lead 6 reduces to a wording nit, which Session 1 has addressed on phase3/main.
  - Reproduction: [bench/p3/followups/e0944.md](../p3/followups/e0944.md).

## E2. The behaviour difference on `c4a2767c8` is printed rounding, not a divergence

- **Date:** 2026-12-12.
- **Sections:** 2.4 ("1 differs") and 5 (lead 5).
- **Baseline said:** one global's final value differs from OverPy's output, so either
  compilation differs in a way `compare` does not observe, or `compare` has a blind spot.
- **Corrected:** there is no divergence and no blind spot.
  - **Mechanism.** OverPy's default optimiser folds a constant product to a decimal literal,
    e.g. `-0.15 * 7` to `-1.05`. OverRust, and OverPy's own unoptimised build, compute it in
    32-bit, one unit in the last place away. The sum lands on a two-decimal halfway point, so
    `simulate`'s printout reads 9.32 against 9.33. The harness compared those printed strings.
  - **`compare` is right.** It compares final globals numerically, within about 1e-5, and
    reports them as the same. The game's own equality band is wider still (1/65536).
  - **Evidence.**
    - OverPy's default and unoptimised outputs split the same way. {opy, opy-size,
      opy-size-strict} agree with each other, and {opy-noopt, or-opy, or-opy-noopt,
      or-opy-size} agree with each other.
    - The value is stable from 1 s to 60 s.
    - The fresh hand-written reproduction `fold.opy` (Session 1, evidence `phase3-m0/`) prints
      -0.91 against -0.92, and `compare` reports the same.
  - **The level should have been "same".** The corrected behaviour summary for 2.4 is 59
    same (the baseline said 58), 2 same up to coercion, 1 trace text, 7 nothing observable,
    0 differs.

## E3. "The 190 actions match" covered a prefix

- **Date:** 2026-12-12.
- **Sections:** 5 (lead 5), and every "trace" comparison in 2.4.
- **Corrected:** `simulate` prints only the first 200 or so actions ("... and 5020 more" on
  `c4a2767c8`). The harness's action-trace comparison therefore covers only that prefix. The
  whole-run behaviour check is `compare`'s, over four scenarios.

## E4. `simulate`'s world is not one of `compare`'s

- **Date:** 2026-12-12.
- **Section:** 6, method.
- **Corrected:**
  - `simulate`'s default world is skirmish with no deaths (Session 1, from the simulator's
    source). `compare` never runs a deathless world.
  - A self-noise run (`bench/p3/selfnoise.py`) re-checked every difference seen only in
    `simulate`'s world, numerically, after the Null/False/0 coercion. Each one is either within
    one printed unit (`c4a2767c8`) or a coercion-only difference (False against 0), in
    OverRust's outputs and in OverPy's own variants alike.
  - No deathless-only divergence beyond rounding and coercion was found.

## E5. The OSTW variable-limit result was the port; the size gap was not

- **Date:** 2026-12-12.
- **Sections:** 4 (the OSTW port bullet) and 7 (in-game question b).
- **Corrected:** with one shared loop counter (configuration `ostw-sharedi`, pass S4):
  - OSTW's `rules1000` output uses 6 globals, not 172, and passes the behaviour check.
  - Element counts are identical with either port. OSTW's 8.1–8.6% size gap to OverRust from
    `rules10` up is therefore a property of OSTW 3.5.0 on these programs, not of the port.
  - In-game question (b) is withdrawn.

## E6. OverPy's size mode is not behaviour-equivalent to its default by `compare`

- **Date:** 2026-12-12.
- **Sections:** 3 (loss 1, code size) and 5 (recommendation 2, "strict size mode keeps nearly
  all of its gain").
- **Corrected:**
  - In pass A, against OverPy's default, `opy-size` and `opy-size-strict` each "differ" on 9
    programs, and on 3 more the coercion was not judged.
  - In the self-noise run they differ in `compare` on 23 of 48 corpus programs.
  - The size comparison in loss 1 therefore sets OverRust against output that OverRust's
    simulator does not judge equivalent, and strict mode does not prevent it.
  - The loss stands as a size measurement, but needs a caveat: either OverPy's size
    optimisations change observable behaviour, or `compare` gives false positives on them. Only
    the game can settle which.
  - In the second case, the baseline's "differs" verdicts against competitors are weaker than
    presented.
  - Recommendation 2's inference that OverPy's size rewrites are safe because strict mode keeps
    the gain is withdrawn.

## E7. The OSTW size gap: scope

- **Date:** 2026-12-12.
- **Section:** 4.
- **Corrected:** E5's "the size gap is not the port" is narrowed.
  - S4 rules out only the loop-counter choice. The rest of each OSTW port is still the
    benchmark author's own.
  - The `rules*` workloads are one template at different sizes.
  - OSTW's output is smaller than OverRust's on 5 of the 23 hand-written workloads.
