# Competitor Research: Overwatch Workshop Languages and Tooling

Research date: 2026-11-28. Sources are linked inline. Anything marked
**UNVERIFIED** was inferred and not confirmed against a primary source or a
local run.

> **Clean-room rule for OverRust.** This document describes *observable*
> behaviour (syntax, CLI surface, output, issues) only. Do not copy or port the
> compiler implementations. Licences matter: OverPy is GPL-3.0 on GitHub; the
> WrightKit `opy-rs` and `wright` crates are AGPL-3.0-or-later; `workshop-rs`
> and `deltin-rs` are MIT. OSTW's repository reports no SPDX licence through
> the GitHub API (**UNVERIFIED**; check the repository before reusing anything,
> including test fixtures).

---

## 1. OverPy (Zezombye)

- Repo: https://github.com/Zezombye/overpy. About 240 stars, 42 forks, about 28 open issues, last push 2026-11-15, GPL-3.0, more than 1,080 commits.
- npm: `overpy@9.7.21` (latest, published about 2 weeks before this research), 50 versions, zero dependencies, 3.8 MB unpacked, `bin: { overpy: "cli.js" }`, `main: "./overpy.js"`. Verified with `npm view overpy`. The npm metadata shows licence "Proprietary" because the published `package.json` has no licence field, even though the repo is GPL-3.0. The npm package was created on 2026-03-01, so the CLI is recent.
- Implementation: TypeScript bundled with esbuild into several targets (`extension`, `lsp`, `standalone`, `cli`), run on Node. The repo's `engines` field contains `"npm": "please-use-pnpm"`, and the README says npm is unsupported for development "for security reasons". End users can still `npx` it.

### 1.1 Syntax overview (Python-like)
- Four-space indentation (a tab counts as four spaces). Comments are `#` and `/* */`.
- `rule "name":` with annotations: `@Event`, `@Condition`, `@Team`, `@Hero`, `@Slot`, `@Delimiter`, `@Disabled`, `@NewPage`, `@SuppressWarnings`.
- `globalvar` and `playervar` declarations, with optional explicit indexes. The Workshop default names A to DX need no declaration.
- Workshop functions are camelCased (`setMatchTime(3600)`). A function whose first argument is a player, array or string becomes a member call (`eventPlayer.cancelPrimaryAction()`). Constants become enums (`Hero.ANA`, `Map.HANAMURA`).
- Python-style operators: `and`, `or`, `not`, `**`, compound assignment including `max=` and `min=`.
- Named arguments: `hudHeader(text="...")`.
- Control flow: `if`/`elif`/`else`, `while`, `for x in range(a,b,step)`, `switch`/`case`/`default` with fallthrough by default, `goto` to labels (same rule only, forward only; computed `goto loc+A` is discouraged).
- Dictionary literals as lookups: `{0: 4, Hero.ANA: 2}[A]`, with an optional `default` key.
- Subroutines: `def name():`. They take **no parameters and return nothing**, mirroring the Workshop. Async calls use the Workshop "start rule" semantics (`async`, **UNVERIFIED** exact keyword form).
- Lambdas over arrays (`sorted`, `filter`, `[x for x in ...]` style comprehensions): supported per opy-rs's support matrix ("Arrays, dictionaries and lambdas").

### 1.2 Features
- **Preprocessor directives (`#!`)**:
  - Files: `#!include "path"`, `#!mainFile "path"`, `#!define` (text macro).
  - Warnings: `#!suppressWarnings`, `#!allowMacroRedeclaration`.
  - Output: `#!debugElementCount` (per-rule element counts as comments), `#!writeToOutputFile` (write `.ws.txt` instead of the clipboard).
  - Optimisation: `#!disableOptimizations`, `#!enableOptimizations`, `#!optimizeForSize`, `#!optimizeForSizeAggressive`, `#!optimizeStrict`, `#!disableOptimizeForSize`, `#!disableOptimizeStrict`, and value-replacement tricks (`#!replaceTeam1ByControlScoringTeam`, `#!replace0ByCapturePercentage`, `#!replace0ByPayloadProgressPercentage`, `#!replace0ByIsMatchComplete`, `#!replace1ByMatchRound`). These swap literals for cheaper equivalent values, which is a form of output obfuscation.
  - Hooks: `#!postCompileHook "file.js"`, which runs arbitrary JS over the compiled text.
  - Rule naming: `#!rulePrefix`, `#!rulePrefixTemplate` (`$rule`, `$prefix`, `$file`, `$path`).
  - `#!extensions` (Workshop extensions in the settings block).
  - Translations: `#!translations en fr ...`, `#!translateWithPlayerVar [noTlErr]`, `#!keepUnusedTranslations`, `#!disableTranslationSourceLines`. Translations are stored in `.po` files.
  - `#!useVariableForCompressionAlphabet`.
