"""Tests of the harness itself: every expectation here must be able to fail.

Run with `python -I verify/qual/run.py --self-test`. No compiler is needed."""

import os
import re
import sys
import unittest
from types import SimpleNamespace

import c_budgets
import c_carry
import c_isolation
import c_left
import c_packages
import c_sweep
import core
import corpus
import gen
import lang
import owtext
import run
import shapes
from reduce import reduce
from tool import Work, final_globals
from tool import run as process

OW = """variables
{
	global:
		0: total
		1: _tmp0
	player:
		0: kills
		1: s_n
}

subroutines
{
	0: s
}

rule("l")
{
	event
	{
		Player Left Match;
		All;
		All;
	}
	actions
	{
		Call Subroutine(s);
		Global.total = 1;
	}
}

rule("s")
{
	event
	{
		Subroutine;
		s;
	}
	actions
	{
		Event Player.s_n = 2;
	}
}
"""


class Text(unittest.TestCase):
    def test_leaver_storage_is_found_through_a_call(self):
        text = owtext.parse(OW)
        self.assertEqual([r.title for r in text.rules], ["l", "s"])
        self.assertTrue(owtext.leaver_storage(text, {"total", "kills"}))

    def test_a_declared_variable_is_not_storage_of_the_compiler(self):
        self.assertFalse(owtext.leaver_storage(owtext.parse(OW), {"total", "kills", "s_n"}))

    def test_another_event_is_not_a_leaver(self):
        self.assertFalse(owtext.leaver_storage(owtext.parse(OW.replace("Left", "Joined")), {"total", "kills"}))

    def test_event_player_in_a_global_rule_is_found_through_a_call(self):
        text = OW.replace("Player Left Match;\n\t\tAll;\n\t\tAll;", "Ongoing - Global;")
        self.assertFalse(owtext.nobody_there(owtext.parse(text), {"total", "kills"}))
        self.assertTrue(owtext.nobody_there(owtext.parse(text.replace("s_n", "kills")), {"total", "kills"}))
        self.assertTrue(owtext.nobody_there(owtext.parse(text.replace("= 2", "= Slot Of(Event Player)").replace(
            "Event Player.s_n", "Global.total")), {"total", "kills"}))

    def test_undeclared(self):
        self.assertFalse(owtext.undeclared(owtext.parse(OW)))
        self.assertTrue(owtext.undeclared(owtext.parse(OW.replace("Global.total = 1", "Global.gone = 1"))))

    def test_limits(self):
        def text(n):
            return SimpleNamespace(globals={f"g{i}": i for i in range(n)}, players={}, subs={})
        self.assertFalse(owtext.over_limits(text(128)))
        self.assertTrue(owtext.over_limits(text(129)))
        self.assertTrue(owtext.over_limits(SimpleNamespace(globals={"a": 128}, players={}, subs={})))
        self.assertTrue(owtext.over_limits(SimpleNamespace(globals={"a": 1, "b": 1}, players={}, subs={})))

    def test_the_game_reference_names_live_actions(self):
        self.assertIn("Create HUD Text", owtext.LIVE)
        self.assertNotIn("Small Message", owtext.LIVE)


class LeftText(unittest.TestCase):
    """`changed_rules` ignores names and slots, and nothing else."""

    def changed(self, a, b):
        return c_left.changed_rules({"total", "kills"}, owtext.parse(a), owtext.parse(b))

    def test_names_are_free(self):
        self.assertFalse(self.changed(OW, OW.replace("s_n", "_tmp4")))

    def test_scope_is_not(self):
        self.assertTrue(self.changed(OW, OW.replace("Event Player.s_n", "Global._tmp0")))

    def test_numbers_are_not(self):
        self.assertTrue(self.changed(OW, OW.replace("s_n = 2", "s_n = 3")))

    def test_declared_names_are_not(self):
        self.assertTrue(self.changed(OW, OW.replace("Global.total = 1", "Global._tmp0 = 1")))

    def test_a_renamed_copy_is_free_and_a_changed_one_is_not(self):
        other = re.sub(r"\bs\b", "s_left", OW)
        self.assertFalse(self.changed(other, OW))
        self.assertTrue(self.changed(other.replace("= 2", "= 3"), OW))


    def test_a_dead_store_is_told_from_a_changed_one(self):
        self.assertTrue(c_left.only_stores("A\n  Global.? = 1;\nB", "A\nB"))
        self.assertFalse(c_left.only_stores("A\n  Global.? = 1;\nB", "A\n  Global.? = 2;\nB"))
        self.assertFalse(c_left.only_stores("A\n  Global.total = 1;\nB", "A\nB"))


