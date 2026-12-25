"""Tests that no child outlives the harness: each case starts real processes that never end."""

import os
import re
import subprocess
import sys
import textwrap
import time
import unittest
from unittest import mock

import lsp
import proc
import tool

HERE = os.path.dirname(os.path.abspath(__file__))
HANG = "import time\nwhile True: time.sleep(0.1)"
# A process that starts another, prints both ids and never ends. The other ignores its parent's end.
FAMILY = ("import os, subprocess, sys, time\n"
          f"p = subprocess.Popen([sys.executable, '-c', {HANG!r}])\n"
          "print('pids', os.getpid(), p.pid, flush=True)\n" + HANG)


def gone(pid, seconds=10):
    end = time.monotonic() + seconds
    while proc.alive(pid):
        if time.monotonic() > end:
            return False
        time.sleep(0.02)
    return True


def pids(text):
    return [int(x) for line in re.findall(r"pids ([\d ]+)", text) for x in line.split()]


class Processes(unittest.TestCase):
    def check_gone(self, ids, count):
        self.assertEqual(len(ids), count)
        for pid in ids:
            self.assertTrue(gone(pid), f"{pid} is alive")

    def test_alive_tells_a_live_process(self):
        c = proc.Child([sys.executable, "-c", HANG])
        try:
            self.assertTrue(proc.alive(c.pid))
            self.assertTrue(proc.alive(os.getpid()))
        finally:
            c.end()
        self.check_gone([c.pid], 1)

    def test_a_child_over_its_memory_cap_fails_and_is_gone(self):
        before = proc.MEMORY
        proc.set_memory(200)
        try:
            grab = "x = bytearray(600 * 2 ** 20)\nprint('got it')"
            r = tool.run([sys.executable, "-c", grab], HERE, 30)
        finally:
            proc.MEMORY = before
        self.assertNotEqual(r.code, 0)
        self.assertNotIn("got it", r.out)
        r = tool.run([sys.executable, "-c", "x = bytearray(50 * 2 ** 20)\nprint('fine')"], HERE, 30)
        self.assertIn("fine", r.out)

    def test_a_hanging_child_dies_at_its_limit(self):
        r = tool.run([sys.executable, "-c", "import os\nprint('pids', os.getpid(), flush=True)\n" + HANG], HERE, 1.5)
        self.assertTrue(r.timed_out)
        self.check_gone(pids(r.out), 1)

    @unittest.skipUnless(proc.WINDOWS, "processor time is read on Windows only")
    def test_waiting_is_not_taken_for_an_endless_compile(self):
        spin, wait = (tool.run([sys.executable, "-c", x], HERE, 1.5) for x in ("while True: pass", HANG))
        self.assertTrue(tool.judged(spin).timed_out)
        with self.assertRaises(tool.Starved):
            tool.judged(wait)

    def test_a_child_of_a_child_dies_with_it(self):
        r = tool.run([sys.executable, "-c", FAMILY], HERE, 2)
        self.assertTrue(r.timed_out)
        self.assertLess(r.seconds, 8)
        self.check_gone(pids(r.out), 2)

    def test_a_child_of_a_child_that_ended_dies_too(self):
        code = FAMILY.replace("[sys.executable, '-c',", "stdin=-3, stdout=-3, stderr=-3, args=[sys.executable, '-c',")
        r = tool.run([sys.executable, "-c", code[:code.rindex("import time")]], HERE, 10)
        self.assertEqual((r.timed_out, r.code), (False, 0), r.err)
        self.check_gone(pids(r.out), 2)

    def test_an_exception_takes_the_child_along(self):
        seen = []

        def fail(child, *_args, **_kw):
            seen.append(child.pid)
            raise RuntimeError("no")
        with mock.patch.object(proc.Child, "communicate", fail), self.assertRaises(RuntimeError):
            tool.run([sys.executable, "-c", HANG], HERE, 60)
        self.check_gone(seen, 1)

    def test_a_language_server_that_never_answers_is_given_up_and_killed(self):
        made = []

        class Client(lsp.Client):
            def __init__(self, *args):
                super().__init__(*args)
                made.append(self.p.pid)
        with mock.patch.object(lsp, "Client", Client), self.assertRaisesRegex(lsp.Silent, "no answer to initialize"):
            lsp.session([sys.executable, "-c", HANG], HERE, "", "", 1)
        self.check_gone(made, 1)

    def test_a_language_server_that_only_chatters_is_given_up(self):
        chatter = ("import sys, time\nwhile True:\n    b = b'{\"jsonrpc\":\"2.0\",\"method\":\"x\"}'\n"
                   "    sys.stdout.buffer.write(b'Content-Length: %d\\r\\n\\r\\n%s' % (len(b), b))\n"
                   "    sys.stdout.flush()\n    time.sleep(0.005)")
        start = time.monotonic()
        with self.assertRaisesRegex(lsp.Silent, "no answer to initialize"):
            lsp.session([sys.executable, "-c", chatter], HERE, "", "", 1)
        self.assertLess(time.monotonic() - start, 10)

    def test_a_process_left_behind_is_reported(self):
        c = proc.Child([sys.executable, "-c", HANG])
        try:
            left = proc.survivors([c.args[0], getattr(sys, "_base_executable", sys.executable)], 0.2)
            self.assertIn(c.pid, [pid for pid, _ in left])
            self.assertTrue(gone(c.pid))
        finally:
            c.end()
        self.assertEqual(proc.survivors([sys.executable], 2), [])