- **Macros**: AST-aware `macro` (constants and functions, member macros via `self`, default and keyword arguments), text `#!define`, and **JavaScript macros** `__script__("file.js")`, which execute arbitrary JS at compile time.
- **Enums**: auto-increment, extendable built-ins, `len()`, `.toArray()`. Enum members are inlined.
- **Settings**: a `settings { ... }` block that supports macros, enums and conditionals, or an imported `settings "file.opy.json"`. Unknown keys pass through. A JSON schema is generated.
- **Strings**: `.format()` with `{}` or `{0}`. Strings are **auto-split** to respect the Workshop limits of 128 characters and 3 placeholders. Prefix modifiers: `l` (legacy localized), `w` (fullwidth), `b` (big), `c` (case-sensitive), `t` (translatable), `f` (inline formatting). Escapes: `\n`, `\xHH`, `\uHHHH`, `\&name;`. With `#!setupTags`, colour tags `<fgRRGGBBAA>` and texture tags `<TX...>` work.
- **Builtin helper macros**: `hudHeader`, `hudSubheader`, `hudSubtext`, `spacesForString`, `strVisualLength`, `compressed()` / `compress` / `decompressNumbers` / `decompressVectors` (string compression of data tables), `splitDictArray`, `tabular`, 2D and 3D array assignment, `debug()`, `print()`, `hsl()`, `lineIntersectsSphere()`, and others.
- **Multi-language output**: compiles to and decompiles from every in-game locale (`de`, `en`, `es`, `fr`, `it`, `ja`, `ko`, `pl`, `pt`, `ru`, `th`, `tr`, `zh_cn`, `zh_tw`, and more), so users do not need to switch the game to English.
- **Decompiler**: Workshop text to OverPy, via VS Code "Decompile" or the CLI. It adds `#!optimizeStrict` by default. The README advises against repeated round-tripping.
- **Optimisations** (on by default): dead-code removal, constant folding, and pattern-to-builtin rewrites (for example, `not x.isDead()` becomes `x.isAlive()`). Size optimisations are tracked in pinned issues [#33](https://github.com/Zezombye/overpy/issues/33) and [#238](https://github.com/Zezombye/overpy/issues/238). Strict mode exists because some optimisations change behaviour in type-conversion edge cases. The compiler guarantees a fixed instruction count per logical line, which keeps `goto` and skip offsets stable.
- **Workshop-bug warnings**: built in, for example `w_ow2_rule_condition_chase`, `w_chased_var_in_for`, `w_start_rule_crash` (a server crash after about 465 accumulated subroutine restarts that include waits), and `w_wait_until`.
- **"Obfuscation"**: the README has no dedicated obfuscation feature. The literal-replacement directives, string compression and the `optimizeForSizeAggressive` mode give obfuscated-looking output as a side effect.

### 1.3 Editor and distribution
- **VS Code extension** "OverPy" (Marketplace): highlighting, completion, hover docs, "Insert Template", "Decompile", and compile-to-clipboard.
- **Standalone LSP**: `pnpm run compile-lsp`, then `node out/languageServer.js --stdio`. The source is under `src/languageServer/` (completions, code actions, colours).
- **Browser demo**: linked from the README.
- **npm package with CLI and JS API**: added in 2026.

### 1.4 Headless invocation (benchmarking)
The commands below come from `src/cli.ts` in the repo and the README. Run them in a local project directory, never globally:
```sh
# one-off, no install (downloads overpy@9.7.21 into the npx cache)
npx overpy@9.7.21 --help
npx overpy@9.7.21 compile -i main.opy -o out.txt
npx overpy@9.7.21 compile -i main.opy -o out.txt -l en-US --root ./src --main-file main.opy
cat main.opy | npx overpy@9.7.21 compile > out.txt
npx overpy@9.7.21 decompile -i workshop.txt -o script.opy [--ignore-variable-index] [--ignore-subroutine-index]

# pinned local install for repeatable benchmarks
pnpm add -D overpy@9.7.21     # or: npm i -D overpy@9.7.21 (an engines warning is possible)
node node_modules/overpy/cli.js compile -i main.opy -o out.txt
```
The JS API, from the `OverpyModule` type in `src/cli.ts`, avoids Node startup cost inside the timing loop:
```js
const opy = require("overpy");            // loads ./overpy.js
await opy.readyPromise;
const t0 = performance.now();
const { result, encounteredWarnings } = await opy.compile(src, "en-US", rootPath, "main.opy");
console.log(performance.now() - t0, result.length);
// opy.decompileAllRules(text, "en-US", { ignoreVariableIndex: true })
```
Flags: `-i/--input`, `-o/--output`, `-l/--language` (default `en-US`), `--root`, `--main-file`, `--ignore-variable-index`, `--ignore-subroutine-index`, `-h`, `-V`. With no `-o`, output goes to stdout.

For a Node-free baseline, WrightKit's `opy-cli compile main.opy` (Rust, see §3) targets structural output parity with `overpy@9.7.17`.

### 1.5 Known limitations
- Dynamically typed. Type checking ([#123](https://github.com/Zezombye/overpy/issues/123)) and typed variables ([#124](https://github.com/Zezombye/overpy/issues/124)) have been open since February 2020.
- No subroutine parameters or return values, no structs or classes ([#480](https://github.com/Zezombye/overpy/issues/480), opened 2026-11-15), and no `for x in array` ([#483](https://github.com/Zezombye/overpy/issues/483)).
- No compile-time error when the element limit is exceeded ([#485](https://github.com/Zezombye/overpy/issues/485)).
- Macro recursion is not caught ([#300](https://github.com/Zezombye/overpy/issues/300)).
- The text-based `#!define` carries the usual C-preprocessor hazards (the README tells users to add parentheses).
- `goto` is restricted. Some optimisations are unsound without strict mode.
- Translated strings stored in variables become arrays, which breaks string operations on them.
- JS macros and `#!postCompileHook` run arbitrary code at compile time, which is a supply-chain and sandboxing concern.
- The decompiler cannot auto-detect the input language ([#284](https://github.com/Zezombye/overpy/issues/284)).

### 1.6 Open issue themes ([issues](https://github.com/Zezombye/overpy/issues))
- Language-feature requests: structs and classes, `for in`, `$_` and `$#` shorthand, `#!waitlessLoopVariable`, semicolons, cursor menu, extended variable collection.
- Types: #123 and #124.
- Diagnostics and safety: #485 and #300.
- Size optimisation: #33, #238, #463.
- Editor: #479 (Workshop-language syntax colouring), #196 (template inserted on save).
- Translations rework (#408).

No open issue complains about compile speed. Performance is **UNVERIFIED**: no published numbers. One mitigating factor is that OverPy is a single-developer project.

---

## 2. OSTW: Overwatch Script To Workshop (Deltin)

- Repo: https://github.com/ItsDeltin/Overwatch-Script-To-Workshop. About 232 stars, 34 forks, 79 open issues, last push 2026-09-05, C# on .NET 8 (`net8.0`; runtime IDs `win-x64`, `win-x86`, `linux-x64`), more than 2,360 commits.
- Releases: [v3.5.0](https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/releases), 2026-09-05. Assets: `v3.5.0-win-x64.zip`, `-win-x86.zip`, `-linux-x64.zip`, `-crossplatform.zip` (about 3.4 MB each). A rolling "Master Build" pre-release also exists. `Program.cs` still says `VERSION = "v3.4.0"`.
- **Maintenance risk**: [#505 "The state of OSTW - Looking for maintainers"](https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/issues/505) (2024) says there are no active maintainers and that Season 11 broke many things. Releases still land occasionally (new heroes and maps, bug fixes).
- Docs: [wiki](https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/wiki), 28 pages.

### 2.1 Syntax and features (C#-like)
- File extensions: `.del`, `.ostw`, `.workshop`.
- Rules: `rule: "name" { ... }` with event, team, player and condition clauses.
- Variables: `globalvar` and `playervar`, typed or `define` (untyped).
- **Types**: `Number`, `String`, `Boolean`, `Player`, `Vector`, `Any`, arrays `T[]`, enums, structs (value types, recommended), classes (reference types, heap-allocated in Workshop arrays, **max 999 live objects**, manual `delete(obj)`), interfaces (partial, [#109](https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/issues/109)), and generics (there is a `GenericsTest.cs`). Casts use `<Type>expr`. Type aliases exist (#350).
- **Classes**: constructors, `public`/`private`/`protected`, inheritance `class B : A`, `virtual`/`override`, and `static`. Virtual calls can greatly inflate element count. Variables compile to `_objectVariable_N` arrays. The opt-in `track_class_generations` and `global_reference_validation` settings add runtime pointer validation, at a cost in elements.
- **Methods**: inline methods (with parameters and returns), **macros** (`T Name(...): expr;`, which emit no actions and so are usable in conditions), **subroutines** (`void S() "Rule Name" { }`, `playervar` scoped, `async S();` / `async! S();`), and parameter modes `in` and `ref`.
- **Recursion**: the `recursive` keyword. Parameters and locals become Workshop array stacks. Inline recursion adds a continuation variable. Recursive virtual methods add an object stack.
- **Lambdas and function types**: first-class function values ([wiki](https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/wiki/Lambdas-and-function-types)). Constant lambdas are inlined.
- Other features: dictionaries, ternary, `switch`, pattern matching over expanded enums, file imports, JSON data import, model and custom-text import, built-in **pathfinding** (pathmap editor, `.csv` to `.pathmap`), lobby settings (with a JSON schema via `--schema`), and "Workshop superset" mode (raw Workshop syntax accepted).
- Decompiler: Workshop to OSTW (`.ow` input, or `--decompile-clipboard <file>`).
- **Emulator and debugger**: the test project uses `Deltin.Deltinteger.Emulator` (`Compile(...).EmulateTick()`, `AssertVariable`). The wiki has a "Debugger" page. A **partial Workshop simulator already exists** in OSTW (**UNVERIFIED** how complete it is).
- Project config `ds.toml`: `out_file`, `optimize_output` (default true), `c_style_workshop_output`, `compile_miscellaneous_comments`, `use_tabs_in_workshop_output`, `entry_point`, `reset_nonpersistent`, `track_class_generations`, `global_reference_validation`, `reference_validation_type`, `abort_on_error`, `log_delete_reference_zero`, `new_class_register_optimization`, and others ([wiki](https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/wiki/%60ds.toml%60)).
- Editor: the VS Code extension "Overwatch Script To Workshop" spawns `Deltinteger(.exe) --langserver` (stdio LSP). The extension setting `ostw.deltintegerPath` must point at the downloaded binary. The server pushes custom notifications `workshopCode`, `elementCount` and `serverError`. A browser-wasm build (`@ostw/ostw`, `main.js`) powers a web editor.
- **Output reputation**: generally larger output than OverPy for equivalent logic, because of class heaps, stacks, validation and virtual dispatch. OverPy's own pitch centres on element savings. No head-to-head numbers are published (**UNVERIFIED**; this is what our benchmarks should settle). The element count can also be wrong ([#375 "Element count inaccuracy"](https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/issues/375)).

### 2.2 Headless invocation (benchmarking)
This is based on `Deltinteger/Deltinteger/Program.cs` on `master`. The CLI is **not designed for headless use**:
- `Deltinteger.exe <script.del|.ostw>` parses, prints diagnostics to stdout, then prints *"Press enter to copy code to clipboard..."*, calls `Console.ReadLine()`, and **writes the compiled code to the clipboard**, not to stdout or a file.
- `Program.Script()` builds `TranslateSettings(diagnostics, text)` from the file text only, so the `ds.toml` `out_file` setting and relative imports are probably **not** honoured in CLI mode (**UNVERIFIED**; test it).
- Other modes: `--langserver`, `--decompile-clipboard <out>`, `--schema`, `--editor`, `--ping`, `-verbose`, `-quiet`. A `.ow` argument decompiles (result goes to the clipboard), `.csv` converts to `.pathmap`, and `.pathmap` opens the editor.

Recommended benchmark harnesses, in order of fidelity:
```sh
# A. Crude wall-clock timing (Windows): feed stdin so ReadLine returns, then read the clipboard
unzip v3.5.0-win-x64.zip -d ostw/   # into a dedicated, empty directory
echo. | ostw\Deltinteger.exe path\to\main.del -quiet
powershell -c Get-Clipboard > out.ow        # on headless Linux the clipboard call may throw: "Internal exception"
# crossplatform zip: dotnet ostw/Deltinteger.dll main.del

# B. LSP driver: spawn `Deltinteger --langserver`, send initialize + didOpen(main.del),
#    wait for the custom `workshopCode` and `elementCount` notifications; measure didOpen -> workshopCode.
#    This honours ds.toml and imports the way users experience them.

# C. In-process C# harness: reference Deltinteger.dll, mirror Tests/TestUtils.cs:
#    LoadData.LoadFromFileSystem();
#    var d = new Diagnostics();
#    var ds = new DeltinScript(new TranslateSettings(d, text){ SourcedSettings = ... OptimizeOutput = true });
#    ds.WorkshopCode  // string;  ds.WorkshopRules  // rule list
```
Harness B is the fairest end-user comparison. Harness C isolates compiler time from .NET start-up. Report both cold time (including JIT) and warm time.

### 2.3 Limitations and issue themes ([issues](https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/issues))
- **Compiler exceptions instead of diagnostics**: #569, #520, #406, #399, #234 ("Add an error when exceeding the variable limit rather than throwing an exception"), #228, #491, #489.
- **Unhelpful errors**: #524, #329, #339 ("diagnostics should be constants in a centralized location").
- **Type-system holes**: #325 ("Operations always presume that a variable's type is Number, even when explicitly typed"), #359, #431, #322, #527.
- **Miscompilation**: #528 (struct array removal shifting), #413 (method calls in conditions do not refresh arguments), #361, #410, #249, #327, #521 (`.Format` with more than 3 values).
- **Missing features**: modules RFC (#219, open since 2020), nested types (#341), operator overloading (#347), base constructor calls (#110), interfaces (#109), `+=` for strings (#522), struct equality (#517).
- **LSP and UX**: #338 (no outline), #303, #301, #244, #260, #422 (no formatter), #506 (closest `ds.toml`), #525 (VSCodium), #530 (server fails when the path contains a space).
- **Distribution**: #400 (zip cannot be unpacked on Linux), a manual binary path, and a .NET runtime dependency.
- **Decompiler**: #353 (comments), #226, #239.

---

## 3. WrightKit

**What it is**: a new (created August 2026), very active, multi-repo **Rust** organisation, https://github.com/wrightkit. It builds tooling for the Overwatch Workshop and is explicitly **agent-oriented** (MCP, agent skills, "Language Provider Protocol"). Every repo shows 0 or 1 stars, so it has no visible community yet, but it releases several times a day. This is the **most direct competitor to OverRust in implementation language and positioning**.

| Repo | Role | Licence | Latest (2026-11) |
|---|---|---|---|
| [`wright`](https://github.com/wrightkit/wright) | User CLI: `check`, `lint` (`--fix` with validated diffs), `analyze` (element cost, hotspots, server-load risk, labelled exact/static/heuristic), `inspect`, `compile`, `convert --target opy`, `lookup`, `serve` (JSON-RPC and MCP), `agent install`, plus `wright-lsp`. JSON output and GitHub Actions annotations. | AGPL-3.0+ | v0.50.0 (2026-11-24) |
| [`workshop-rs`](https://github.com/wrightkit/workshop-rs) | Canonical raw-Workshop parse, validate and emit library and CLI. Catalog of actions, values and enums, locale conversion for every client locale, source preservation, element-count queries. On crates.io: `workshop-rs`, `workshop-rs-cli`. | MIT | v1.33.0 (2026-11-23) |
| [`opy-rs`](https://github.com/wrightkit/opy-rs) | Rust re-implementation of OverPy (no Node). Preprocessor, `__script__` JS macros in an embedded runtime, diagnostics with locations across includes, compile, partial decompile. Structural parity with `overpy@9.7.17`, verified by a differential oracle. On crates.io: `opy-cli`, `opy-rs`. | AGPL-3.0+ | v0.4.15 (2026-11-22) |
| [`deltin-rs`](https://github.com/wrightkit/deltin-rs) | Rust parser and type checker for OSTW. Compile is partial and reconstruct is not done. **Development paused.** | MIT | v0.1.5 (2026-09-09) |
| [`athena`](https://github.com/wrightkit/athena) | Runtime-behaviour **probes** captured from the real client, plus `athena-sim`, a **scheduler simulator** library (WASM-capable) that runs Workshop text with a JSON scenario and returns a timeline trace. | n/a | no release |
| `language-provider-protocol`, `setup-wright` (GitHub Action), `homebrew-tap`, `skills`, `workshop-md-converter`, `lint-rules`, `wrightkit.dev` | Ecosystem pieces | | |

Other details:
- Languages: Wright supports raw Workshop, OverPy (partial: check, compile, lint, analyze, inspect, convert, LSP) and recognises DEL/OSTW without supporting it. **It does not define its own language.** It is tooling around the existing languages.
- Install: `brew install wrightkit/tap/wright`, or `curl -fsSL https://install.wrightkit.dev/wright/install.sh | bash`, or `irm https://install.wrightkit.dev/wright/install.ps1 | iex` on Windows, or `cargo install opy-cli` / `cargo install workshop-rs-cli`.
- Running it, per the READMEs (not run locally):
  ```sh
  opy-cli compile main.opy [--format json]      # Node-free OverPy compile
  wright compile main.opy -o out.ow [--to LOCALE]
  wright analyze main.opy --format json         # element cost report (useful as an independent counter)
  workshop-rs-cli parse out.ow                  # validate any compiler's output
  ```
- Maturity: fast-moving, early pre-1.0 apart from workshop-rs, with no community adoption signal. `opy-cli`'s compile *speed* versus Node OverPy is **UNVERIFIED** (no published benchmarks; its `docs/README.md` mentions a private benchmark suite).
- Implication for OverRust: WrightKit owns the "Rust plus agents plus analysis for existing languages" niche. OverRust's differentiator has to be **a new statically typed language** with Rust ergonomics, plus a compiler that beats OverPy and OSTW output. We can also interoperate: `workshop-rs-cli` (MIT) can serve as an *external* output validator in CI, invoked as a binary, not linked or copied.

---

## 4. Other tools (brief)

| Tool | Notes | Status |
|---|---|---|
| [Workshop.codes Editor](https://workshop.codes/) | Browser editor for raw Workshop syntax with extras: folders, **mixins**, automatic variables, `each`-style helpers, autocomplete, wiki-linked docs. Raw Workshop superset rather than a new language (**UNVERIFIED** detail; no public spec found). This is the de-facto community hub (wiki, Discord). | Active |
| [owlang (vicerust)](https://github.com/vicerust/owlang) | VS Code LSP for raw `.ow` Workshop text (completion, highlighting). | Last push 2023 |
| [OWScript (adapap)](https://github.com/adapap/OWScript) | Python transpiler for a Python-like language. CLI `python OWScript.py in -s out -m`, npm wrapper `owscript`. | Dead since 2019 |
| [Omnium](https://github.com/Beier/Omnium), [OverTS](https://github.com/GKD-OW/OverTS), [overwatch-workshop-js](https://github.com/SnowLune/overwatch-workshop-js), [ramattra](https://github.com/bycruz/ramattra) (TypeScript-like, on hiatus), [OverwatchCS](https://github.com/jasonmeisel/OverwatchCS), [Overwatch-Code](https://github.com/Groodion/Overwatch-Code) (Java), [OverScript](https://github.com/fredi-68/OverScript) | TypeScript, JS, C# or Java front-ends. All small and abandoned. They show recurring demand for "a real language" but no staying power. | Inactive |
| [OWWvisualScripting](https://github.com/fredi-68/OWWvisualScripting) | Visual scripting. | Dead |
| OSTW libraries: [OSTWUtils](https://github.com/GrandeurHammers/OSTWUtils), [ostw-method-library](https://github.com/TrueCP6/ostw-method-library), [MenuLib_OSTW](https://github.com/Protowalker/MenuLib_OSTW) | Copy-paste libraries. Evidence that there is **no package manager**. | Small |
| Lua-to-Workshop | No notable project found (**UNVERIFIED** absence). | n/a |

---

## 5. Comparison table

| | OverPy | OSTW | WrightKit (opy-rs + wright) | **OverRust (target)** |
|---|---|---|---|---|
| Paradigm | Python-like imperative, rule-centric, macros | C#-like OOP (classes, structs, generics, lambdas, recursion) | No own language. Tooling for OverPy and raw Workshop | Rust-inspired, expression-oriented, ADTs, traits/generics (monomorphised), rule-centric |
| Type system | Dynamic; type checking requested since 2020 | Static but leaky (`define`/`Any`, #325) | Inherits OverPy (dynamic); type-checks OSTW in deltin-rs | Sound static types, inference, no implicit `Any` |
| Diagnostics | Warnings plus errors, some known-bug warnings; no element-limit error | LSP diagnostics, but frequent internal exceptions and unhelpful messages | Precise spans, JSON output, lint with fix previews | rustc/ariadne-style spans, codes, suggestions, fix-its |
| Decompile | Yes (all locales) | Yes (some bugs) | Partial (Workshop to OPY) | Planned: Workshop to OverRust |
| Editor | VS Code extension plus standalone LSP plus browser demo | VS Code plus LSP (manual binary path), web build | `wright-lsp`, MCP, GitHub Action | First-class LSP (rename, outline, inlay types, element-cost hints), formatter |
| Optimisation | Strong peephole, constant folding, size modes, string compression | Optional optimisation; heavy runtime constructs inflate output | Matches OverPy; cost analysis | IR-level DCE, CSE, inlining, variable/register allocation, size-tuned codegen |
| Multi-file | `#!include` (textual) | `import` (no modules, #219) | Follows the source languages | Real module system plus package manager |
| Output locales | All | English plus some i18n (**UNVERIFIED** breadth) | All (workshop-rs) | All |
| Runtime | Node | .NET 8 | Native Rust | Native Rust (plus WASM for web) |
| Speed (data) | None published | None published | None published | Benchmark per §7 |
| Output size (data) | Generally smallest; no public numbers | Generally larger; element count sometimes inaccurate (#375) | Same as OverPy | Target: at most OverPy's element count on the shared corpus |
| Simulator | No | Emulator in tests, plus a debugger | `athena-sim` scheduler simulator | Planned |

---

## 6. Opportunities for OverRust

1. **Sound static typing.** Neither incumbent has it: OverPy is dynamic (#123 and #124, six years old) and OSTW's types leak (#325, `define`). Offer inference, `Option`-like null handling, typed player/global variables, typed arrays, enums with payloads lowered to arrays, and compile-time unit checks for vectors versus numbers.
2. **Workshop limits as compile errors.** Element count, variable count (128 globals and 128 per player), string length and placeholder limits, subroutine count, and action limits per rule should all be checked statically with exact counts. OverPy #485 and OSTW #234 and #375 show this is wanted. Show per-rule and per-function cost in the LSP as inlay hints.
3. **Diagnostics quality.** Replace OSTW's internal-exception class of bugs with error recovery, stable error codes, explanations (`--explain`) and suggestions. Back this with fuzzing, so there are no panics.
4. **Functions with parameters and returns, without OSTW's bloat.** Lower calls to subroutines with caller-saved variable allocation, inline small functions, and make recursion explicit and costed. OverPy has no subroutine parameters at all.
5. **Zero-cost abstractions.** Use structs, traits and generics with monomorphisation and no runtime heap by default (OSTW classes cap at 999 objects, require manual `delete` and validation code). Offer an opt-in arena when a heap is truly needed.
6. **A real module and package system.** Neither tool has one (OSTW #219; OverPy uses textual includes). Provide `overrust.toml` and a registry, or git dependencies, for libraries such as menus, HUD and pathfinding, which today are copy-pasted.
7. **Deterministic, hermetic builds.** No arbitrary JS at compile time, unlike OverPy's `__script__` and post-compile hooks. Offer sandboxed `const fn` or compile-time evaluation instead.
8. **Speed and incremental compilation.** Use salsa-style incremental queries for the LSP, a single static binary, millisecond rebuilds, and a watch mode. Both incumbents pay Node or .NET start-up costs.
9. **A formatter and linter** (`overrust fmt` and `overrust lint`). OSTW #422 asks for a formatter; OverPy has none.
10. **A simulator and test runner** (`overrust test`). Execute rules tick by tick in a deterministic simulator with property tests. OSTW has an internal emulator and WrightKit has `athena-sim`; neither is exposed as a user-facing unit-test framework for the source language.
11. **Better optimisation.** Use a typed IR enabling CSE, condition hoisting, variable packing into array slots, string deduplication and compression, dead-rule elimination, and constant-table compression. Benchmark against OverPy's size modes.
12. **Decompile and migrate tooling.** Provide Workshop-to-OverRust and best-effort OverPy-to-OverRust converters, so existing projects (see §7) can move over.
13. **Distribution.** Ship one binary via cargo, winget, scoop and brew, plus a VS Code extension that bundles the server (OSTW requires a manual path and breaks on paths with spaces, #530), and a WASM playground.
14. **Agent readiness.** WrightKit is pushing MCP and agent workflows, so OverRust should at least offer JSON diagnostics and machine-readable cost reports.

---

## 7. Benchmarking plan

### 7.1 Corpus

| Project | Language | Size / notes |
|---|---|---|
| [Zezombye/overpy `examples/`](https://github.com/Zezombye/overpy/tree/master/examples) and `src/tests/*.opy` | OverPy | 107 `.opy` files in the repo. Multi-file `examples/meipocalypse/` (about 10 files), `Zencopter`, `lucioball_all_heroes`. Feature-coverage tests. |
| [Overwatch-1-Emulator/ow1-emulator](https://github.com/Overwatch-1-Emulator/ow1-emulator) | OverPy | About 2.6 MB repo, 22 stars. A large, heavy real-world mode. |
| [WallerTrevor/zombies](https://github.com/WallerTrevor/zombies) | OverPy | About 62 MB repo (check how much is source). Actively updated. |
| [tylovejoy/genji-framework](https://github.com/tylovejoy/genji-framework) | OverPy | A parkour framework. |
| [OWBastion/Bastion](https://github.com/OWBastion/Bastion) ("Bastion Escape 3"), [OWBastion/plants-vs-zombies](https://github.com/OWBastion/plants-vs-zombies) | OverPy | Medium to large. |
| [Genji-Ball-Team/GenjiBall-CE](https://github.com/Genji-Ball-Team/GenjiBall-CE), [deceptiveLlama/soldier_x](https://github.com/deceptiveLlama/soldier_x), [ballhallaa/ballkour](https://github.com/ballhallaa/ballkour), [sanykey/Overwatch-Zombie-Survival-Missions-Reforged](https://github.com/sanykey/Overwatch-Zombie-Survival-Missions-Reforged) | OverPy | Medium. |
| OSTW `Deltinteger.Tests/Assets/TestWorkshopScripts/` | Probably raw Workshop text used for round-trip tests (**UNVERIFIED**) | `OverwatchUnlimited3.ostw` (542 KB), `PokemonOverwatch.ostw` (203 KB), `RollForInitiative.ostw` (119 KB), `GetStickBuggedLol.ostw` (80 KB), `SUPERHOT.ostw` (30 KB). Large inputs for parse speed and decompile tests. |
| OSTW `Deltinteger/Modules/*.del` (PathfindEditor, Debug Tools, Container, Debug Camera), [`Examples/Jump-pad pathfinding`](https://github.com/ItsDeltin/Overwatch-Script-To-Workshop/tree/master/Examples), [OSTWUtils](https://github.com/GrandeurHammers/OSTWUtils), [MenuLib_OSTW](https://github.com/Protowalker/MenuLib_OSTW), [scorttt/overdub-ostw](https://github.com/scorttt/overdub-ostw) | OSTW | The OSTW corpus is thin on GitHub, and most OSTW modes are shared only as Workshop codes. The "Lava" example is referenced in the OSTW README. |

Check each project's licence before vendoring it. Prefer pinning by git SHA in a `bench/corpus.toml` and fetching at bench time, rather than committing third-party sources.

**Equivalent-program suite (essential for output-quality claims).** Hand-port 10 to 20 programs into OverRust, OverPy and OSTW with identical behaviour. Candidates: a HUD/menu system, a round state machine, a projectile physics loop, a pathfinding graph, string-heavy translation tables, recursion (flood fill), a class/struct-heavy inventory, large constant tables. Verify equivalence by pasting into the client, or with OSTW's emulator or `athena-sim`, used only as external black boxes.

### 7.2 Metrics
- **Output quality**: total element count (the in-game limit is 32,768), rule count, action count, condition count, global and player variable slots used, subroutine count, and output byte length. Count with **one independent counter** applied to every compiler's output: our own Workshop parser, cross-checked against `wright analyze --format json` or `workshop-rs-cli` and against in-game numbers for a few samples. Do not trust each tool's self-reported count (OSTW #375).
- **Compile wall time**: cold process (`hyperfine --warmup 3 --runs 20 'npx overpy compile -i main.opy -o /dev/null'`, using a local `node_modules/.bin/overpy` rather than npx in the timed loop) and warm in-process (OverPy JS API loop; OSTW C# harness C; OverRust library API).
- **Peak RSS**: `/usr/bin/time -v` on Linux (Maximum resident set size), or on Windows `Get-Process` peak working set, or a small `psutil` wrapper.
- **Incremental and LSP latency**: time from `didChange` to `publishDiagnostics` for a one-character edit in a large project (OverPy LSP, OSTW `--langserver`, `wright-lsp`, OverRust LSP).
- **Diagnostics quality** (qualitative, scored): a fixed set of 30 seeded errors (type mismatch, undefined variable, too many variables, string too long, wrong argument count, missing import). Score each tool on correct location, clarity, suggestion and absence of crashes.
- **Correctness**: the output must parse with an independent Workshop parser and paste into the client without errors (manual spot checks).

### 7.3 Procedure
1. Use a pinned toolchain: `overpy@9.7.21` (local `pnpm add -D`), OSTW `v3.5.0` zip in `bench/tools/ostw/`, and `opy-cli` at a pinned version via `cargo install --root bench/tools`.
2. A script (`bench/run.rs` or a Python file in `bench/`) iterates over the corpus and runs each compiler. It stores the outputs and then runs the independent counter. It emits CSV/JSON with the columns `project, tool, version, wall_ms_p50, wall_ms_p95, rss_mb, elements, rules, actions, conditions, gvars, pvars, bytes`.
3. Run on a fixed machine, with the CPU governor pinned and the median of 20 runs. Publish the results table in `docs/benchmarks.md` and track regressions in CI.
4. For OverPy-to-OverRust comparisons on real projects (which are not equivalent programs), compare only parse and compile speed. Compare output quality only on the hand-ported equivalent suite.

---

## Sources
- OverPy: https://github.com/Zezombye/overpy (README, `src/cli.ts`, `package.json`, issues); `npm view overpy` (9.7.21).
- OSTW: https://github.com/ItsDeltin/Overwatch-Script-To-Workshop (`Deltinteger/Deltinteger/Program.cs`, `Deltinteger.csproj`, `Deltinteger.Tests/TestUtils.cs`, `overwatch-script-to-workshop/src/languageServer.ts`, wiki pages Classes, ds.toml, Getting Started, Methods-Macros-and-Subroutines, Data types; releases; issues #505 and others).
- WrightKit: https://github.com/wrightkit (READMEs of wright, workshop-rs, opy-rs, deltin-rs, athena; `opy-rs/docs/language-support.md`; `wright/docs/cli.md`); crates.io entries `workshop-rs`, `workshop-rs-cli`, `opy-cli`, `opy-rs`.
- Others: https://workshop.codes/, https://github.com/vicerust/owlang, https://github.com/adapap/OWScript, https://github.com/bycruz/ramattra, https://github.com/Beier/Omnium, https://github.com/SnowLune/overwatch-workshop-js, the GitHub search for `language:OverPy` repos.
- Blizzard forums thread on OverPy: https://us.forums.blizzard.com/en/overwatch/t/overpy-a-high-level-language-for-the-workshop/558250
