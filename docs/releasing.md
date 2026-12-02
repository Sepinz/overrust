# Releasing

How a release of OverRust is built and published, and how a fix found
during qualification reaches it.

## History: the stack

Versions 0.1.1 to 0.9.0 were developed as stacked branches, each on top
of the one below, and qualified one at a time. None was released on its
own. On 2026-12-01 they were merged into `main` in order, each with a
merge commit so its history is kept, and the website branch last:

| Version | Branch | PR |
|---|---|---|
| 0.1.1 | `release/v0.1.1` | #3 |
| 0.2.0 | `feat/source-maps` | #1 |
| 0.3.0 | `feat/v0.3` | #2 |
| 0.4.0 | `feat/v0.4` | #4 |
| 0.5.0 | `feat/v0.5` | #5 |
| 0.6.0 | `feat/v0.6` | #7 |
| 0.7.0 | `feat/v0.7` | #8 |
| 0.9.0 | `feat/v0.9` | #9 |
| site | `feat/web` | #6 |

Their first public release is 1.0.0-rc.1. The CHANGELOG keeps each
version's section, marked as part of it.

## A fix found during qualification

1. Fix it on a branch from `main`, with a regression test.
2. Open a PR into `main` and wait for CI on every platform.
3. Merge it with **Create a merge commit**.

No release is tagged while it has an open correctness problem.

## Versions

One version names a release everywhere. `release.yml` refuses a tag
unless the tag, the workspace `Cargo.toml` version and the VS Code
extension's version agree:

* `Cargo.toml`, `[workspace.package] version` (every crate inherits it);
  then `cargo build` updates `Cargo.lock`, which is committed, since the
  release builds with `--locked`.
* `editors/vscode/package.json` and its `package-lock.json`
  (`npm version X --no-git-tag-version` in `editors/vscode`).
* CHANGELOG.md: a `## [X] - Unreleased` section, dated on release day.
* The website takes its version from the binary (`overrust --version`),
  and the installers install the newest release, pre-releases included.

A release candidate is `X.Y.Z-rc.N`. Its tag is `vX.Y.Z-rc.N`, and the
release workflow drafts every release as a pre-release.

## Dry run

The release workflow can run without a tag: Actions → Release → Run
workflow (`gh workflow run release.yml --ref <branch>`). It runs the
tests and builds every archive and VS Code extension, and uploads them
as the run's artefacts with `SHA256SUMS.txt`. It skips the tag check and
drafts no release. Compare the artefacts with a local release build
before tagging.

## Release day

1. The release's in-game checks pass ([verify/GUIDE.md](../verify/GUIDE.md)).
2. On a branch from `main`, change `## [X] - Unreleased` in CHANGELOG.md
   to the date; merge it into `main` with a merge commit.
3. Check that `main`'s `Cargo.toml` and the VS Code extension both say
   `X`, then tag the merge commit: `git tag -a vX -m "OverRust X"` and
   push the tag.
4. The tag runs `release.yml`: it checks the versions, runs
   `cargo test --workspace --locked`, builds the binaries and VS Code
   extensions for each platform and **drafts** a pre-release with
   checksums. Look at the draft, then publish it by hand.
5. Once the release is public, deploy the website: Actions → Website →
   Run workflow on `main` (`gh workflow run pages.yml --ref main`). A
   merge into `main` builds and checks the site but never publishes it.