class Harness(unittest.TestCase):
    """The harness itself, as another process, with a family of hanging children."""

    def start(self, body):
        code = f"import sys\nsys.path.insert(0, {HERE!r})\nsys.dont_write_bytecode = True\n" + textwrap.dedent(body)
        return subprocess.Popen([sys.executable, "-c", code, FAMILY], stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                text=True)

    RUN = """
        import threading, tool, proc
        real = proc.Child.communicate
        def loud(c, *a, **k):
            print(c.stdout.readline().decode(), end="", flush=True)
            return real(c, *a, **k)
        proc.Child.communicate = loud
        """

    def finish(self, p):
        try:
            p.wait(20)
        finally:
            p.kill()
            p.stdout.close()
            p.stderr.close()

    def test_killed_from_outside(self):
        p = self.start(self.RUN + """
        tool.run([sys.executable, "-c", sys.argv[1]], ".", 600)
        """)
        ids = pids(p.stdout.readline())
        self.assertEqual(len(ids), 2)
        self.assertTrue(all(proc.alive(i) for i in ids))
        p.kill()                            # TerminateProcess, or SIGKILL: no code of the harness runs
        self.finish(p)
        for i in ids:
            self.assertTrue(gone(i), f"{i} outlived the harness")

    def test_ctrl_c_stops_the_workers_and_their_children(self):
        p = self.start(self.RUN + """
        import _thread, time, types, run, core
        case = lambda n: core.Case("x", n, lambda c: tool.run([sys.executable, "-c", sys.argv[1]], ".", 600))
        o = types.SimpleNamespace(workers=2, deep=False, ends=time.monotonic() + 600)
        threading.Timer(3, _thread.interrupt_main).start()
        try:
            run.parallel(o, lambda c: run.guarded(c, None), [case(str(i)) for i in range(9)])
        except KeyboardInterrupt:
            print("stopped", proc.started(), flush=True)
        """)
        try:
            out, err = p.communicate(timeout=30)
        finally:
            p.kill()
        ids = pids(out)
        self.assertEqual(len(ids), 4, out + err)        # two workers, two processes each, and no third case
        self.assertIn("stopped []", out)
        for i in ids:
            self.assertTrue(gone(i), f"{i} outlived Ctrl+C")


    def test_a_case_that_never_ends_ends_the_run_with_its_stack(self):
        p = self.start(self.RUN + """
        import time, types, run, core
        run.CASE = (2, 2)
        case = lambda n: core.Case("x", n, lambda c: tool.run([sys.executable, "-c", sys.argv[1]], ".", 600))
        o = types.SimpleNamespace(workers=2, deep=False, ends=time.monotonic() + 600)
        try:
            run.parallel(o, lambda c: run.guarded(c, None), [case(str(i)) for i in range(4)])
        except run.Overrun as e:
            print("overrun", "in run" in str(e), "--- 0" in str(e), flush=True)
            run.os._exit(0)
        """)
        try:
            out, err = p.communicate(timeout=40)
        finally:
            p.kill()
        self.assertIn("overrun True True", out, err)
        for i in pids(out):
            self.assertTrue(gone(i), f"{i} outlived the case's limit")


if __name__ == "__main__":
    unittest.main()
