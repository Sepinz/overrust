"""The harness's own tests: python -I verify/modequal/test_modequal.py

Most need no compiler. Those marked `needs the compiler` run rc5.exe (or MODEQUAL_EXE) and are skipped
when it is missing."""

import os
import shutil
import sys
import tempfile
import time
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

import mode as modes        # noqa: E402
import mutate               # noqa: E402
import report               # noqa: E402
import rulesize             # noqa: E402
import tracelog             # noqa: E402
from context import FAIL, KNOWN, NOT_RUN, PASS, worst     # noqa: E402
from tool import Runner, execute, quote, rel             # noqa: E402

EXE = os.environ.get("MODEQUAL_EXE", r"C:\OverRust-durable\bin\left-rounds\rc5.exe")


def act(tick, action, args, thread='rule "r"', frames=None):
    return {"kind": "action", "time": tick / 62.5, "tick": tick, "thread": thread, "action": action,
            "args": args, "frames": frames or []}


def start(tick, thread):
    return {"kind": "start", "time": tick / 62.5, "tick": tick, "thread": thread}


class Trace(unittest.TestCase):
    def test_log_counts_and_windows(self):
        log = tracelog.actions({"entries": [act(10, "Big Message", ["{}", '"Team 1 captured the hill!"']),
                                            act(70, "Big Message", ["{}", '"Team 2 captured the hill!"'])]})
        self.assertEqual(tracelog.match(log, {"action": "Big Message", "text": "captured"}), (2, True))
        self.assertEqual(tracelog.match(log, {"action": "Big Message", "text": "Team 1", "count": 1}), (1, True))
        self.assertEqual(tracelog.match(log, {"action": "Big Message", "max": 0}), (2, False))
        self.assertEqual(tracelog.match(log, {"action": "Big Message", "text": "OVERTIME", "max": 0}), (0, True))
        self.assertEqual(tracelog.match(log, {"action": "Big Message", "after": 1.0}), (1, True))
        self.assertEqual(tracelog.match(log, {"action": "Small Message"}), (0, False))
        self.assertIn("exactly 1", tracelog.describe({"action": "X", "count": 1}))
        self.assertIn("0 to 0", tracelog.describe({"action": "X", "max": 0}))

    def test_rules_and_subroutines_reached(self):
        t = {"entries": [start(0, 'rule "Setup"'), start(60, 'rule "Joined" [player 0]'),
                         act(0, "Call Subroutine", ['"spawn"'])]}
        self.assertEqual(tracelog.rules_reached(t), ({"Setup", "Joined"}, {"spawn"}))

    def test_peaks_follow_destroys_and_leavers(self):
        t = {"entries": [
            act(0, "Create HUD Text", ["{}", '"a"']), act(0, "Create Effect", ["{}", "Ring"]),
            act(0, "Destroy Effect", ["0"]),                      # no entity: not counted
            act(1, "Create Dummy Bot", ["Ana", "Team 2", "3"]),
            start(2, 'rule "Joined" [player 5]'),
            act(2, "Create HUD Text", ["Player 5", '"b"'], 'rule "Joined" [player 5]'),
            act(3, "Destroy Dummy Bot", ["Team 2", "3"]),        # the bot's own text goes with it
            act(4, "Create Icon", ["{}"]), act(5, "Destroy Icon", ["#ab12"]),
        ]}
        self.assertEqual(tracelog.peaks(t), (2, 2))
        t["entries"].append(act(6, "Create HUD Text", ["{}", '"c"']))
        self.assertEqual(tracelog.peaks(t), (2, 2))


class RuleSize(unittest.TestCase):
    def test_counts_by_kind(self):
        text = '''rule("r")
{
	event
	{
		Ongoing - Global;
	}

	conditions
	{
		Compare(Global Variable(a), ==, 1);
	}

	actions
	{
		Set Global Variable(b, Add(Global Variable(a), 2));
		Small Message(Event Player, Custom String("hi"));
		Set Player Variable(Event Player, x, Player Variable(Event Player, y));
		End;
	}
}
'''
        [(title, kb, n)] = rulesize.estimate(text)
        self.assertEqual(title, "r")
        self.assertEqual(n["steps"], 5)
        self.assertEqual(n["globals"], 2)
        self.assertEqual(n["players"], 1)
        self.assertEqual(n["references"], 2)
        self.assertEqual(n["numbers"], 2)
        self.assertEqual(n["texts"], 1)
        self.assertEqual(n["text_bytes"], 2)
        self.assertGreater(kb, 0)


SOURCE = '''// a comment with a > b and Team::Team1
const N: Number = 10;
global s: Number;
rule "r" when s > 0 && !done() {
    s = 0;
    s += 1;
    small_message(all_players(), format!("x > {} != y", s));
    if s == 1 { declare_team_victory(Team::Team1); }
    s = min(s - 1, 3);
}
'''


