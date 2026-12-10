# Qualification: Phase II E1 and E2, the language server

_2026-12-08, branch `p2/lsp-cache`, against phase2/main 6bcd832. Items 1
and 2 of package E of [docs/design/phase2.md](../design/phase2.md)._

## What is new

**E1, robustness and speed.**

* **Project cache** (`crates/overrust-lsp/src/cache.rs`). The analysis of a
  program and the compile for its diagnostics are kept by root file, with
  the hash of the text of every file the compiler read to make them and of
  the program's package list. A request reads the files again (open
  documents from memory, the rest from disk) and uses the result while all
  hashes match. A change recompiles its own program; other programs stay
  cached (eight per kind, least recently used out). The unit is the
  program, not the file: the parse of an unchanged file of a changed
  program is not reused.
* **Debounce and cancellation** (`session.rs`). One thread reads messages;
  the loop looks at what has arrived before serving each one.
  A `didChange` is applied at once and its diagnostics are compiled when
  the client has been quiet for 120 ms; a burst of keystrokes is one
  compile. Requests for the whole document (semantic tokens, hints,
  folding, lenses, outline) wait for a quiet moment (30 ms, at most ten
  times that) and are answered ContentModified (-32801) when a change to
  their program came first. `$/cancelRequest` answers a request that has
  not started with RequestCancelled (-32800) without running it. A compile
  that has started cannot be interrupted.
* **Unwinding build.** `[profile.release]` had `panic = "abort"`, so the
  `catch_unwind` the server already had was never reached in the shipped
  binary. The release profile now unwinds (the playground's `web` profile
  keeps `abort`). Every request, and every debounced compile, runs under
  `catch_unwind`: the panic is written to standard error and to the client
  as `window/logMessage`, the request gets an internal error (-32603), and
  the server goes on. The process's own input is read by a detached thread,
  so `exit` ends the process even when the editor keeps the pipe open.

**E2, features.** All read the compiler's semantic index and syntax tree;
none has a resolver of its own.