class Reference(unittest.TestCase):
    def test_every_mode_generates_the_same_program_twice(self):
        for mode in gen.MODES:
            a, b = gen.generate(3, mode), gen.generate(3, mode)
            self.assertEqual(a.text(), b.text())
            self.assertNotEqual(a.text(), gen.generate(4, mode).text())

    def test_the_inlined_form_drops_the_attribute_only(self):
        files = gen.generate(5, "nowait").text()
        inlined = gen.inline(files)
        self.assertIn("#[subroutine]", "".join(files.values()))
        self.assertLess("".join(inlined.values()).count("#[subroutine]"), "".join(files.values()).count("#[subroutine]"))
        self.assertEqual([x for t in files.values() for x in t.splitlines() if "#[subroutine]" not in x],
                         [x for t in inlined.values() for x in t.splitlines() if "#[subroutine]" not in x])

    def test_the_evaluator_gives_up_rather_than_guess(self):
        self.assertTrue(issubclass(lang.TooBig, Exception))


class Reducer(unittest.TestCase):
    def test_keeps_what_shows_and_drops_the_rest(self):
        files = {"main.ovr": "".join(f"line {i}\n" for i in range(40))}
        small = reduce(files, lambda f: "line 7\n" in f["main.ovr"], 5)
        self.assertEqual(small["main.ovr"], "line 7\n")

    def test_gives_nothing_when_the_fault_is_not_there(self):
        files = {"main.ovr": "a\nb\n"}
        self.assertFalse(reduce(files, lambda f: False, 2))


class Isolation(unittest.TestCase):
    TESTS = [["#[test]", "fn a() {", "    s(1);", "    assert(total == 0);", "}"],
             ["#[test]", "fn b() {", "    s(2);", "}"],
             ["#[test]", "fn c() {", "    wait(1);", "    s(3);", "}"]]

    def test_every_variant_has_a_test_and_they_differ(self):
        seen = {name: "\n".join(x) for name, x in c_isolation.variants(self.TESTS, 1)}
        self.assertEqual(len(set(seen.values())), len(seen))
        for name, text in seen.items():
            self.assertIn("#[test", text, name)

    def test_beside_tests_leaves_the_functions(self):
        lines = ["fn h() {", "    x();", "}", "#[test]", "fn t() {", "    if a {", "    }", "}", "const A: Number = 1;"]
        self.assertEqual(c_isolation.beside_tests(lines), [*lines[:3], lines[-1]])

    def test_difference_names_the_line(self):
        self.assertIn("line 2", c_isolation.difference("a\nb", "a\nc"))
        self.assertIn("2 lines without, 3", c_isolation.difference("a\nb", "a\nb\nc"))


class Shapes(unittest.TestCase):
    def test_every_subroutine_is_run_by_a_rule(self):
        for seed in range(50):
            text = shapes.shape(seed).files["main.ovr"]
            for name in re.findall(r"#\[subroutine\]\nfn (\w+)", text):
                self.assertGreater(len(re.findall(rf"\b{name}\(", text)), 1, f"{seed}: {name}")


