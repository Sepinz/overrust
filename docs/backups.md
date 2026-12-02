# Backups

On 2026-12-02 the external drive that held every checkout failed. The
commits on GitHub survived. Everything else on that drive is unavailable:
work not yet pushed, and every result folder Git ignores (`bench/out/`,
in-game screenshots, load runs). See
[qualification/evidence-status.md](qualification/evidence-status.md).
These rules make sure it does not happen twice.

## Rules

1. **Push development branches** (`p2/*`, `p2s/*`) at every checkpoint,
   unfinished work included: commit it as "in progress" and push. A
   remote branch is the only copy that survives the machine.
2. **Keep evidence out of the checkout.** A result folder is evidence
   when a report cites it, and screenshots and in-game data always are.
   It is copied into the store on the day it is made:

   ```text
   python bench/backup.py --evidence bench/out/ingame-YYYY-MM-DD
   ```

   The copy carries a SHA-256 `MANIFEST`, and evidence is never
   overwritten. `python bench/backup.py --check` verifies every manifest.
3. **Snapshot unfinished work** before long or risky runs and at the end
   of a session: `python bench/backup.py` writes, for each worktree, a Git
   bundle of the commits no remote has and a patch of the uncommitted
   changes.
4. **A second copy off the machine.** Point `OVERRUST_BACKUP_TARGET` at
   another disk or a synced folder; every run then mirrors the store
   there and checks each copy by hash. Without it, the tool says the
   store has no second copy.
5. **No working state in temporary folders.** Assistant scratchpads,
   `%TEMP%` and `target/` are not backups.
6. **No checkout on an external USB drive.** The drive that failed was
   one. Checkouts and the store live on the internal disk; an external
   drive is only ever a mirror target.

## Layout

There is one store per machine: `$OVERRUST_SAFE`, by default
`OverRust-durable` beside the folder holding the main checkout. On the
development PC the main checkout is `C:\Projects\OverRust` and the store
is `C:\OverRust-durable`. It sits outside every checkout, so `git clean`
and a deleted worktree leave it alone.

```text
OverRust-durable/
  wip/<date>/<worktree>/    unpushed.bundle, uncommitted.patch, HEAD
  wip/session1, session2/   hand-made rescues of each session's work
  evidence/<name>/          result folders, each with a MANIFEST
  qual/                     qualification snapshots
  session-notes/            notes shared between sessions
  scratch-archive/          archived assistant scratchpads (2026-12-02)
```

To restore a bundle, use `git fetch <bundle> HEAD:refs/heads/<branch>`.
To restore a patch, use `git apply uncommitted.patch` on the commit named
in `HEAD`.

## What can be rebuilt instead of backed up

* The OverPy corpus: `python bench/opy_corpus.py`, then `--verify`, which
  restores the pinned commits and licences in `bench/opy_corpus.tsv`.
* The comparison compilers: `python bench/setup_competitors.py`, with the
  downloads checked against recorded SHA-256 sums.
* Generated workloads: `python bench/gen_workloads.py`.

A rebuilt input gives a new measurement, recorded with its own date. It
never stands in for a lost result.
