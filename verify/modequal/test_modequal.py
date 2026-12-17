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

import live                 # noqa: E402
import mode as modes        # noqa: E402
import mutate               # noqa: E402
import report               # noqa: E402
import rulesize             # noqa: E402
import tracelog             # noqa: E402
from context import FAIL, KNOWN, NOT_RUN, PASS, worst     # noqa: E402
from tool import Runner, execute, quote, rel             # noqa: E402

EXE = os.environ.get("MODEQUAL_EXE", r"C:\OverRust-durable\bin\left-rounds\rc5.exe")
RC4 = os.environ.get("MODEQUAL_RC4", r"C:\OverRust-durable\bin\left-rounds\rc4.exe")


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


LIVE_TEXT = '''variables
{
	global:
		0: owner
		1: o
		2: name
}

rule("make")
{
	event
	{
		Ongoing - Global;
	}

	actions
	{
		Global.o = Global.owner;
		Global.name = Custom String("a, b. c");
		Create In-World Text(All Players(All Teams), (Global.o == 1) ? Global.name : Custom String("x.y"), Vector(0, 0, 0), 1, Do Not Clip, Visible To Position and String, Color(White), Default Visibility);
		Create HUD Text(Evaluate Once(Global.o), Global.o, Null, Null, Top, 0, Color(White), Color(White), Color(White), Visible To, Default Visibility);
		Event Player.hud[2] += 1;
	}
}
'''


class LiveArguments(unittest.TestCase):
    """C9 without the compiler: the parser, the provenance rule and the option table."""

    def scan(self, lines):
        smap = live.SourceMap({"sources": ["m.ovr"], "origins": [[0, 7, 5, -1], [0, 6, 5, -1]], "lines": lines})
        return live.scan(LIVE_TEXT, smap, {("global", "owner")})

    def test_temporary_of_the_creating_statement(self):
        found, n = self.scan([[18, 0], [19, 1], [20, 0], [21, 0]])
        self.assertEqual(n, 2)
        by = {(f["action"], f["variable"]): f for f in found}
        f = by[("Create In-World Text", "Global.o")]
        self.assertEqual((f["verdict"], f["argument"], f["source"]), ("FAIL", "1 (header)", "m.ovr:7"))
        self.assertNotIn(("Create In-World Text", "Global.name"), by, "the author's statement (line 6)")
        g = by[("Create HUD Text", "Global.o")]
        self.assertEqual(g["verdict"], "KNOWN", "the header is not re-evaluated under `Visible To`")
        self.assertEqual(len(found), 2, "Evaluate Once(Global.o) in visible_to is read once by choice")

    def test_unmapped_writes_are_glue_and_declared_variables_are_the_authors(self):
        found, _ = self.scan([[20, 0], [21, 0]])
        self.assertTrue(all("no source line" in f["how"] for f in found))
        self.assertEqual({f["variable"] for f in found}, {"Global.o", "Global.name"})
        none, _ = live.scan(LIVE_TEXT, live.SourceMap({"lines": []}), {("global", "o"), ("global", "name")})
        self.assertEqual(none, [])

    def test_w0114_makes_a_finding_known(self):
        err = ("warning[W0114]: the `header` argument of `create_hud_text` uses a value computed once, when the "
               "action runs: it will not update\n  --> c9\\p3_player_sub.ovr:10:37\n   |\n")
        said = live.warnings(err)
        self.assertEqual(said, {("p3_player_sub.ovr", 10, "header")})
        mk = lambda at, param: {"verdict": "FAIL", "at": at, "param": param, "how": "x"}  # noqa: E731
        hit, other_arg, other_line = mk(["p3_player_sub.ovr:10"], "header"), mk(["p3_player_sub.ovr:10"], "string"), \
            mk(["p3_player_sub.ovr:11"], "header")
        live.warned([hit, other_arg, other_line], said)
        self.assertEqual((hit["verdict"], hit.get("warned")), ("KNOWN", True))
        self.assertEqual((other_arg["verdict"], other_line["verdict"]), ("FAIL", "FAIL"))

    def test_parts_reads_and_writes(self):
        table = live.CREATIONS["Create HUD Text"][2]
        self.assertEqual(live.parts("Visible To Sort Order String and Color", table), {0, 1, 2, 3, 5, 6, 7, 8})
        self.assertEqual(live.parts("None", table), set())
        self.assertIsNone(live.parts("Direction and Turn Rate", table))
        self.assertEqual(live.parts("True", live.OTHERS["Start Scaling Player"][2]), {1})
        self.assertEqual(live.reads('Custom String("Global.x {0}", Global.leader.hill_time, 0.5)'),
                         {("global", "leader"), ("player", "hill_time")})
        self.assertEqual(live.reads("Evaluate Once(Global.a[Global.b]) + Event Player.c"), {("player", "c")})
        self.assertEqual(live.action("Global.x[Global.i] = 1;", 1)["writes"], ("global", "x"))
        self.assertEqual(live.action("Event Player.x -= 1;", 1)["writes"], ("player", "x"))
        self.assertIsNone(live.action("If(Global.x == 1);", 1)["writes"])
        self.assertEqual(live.action("Modify Player Variable(Event Player, k, Add, 1);", 1)["writes"],
                         ("player", "k"))
        self.assertEqual(live.action("For Global Variable(i, 0, 3, 1);", 1)["writes"], ("global", "i"))

    def test_declared_with_struct_fields(self):
        d = tempfile.mkdtemp()
        try:
            f = os.path.join(d, "m.ovr")
            modes.write(f, "struct Pair { left: Number, right: Box }\nstruct Box { w: Number }\n"
                           "global p: Pair;\nplayer score: Number = 0;\nglobal hill: Circle;\n")
            got = live.declared([f])
            for v in [("global", "p"), ("global", "p_left"), ("global", "p_right_w"), ("player", "score"),
                      ("global", "hill_center")]:
                self.assertIn(v, got)
        finally:
            shutil.rmtree(d, ignore_errors=True)