class Mutation(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp()
        self.path = os.path.join(self.dir, "main.ovr")
        modes.write(self.path, SOURCE)

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def test_sites_skip_comments_and_strings(self):
        lines, per = mutate.sites(self.path)
        everything = [new for items in per.values() for i, new, what in items]
        for new in everything:
            if new:
                self.assertTrue(new.count('"x > {} != y"') or "format" not in new)
        self.assertFalse([i for items in per.values() for i, new, what in items if i == 0], "the comment line")
        self.assertTrue(any("s >= 0" in n for i, n, w in per["comparison"]))
        self.assertTrue(any("||" in n for i, n, w in per["logic"]))
        self.assertTrue(any("&& done()" in n for i, n, w in per["negation"]))
        self.assertFalse(any("format(" in n for i, n, w in per["negation"]), "a macro's ! is no negation")
        self.assertTrue(any("Team::Team2" in n for i, n, w in per["team"]))
        self.assertTrue(any("max(" in n for i, n, w in per["min-max"]))
        self.assertTrue(any("= 11;" in n for i, n, w in per["number+1"]))
        self.assertEqual(len(per["dropped reset"]), 1)
        self.assertEqual(len(per["dropped step"]), 1)

    def test_choose_round_robin(self):
        m = modes.Mode("t", self.dir, self.path, [self.path])
        chosen, total = mutate.choose(m, 8)
        self.assertEqual(len(chosen), 8)
        self.assertEqual(len({c[0] for c in chosen}), 8, "eight kinds before any kind twice")
        self.assertGreater(total, 8)
        planted = mutate.plant(chosen[0])
        self.assertNotEqual(planted[self.path], SOURCE)


class Modes(unittest.TestCase):
    def test_locate_copy_and_scenarios(self):
        d = tempfile.mkdtemp()
        try:
            folder = os.path.join(d, "m")
            modes.write(os.path.join(folder, "main.ovr"), "global g: Number;\n")
            modes.write(os.path.join(folder, "lib.ovr"), "fn f() {}\n")
            modes.write(os.path.join(folder, "scenarios", "scenarios.ovr"),
                        "#[test(players: 3, seconds: 20)]\nfn scen_a() { }\n")
            modes.write(os.path.join(folder, "scenarios", "scenarios.toml"),
                        '[[scenario]]\ntest = "scen_a"\ncovers = "a"\n[[scenario.log]]\naction = "X"\n')
            m = modes.locate(folder)
            self.assertEqual(m.name, "m")
            self.assertEqual([os.path.basename(s) for s in m.sources], ["lib.ovr", "main.ovr"])
            [s] = m.scenarios
            self.assertEqual((s.test, s.players, s.seconds, len(s.log)), ("scen_a", 3, 20.0, 1))
            entry = modes.copy_mode(m, os.path.join(d, "copy"))
            text = modes.read(entry)
            self.assertTrue(text.startswith("global g: Number;"))
            self.assertIn("fn scen_a()", text)
            self.assertFalse(os.path.exists(os.path.join(d, "copy", "scenarios")))
            self.assertEqual(modes.read(os.path.join(folder, "main.ovr")), "global g: Number;\n", "untouched")
            modes.write(os.path.join(folder, "scenarios", "scenarios.toml"), '[[scenario]]\ntest = "nope"\n')
            with self.assertRaises(SystemExit):
                modes.locate(folder)
        finally:
            shutil.rmtree(d, ignore_errors=True)


class Verdicts(unittest.TestCase):
    def test_worst(self):
        self.assertEqual(worst(PASS, PASS), PASS)
        self.assertEqual(worst(PASS, NOT_RUN), KNOWN)
        self.assertEqual(worst(KNOWN, FAIL, PASS), FAIL)
        self.assertEqual(worst(), PASS)

    def test_command_text(self):
        self.assertEqual(quote("a b"), '"a b"')
        self.assertEqual(quote("*"), '"*"')
        self.assertEqual(quote("main.ovr"), "main.ovr")
        root = tempfile.gettempdir()
        self.assertEqual(rel(os.path.join(root, "x", "y.ovr"), root), "x/y.ovr")
        self.assertEqual(report.c(["c1", "c2"]), "[c1] [c2]")


class Processes(unittest.TestCase):
    def test_a_command_past_its_limit_dies(self):
        code = "import subprocess, sys, time; subprocess.Popen([sys.executable, '-c', 'import time; time.sleep(60)']); time.sleep(60)"
        t = time.monotonic()
        rc, out, err, late, seconds = execute([sys.executable, "-I", "-c", code], HERE, 1.5)
        self.assertTrue(late)
        self.assertLess(time.monotonic() - t, 20)

    def test_runner_records_commands(self):
        r = Runner(sys.executable, HERE, limit=20)
        res = r.run(["-I", "-c", "print('hi')"])
        self.assertTrue(res.ok)
        self.assertEqual(res.out.strip(), "hi")
        self.assertEqual(res.cmd, "c1")
        self.assertIn("print('hi')", r.line("c1"))


@unittest.skipUnless(os.path.isfile(EXE), "needs the compiler")
class WithCompiler(unittest.TestCase):
    """A fault the scenarios must catch, and a harmless copy they must pass, on koth-std."""

    def setUp(self):
        self.out = tempfile.mkdtemp()

    def tearDown(self):
        shutil.rmtree(self.out, ignore_errors=True)

    def run_tests(self, replace=None):
        m = modes.locate(os.path.join(modes.REPO, "examples", "koth-std"))
        dest = os.path.join(self.out, "m")
        entry = modes.copy_mode(m, dest, replace=replace)
        r = Runner(EXE, modes.REPO, limit=120)
        res = r.run(["test", os.path.basename(entry), "--message-format", "json", "-q"], cwd=dest)
        from context import parse_tests
        return m, parse_tests(res)

    def test_scenarios_pass_and_a_fault_is_caught(self):
        m, ok = self.run_tests()
        self.assertTrue(ok)
        self.assertTrue(all(v["result"] == "passed" for v in ok.values()), ok)
        src = modes.read(m.entry)
        bad = src.replace("progress = min(progress + CAPTURE_RATE", "progress = min(progress - CAPTURE_RATE")
        self.assertNotEqual(bad, src)
        _, res = self.run_tests({m.entry: bad})
        self.assertTrue(any(v["result"] == "failed" for v in res.values()))


if __name__ == "__main__":
    unittest.main(verbosity=1)
