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
| Run test lens | above each `#[test]` function; the command `overrust.runTest` (root file, test name) is run by the extension as `overrust test ROOT --filter NAME` |
| Quick fixes | from the compiler's fixes, carried in the diagnostic's `data.fixes` |

Not done: VS Code **Test Explorer**. It needs a test controller that
discovers tests, runs them and maps the report back; the lens covers running
one test. The TypeScript changes are small (`runTest`, the inlay middleware)
and **not built or run**: `npm install` was not run here.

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

* `--filter` matches by substring, so a lens on a test whose name prefixes
  another runs both.
* The inbox is unbounded: a client that floods the server grows it. The
  messages are small and a client that floods is the one that waits.
* The cache key is a 64-bit hash (SipHash 1-3 of each file's text): a
  collision would serve a stale result for an edit that happens to hash alike.
  Odds of about 2^-64 per edit; not worth the memory of storing the texts.
* VS Code's Test Explorer.
* The test of the `didChange` skip can only bound the count of changes run
  (the reader thread races the loop); the rule is exercised, not proved.

## Open points

* The cache is per program. Reusing the parse of unchanged files of a
  changed program would need an entry point in the compiler that takes
  parsed files.
* A compile cannot be cancelled once started, so a very slow program still
  delays what follows it by one compile.
