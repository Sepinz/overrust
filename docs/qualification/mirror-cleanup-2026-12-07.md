# Evidence mirror cleanup, 2026-12-07

The private evidence mirror (`Sepinz/overrust-evidence`, the GitHub copy of
`C:/OverRust-durable` that `bench/backup.py` pushes) held programs compiled
from the licensed corpus and a few extracts of competitor material. Its
history was rewritten to remove them, with the user's approval. OverRust's
own repository was not touched. Every removed file is still in the local
store, which is where it belongs; only the off-site copy changed.

## What was removed

144 paths, from all 69 commits (`purge-list.txt` beside the bundle below):

| Paths | Files | Why |
|---|---|---|
| `evidence/first-global-pass-2026-12-07/outputs/*`, `outputs-5085349/*`, `outputs-86574ad/*` | 78 | before/after outputs of the first-global-pass change; they compile corpus programs (the island-party family among them) |
| `evidence/s6-action-events/s-1-*.ow` | 2 | `opy_diff` program 1 compiled with two builds; pushed on 2026-12-03, before `LOCAL-ONLY.txt` existed |
| `scratch-archive/session1-2026-12-02/catalog/o.txt`, `catalog/r.txt` | 2 | a corpus mode's settings block (one blob under two names); found by the guard's line check |
| `scratch-archive/session1-2026-12-02/st_ovr.txt` | 1 | 14 of its 494 long lines occur only in the corpus; found by the guard's line check |
| `scratch-archive/session1-2026-12-02/catalog/ostw-actions.txt`, `ostw-values.txt`, `ostw-enum-*.txt` | 53 | element lists extracted from a competitor tool (OSTW) |
| `scratch-archive/session1-2026-12-02/opyaud_x7/w1_*/opy.txt`, `red_s1*_*.txt` | 8 | outputs of OverPy runs in an audit |

The first 80 were identified before the rewrite was approved. The other 64
came from the search for further material the approval asked for: the new
guard's scan (below) found the first three; the ostw and opyaud files were
found by name and removed on the safe side, since a removal from the mirror
loses nothing. Session 1, whose scratch archive they are in, was told before
the rewrite and asked to say if any of them is purely its own text.

Not removed, after checking: every other path whose name mentions `opy`,
`ostw` or `corpus` (263 in all: our own audit scripts, logs, `overrust
compare` reports, `opy_snippets`, `evidence/opy-mod0-2026-12-03`, which is
our own program and is listed in `OFFSITE-ALLOW.txt`). Each of the
scratch-archive ones shares no long line with the corpus that OverRust's
own history lacks. No blob in the mirror is byte-identical to a file of
`bench/competitors` (7357 blobs against 6362 hashes, before the rewrite).

## How

1. `git clone --mirror` into a scratch folder; `main` was `ae9e738`, the
   only ref (no other branch, no tag).
2. The whole history bundled to
   `C:/OverRust-durable/mirror-rewrite-2026-12-07/pre-rewrite-ae9e738.bundle`
   (86 MB, `git bundle verify`: complete). The folder is in
   `LOCAL-ONLY.txt`.
3. A snapshot of every commit: author, committer, dates, message, and
   every (path, blob) of its tree.
4. `git filter-branch --index-filter 'git rm --cached --ignore-unmatch
   --pathspec-from-file=purge-list.txt' -- --all` with literal
   pathspecs. (A first run read the list as one NUL-separated path, matched
   nothing and left `main` unchanged; nothing was pushed from it.)
5. `refs/original` deleted, reflogs expired, `gc --prune=now`.
6. The checks below, then the guard installed as the clone's pre-push
   hook and `git push --force-with-lease=main:ae9e738 origin main`. The
   hook ran (`mirror guard: ok`) and `main` became `2f4f28f`.

## Verification

In the rewritten clone, against the snapshot:

* 69 commits before and after; every commit's author, committer, dates
  and message unchanged;
* every commit's tree is exactly its old tree minus the 144 paths:
  447,661 (commit, path, blob) entries identical, none added;
* none of the 144 paths in any commit; `main` the only ref;
* none of the 139 removed blobs left in the object store. (140 were
  removed; one, `goal-speed-6-base.ow`, has the same bytes as our own
  request `evidence/sitting-2026-12-05/requests/s1-heroes-1a9a972.ow`,
  which stays);
* `python bench/mirror_guard.py scan` over the whole history: ok (the
  same scan of the old history refused 83 files).

From GitHub after the push: a fresh `git clone --mirror` has `main` at
`2f4f28f` and nothing else, and the same 69 commits with the same trees
as the verified clone. It holds none of the 144 paths.

