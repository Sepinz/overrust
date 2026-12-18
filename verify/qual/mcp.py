"""A small client for `overrust mcp`: newline-delimited JSON-RPC on stdin and stdout."""

import json
import queue
import subprocess
import threading
import time

from proc import Child


class Silent(Exception):
    """The server did not answer in time, or went away."""


def call(command, cwd, calls, limit):
    """Initialise, make each (tool, arguments) call, and return the text of each answer. Raises Silent."""
    p = Child(command, cwd=cwd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    inbox = queue.Queue()

    def read():
        try:
            for line in p.stdout:
                try:
                    inbox.put(json.loads(line))
                except ValueError:
                    continue
        except OSError:
            pass
        inbox.put(None)
    threading.Thread(target=read, daemon=True).start()

    def send(m):
        try:
            p.stdin.write((json.dumps({"jsonrpc": "2.0", **m}) + "\n").encode())
            p.stdin.flush()
        except OSError as e:
            raise Silent(f"the server is gone: {e}") from e

    def answer(i):
        end = time.monotonic() + limit
        while True:
            try:
                m = inbox.get(timeout=max(0.01, end - time.monotonic()))
            except queue.Empty:
                raise Silent(f"no answer to request {i} in {limit} s") from None
            if m is None:
                raise Silent("the server ended")
            if m.get("id") == i:
                return m
    try:
        send({"id": 0, "method": "initialize", "params": {"protocolVersion": "2024-11-05", "capabilities": {},
                                                          "clientInfo": {"name": "qual", "version": "1"}}})
        answer(0)
        send({"method": "notifications/initialized"})
        out = []
        for i, (tool, args) in enumerate(calls, 1):
            send({"id": i, "method": "tools/call", "params": {"name": tool, "arguments": args}})
            m = answer(i)
            if "error" in m:
                raise Silent(f"{tool} answered with an error: {m['error']}")
            out.append("".join(c.get("text", "") for c in m["result"].get("content", [])))
        return out
    finally:
        p.end()