class Budgets(unittest.TestCase):
    def test_held_locals_are_all_read_after_the_wait(self):
        before, after = c_budgets.held(12, "total").split("wait(1);")
        self.assertEqual(before.count("let "), 12)
        for i in range(12):
            self.assertIn(f"a{i} * a{i}", after)

    def test_the_count_of_subroutines_is_the_one_asked(self):
        for n in (127, 128, 129):
            self.assertEqual(c_budgets.shared(0, ["died"], subs=n, body="").count("#[subroutine]"), n)

    def test_the_count_of_globals_is_the_one_asked(self):
        for who in (["died"], ["died", "init"]):
            self.assertEqual(len(re.findall("^global ", c_budgets.shared(12, who, 116), re.M)), 116)


class Sweep(unittest.TestCase):
    def test_a_change_of_meaning_has_no_reason(self):
        self.assertIsNone(c_sweep.why_changed(OW.replace("Left", "Joined"),
                                              OW.replace("Left", "Joined").replace("= 2", "= 3")))

    def test_a_change_of_names_has(self):
        self.assertIn("names", c_sweep.why_changed(OW, OW.replace("s_n", "s_m")))

    def test_a_left_rule_does_not_excuse_the_others(self):
        other = OW + OW[OW.index('rule("s")'):].replace('rule("s")', 'rule("x")').replace("Subroutine;\n\t\ts;", "Ongoing - Global;")
        self.assertIsNotNone(c_sweep.why_changed(other, other.replace("Global.total = 1", "Global.total = 4")))
        head, tail = other.split('rule("x")')
        self.assertIsNone(c_sweep.why_changed(other, head + 'rule("x")' + tail.replace("= 2", "= 3")))


class Corpus(unittest.TestCase):
    def test_ids_are_unique(self):
        ids = [k.id for k in corpus.ALL]
        self.assertEqual(len(ids), len(set(ids)))

    def test_a_wrong_value_is_wrong(self):
        p = SimpleNamespace(finals=lambda *_: {"gi": 6})
        with self.assertRaises(corpus.Wrong):
            corpus.gives(1, gi=21)(p)
        corpus.gives(1, gi=6)(p)

    def test_a_missing_value_is_wrong(self):
        with self.assertRaises(corpus.Wrong):
            corpus.gives(1, gi=21)(SimpleNamespace(finals=lambda *_: {}))


class Running(unittest.TestCase):
    def test_a_process_is_stopped_at_its_limit(self):
        with Work({"a.ovr": ""}) as w:
            r = process([sys.executable, "-c", "while True: pass"], w.path, 0.5)
        self.assertTrue(r.timed_out)
        self.assertEqual(core.broken(r), "hang")

    def test_an_exit_code_of_its_own_is_a_crash(self):
        with Work() as w:
            self.assertEqual(core.broken(process([sys.executable, "-c", "import os; os._exit(101)"], w.path, 20)), "crash")
            self.assertIsNone(core.broken(process([sys.executable, "-c", "raise SystemExit(1)"], w.path, 20)))

    def test_a_report_without_values_is_none(self):
        self.assertIsNone(final_globals("nothing"))
        self.assertEqual(final_globals("global variables at the end:\n    a = 2\n"), {"a": 2})

    def test_an_exception_in_a_case_is_reported(self):
        found, error = run.guarded(core.Case("x", "y", lambda c: 1 / 0), None)
        self.assertEqual(found, [])
        self.assertIn("ZeroDivisionError", error)


class Ends(unittest.TestCase):
    def test_isolation_makes_every_program_in_bounded_time(self):
        """Program 90 of `player` once kept drawing calls for ever: none fits the evaluator's limit."""
        files, tests, _, _ = c_isolation.source("player", 90)
        self.assertTrue(files)
        self.assertLessEqual(len(tests), 4)


