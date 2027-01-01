# Packages

A package is a folder with an `overrust.toml`. A mode is a package; so is
a library of rules and functions other modes use. Packages come from Git
repositories or from folders next to yours. Dependencies are resolved the
same way on every machine, recorded in `overrust.lock`, and cost the mode
only what it uses.

```text
$ overrust new koth
created mode `koth`: koth/overrust.toml, koth/main.ovr, koth/README.md and koth/.gitignore
$ cd koth
$ overrust add https://github.com/someone/ow-zones
added `ow_zones` (version 1.3.0)
$ overrust check
$ overrust compile -o koth.txt
```

`check`, `compile`, `test`, `stats` and the other commands work in a
package folder, or any folder inside one, without naming a file. Given a
file, they use the dependencies of the package the file is in.

## The manifest: `overrust.toml`

```toml
[package]
name = "koth"            # lower case, digits and _, at most 16 characters
version = "0.1.0"        # needed only to be depended on by version
overrust = "1.0"         # the oldest compiler that can build it (a pre-release such as 1.0.0-rc.1 counts as 1.0.0); `overrust new` writes its own release
entry = "main.ovr"       # where its items start (default main.ovr; lib.ovr for a library)

[dependencies]
zones = { path = "../zones" }
kit   = { git = "https://github.com/someone/ow-kit", version = "1.2" }
fx    = { git = "https://github.com/someone/ow-fx", tag = "v0.4.0" }
art   = { git = "git@github.com:someone/ow-art.git", rev = "3f2a9c1" }
```

* A dependency is a `path`, or a `git` URL with one of `version`, `tag` or
  `rev`.
* The key (`kit`) is the name the program uses for it, and the prefix of
  its variables in the Workshop. Short names keep Workshop names short.
* `std` is built in and never listed.
* An unknown key, a malformed value or a duplicate is an error with its
  line and the nearest valid key.

Only `https://`, `ssh://` and `git@host:path` URLs are accepted. Plain
`http://`, `file://`, `ext::` and any URL that could be read as an option
are refused before Git runs.

## Versions

A version is a Git tag `vX.Y.Z` (`v1.2.0`). A requirement is a
**minimum**: `version = "1.2"` means 1.2.0 or newer, below 2.0.0
(`"0.3"` means below 0.4.0).

OverRust picks versions by minimal version selection: for each package,
the **smallest** version that meets every requirement in the graph, that
is the highest minimum anyone asks for. It never picks a newer version
because one was published. A dependency changes only when you change a
requirement, with `overrust update` or by hand.

* **One copy of each package.** A mode cannot hold two copies of a
  library: their variables would count twice against the 128 slots. Two
  requirements across a major version (1.x and 2.x) are an error that
  names both requirers.
* `tag` and `rev` pin exactly. Two different pins of one package are an
  error.
* A cycle is an error that shows the cycle.
* Path dependencies have no version; they are read as they are.

## The lockfile: `overrust.lock`

```toml
# Written by overrust. Commit it; do not edit it.
version = 1

[[package]]
name = "kit"
version = "1.2.0"
minimum = "1.2.0"
source = "git+https://github.com/someone/ow-kit"
commit = "9c1e04…"
hash = "sha256-…"
dependencies = []
```

Commit it with your mode. It records, for each Git package, the commit
the tag pointed to and a SHA-256 hash of the package's files (its `.ovr`
files and its manifest, read from Git objects, so line endings on Windows
cannot change it). It is sorted and has no timestamps: the same manifests
always write the same bytes.

* With a lockfile that still matches the manifests, a build uses the
  locked commits and needs no network.
* A moved tag cannot change a locked build: the commit is pinned. Adding,
  removing or updating another package does not change it either, unless the
  other package asks for a newer commit of the same repository: a note then
  names both commits. `overrust update` follows a moved tag that is no
  version (`beta`). To follow every moved tag, delete `overrust.lock`.
* For a tag that is no version (`--tag beta`, `v1.0.0-rc.1`) the entry also
  has `tags`, and the file is `version = 2`. OverRust 1.0.0-rc.9
  and older refuse such a file (``unknown key `tags` ``): update OverRust.
  Every other lockfile stays version 1.
