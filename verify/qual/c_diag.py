"""Oracle (e): the language server and the MCP server say what the command line says.

Each feature program gets one of: nothing, an error in the mode, an error in a test, a warning in the
mode. Then: the CLI's `check --message-format json` diagnostics of main.ovr (code and line) against the
language server's for the opened main.ovr; the CLI's `check` text (codes and lines) against MCP's
`overrust_check` on the same path; and the CLI's `test` verdicts against MCP's `overrust_test`.
Always without --flags: neither server takes compiler flags. Cannot see: diagnostics of other files in the language server; quick fixes, hovers and their text."""

import json
import os
import re

import forgework as fw
import lsp
import mcp
from core import Finding
from tool import Build, Work

INJECT = ["none", "mode error", "test error", "warning"]
SAID = re.compile(r"^(?:error|warning)\[([EW]\d+)\][^\n]*\n\s*--> ([^\n]+?):(\d+):\d+", re.M)
VERDICT = re.compile(r"^test (\S+) \.\.\. (ok|FAILED|ignored)", re.M)


def cases(ctx, seeds, start=0):
    return fw.cases("diag", ctx, seeds, start, run)


def inject(p):
    kind = INJECT[p.seed % len(INJECT)]
    q = fw.forge.Program(**vars(p))
    if kind == "mode error":
        q.mode = [x.replace("    out_f = f(3);", "    out_f = f(nosuch);") for x in p.mode]
    elif kind == "warning":
        q.mode = [x.replace("    out_f = f(3);", "    let unused_w = 3;\n    out_f = f(3);") for x in p.mode]
    elif kind == "test error":
        q.tests = [x.replace("    let a = ", "    let a = nosuch_t + ", 1) for x in p.tests]
        if q.tests == p.tests:
            q.tests = p.tests + ["#[test]", "fn right_broken() {", "    let z = nosuch_t;", "}"]
    return kind, q


def cli_json(build, w):
    r = build("check", "main.ovr", "--message-format", "json", cwd=w.path)
    out = set()
    for line in r.err.splitlines():
        if line.startswith("{"):
            m = json.loads(line)
            if os.path.basename(m.get("file") or "") == "main.ovr" and m.get("code"):
                out.add((m["code"], m["line"]))
    return out


def run(ctx, p):
    if not fw.fit(ctx, p):
        return []
    # The language server and MCP take no compiler flags: under --flags the CLI is asked without them too.
    plain = Build(ctx.exe.exe, ctx.exe.limit)
    kind, q = inject(p)
    files = q.files()
    found = []
    with Work(files) as w:
        mine = cli_json(plain, w)
        try:
            first, _, _ = lsp.session([ctx.exe.exe, "lsp"], w.path, files["main.ovr"], files["main.ovr"], ctx.exe.limit * 3)
            heard = {(d.get("code"), d["range"]["start"]["line"] + 1) for d in first if d.get("code")}
            if heard != mine:
                found.append(Finding("diag", "the language server and `check` disagree",
                                     f"{kind}: check says {sorted(mine)}, the server {sorted(heard)}", files,
                                     "overrust check main.ovr --message-format json; overrust lsp"))
        except lsp.Silent as e:
            found.append(Finding("hang", "hang: lsp", str(e), files, "overrust lsp"))
        path = os.path.join(w.path, "main.ovr")
        text = plain("check", "main.ovr", cwd=w.path)
        test = plain("test", "main.ovr", cwd=w.path, limit=ctx.exe.limit * 3)
        try:
            check_mcp, test_mcp = mcp.call([ctx.exe.exe, "mcp"], w.path, [("overrust_check", {"path": path}),
                                                                         ("overrust_test", {"path": path})],
                                           ctx.exe.limit * 4)
        except mcp.Silent as e:
            return found + [Finding("hang", "hang: mcp", str(e), files, "overrust mcp")]
        said = lambda t: {(c, os.path.basename(f), int(n)) for c, f, n in SAID.findall(t)}
        if said(text.out + text.err) != said(check_mcp):
            found.append(Finding("diag", "MCP's check and `check` disagree",
                                 f"{kind}: check {sorted(said(text.out + text.err))}, MCP {sorted(said(check_mcp))}",
                                 files, "overrust check main.ovr; overrust mcp overrust_check"))
        if set(VERDICT.findall(test.out + test.err)) != set(VERDICT.findall(test_mcp)):
            found.append(Finding("diag", "MCP's test and `test` disagree",
                                 f"{kind}: test {sorted(VERDICT.findall(test.out))}, MCP {sorted(VERDICT.findall(test_mcp))}",
                                 files, "overrust test main.ovr; overrust mcp overrust_test"))
    ctx.count(f"diag: programs compared ({kind})")
    return found
