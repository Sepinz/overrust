# Releasing

How the stacked releases v0.1.1 to v0.7.0 reach `main`, and how a fix
found during qualification reaches every release that needs it.

## The stack

Each branch contains the one below it:

| Release | Branch | PR | In-game checks ([verify/GUIDE.md](../verify/GUIDE.md)) |
|---|---|---|---|
| 0.1.1 | `release/v0.1.1` | #3 | steps 3 and 4, `verify.ow` and `audit.ow` |
| 0.2.0 | `feat/source-maps` | #1 | step 5, `events.ow` |
| 0.3.0 | `feat/v0.3` | #2 | step 6, `calls.ow` |
| 0.4.0 | `feat/v0.4` | #4 | step 7, `limits.ow` (F1 is information only) |
| 0.5.0 | `feat/v0.5` | #5 | none |
| 0.6.0 | `feat/v0.6` | #7 | step 2, the settings paste (A15-A17, E1 and P1 in step 8 are information only) |
| 0.7.0 | `feat/v0.7` | #8 | step 9, G1 and G2 |
| site | `feat/web` | #6 | not a release; deployed after 0.5.0 is public |

## A fix found during qualification

1. Find the oldest release the problem affects.
2. Fix it on that release's branch, with a regression test.
3. Merge that branch into the next one up, and so on to `feat/v0.7`, one
   merge commit per step (and `feat/v0.5` into `feat/web` when v0.5 or
   anything older changed). Resolve conflicts at the step where they
   appear; never cherry-pick the fix separately onto a higher branch.
4. Push every changed branch and wait for CI on each.

No release is tagged while it, or anything it contains, has an open
correctness problem.

## Release day

Releases go out in order, one at a time. For each one:

1. Its in-game checks pass (or the failure is fixed as above and checked
   again).
2. Set the release date: on the release's branch, change
   `## [X.Y.Z] - Unreleased` (or `- not yet released`) in CHANGELOG.md to
   the date, then merge it upward as in a fix. Only that one heading
   changes, so the merges are clean.
3. Point the PR at `main` (`gh pr edit <n> --base main`) unless it already
   is, mark it ready, and merge it with **Create a merge commit**. Squash
   or rebase would give the commits new ids and break every PR above it.
4. Check that `main`'s `Cargo.toml` version is `X.Y.Z`, then tag the merge
   commit: `git tag -a vX.Y.Z -m "OverRust X.Y.Z"` and push the tag.
5. The tag runs `release.yml`. Its first job refuses the tag unless the
   tag, the workspace `Cargo.toml` version and the VS Code extension's
   version agree, and `cargo test --workspace --locked` passes. It then builds the binaries and
   VS Code extensions for each platform and **drafts** a prerelease
   with checksums. Look at the draft, then publish it by hand.

Delete no branch until the whole stack is on `main`.