class FromTests(unittest.TestCase):
    """The generators of c_carry and c_packages make what their checks rest on."""

    def test_put_leaves_the_braces_of_the_code(self):
        self.assertEqual(c_carry.put("if {e} { 1 } else {f}", e="a", f="b"), "if a { 1 } else b")

    def test_tests_come_last_and_repeat_the_modes_expressions(self):
        shared = 0
        for seed in range(50):
            mode, tests = c_carry.typed(seed)
            self.assertFalse([x for x in mode if "#[test" in x])
            self.assertEqual(tests[0], "#[test]")
            shared += any(e in "\n".join(tests) and e in "\n".join(mode[mode.index('rule "fill" {'):])
                          for e in c_carry.EXPRS)
        self.assertGreater(shared, 40)

    def test_a_package_tree_names_only_packages_it_has(self):
        for seed in range(50):
            mode, tested = c_packages.tree(seed)
            for path, lines in c_packages.joined(mode, tested, tuple(tested)).items():
                if path.endswith(".ovr"):
                    listed = "\n".join(mode[path.split("/")[0] + "/overrust.toml"])
                    for name in re.findall(r"(\w+)::", lines):
                        self.assertIn(f'{name} = {{ path = "../{name}" }}', listed)

    def test_a_message_of_a_dependency_is_told_from_one_about_its_tests(self):
        first = {"kit/lib.ovr": 10}
        at = lambda line: {"file": "C:\\t\\kit\\lib.ovr", "line": line}
        self.assertEqual([c_isolation.in_tests(at(n), first) for n in (9, 10)], [False, True])



class Forced(unittest.TestCase):
    def test_left_leaves_out_outlining_flags(self):
        self.assertTrue(c_left.outlines(("--goal", "size")))
        self.assertTrue(c_left.outlines(("--experimental", "all")))
        self.assertTrue(c_left.outlines(("--experimental", "f32-fold,outline")))
        self.assertFalse(c_left.outlines(("--experimental", "const-tables", "--goal", "speed")))
        self.assertFalse(c_left.outlines(()))

    def test_order_model_follows_the_agreed_rule(self):
        import c_order
        for seed in range(30):
            files, want = c_order.program(seed)
            self.assertIn("acc", want)
            self.assertTrue(all(isinstance(v, int) for v in want.values()))
        # n6-order: z is taken before the default m runs
        state = {"acc": 1}
        z = c_order.value(("read", 0, 0), state)
        c_order.value(("tick", 10, 0), state)
        self.assertEqual((z, state["acc"]), (1, 11))


class Robust(unittest.TestCase):
    def test_a_checkpoint_gives_back_finished_cases(self):
        import tempfile
        import run
        from core import Case, Finding
        with tempfile.TemporaryDirectory() as d:
            book = run.Checkpoint(d, None)
            case = Case("x", "1", None)
            book.put(case, ([Finding("k", "sig", "msg", {"main.ovr": "a"}, known="N1")], None))
            book.put(Case("x", "2", None), ([], "boom"))
            book.close()
            again = run.Checkpoint(d, d)
            fs, error = again.get(case)
            self.assertEqual((fs[0].signature, fs[0].known, error), ("sig", "N1", None))
            self.assertEqual(again.get(Case("x", "2", None)), ([], "boom"))
            self.assertIsNone(again.get(Case("x", "3", None)))
            again.close()

    def test_a_cut_last_line_is_skipped(self):
        import tempfile
        import run
        from core import Case
        with tempfile.TemporaryDirectory() as d:
            with open(os.path.join(d, "checkpoint.jsonl"), "w") as f:
                f.write('{"check": "x", "case": "1", "error": null, "findings": []}\n{"check": "x", "ca')
            book = run.Checkpoint(d, d)
            self.assertEqual(book.get(Case("x", "1", None)), ([], None))
            book.close()


