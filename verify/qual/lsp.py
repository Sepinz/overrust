"""A small client for `overrust lsp`: open, edit and close a document, and expect answers in time."""

import json
import os
import queue
import subprocess
import threading
import time

from proc import Child


class Silent(Exception):
    """The server did not answer in time, or went away."""


class Client:
    def __init__(self, command, cwd, limit):
        self.limit, self.ids, self.inbox, self.seen = limit, 0, queue.Queue(), []
        self.p = Child(command, cwd=cwd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        try:
            while True:
                length = None
                while (line := self.p.stdout.readline()) not in (b"\r\n", b""):
                    if line.lower().startswith(b"content-length:"):
                        length = int(line.split(b":")[1])
                if length is None:
                    break
                self.inbox.put(json.loads(self.p.stdout.read(length)))
        except (OSError, ValueError):
            pass
        self.inbox.put(None)

    def send(self, message):
        body = json.dumps({"jsonrpc": "2.0", **message}).encode()
        try:
            self.p.stdin.write(b"Content-Length: %d\r\n\r\n%s" % (len(body), body))
            self.p.stdin.flush()
        except OSError as e:
            raise Silent(f"the server is gone: {e}") from e

    def wait(self, want, what):
        end = time.monotonic() + self.limit
        while True:
            try:
                if time.monotonic() > end:      # chatter is no answer
                    raise queue.Empty
                m = self.inbox.get(timeout=max(0.01, end - time.monotonic()))
            except queue.Empty:
                raise Silent(f"no answer to {what} in {self.limit} s") from None
            if m is None:
                raise Silent(f"the server ended while {what} was open")
            self.seen.append(m)
            if "id" in m and "method" in m:             # a question of the server's own
                self.send({"id": m["id"], "result": None})
            elif want(m):
                return m

    def ask(self, method, params):
        self.ids += 1
        self.send({"id": self.ids, "method": method, "params": params})
        answer = self.wait(lambda m, i=self.ids: m.get("id") == i, method)
        if "error" in answer:
            raise Silent(f"{method} answered with an error: {answer['error']}")
        return answer["result"]

    def tell(self, method, params):
        self.send({"method": method, "params": params})

    def diagnostics(self, uri, version, what):
        """The diagnostics published for a document at `version` or later."""
        def fits(m):
            p = m.get("params", {})
            return m.get("method") == "textDocument/publishDiagnostics" and _same(p["uri"], uri) \
                and p.get("version", version) >= version
        return self.wait(fits, what)["params"]["diagnostics"]

    def close(self):
        self.p.end()


def _same(a, b):
    return os.path.basename(a) == os.path.basename(b)


def session(command, cwd, before, after, limit):
    """Open main.ovr as `before`, change it to `after`, ask for its symbols, change it back, close it.
    Returns the diagnostics of both versions. Raises Silent."""
    path = os.path.join(cwd, "main.ovr").replace("\\", "/")
    uri = "file:///" + path.lstrip("/")
    c = Client(command, cwd, limit)
    try:
        c.ask("initialize", {"processId": None, "rootUri": "file:///" + cwd.replace("\\", "/").lstrip("/"),
                             "capabilities": {"textDocument": {"publishDiagnostics": {"versionSupport": True}}}})
        c.tell("initialized", {})
        doc = {"uri": uri}
        c.tell("textDocument/didOpen", {"textDocument": {**doc, "languageId": "overrust", "version": 1, "text": before}})
        first = c.diagnostics(uri, 1, "the opened document")
        c.tell("textDocument/didChange", {"textDocument": {**doc, "version": 2}, "contentChanges": [{"text": after}]})
        second = c.diagnostics(uri, 2, "the edit")
        symbols = c.ask("textDocument/documentSymbol", {"textDocument": doc})
        c.ask("textDocument/hover", {"textDocument": doc, "position": {"line": 2, "character": 8}})
        c.tell("textDocument/didClose", {"textDocument": doc})
        c.ask("shutdown", None)
        return first, second, symbols
    finally:
        c.close()