## Clones

* `C:/OverRust-mirror` (the clone `bench/backup.py` uses) was clean, with
  nothing unpushed and nothing stashed. It was fetched, reset to
  `origin/main`, its reflog expired and `gc --prune=now` run: none of the
  139 removed blobs is left in it. Its pre-push hook is installed.
* No other clone of the mirror exists on `C:`. Session 1 was asked to
  delete and re-clone any clone it has rather than pull. An old clone cannot
  put the history back by an ordinary push: it is not a fast-forward, and
  the hook refuses the files.

## Fails closed from now on

`bench/mirror_guard.py` (branch `p2s/mirror-guard`) decides what may go
off-site, for `bench/backup.py` and as the pre-push hook of every clone of
the mirror (see [backups](../backups.md)). Without `LOCAL-ONLY.txt`, or with
`bench/competitors` missing or under 1000 files, nothing is mirrored and
every push is refused; a program goes off-site only if `OFFSITE-ALLOW.txt`
lists it. Old copies of `backup.py` push through the clone, so the hook
checks them too. The push of the rewrite found one bug: in a bare clone git
runs the hook with `GIT_DIR=.`, which the guard's own git calls inherited,
so the hook refused everything (fixed in `0ca9f01`, with a test).
`LOCAL-ONLY.txt` now also lists the scratch-archive files removed here.

## Second pass: one more file

Session 1, whose scratch archive it is, then named one file the first
pass had missed: `scratch-archive/session1-2026-12-02/st_err.txt`
(989 bytes), OverPy's error message on a corpus program, which quotes the
program's path and first line. Its sibling `st_opy.txt` is empty and was
never in the mirror. The same procedure removed it:

1. `git clone --mirror`: `main` at `2f4f28f`, the only ref. Bundled to
   `C:/OverRust-durable/mirror-rewrite-2026-12-07/pre-rewrite2-2f4f28f.bundle`
   (`git bundle verify`: complete).
2. Snapshot, `git filter-branch --index-filter 'git rm --cached
   --ignore-unmatch -- <path>' -- --all`, `refs/original` deleted, reflogs
   expired, `gc --prune=now`.
3. Checked against the snapshot: 69 commits before and after, every
   commit's metadata unchanged, every tree its old tree minus that path
   (447,592 entries identical), `main` the only ref; both of its blobs
   (with and without CRLF) gone from the object store.
4. The guard's `scan` of the whole history: ok. Pushed with
   `--force-with-lease=main:2f4f28f`; the hook ran, and `main` became
   `ec5db93`. A fresh `git clone --mirror` from GitHub has exactly the
   verified commits and refs, and no commit with the path.
5. `C:/OverRust-mirror` (clean, nothing unpushed) was fetched, reset to
   `origin/main`, its reflog expired and `gc --prune=now` run; the blob is
   not in it. Session 1 had not cloned the mirror again yet.

Both files are now in `LOCAL-ONLY.txt`. Session 1 also confirmed that the
eight `opyaud_x7` files of the first pass (`red_s1*_*.txt`,
`w1_*/opy.txt`) are purely its own text: reductions from its own fuzz
generators, and OverPy's output for hand-written inputs of 90 to 224
bytes. Removing them from the mirror lost nothing (they are in the
store), so they stay local. A search of every path in the history found
none under `opyaud_x7/mut/` and no `*/mut/*.opy`.

The guard was then made stricter after Session 1's review (merges,
encodings, archives, case, identities, see [backups](../backups.md)); its
`scan` of the rewritten history is ok with the new rules, once our own
builds and bundles were listed in `OFFSITE-ALLOW.txt`.

## What is left

GitHub still answers a request for an old commit by its hash
(`ae9e738`, and `2f4f28f` after the second pass: the API returns them). The repository is private, has no forks
and no pull requests, so nothing points at the old objects; GitHub removes
unreachable objects in its own garbage collection, and GitHub Support can
purge them sooner on request. That request is the repository owner's to
make.

## Workflow verified, 2026-12-08

Before backups resumed, the corrected workflow (this branch at `a022162`)
was checked with the real store, lists and competitor set:

* `python -m unittest bench.test_mirror_guard`: 21 tests ok.
* The store's hook copy (`tools/mirror_guard.py`) was older than the
  reviewed guard. `install` replaced it; it now has the branch's bytes.
* Pushes from a local copy of the mirror (a bare clone on this machine,
  nothing sent to GitHub), each refused by the hook as intended:
  * a corpus-compiled output under its `LOCAL-ONLY.txt` path;
  * a competitor file's bytes under an innocent name (`notes.md`);
  * an unlisted `.ow` program;
  * a zip archive;
  * a commit by another identity;
  * a file holding an e-mail address.
  A plain text file was pushed.
