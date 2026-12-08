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
   (from a copy in the store's `tools/`). `backup.py` commits only the
   files it copied, and pushes only when the clone has no other changes
   and the guard is the hook git will run (`core.hooksPath` included); it
   never replaces a pre-push hook it did not write. Every push of the
   clone is checked, whichever script or person makes it: each new commit
   against every parent (merges included), and every new object. A file
   stays on the machine when:
   * a folder on its path is a clone, build or corpus folder, or its name
     starts with `clone`, `corpus` or `competitor`. Case is ignored
     everywhere, as on NTFS;
   * the store's `LOCAL-ONLY.txt` lists it (patterns relative to the
     store; `*` also crosses folders): evidence holding programs compiled
     from the licensed corpus, such as the before and after outputs of a
     compiler change, which no rule can tell by name;
   * it is over 50 MB, or under `scratch-archive/` anything but text up
     to 5 MB;
   * it is a program that the store's `OFFSITE-ALLOW.txt` does not pin:
     by any of its extensions (`.ow`, `.opy`, `.ostw`, `.del`, `.ovr`, so
     `x.ow.txt` and `x.ow.bak` too, trailing dots and spaces ignored), or
     by its content: Workshop text in any language (a `rule("..")` line,
     `{`, an indented block and its `{`), OverPy (`rule "..":` and
     `@Event`) or OverRust (`rule ".." on`). Programs stay local unless
     they are pinned (below);
   * its SHA-256 equals a file in `bench/competitors` (the corpus and the
     competitor tools are licensed for testing only), or, for text, the
     SHA-256 of its text without any whitespace or BOM equals that of a
     competitor text (64 characters or more), so line endings, indents
     and stripped spaces do not hide a copy;
   * it is an archive (zip, gzip, 7z, xz, bzip2, zstd, rar, cab, tar);
   * it is binary (it has a NUL byte) or UTF-16, unless it is an image that
     ends where its format ends (PNG `IEND`, JPEG `FFD9`, GIF `;`, WebP its
     RIFF size: nothing hidden behind it) or `OFFSITE-ALLOW.txt` pins it.
     New worktree bundles are not pinned: their objects would go off-site
     unscanned, so they stay in the local store, and pushed branches carry
     the commits;
   * it holds an e-mail address other than the mirror's noreply identity
     and example addresses;
   * it is text sharing long lines (30 characters or more without their
     whitespace) with `bench/competitors` that OverRust's own history
     (`origin/main`, `origin/phase2/main`) never has: 20 or more such
     lines; or 5 or more and one in 40 of its own; or, in a file with
     fewer than 10 long lines, half of them. This applies to listed files
     too, and to UTF-16 text and any line ending.

   A commit or tag whose author, committer or tagger is not the mirror's
   identity (`Sepinz`, the GitHub noreply address), or whose message holds
   an e-mail address, is refused too, and so is a commit record git does
   not give whole.

   **The mirror only grows.** A push may only move `refs/heads/main`
   forward: any other branch or tag, deleting `main`, and an update that
   is not a fast-forward of the remote's `main` (a force push, a new root)
   are refused. A push to a mirror with no `main` at all is refused unless
   `OVERRUST_MIRROR_FIRST_PUSH=1` is set for it.

   The hook names the SHA-256 of the guard it was installed with, and
   refuses every push when `tools/mirror_guard.py` no longer has it
   (`backup.py` reinstalls it each run). It is installed only into the
   clone's own git folder, never into a shared `core.hooksPath`, and is
   not counted as active there. Its git calls ignore replace objects.

   **It fails closed.** Without `LOCAL-ONLY.txt`, with no pattern in it,
   or with `bench/competitors` missing or under 1000 files, nothing is
   mirrored and the hook refuses every push; so it does for a pre-push
   line it cannot read, or an object git cannot read in full. A refused
   push names each file; take it out of the clone's history (see
   [the 2026-12-07 cleanup](qualification/mirror-cleanup-2026-12-07.md)),
   never push past the hook. `python bench/mirror_guard.py scan --repo
   C:/OverRust-mirror --competitors C:/Projects/OverRust/bench/competitors`
   checks every commit and blob in the mirror's history.

   **Pins.** `OFFSITE-ALLOW.txt` lifts the program and binary rules only
   for a pin, `sha256:<hash>  <exact path>`: those bytes at that path, so a
   changed file, or the same bytes elsewhere, is refused again. A line that
   is not a pin lifts nothing; a file it matches is refused as "listed but
   its SHA-256 is not pinned". Every other rule still applies to pinned
   files. `bench/mirror_pin.py` writes the list: it checks every version
   of every file in the mirror's history, and the store files `--add`
   names, and pins a file only when every other rule passes and its
   content makes it ours: a blob of OverRust's history; half its long
   lines from that history; our tools' output (simulator, cargo test,
   diagnostics), every line of it, naming only programs of that history;
   an OverRust build whose strings (ASCII and UTF-16) name our crates and
   pass the text rules, and that names no user's profile folder; a
   worktree bundle whose commits are ours and whose files all pass; or a
   file looked at by hand, listed with its hash and reason in the store's
   `OFFSITE-ACCEPT.txt`. Output counts only when no line is longer than
   200 characters (a simulator note, 1000), free-text lines (a source
   excerpt, a continued note) come at most a few in a row, and every
   program it names, a diagnostic's `-->` included, is in that history.
   Text naming the current user's profile folder (`C:\Users\<name>`,
   `C:/Users/<name>`, `/c/Users/<name>`, `c%3A/Users/<name>`; the name is
   read from USERPROFILE when the guard runs) is refused. The files of the
   mirror's history from before that rule are pinned by exact path and
   hash through `OFFSITE-ACCEPT.txt` ("existing history; user-profile path;
   private repo; not rewritten"); nothing else that names it is pinned, so
   new logs holding the path stay local. Rule names never make a program ours: a
   translation of someone else's program keeps them and rewrites every
   line, so such a program needs a look and an `OFFSITE-ACCEPT.txt` line. Before a backup carries new
   evidence that needs a pin, run it with `--add 'evidence/<folder>/*'`
   and `--write`, and read what it does not pin.

   What it does not cover (accepted as inherent):
   * The hook runs on this machine only. `git push --no-verify`, another
     clone without the hook, or GitHub's web editor bypass it. `backup.py`
     is the only thing that should write to the mirror.
   * Competitor content split across files, paraphrased, or encoded
     (base64 and the like) is not recognised.
   * The e-mail check is a pattern: an address written unusually (`name
     at host dot com`, or with odd characters) is not seen.
   * What a remote-tracking ref of the clone already reaches counts as
     checked, since it was when it was pushed. Something pushed past the
     hook once stays unchecked until a `scan`.
   * Lines that OverRust's own published history has are not the corpus's,
     even if they came from it: they are public already.
   * Local paths such as `C:/Users/<name>/` are not refused. The mirror is
     private and its history already has them in hundreds of files; a
     refusal would only keep new evidence off-site.
   * The line check finds copies, not paraphrases, and binary files that
     `OFFSITE-ALLOW.txt` pins are read only by `mirror_pin.py` (their
     strings) when they are pinned. The cache of corpus lines
     (`%LOCALAPPDATA%/overrust-mirror-guard`, JSON keyed by the hash of
     every competitor file and our two heads) is trusted like the guard's
     own copy in `tools/`.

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