| Feature | Notes |
|---|---|
| Semantic tokens | full document; function, variable, parameter, enum, enumMember, struct, event, property; modifiers declaration, readonly, defaultLibrary (the game's own names) |
| Workspace symbols | open programs and the `.ovr` files under the workspace folders (at most 300 files, depth 6); letters of the query in order, names that start with it first, at most 200 |
| Inlay hints | the type of a `let` without one (`: Number`), and `name:` before each argument of a call to a function, method, action or value; not for named arguments, an argument that is the name, or `_` parameters. The element-cost hints are unchanged |
| Folding | blocks, `struct`, `enum`, `impl`, `settings`, `match`, runs of `//` lines; the closing brace stays visible |
| Call hierarchy | prepare on a function, a call, or a rule; incoming (functions and rules, with the call ranges) and outgoing |
| Run test lens | above each `#[test]` function; the command `overrust.runTest` (root file, test name) is run by the extension as `overrust test ROOT --filter NAME` (`--exact` since 2026-12-10) |
| Quick fixes | from the compiler's fixes, carried in the diagnostic's `data.fixes` |

VS Code **Test Explorer** was left out here and is done since; see
[Test Explorer](#test-explorer-2026-12-10) below.

**Fixes on diagnostics.** `Diagnostic` has a `fixes` list: each fix has a
title, edits (a span and the new text) and whether it is certain. Fixes are
not rendered: the text of every diagnostic is unchanged. `overrust check
--fix` (and `compile --fix`) applies the certain ones to the files in the
program's own folder and compiles again (up to four times); `--fix-guesses`
applies the guesses too. Overlapping edits keep the first.

| Diagnostic | Fix | Certain |
|---|---|---|
| E0100, expected `;` | add `;` after the previous token | yes when the next token starts a statement (`let`, `if`, `while`, `for`, `loop`, `break`, `continue`, `return`, `match`), is `}` or the end, or is a name or literal on a new line; otherwise a guess (`let a = 1 2;`, or a line starting `else`, `,`, `=>`) |
| E0100, `=` in a condition | write `==` | yes |
| E0301, E0320, E0410, E0420, E0443 | replace the name with the "did you mean" suggestion | no |

**C2 remainder, not applicable.** `--workshop-language` is an option of
`compile`; a project has no language setting, and the server shows no
Workshop text (hover shows the catalogue's English names, as before).

## Checks

| Check | Result |
|---|---|
| Compiled Workshop text and diagnostic text | unchanged: the compiler's suites pass with the new field, and `a_fix_is_data_the_rendered_diagnostic_does_not_change` (CLI) compares the rendered text exactly |
| `overrust-lsp` protocol suite (existing, 27 tests) | unchanged but one: `textDocument/foldingRange` is no longer the example of an unsupported request |
| New tests | LSP: `features.rs` 9, `session.rs` 6, `cache.rs` 3; CLI: `fix.rs` 5; unit tests of the cache (2), the line index (1) and the fix applier (4) |
| Panic in a request / in a debounced compile | both answered or logged, the session ends cleanly (`session.rs`, test-only hook `Config::hook`) |
| Stale and cancelled requests | stale: -32801 for the request before an edit, the one after answers; cancelled: -32800, and the hook proves it never ran |
| `--fix` | semicolons added in two rounds, `==`, a guess only with `--fix-guesses`, refused for other commands |

| Workspace check | Result |
|---|---|
| fmt, clippy `-D warnings`, Rust 1.88 check | ok |
| Release workspace suite | 99 suites, 1,078 tests, all ok (the first run had one failure, a path separator in a new test, since fixed; the cli and lsp suites were run again: 19 suites, 185 tests, all ok) |

## Numbers for Session 1

Measured by Session 1 on 2026-12-08 at `8eb1690`; evidence in
C:\OverRust-durable\qual\p2-lsp-cache-2026-12-08c (SHA256SUMS).

`cargo run --release -p overrust-lsp --example latency -- FILE`, on the three
largest programs of the repository:

| Program | Lines | Open + diagnostics | Hover |
|---|---|---|---|
| `verify/promo-o7.ovr` | 671 | 3.5 ms | 0.3 ms |
| `verify/verify.ovr` | 571 | 3.9 ms | 0.3 ms |
| `verify/v09.ovr` | 381 | 3.9 ms | 0.2 ms |

The base has no latency example, so hover is not compared with `6bcd832`.
A typing session in VS Code was not measured (the extension is unbuilt here).

`panic = "unwind"` against `abort` (release profile):

| | Base `6bcd832` (abort) | `8eb1690` (unwind) |
|---|---|---|
| `overrust.exe` size | 6,363,136 bytes | 7,231,488 bytes (+13.6%) |
| Compiling the 113 `.ovr` files of the repository, one process each, 5 alternating rounds (median) | 1.79 s | 1.80 s (+0.3%, within noise) |

The binary also carries the new server code, so the size change is not the
profile alone. Compile time is unchanged within noise.

## After review (Session 1)

* `--fix` writes atomically: every file's fixed text is computed, written to
  a temporary file beside the original (permissions copied), and renamed over
  it only when all are written; a failed write changes nothing, a failed
  rename names the files already replaced and leaves the rest.
* The temporary file is created with `create_new` under a name unique to the
  process and a counter, so no existing file is ever overwritten. A path that
  is a symbolic link is written through: the temporary is made beside the
  real file and renamed over it, so the link stays. A file with other hard
  links is refused (Unix only, where the count is stable; on Windows it is
  not detected and a rename replaces the one name): writing in place would not
  be atomic, and a rename would leave the other names with the old text.
* A fix applies whole: edits that overlap each other, or an earlier fix's,
  drop the fix, not one of its edits.
* The element-cost cache is validated like the projects (file hashes and
  package list), so a change on disk to an unopened dependency, or to the
  packages, invalidates it.
* At `exit` and at the end of input the work that waits (diagnostics after a
  debounce, deferred requests) is dropped, not compiled. Before `shutdown`
  it is still done, so the client gets its answers. After `shutdown` nothing
  is scheduled or published, and a write error then (a closed pipe) is a clean
  exit.
* A panic while compiling for diagnostics (debounced or at open) publishes one
  warning, code `internal`, in place of the diagnostics, so stale ones do not
  stand for the program; the next change compiles again. `didOpen` and
  `didChange` store the text before compiling, in a step of their own.
* `$/cancelRequest` with no id is ignored.
* A queued `didChange` is skipped when a later one for the same document
  replaces the whole text and only notifications lie between them: a request
  in between is answered on the text the earlier change leaves.
* After a failed compile the warning stands on the document, the program's
  other files that had diagnostics are cleared, and all are recorded as
  published, so the next compile that succeeds replaces them.
* The root file of a file (which reads its folder) is remembered, and
  forgotten on `didChangeWatchedFiles`, a save, a document opened or closed,
  or an edit that changes a document's `mod` lines. A `.ovr` file changed or
  created on disk without such a notification is not noticed until then.
  Not done: the debounced compile still reads every dependency file's hash
  from disk per request (cheap, and what makes the cache exact).

## Left as it is

* ~~`--filter` matches by substring, so a lens on a test whose name prefixes
  another runs both.~~ The lens passes `--exact` since 2026-12-10.
* The inbox is unbounded: a client that floods the server grows it. The
  messages are small and a client that floods is the one that waits.
* The cache key is a 64-bit hash (SipHash 1-3 of each file's text): a
  collision would serve a stale result for an edit that happens to hash alike.
  Odds of about 2^-64 per edit; not worth the memory of storing the texts.
* The test of the `didChange` skip can only bound the count of changes run
  (the reader thread races the loop); the rule is exercised, not proved.

## Open points

* The cache is per program. Reusing the parse of unchanged files of a
  changed program would need an entry point in the compiler that takes
  parsed files.
* A compile cannot be cancelled once started, so a very slow program still
  delays what follows it by one compile.

## Test Explorer (2026-12-10)

_Branch `p2/test-explorer`, from phase2/main `8f01c10`._

**How it works.**

* **Discovery.** A new request of the language server, `overrust/tests`
  (`crates/overrust-lsp/src/outline.rs`), answers for a document, open or
  only on disk, `{ root, tests: [{ name, range, ignored }] }`: the program's
  root file and the `#[test]` functions written in that file. It shares
  its code with the Run test lens, and both now pick tests as the compiler
  does (functions at the top level of the program's own files; a
  `#[test]` method, which `overrust test` never ran, no longer gets a
  lens). The extension (`editors/vscode/test-explorer.js`) asks it for each
  `.ovr` file of the workspace (at most 1000, not under `node_modules`,
  `target` or `.git`) once the server has started, and again on open, on
  save, on a change (after 500 ms of quiet) and when a file is created or
  changed on disk; a deleted file, or one left with no tests, leaves the
  tree. Tests are grouped by file; an ignored test says so. The extension
  now also activates when the workspace contains a `.ovr` file, so the
  Testing view fills without opening one.
* **Run.** Each chosen test runs in its own process: `overrust test ROOT
  --filter NAME --exact --message-format json`, from the root's folder,
  after the dirty `.ovr` documents are saved. `--filter` matched by
  substring, so **`--exact`** is new in the CLI (as cargo's): with it, the
  filter is the whole name; no test of that name is an error, exit status
  2 ("no test is named `x`"). The lens uses it too.
* **Results.** Each JSON line maps to passed (with the wall time of its
  process; the game seconds it took go to the test output), failed (the
  CLI's message, the last actions on the game, the call chain when the
  assert was inlined, and a location at the assert's file and line, made
  absolute against the run's folder) or skipped (`ignored`). A test the
  report does not name (the program does not compile, the binary is
  missing, the two-minute limit) is errored with what overrust wrote to
  standard error. An `#[ignore]` test is skipped when its file or the
  workspace runs, and runs when it is chosen by itself, as on the command
  line. Cancelling kills the running process; that test and the ones
  after it are skipped.
* **Debug.** A Debug profile starts the existing debugger (`program`:
  the root, `test`: the name) on the first chosen test. Its verdict is in
  the debug session; it is not mapped back to the Testing view.

**Checks.**

| Check | How | Result |
|---|---|---|
| `--exact` | `an_exact_filter_picks_one_name_only` (CLI unit test: `add` alone, `add_more` alone, a part of a name matches nothing) and an argument test (`test --filter add --exact`; `compile --exact` refused) | ok |
| `overrust/tests` | `the_tests_of_a_file_name_their_root_and_ignore` (LSP, through the real transport): a module on disk names its root, lists only its own tests in order, the ignored flag, the name's range; an absent file answers `null`. The lens test is unchanged and passes | ok |
| Report and discovery parsing | `editors/vscode/test/report.js` (`npm run test:report`): malformed and repeated entries, every result kind, relative and absolute files, the trace, a missing test; then the release binary on a two-file program (`add` runs alone, `add_more` fails at `util.ovr:3`, an ignored test runs by name, `--exact ad` is exit 2, `--exact` alone is exit 2); after review also the fallback arguments and the recognition of an overrust without `--exact`, the output-limit and time-limit messages, choosing tests (each once; an excluded file wins over its included test) and the files discovery lists past its cap | 40 checks ok |
| The controller | `editors/vscode/test/explorer.js` (`npm run test:explorer`): `test-explorer.js` loaded with a stand-in for the `vscode` module, talking to the real `overrust lsp` over `vscode-jsonrpc` and running the real `overrust test`. File items only for files with tests; order; ranges; ignored marked; a failure with message, duration and location; ignored skipped with its file and run by itself; `add` does not run `add_more`; exclusions; cancelling kills a running process (node stands in for overrust, waiting 60 s; the run ended in about 0.5 s) and skips it and the rest; Debug launches with the root and the name; a file whose tests are removed leaves the tree. After review also: a deleted folder (reported alone) takes its files' items away; a refresh keeps the items of unchanged tests; a test included with its file runs once; an excluded file wins; a file that cannot be saved errors its tests; a run uses the root after a `mod` line added on disk; an overrust refusing `--exact` (node standing in) is run again without it, and that is logged | 31 checks ok |
| The other extension tests | `npm test` runs `node --check extension.js`, grammar, server, debug, report and explorer | ok |
| `npm ci` | Node 24.19.0, npm 12.0.2; the lockfile installs (11 packages, 0 vulnerabilities) | ok |

**Not verified at first.** These checks ran against the stand-in only.
The controller has since run in a real VS Code extension host; see
[In a real VS Code](#in-a-real-vs-code-2026-12-10), which found a bug the
stand-in missed. Still not seen by eye: the Testing view itself, the
gutter icons and how VS Code draws the messages. The extension was not
packaged (`vsce`). The inlay middleware of E2 is not exercised by any
suite.

**After review (2026-12-10).**

* A folder deleted or renamed is reported as the folder alone: a second
  watcher sees every deletion and drops the items of the files under it;
  a rename inside VS Code lists the workspace again.
* Before a run, the chosen tests' files are listed again, so the root is
  current; when a file's root or tests change on an event, the other
  listed files of its folder are listed again. A refresh keeps the items
  of tests that stay (a run request holds items). The language client
  passes `.ovr` changes on disk to the server (`synchronize.fileEvents`),
  which forgets the roots it knew; without that, a `mod` line added
  outside the editor went unseen.
* A test stopped by cancelling is skipped, not errored.
* With an overrust older than `--exact` (it reports an unknown option),
  the explorer runs again with `--filter` alone and says so once in the
  *OverRust* output; the lens does the same. The README and changelog
  give the version (newer than 1.0.0-rc.3).
* `--exact` without `--filter` is an error. The list follows a document
  closing too. The output limit has its own message. Open documents are
  listed past the 1000-file cap, which is logged when reached. A test
  chosen twice runs once, and an excluded file excludes its included
  tests. A document that cannot be saved errors its tests ("Could not
  save").
* Left as they were: the Debug handler, and discovery that may overlap
  with an event's refresh (the later answer wins).

| Workspace check | Result |
|---|---|
| `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` | ok |
| `cargo test --release --workspace --locked` | 114 suites, 1,336 passed, 0 failed, 5 ignored |
| `npm test` (editors/vscode) | ok |

## In a real VS Code (2026-12-10)

`npm run test:vscode` (`editors/vscode/test/vscode.js`) starts the
installed VS Code (`%LOCALAPPDATA%\Programs\Microsoft VS Code\Code.exe`;
nothing is downloaded) with a throwaway profile (`--user-data-dir` and
`--extensions-dir` in a temporary folder, `--disable-extensions`,
`--disable-workspace-trust`), the extension from `editors/vscode` and the
suite `test/integration/index.js`, on a temporary workspace whose
settings set `overrust.path` to the release binary. `activate()` now
returns `{ tests }` (the controller's handles) for it. The suite activates
the extension, waits for discovery through the real language client,
checks the tree (two files, the file without tests left out, names in
order, the ignored test marked, a name's range), wraps
`createTestRun` to record the real TestRun's calls, runs the real run
handler over every item but the long one (`adds` passed, `adds_wrongly`
failed with its message at `util.ovr:10`, `slow` skipped), then runs the
long test (about a minute in the simulator) and cancels it after it
starts (skipped, ended within 20 s). It exits non-zero on any failure.

**First attempts: it did not start.** VS Code 1.148.0 refused to start,
twice: "Code is currently being updated. Please wait for the update to
complete before launching." A background update held the installer's
lock until the open VS Code closed (the launcher now warns when an update
is pending).

**First real run (VS Code 1.150.0, after the update), by Session 1:**
the extension loaded, `activate()` returned the handles, `adds` passed,
`adds_wrongly` failed at `util.ovr:10` with a duration, and the ignored
test was skipped. **Discovery failed:** the suite waited its full 60 s and
every tree check failed; the cancellation step then crashed in VS Code's
`createTestRun` (`Cannot read properties of undefined (reading
'parent')`).

*Cause.* The file items were labelled with
`workspace.asRelativePath(uri, true)`. With `true`, VS Code puts the
workspace folder's name first even when there is a single folder, so the
labels were `workspace/main.ovr`, not `main.ovr`. The suite finds files
by label, so it found none: the tests were discovered, but the suite's
wait never saw them. Its request for the long test then held `undefined`
in place of an item, which is what VS Code's `createTestRun` failed on.
The stand-in's `asRelativePath` ignored that argument, so it could not
see this.

*Fix.* `asRelativePath(uri)`: VS Code's default, which names the folder
only when the workspace has several. The stand-in now treats the argument
as VS Code does; with the old call, `test/explorer.js` fails ("one item
per file with tests"). The suite now stops with a clear error, not a
crash, if the long test is not found.

**Second real run (VS Code 1.150.0), after the fix: all 17 checks ok,
exit status 0.** Discovery took 249 ms. The labels are `main.ovr` and
`util.ovr`, in order, with the ignored test marked and the name's range.
The run of all items but the long one recorded these calls on the real
TestRun:

* `adds` passed;
* `adds_wrongly` failed with "arithmetic" at the temporary workspace's
  `util.ovr:10`, with a duration;
* `slow` was skipped;
* `long_wait` was not run.

The long test, cancelled one second after it started, was skipped, and
the run ended 1,052 ms after it began (uncancelled, the test takes about a
minute). The profile and the workspace were temporary; the user's profile
was not opened.