* Run directly, the hook refused every push (exit 2) when:
  * the store had no `LOCAL-ONLY.txt`, or one with no pattern;
  * the competitor folder was empty or missing;
  * the pre-push line was garbled.
  With the real settings it passed (exit 0).
* `mirror_guard.py scan` of the whole mirror history: ok.
* `backup.py --check`: every evidence manifest ok.
* `backup.py` with `OVERRUST_BACKUP_REPO=C:/OverRust-mirror` ran through
  the hook: 910 files copied, 7,860 unchanged, 35,055 kept local only.
  `main` went from `ec5db93` to `335c172`.
* A fresh clone from GitHub has `main` at `335c172`. Of its 8,776 files,
  8,770 are byte-identical to the store. The other six differ for known
  reasons:
  * `LOCAL-ONLY.txt` holds the 2026-12-07 version, because the lists are
    no longer mirrored.
  * Five logs of `qual/s8-hardening-review-2026-12-05/` were later
    removed from the store, and the mirror never deletes.

Backups may resume: `backup.py` is the only writer of the mirror.

Left for the repository owner: asking GitHub Support to purge the
unreachable pre-rewrite commits (`ae9e738`, `2f4f28f`). Until GitHub's
own garbage collection runs, those commits still answer by hash.

## Review fixes (Session 1 review of e11bab2), 2026-12-08

- Refs: only `refs/heads/main`, forward only; no delete, no force, no new
  root; a first push needs `OVERRUST_MIRROR_FIRST_PUSH=1`.
- The hook is pinned to the guard's SHA-256 and installed only into the
  clone's own git folder; git runs with replace objects ignored.
- Content: every extension counts, programs are recognised by content in
  any language, competitor text is matched with its whitespace removed,
  images must end where their format ends, tag messages and malformed
  records are refused, and `git add` takes paths literally.
- A test for each fix (`bench/test_mirror_guard.py`, 28 tests pass).
- The stricter rules flagged 516 files in the mirror's history, all our
  own: probe pastes, the game's copies of them, test snapshots and notes.
  Each was checked by name and listed in the store's `OFFSITE-ALLOW.txt`
  (the earlier copy is kept); the full-history scan is then ok.
- Inherent limits are listed in docs/backups.md.

## Bundles stay local, 2026-12-08

Session 1's review of the merge noted that `wip/*/unpushed.bundle` was an
allowed binary, so a bundle's objects went off-site unscanned. The entry
is removed from `OFFSITE-ALLOW.txt`. The 22 bundles already in the mirror
were each unpacked into a scratch repository and every new blob scanned
with the guard: all commits are by the noreply identity, and the only
refusals are the program rule on our own sources (compiler tests,
`verify/*.ovr`, `verify/*.ow`, `docs/language.md`); nothing matches a
competitor file or the corpus lines, and no e-mail address appears.

## Pins by content, 2026-12-08

`OFFSITE-ALLOW.txt` named files by pattern, so a file that matched the
name was trusted whatever it held. It now lifts the program and binary
rules only for a pin, `sha256:<hash>  <exact path>`; a pattern lifts
nothing (`bench/mirror_guard.py` `allow_list`, tests in
`bench/test_mirror_guard.py`: 31 pass).

`bench/mirror_pin.py` regenerated the list from every version of every
file in the mirror's history. A file is pinned only when every rule a pin
does not lift passes (competitor bytes exact and with whitespace changed,
corpus lines, e-mail addresses) and its content makes it ours:

| category | pins | how it was checked |
|---|---|---|
| history | 168 | its bytes are a blob of OverRust's git history |
| lines | 134 | at least half its long lines are lines of that history |
| rules | 161 | every rule name is made of words of that history |
| output | 294 | first line of our simulator, a cargo test run or a diagnostic |
| build | 141 | a PE file naming `overrust-compiler` 10+ times; its strings pass the text rules |
| bundle | 22 | unpacked; commits by the mirror's identity; every new file passes |
| accepted | 10 | looked at by hand; hash and reason in the store's `OFFSITE-ACCEPT.txt` |

930 pins in all. One file is not pinned: `evidence/opy-mod0-2026-12-03/out/0.ow`
(99 bytes), the output the pinned OverPy release wrote for our two-setting
input. It is made by a competitor tool, so it is not pinned without a
decision; until then the full-history scan reports it and nothing is
pushed. Backups stay paused.
