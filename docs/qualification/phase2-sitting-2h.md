# Qualification: the sitting of 2026-12-06, English (row 2h and others)

_2026-12-06, branch `p2/sitting-2h` on `phase2/main` `6212b1f`. Applies
the compiler findings of the in-game sitting that Session 2 ran in English
(evidence: C:\OverRust-durable\evidence\sitting-2026-12-05)._

## What changed

The catalog, as the game takes it (row 2h, the 1229-rule localisation
export, and the projectile-sounds probe):

* Removed what the game refused: Stop Modifying Voice Lines; the maps
  Busan Downtown Lunar New Year and Eichenwalde Halloween; the five April
  Fools, four Community and Assault Balanced Overwatch modes; the `{0}`
  string. Enable Voice Chat takes one argument. An OverPy program naming a
  removed map or mode gets E0944, which says the game refuses it.
* The 14 hero statistics (All Damage Dealt and the others after Healing
  Received) are refused in Player Stat, not in the game: they stay in the
  enum for Player Hero Stat, and Player Stat with one of them is E0495.
  Player Hero Stat taking each of them is requested in game
  (`requests\s1-hero-stats.ow`).
* The default of Start Throttle In Direction's behaviour is spelled as the
  game writes it (`Replace existing throttle`), so the decompiler again
  leaves it out; a catalog test holds every constant default to its
  variant's spelling.
* `number(x)` and `team(t)` compile to their argument: the game takes only
  a literal in `Number(..)` and refuses `Team(All Teams)`.
* The game's spellings: `Number Of Players` and the other `Number Of`
  values, `Max Health Of Type`, `Move Player to Team`, `Return to Lobby`,
  `Capture the Flag`, `Circuit royal`, `NEON JUNCTION`, the throttle and
  Zenyatta constants. The Balanced Overwatch modes and Stadium Practice
  Range are accepted and read back as their base mode.
* The hero projectile types need the Projectiles extension (W0511).
* A projectile's explosion sound must be one of the 43 the game took (the
  three plain explosion sounds, and the hero sounds of the Explosion Sounds
  extension): any other is E0494.
* The Workshop reader takes `Team(All)`, as the game writes every team
  there.

Numbers (row 2b): the game refused a 39-digit literal (3e38 written out).
A number at 1e15 or beyond, or nonzero below 1e-6, is written as a product
or quotient of short literals, made in the program after analysis and
before counting, so the count, the text and a reading of it agree. Each
step is a power of ten at most 10^10, exact in 32 bits.

The localisation probes and aligner: the pastes write what the game takes
(`Team(All)`, `Number(12345)`, an explosion sound, 18 variables), and the
aligner reads the forms the game writes without a name (`Global.x`, an
index, a number, a bare team, the comparison and modification operators).

Probes (rows 1, 2g, 2i, 3): E5 waited a fixed 3 s, which ended before the
start; the hero lines re-read one variable; the entity and event rows read
before the host, or a new bot, could be seen or hurt. Each now waits.

## Review

A rust-reviewer agent read `1a9a972` and found nothing critical or high.

* MEDIUM, fixed in `619e245`: the number split ran before analysis, which
  reads a constant wait or duration as a number and expects a node's
  arguments before it; and its 10^14 steps are not exact in 32 bits. It now
  runs after analysis, in steps of at most 10^10, with a test of the
  32-bit value.
* LOW, kept: `Number(..)` in a Workshop-text input keeps its wrapper, so a
  huge literal there would be split inside it (the game cannot export
  one); `Team(All)` is read only in English (another language's word is
  for its table); the aligner's reading of a bare value assumes the game
  writes a value without its name only where English does; E0494 checks a
  literal sound, not one held in a variable, nor OverPy input.

The first run, of `1a9a972`, was stopped for these fixes and is void; its
test stage had also failed for the environment (a test process could not
start, STATUS_DLL_INIT_FAILED).

A second review, of `ee9756e` and `1bcda74`, found one HIGH: E0494 and
E0495 ran only in the OverRust lowering, so OverPy's
`getStatistic(HeroStat.SHOTS_FIRED)` wrote a Player Stat the game refuses.
Fixed in `469269f`: one check (`refused.rs`) for both front ends, naming
the hero statistics rather than relying on the enum's order, with OverPy
tests. For OverPy only arguments written in the program are checked, not
one OverPy fills in itself. The game was then asked about OverPy's own
default sound, `Good Explosion` (`requests\s1-projectile-effects.ow`): it
refuses it in the sound slot, as it refuses Bad Explosion, Ring Explosion
and the pickup effects, with or without the Explosion Sounds extension
(`observed\s1-projectile-effects.txt`, 2026-12-07). So E0494's refusal of
every non-sound there matches the game. OverPy requires that argument, so
its default is not written in practice. Also kept, LOW: OverPy has no name
for Melee Final Blows (as before this branch).

A third review, of `469269f`, found nothing critical or high. LOW, kept:
OverPy's `__internal__` names are not checked (an escape hatch); no test
reaches an argument OverPy fills in (`createProjectile` requires its
sound); the hero statistics are a second list beside the enum, with a test
that each is in it.

## Evidence

Base: `bin/overrust-p2main-6212b1f-s1.exe`. Runs in
C:\OverRust-durable\qual\, each with SHA256SUMS:

* `p2-sitting-2h-2026-12-06` (`1a9a972`): void, as above (VOID.txt).
* `p2-sitting-2h-2026-12-06b` (`619e245`): superseded (SUPERSEDED.txt).
  OverPy compile went from 95 to 85 succeeding programs: two scrimtime
  programs used hero statistics, which this run had removed from the game
  entirely, and eight used Eichenwalde Halloween. The statistics were
  restored for Player Hero Stat in `ee9756e`.
* `p2-sitting-2h-2026-12-06c` (`ee9756e`): fmt, clippy, MSRV 0; 1000 tests
  in 90 suites pass; 676 changed outputs, none behaving differently. OverPy
  compile 95 → 87, the eight programs naming Eichenwalde Halloween.
  Reviewed in NOTES.txt there: in default mode 168 of the 193 changed
  outputs differ only in letter case, numerics by the number split, and
  the rest fail on the refused map. The OverPy work change (+5655.6/s in
  brawl, one program) comes from the simulator: it picks an unknown map as
  a hash modulo the number of maps, which this branch changed. The review
  found the throttle default above.
* `p2-sitting-2h-2026-12-06d` (`1bcda74`): void, stopped for the OverPy
  finding (VOID.txt).
* `p2-sitting-2h-2026-12-06e` (`469269f`): void, cut short when the
  machine rebooted during its compare stage (VOID.txt).
* `p2-sitting-2h-2026-12-06f` (`469269f`), qualifying: fmt, clippy, MSRV 0;
  1003 tests in 90 suites pass; compare, simulate and behaviour 0 (676
  changed outputs, none behaving differently). The compiled outputs match
  06c's in count and kind: 193 in default mode, OverPy compile 95 → 87.
  Decompile now differs only for the two regenerated locale probes (the
  throttle default is fixed). measure exits 1 on the same 99 simulated
  programs as 06c, the map-count and spelling differences above; elements
  +33 and work +0.6/s, all in `verify/numerics.ovr` (the number split).

## Left

The other text languages (rows 2h and 2j), the probes re-run in game
(`requests\s1-*-1a9a972.ow` and `s1-numerics-619e245.ow`), and the
compiler findings that have their own branches: player variables set on
Player Joined Match (row 2j D4, confirmed in game), and array lambdas
nested two deep, which the game refuses (row 2d).
