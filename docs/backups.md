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
4. **A second copy off the machine.** The off-site copy is a private
   GitHub repository (`overrust-evidence`, created 2026-12-03). Set
   `OVERRUST_BACKUP_REPO` to a clone of it (on the development PC,
   `C:\OverRust-mirror`). Every run then copies the off-site part of the
   store into the clone, commits it and pushes. Files are stored byte for
   byte (`* -text`) and are never removed. `OVERRUST_BACKUP_TARGET` (another
   disk or a synced folder) still mirrors the whole store. With neither
   set, the tool says the store has no second copy.

   What may go off-site is decided by `bench/mirror_guard.py`, which
   `backup.py` uses and also installs as the clone's Git pre-push hook
   (from a copy in the store's `tools/`). Every push of the clone is
   checked, whichever script or person makes it. A file stays on the
   machine when:
   * a folder on its path is a clone, build or corpus folder;
   * the store's `LOCAL-ONLY.txt` lists it (patterns relative to the
     store; `*` also crosses folders): evidence holding programs compiled
     from the licensed corpus, such as the before and after outputs of a
     compiler change, which no rule can tell by name;
   * it is a program (`.ow`, `.opy`, `.ostw`, `.del`, `.ovr`) that the
     store's `OFFSITE-ALLOW.txt` does not list. Programs stay local unless
     someone checked they are ours: when a new evidence folder holds our
     own probes, add its pattern there before the next run;
   * its SHA-256 equals a file in `bench/competitors` (the corpus and the
     competitor tools are licensed for testing only);
   * it is text sharing at least 5 long lines (30 characters or more),
     and at least one in 40 of its own, with `bench/competitors` that
     OverRust's own history (`origin/main`, `origin/phase2/main`) never
     has: an extract from a corpus program or a competitor tool;
   * it is over 50 MB, or under `scratch-archive/` anything but text up
     to 5 MB.

   **It fails closed.** Without `LOCAL-ONLY.txt`, or with
   `bench/competitors` missing or under 1000 files, nothing is mirrored
   and the hook refuses every push. A refused push names each file; take
   it out of the clone's history (see
   [the 2026-12-07 cleanup](qualification/mirror-cleanup-2026-12-07.md)),
   never push past the hook. `python bench/mirror_guard.py scan --repo
   C:/OverRust-mirror --competitors C:/Projects/OverRust/bench/competitors`
   checks every blob in the mirror's history.

   To check the off-site copy, clone the repository fresh and compare
   each file's SHA-256 with the store.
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
