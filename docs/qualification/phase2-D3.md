# Qualification: OverPy scripts and post-compile hooks (Phase II D3)

_2026-12-04, branch `p2/overpy` from `phase2/main` `44ba474`._

What OverPy does was observed by running OverPy 9.7 on probe programs as a
black box (`probes/` in the evidence folder); its source was not read. One
probe printed the text of OverPy's `vect` helper; that output is not kept,
and the helper here is written from the observed behaviour alone (an
object with `x`, `y`, `z` whose string is `vect(x,y,z)`).

## What it adds

* **`__script__`** runs with `--allow-scripts` (`compile`, `check` and the
  other commands, and `migrate`), by Node.js 22.13 or later (`node` on the
  path, or `OVERRUST_NODE`). As observed:
  * it runs only as the whole body of a `#!define`; anywhere else it is
    an error (OverPy: unknown function);
  * the script is found from the folder of the file defining the macro;
  * each argument is its text, evaluated as JavaScript, so `1+2` is 3 and
    `["p", 'q']` an array, and defines in it are not expanded;
  * the script sees `vect`, `Hero`, `Gamemode`, `Color`, `Team` and
    `Button` (with OverPy's spellings: `Color` and `Button` keys have `_`
    between letters, `Color.W_H_I_T_E`) and `console`, and no `require`
    or `process`, in a new context at each use;
  * it must end with a string; a number, array, object, boolean or
    `undefined` is an error;
  * the result is read where the macro is used: an expression, several
    statements (later lines indented from the use), an `if` with its
    block, rules and `#!define`s at the top level, or values and
    `#!define` lines inside a multi-line array.
* **`#!postCompileHook`** runs with `--allow-hooks` over the compiled
  text, which it sees as `content`; it must end with a string, which is
  the output (empty is allowed). Its file is found from the main file's
  folder, wherever the directive is. A second one is an error (E0982), as
  in OverPy. `migrate` refuses it: it edits Workshop text.
* Without the flags both are refused as before (E0970, E0973), now with
  the flag to allow them.
* **Trust, not a sandbox.** Allowing scripts is running the program
  author's code; Node's `vm` and its permission model are not a
  boundary against a hostile script (a script reaches Node's `process`
  through any object it is given). What is limited, and tested: one
  `node` process per compile, with `--permission`, so a script cannot
  read or write files or start programs even with `process`; `node`
  is started with only `PATH`, `SystemRoot`, `windir`, `TEMP` and `TMP`
  of the caller's environment, so a script does not see the caller's
  tokens; an answer that is garbled or longer than 256 MiB is an
  error, not a crash; the compiler stops waiting 10 s after a script's
  time, even if `node` stalls. A script can reach the network; OverPy's
  interpreter cannot. Each script is stopped after 30 s
  (`OVERRUST_SCRIPT_TIMEOUT_MS`, refused if not a number), as OverPy
  stops one that does not end. Node.js 22.13 or later is needed for
  `--permission` (22.0 to 22.12 call it `--experimental-permission`).
* **A `#!define` inside brackets** is read as a directive, as OverPy reads
  it (observed); OverRust read the line as a comment, so its macro was
  unknown. Script results rely on this, and ordinary files get it too.
* E0981 (a script fails or cannot be read), E0982, E0983 (the hook
  fails: no output). After a failed macro a placeholder stands for its
  value, so the use reports nothing more.

## Review

An independent review (no HIGH findings) led to these changes before
merging, each with a test:

* a `#!define` on the first line of a script's result was read as a
  comment; directive lines leading a result are now read;
* a directive line inside a macro's argument list was passed on as
  part of the argument (and to the script as JavaScript); it is now
  read as a directive, as everywhere else in brackets;
* the environment, answer length, stalled-runner and timeout-value
  findings above, and the documented claim, which said more than the
  runner gives;
* after a failed script in `if a: f()` the placeholder is `pass`, not
  a value, and the run limit (10,000 scripts) leaves a placeholder
  too, so neither reports a second error.

Not changed: a `#` comment inside a multi-line macro argument reaches
the script as part of its text (a JavaScript error there); what
OverPy does with one was not observed. Each script has its own time
limit, with none for the whole compile.

## Differences that remain

* OverPy refuses a script with a `\n` escape inside a string literal
  ("unexpected end of string", observed); Node.js runs it.
* A hook sees OverRust's output, not OverPy's text: a hook replacing
  particular text may match something else or nothing.
* Rules written by a script take `$file` from the script's result, not
  the file using the macro.
* The design planned to accept hooks that only reformat without the flag.
  Whether a hook only reformats cannot be known without running it, so
  every hook needs `--allow-hooks`.

## Checks

RESULTS

Evidence: `C:\OverRust-durable\qual\overpy-d3-2026-12-04\`.