class Shrinking(unittest.TestCase):
    SRC = {"main.ovr": "global a: Number;\nglobal b: Number;\n#[subroutine]\nfn s() {\n    a = 1;\n}\n"
                       "rule \"r\" {\n    s();\n    b = 2;\n}\nfn unused() { }\n", "overrust.toml": "[package]\n"}

    def test_items_keep_attributes_with_their_item(self):
        import reduce
        lines = [(n, x) for n, t in self.SRC.items() for x in t.splitlines() if x.strip()]
        self.assertEqual(reduce.items(lines)[2], [2, 3, 4, 5])

    def test_items_go_before_lines_and_toml_stays(self):
        import reduce
        small = reduce.reduce(self.SRC, lambda f: "fn s()" in f["main.ovr"] and "s();" in f["main.ovr"], 5)
        self.assertNotIn("unused", small["main.ovr"])
        self.assertNotIn("global b", small["main.ovr"])
        self.assertEqual(small["overrust.toml"], "[package]\n")

class Forge(unittest.TestCase):
    def test_pairwise_rows_cover_every_pair_and_are_seeded(self):
        import cover
        import forge
        rows = forge.rows(2, 0)
        self.assertFalse(cover.check(rows, forge.dims(), 2))
        self.assertEqual(rows, forge.rows(2, 0))
        self.assertNotEqual(rows, forge.rows(2, 1))

    def test_a_dropped_pair_is_reported(self):
        import cover
        import forge
        rows = forge.rows(2, 0)
        pkg_test_only = [r for r in rows if r["pkg"] == "test_only"]
        cut = [r for r in rows if not (r["pkg"] == "test_only" and r["pkgfeat"] == pkg_test_only[0]["pkgfeat"])]
        self.assertTrue(cover.check(cut, forge.dims(), 2))

    def test_the_mode_alone_has_no_test_helper_or_test_package(self):
        import forge
        import forgework
        for i, row in enumerate(forge.rows(2, 0)):
            p = forge.program(row, i)
            alone, full = p.files(False), p.files(True)
            self.assertNotIn("#[test", alone["main.ovr"])
            self.assertFalse(any(n.startswith("tk/") for n in alone))
            self.assertIn("#[test", full["main.ovr"])
            self.assertEqual(forgework.without_tests(full), alone, row)

    def test_a_test_reads_what_a_test_only_package_rule_did(self):
        import forge
        rows = forge.rows(2, 0)
        seen = 0
        for i, row in enumerate(rows):
            p = forge.program(row, i)
            if row["pkg"] == "test_only" and row["pkgfeat"] == "rule":
                seen += 1
                self.assertIn("right_tk_rule", p.right)
                self.assertIn("tk", p.test_only)
                self.assertIn("pub fn tkseen() -> Number {", p.packages["tk"][0])
                self.assertIn("    let x = tk::tkseen();", p.tests)
            self.assertEqual("right_tk_rule" in p.right, any(x.startswith('rule "tk rule"')
                                                             for x in p.packages.get("tk", ([], {}))[0]), row)
        self.assertGreater(seen, 0)

    def test_a_test_reads_a_test_only_package_player_variable(self):
        import forge
        seen = 0
        for i, row in enumerate(forge.rows(2, 0)):
            p = forge.program(row, i)
            has = any(x.startswith("player tkmark") for x in p.packages.get("tk", ([], {}))[0])
            self.assertEqual("right_tk_player" in p.right, has, row)
            if has:
                seen += 1
                self.assertIn("#[test(seconds: 10, players: 2)]", p.tests)
        self.assertGreater(seen, 0)

    def test_mode_mutants_change_the_mode_only(self):
        import c_mutants
        import forge
        p = forge.program(forge.rows(2, 0)[3], 3)
        sites = c_mutants.sites(p)
        self.assertGreater(len(sites), 3)
        for site in sites:
            q = c_mutants.mutant(p, site)
            self.assertNotEqual(q.mode, p.mode)
            self.assertEqual(q.tests[:len(p.tests)], p.tests)