* Files that do not match the hash are refused, both when fetched and
  when read from the cache.
* `--locked` fails instead of writing a changed lockfile (use it in CI);
  `--offline` fails instead of fetching.

## Commands

| Command | Does |
|---|---|
| `overrust new NAME [--lib]` | A folder with `overrust.toml`, `main.ovr` (or `lib.ovr`) with a test, a `README.md` and a `.gitignore`; a mode also gets a `settings` block. |
| `overrust add URL [--version R \| --tag T \| --rev C] [--name N]` | Adds a Git dependency. Without a version, the newest tag becomes the minimum. |
| `overrust add PATH [--name N]` | Adds a folder dependency. |
| `overrust remove NAME` | Removes it (and the lockfile, if nothing is left). |
| `overrust update [NAME]` | Raises version requirements to the newest tag of the same major version: the only way versions move. Follows a tag that is no version (`beta`) to where it points now. |
| `overrust fetch` | Resolves, writes the lockfile and downloads every package, for working offline later. |
| `overrust tree` | The dependency graph, with what each package costs: elements, rules, variables. |

The commands change `overrust.toml` only when asked to, keep its comments
and layout, and put it back as it was if the change does not resolve.

## Using a package

```rust
use kit::{Countdown, start_round};   // import items
use kit::announce as shout;          // under another name
use kit::*;                          // every pub item

rule "Begin" {
    start_round(30);
    kit::announce("Go!");            // or name it in place
}
```

* Only items marked `pub` can be used from outside their package
  (E0512).
* A package's own names come first: an import may not hide one of them
  (E0514), and a local variable still hides any item.
* A program may use only the packages its manifest lists, and a library
  only the ones its manifest lists (E0510).
* `use kit;` alone names the package without importing anything.

The files of one package (`mod util;`) share one namespace, as before.
Packages do not: two packages may both have a `state` or a `Tick`.

## What a dependency costs

The Workshop's limits are tight: 128 global and 128 player variables and
32,768 elements. So a dependency costs only what the mode reaches:

* A package the mode does not mention costs nothing, not even its rules.
* Once the mode mentions a package (`use kit::...` or `kit::name`), the
  package's rules run, and they and everything they use are kept.
* A function is inlined where it is called. Its elements count in the
  calling rule, once per call site.
* Variables and subroutines nothing reaches are dropped.

`overrust tree` shows the cost of each package. Here `kit` declares two
globals and a `Tick` rule, and `koth` calls `kit::announce` and uses a
`std::timer::Countdown`:

```text
$ overrust tree
koth  17 elements, 2 rules, 1 global and 1 player variables
`-- kit 0.1.0 (path ../kit)  7 elements, 1 rule, 1 global and 0 player variables
std::timer (built in)  0 elements, 0 rules, 0 global and 0 player variables
```

`kit`'s unused global is gone, `announce` counts in `koth`'s rule where it
is inlined, and `std` costs nothing of its own: the countdown's variable
is `koth`'s.

A dependency's variables and subroutines are named with its prefix in the
Workshop (`kit_state`, at most 32 characters), and its rules are named
`kit: Tick`. A library may not pin variable slots (`#[index]`, E0517) or
set lobby settings (E0516): those belong to the mode.

## The standard library

`std` is built into the compiler, so it works offline, in the browser
playground and always matches the compiler. See [std.md](std.md).

## The cache and security

Packages are cached in `~/.overrust/cache` (`%USERPROFILE%\.overrust\cache`
on Windows), or `$OVERRUST_HOME/cache`:

* `git/` holds one bare repository per URL;
* `src/NAME-COMMIT/` holds a package's files, written once, read-only.

Deleting the cache is always safe: the next build fetches again and
checks the hashes.

OverRust runs the `git` you have installed, with fixed arguments: only the
https and ssh protocols are enabled, prompts are off, and URLs follow
`--`. Packages are plain source: there are no build scripts and nothing
runs when a package is fetched or compiled. A package with symbolic
links, submodules, paths that leave its folder, case-colliding names or
more than 16 MiB of source is refused.

## The browser

The playground compiles a single program, with the standard library (it
is part of the compiler). It does not fetch packages: build a mode with
dependencies with the command-line compiler, and paste its Workshop
output.