def controls():
    import tomllib
    with open(os.path.join(HERE, "c9", "expected.toml"), "rb") as f:
        return tomllib.load(f)["program"]


class LiveControls(unittest.TestCase):
    """C9's known positives and negative controls (c9/expected.toml) with rc.5 and rc.4, in every flag set.
    Needs the compilers; each one missing is skipped."""

    def check(self, exe, fixed=False):
        if not os.path.isfile(exe):
            self.skipTest(f"needs {exe}")
        out = tempfile.mkdtemp()
        try:
            r = Runner(exe, modes.REPO, limit=120, disk_path=out)
            for c in controls():
                with self.subTest(exe=os.path.basename(exe), program=c["file"]):
                    res = live.check_program(r, os.path.join(HERE, "c9", c["file"]), out)
                    self.assertTrue(all(x["ok"] for x in res["rows"]), res["rows"])
                    want = c.get("fixed", c["verdict"]) if fixed else c["verdict"]
                    self.assertEqual(res["verdict"], want, res["failures"])
                    for row in res["rows"]:
                        verdicts = {f["verdict"] for f in row["findings"]}
                        self.assertEqual(verdicts, set() if want == PASS else {want}, row["flags"])
                        if fixed and c.get("warned"):
                            self.assertTrue(all(f.get("warned") for f in row["findings"]), row["flags"])
                    if "reads" in c and want != PASS:
                        default = next(x for x in res["rows"] if x["flags"] == "default")
                        self.assertIn(c["reads"], {f["variable"] for f in default["findings"]})
        finally:
            shutil.rmtree(out, ignore_errors=True)

    def test_rc5(self):
        self.check(EXE)

    def test_rc4(self):
        self.check(RC4)

    def test_c1_fixed(self):
        """A build with the C1 fix: p1 and p2 pass, p3 is warned of (W0114). Set MODEQUAL_FIXED_EXE to another."""
        self.check(os.environ.get("MODEQUAL_FIXED_EXE", r"C:\OverRust-durable\bin\left-rounds\dev-7dc64ac4.exe"),
                   fixed=True)


if __name__ == "__main__":
    unittest.main(verbosity=1)