class Round10(unittest.TestCase):
    def test_slots_are_counted_from_the_text(self):
        import c_verdicts
        text = "variables\n{\n\tglobal:\n\t\t0: a\n\t\t1: b\n\tplayer:\n\t\t0: c\n}\nsubroutines\n{\n\t0: s\n}\n"
        self.assertEqual(c_verdicts.used_in(text), {"global": 2, "player": 1, "subroutine": 1})
        self.assertEqual(c_verdicts.left_of(c_verdicts.used_in(text), "global variables"), 126)
        m = c_verdicts.FIT.search("the test does not fit on the mode: it needs 3 global variables of its own, "
                                  "and the mode leaves 1 of the Workshop's 128")
        self.assertEqual(m.groups(), ("3", "global variables", "1", "128"))

    def test_an_e0476_with_no_place_is_a_span_finding_not_a_crash(self):
        import c_verdicts
        self.assertTrue(c_verdicts.inside({"file": "main.ovr", "line": 5, "end_line": 7}, 5, 8))
        self.assertFalse(c_verdicts.inside({"file": "main.ovr", "line": 2, "end_line": 7}, 5, 8))
        # compile's JSON for a span with no file (mutant M20 of mutate_src.py): a finding, never a TypeError
        self.assertFalse(c_verdicts.inside({"file": None, "line": None, "end_line": None}, 5, 8))
        self.assertFalse(c_verdicts.inside({}, 5, 8))
        self.assertFalse(c_verdicts.inside({"file": "main.ovr", "line": 0, "end_line": 0}, 0, 0))

    def test_unused_packages_are_left_out_and_their_folders_deleted(self):
        import pkggraph
        for i, row in enumerate(pkggraph.rows(2, 0)):
            g = pkggraph.graph(row, i)
            a, b = g.files(True), g.files(False)
            self.assertEqual(a["main.ovr"], b["main.ovr"])
            for d in g.direct:
                self.assertIn(f"{d} = ", a["overrust.toml"])
                self.assertEqual(f"{d} = " in b["overrust.toml"], d in g.used, row)
            reached = {n.split("/")[0] for n in b if "/" in n}
            self.assertTrue(set(g.used) <= reached)
            for n in reached:       # nothing kept that no used package reaches
                self.assertTrue(n in g.used or any(n in g.packages[u][1] for u in reached), (n, row))

    def test_a_calls_row_calls_an_unused_package_by_method_syntax(self):
        import re
        import pkggraph
        rows = pkggraph.rows(2, 0)
        self.assertTrue(any(r["calls"] == "yes" for r in rows))
        for i, row in enumerate(rows):
            g = pkggraph.graph(row, i)
            self.assertEqual(g.called is not None, row["calls"] == "yes", row)
            if g.called is None:
                continue
            files, name, want = g.called
            m = re.search(r"p = .*\.(\w+)u\(\);", files["main.ovr"])
            pkg = m.group(1)
            self.assertNotIn(pkg, g.used)                          # the package the call needs is an unused one
            self.assertIn(f"{pkg} = ", files["overrust.toml"])
            self.assertNotIn(f"{pkg} = ", g.files(False)["overrust.toml"])
            self.assertNotIn(f"{pkg}::", files["main.ovr"])        # named by method syntax only
            self.assertIn(f"return self + {want - 3};", files[f"{pkg}/lib.ovr"])
            self.assertEqual(name, "p")

    def test_a_text_difference_and_a_one_sided_error_are_told_apart(self):
        import c_pkggraph
        ok = SimpleNamespace(code=0, out="a\nb\n", err="")
        other = SimpleNamespace(code=0, out="a\nc\n", err="")
        bad = SimpleNamespace(code=1, out="", err="error[E0330]: cannot find struct `KitS`\n")
        self.assertIsNone(c_pkggraph.differs(ok, ok))
        self.assertEqual(c_pkggraph.differs(ok, other)[0], "text")
        self.assertEqual(c_pkggraph.differs(bad, ok)[0::2], ("error", "E0330"))
        self.assertIsNone(c_pkggraph.differs(bad, bad))


if __name__ == "__main__":
    unittest.main()
