"""Tests of bench/mirror_guard.py and the mirror part of bench/backup.py:
python -I bench/test_mirror_guard.py"""

import codecs
import gzip
import hashlib
import io
import os
import stat
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import backup  # noqa: E402
import mirror_guard as mg  # noqa: E402
import mirror_pin  # noqa: E402

CORPUS_LINE = "Description: \"a third-party mode, licensed for testing only, 1\""
OUR_LINE = "Max Spectators: 7 and some more text to pass the minimum length"
NAME, MAIL = next(iter(mg.IDENTITIES))
ME = ["-c", f"user.name={NAME}", "-c", f"user.email={MAIL}"]


SHORT = "".join(f"x{i} = y{i} + {i}\n" for i in range(40))
PNG = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR" + b"\0" * 17 + b"\0\0\0\0IEND\xaeB`\x82"
JPEG = b"\xff\xd8\xff\xe0\0\x10JFIF\0\xff\xd9"
WORKSHOP = 'rule("a")\n{\n\tevent\n\t{\n\t\tOngoing - Global;\n\t}\n}\n'
WORKSHOP_DE = 'Regel("a")\n{\n\tEreignis\n\t{\n\t\tLaufend - Global;\n\t}\n}\n'


MZ = b"MZ\x90\0\x03\0"
# What the store's list pins in every test: (path, bytes).
PINNED = [("evidence/probe/jt.ow", b"ours\n"), ("evidence/probe/jt.ow", WORKSHOP.encode()),
          ("evidence/probe/jt2.ow", b"ours too\n"), ("evidence/probe/copy.ow", WORKSHOP.encode()),
          ("evidence/probe/a.ow", b"ours\n"), ("bin/overrust.exe", MZ)]


def pin_line(rel: str, data: bytes) -> str:
    return f"sha256:{hashlib.sha256(data).hexdigest()}  {rel}\n"


def corpus(n: int, start: int = 0) -> str:
    return "\n".join(CORPUS_LINE.replace("1", str(i)) for i in range(start, start + n))


def run(*args, cwd, check=True, data=None, env=None):
    r = subprocess.run(args, cwd=cwd, capture_output=True, text=True, input=data,
                       env={**os.environ, **(env or {})})
    if check and r.returncode:
        raise AssertionError(f"{args} failed: {r.stdout}{r.stderr}")
    return r


def write(repo: Path, files: dict) -> None:
    for rel, content in files.items():
        p = repo / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(content if isinstance(content, bytes) else content.encode("utf-8"))


def commit(repo: Path, files: dict, msg: str = "c", who=ME) -> None:
    write(repo, files)
    run("git", "add", "-A", cwd=repo)
    run("git", *who, "commit", "-q", "-m", msg, cwd=repo)


class Setup(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.root = Path(d.name)
        patcher = mock.patch.dict(os.environ, {"LOCALAPPDATA": str(self.root / "cache")})
        patcher.start()
        self.addCleanup(patcher.stop)
        self.store = self.root / "store"
        self.store.mkdir()
        (self.store / mg.LOCAL_ONLY).write_text("evidence/x/outputs/*\nevidence/secret/*\n", encoding="utf-8")
        self.allow("# ours\nevidence/probe/*.ow\nbin/*.exe\n")
        self.ours = self.root / "ours"
        self.ours.mkdir()
        run("git", "init", "-q", cwd=self.ours)
        commit(self.ours, {"docs/a.md": OUR_LINE + "\n"})
        for ref in ("refs/remotes/origin/main", "refs/remotes/origin/phase2/main"):
            run("git", "update-ref", ref, "HEAD", cwd=self.ours)
        self.comp = self.ours / "bench" / "competitors"
        corp = self.comp / "opy-corpus"
        corp.mkdir(parents=True)
        for i in range(mg.MIN_COMPETITOR_FILES):
            (corp / f"{i}.opy").write_text(f"filler {i}\n", encoding="utf-8")
        (corp / "mode.opy").write_text(corpus(30) + "\n" + OUR_LINE + "\n", encoding="utf-8")
        # Short lines only: no line is long enough for the line check.
        (corp / "short.opy").write_text(SHORT, encoding="utf-8", newline="\n")

    def allow(self, extra: str = "", pins=()) -> None:
        text = extra + "".join(pin_line(r, d) for r, d in [*PINNED, *pins])
        (self.store / mg.OFFSITE_ALLOW).write_text(text, encoding="utf-8")

    def guard(self, **kw) -> mg.Guard:
        return mg.Guard(self.store, self.comp, self.ours, **kw)


class Lists(Setup):
    def test_without_local_only_nothing_passes(self):
        (self.store / mg.LOCAL_ONLY).unlink()
        with self.assertRaises(mg.PolicyError):
            self.guard()

    def test_an_empty_local_only_list_passes_nothing(self):
        (self.store / mg.LOCAL_ONLY).write_text("# only a comment\n\n", encoding="utf-8")
        with self.assertRaisesRegex(mg.PolicyError, "no pattern"):
            self.guard()

    def test_a_bom_does_not_hide_the_first_pattern(self):
        (self.store / mg.LOCAL_ONLY).write_bytes(codecs.BOM_UTF8 + b"evidence/x/outputs/*\n")
        self.assertIn("LOCAL-ONLY", self.guard().refuse("evidence/x/outputs/1.txt", b"x\n") or "")
        # PowerShell 5 writes UTF-16 with a BOM.
        (self.store / mg.LOCAL_ONLY).write_bytes("evidence/x/outputs/*\r\n".encode("utf-16"))
        self.assertIn("LOCAL-ONLY", self.guard().refuse("evidence/x/outputs/1.txt", b"x\n") or "")

    def test_without_competitors_nothing_passes(self):
        with self.assertRaises(mg.PolicyError):
            mg.Guard(self.store, self.root / "missing", self.ours)
        with self.assertRaises(mg.PolicyError):
            self.guard(min_files=10**6)


class Rules(Setup):
    def test_refusals(self):
        g = self.guard()
        data = (self.comp / "opy-corpus" / "mode.opy").read_bytes()
        cases = {
            "evidence/x/outputs/61.ow": "LOCAL-ONLY",
            "evidence/y/out.ow": "a program",
            "evidence/y/out.OPY": "a program",
            "scratch/corpus/a.txt": "corpus folder",
            "evidence/y/copy.txt": "identical",
        }
        for rel, why in cases.items():
            self.assertIn(why, g.refuse(rel, data if rel.endswith("copy.txt") else b"x\n") or "", rel)

    def test_case_does_not_matter(self):
        g = self.guard()
        for rel in ("BENCH/Competitors/x.txt", "x/Corpus/a.txt", "a/Clone/b.md", "a/corpus2/b.md",
                    "a/clone.bak/b.md", "Evidence/Secret/a.txt", "EVIDENCE/X/Outputs/1.md"):
            self.assertIsNotNone(g.refuse(rel, b"plain\n"), rel)

    def test_size_and_scratch_archive(self):
        g = self.guard()
        self.assertIn("50 MB", g.refuse("evidence/big.txt", b"a" * (mg.MAX_BYTES + 1)))
        self.assertIn("scratch-archive", g.refuse("scratch-archive/s/a.jpg", b"\xff\xd8\xff\xe0"))
        self.assertIn("scratch-archive", g.refuse("scratch-archive/s/a.txt", b"a" * (mg.MAX_SCRATCH_BYTES + 1)))
        self.assertIsNone(g.refuse("scratch-archive/s/a.txt", b"notes\n"))

    def test_encodings_and_binary_data(self):
        g = self.guard()
        text = corpus(8)
        cases = {
            "utf16-bom": codecs.BOM_UTF16_LE + text.encode("utf-16-le"),
            "utf16-plain": text.encode("utf-16-le"),
            "one-nul": b"\0" + text.encode(),
            "gzip": gzip.compress(text.encode()),
            "unknown-binary": b"\x01\x02\0\x03" * 10,
        }
        buf = io.BytesIO()
        with zipfile.ZipFile(buf, "w") as z:
            z.writestr("a.txt", text)
        cases["zip"] = buf.getvalue()
        for name, data in cases.items():
            self.assertIsNotNone(g.refuse(f"evidence/y/{name}.txt", data), name)
        # An archive stays refused even where binary data is allowed.
        self.assertIn("archive", g.refuse("bin/x.exe", cases["gzip"]))
        # UTF-16 copies of the corpus are read as text, also when pinned.
        self.allow(pins=[("evidence/probe/a.ow", cases["utf16-bom"])])
        self.assertIn("shares", self.guard().refuse("evidence/probe/a.ow", cases["utf16-bom"]))
        # Line breaks of any kind count.
        self.assertIn("shares", g.refuse("evidence/y/cr.txt", text.replace("\n", "\r").encode()))
        # Images and listed binaries pass; so does UTF-8 with a stray byte.
        self.assertIsNone(g.refuse("evidence/y/shot.jpg", JPEG))
        self.assertIsNone(g.refuse("evidence/y/shot.png", PNG))
        self.assertIsNone(g.refuse("bin/overrust.exe", MZ))
        self.assertIsNone(g.refuse("evidence/y/report.txt", b"caf\xe9 au lait\n"))

    def test_personal_data(self):
        g = self.guard()
        self.assertIn("e-mail", g.refuse("evidence/y/a.txt", b"contact: someone@gmail.com\n"))
        for ok in (MAIL, "git@github.com", "fixture@example.com", "a@host.example"):
            self.assertIsNone(g.refuse("evidence/y/b.txt", f"by {ok}\n".encode()), ok)

    def test_line_share(self):
        g = self.guard()
        self.assertIn("shares 6", g.refuse("scratch/o.txt", corpus(6).encode()))
        # Whitespace changes do not hide a copy.
        spaced = "\n".join("   " + l.replace(" ", "\t ") for l in corpus(6).split("\n"))
        self.assertIn("shares 6", g.refuse("scratch/o.txt", spaced.encode()))
        # A small file with one corpus line in two is refused.
        self.assertIn("shares 1", g.refuse("scratch/s.txt", (corpus(1) + "\n" + OUR_LINE + "1").encode()))
        # So is a long file with many, whatever its size.
        own = "\n".join(f"our own long line of text number {i:05}" for i in range(10000))
        self.assertIn("shares 20", g.refuse("evidence/y/big.txt", (own + "\n" + corpus(20)).encode()))

    def test_what_passes(self):
        g = self.guard()
        self.assertIsNone(g.refuse("evidence/probe/jt.ow", WORKSHOP.encode()))
        self.assertIsNone(g.refuse("evidence/y/notes.md", b"plain notes\n"))
        # Lines OverRust's own history has do not count as the corpus's.
        self.assertIsNone(g.refuse("evidence/y/settings.txt", (OUR_LINE + "\n").encode() * 9))
        # A few shared lines in a long file of our own are not an extract.
        own = "\n".join(f"our own long line of text number {i:04}" for i in range(400))
        self.assertIsNone(g.refuse("evidence/y/observed.txt", (own + "\n" + corpus(5)).encode()))

    def test_cache(self):
        a, b = self.guard(), self.guard()
        self.assertEqual((a.licensed, a.corpus_lines), (b.licensed, b.corpus_lines))
        self.assertNotIn("".join(OUR_LINE.split()), a.corpus_lines)
        cache = list((self.root / "cache" / "overrust-mirror-guard").glob("*.json"))
        self.assertEqual(len(cache), 1)
        # A corrupt cache is rebuilt, not trusted.
        cache[0].write_text("{not json", encoding="utf-8")
        self.assertEqual(self.guard().corpus_lines, a.corpus_lines)
        cache[0].write_text('{"sig": "other", "lines": []}', encoding="utf-8")
        self.assertEqual(self.guard().corpus_lines, a.corpus_lines)
        # A changed competitor file gives a new key.
        (self.comp / "opy-corpus" / "mode.opy").write_text(corpus(3, 100) + "\n", encoding="utf-8")
        self.assertIn("".join(CORPUS_LINE.replace("1", "100").split()), self.guard().corpus_lines)


class Review(Setup):
    """Session 1's review of e11bab2: H2, H3, M4, M5 and the LOW items."""

    def test_a_competitor_text_with_its_whitespace_changed(self):
        g = self.guard()
        for name, data in {
            "crlf": SHORT.replace("\n", "\r\n").encode(),
            "no-spaces": SHORT.replace(" ", "").encode(),
            "bom-and-tabs": codecs.BOM_UTF8 + SHORT.replace(" ", "\t").encode(),
        }.items():
            self.assertIn("whitespace changed", g.refuse(f"evidence/y/{name}.md", data) or "", name)
        # Short texts are not compared whole: too little to tell a copy.
        self.assertIsNone(g.refuse("evidence/y/tiny.md", b"x0 = y0 + 0\n"))

    def test_programs_by_every_suffix_and_by_content(self):
        g = self.guard()
        for rel in ("evidence/y/x.ow.txt", "evidence/y/x.OW.bak", "evidence/y/x.ow. ",
                    "evidence/y/x.opy.", "evidence/y/x.ovr.md"):
            self.assertIn("a program", g.refuse(rel, b"notes\n") or "", rel)
        opy = 'rule "a":\n    @Event global\n    wait()\n'
        ovr = 'rule "a" on each_player(team: All) {\n    wait(1);\n}\n'
        for name, text in {"ws": WORKSHOP, "de": WORKSHOP_DE, "opy": opy, "ovr": ovr,
                           "crlf": WORKSHOP.replace("\n", "\r\n")}.items():
            self.assertIn("looks like a program", g.refuse(f"evidence/y/{name}.txt", text.encode()) or "",
                          name)
        # Listed paths pass, and prose about rules is not a program.
        self.assertIsNone(g.refuse("evidence/probe/copy.ow", WORKSHOP.encode()))
        self.assertIsNone(g.refuse("evidence/y/notes.md", b'The rule("a") fired once; its event was global.\n'))

    def test_images_with_data_after_their_end(self):
        g = self.guard()
        self.assertIsNone(g.refuse("evidence/y/a.png", PNG))
        self.assertIn("after its end", g.refuse("evidence/y/a.png", PNG + b"PK\x03\x04hidden"))
        self.assertIn("after its end", g.refuse("evidence/y/a.jpg", JPEG + b"\0" * 10))
        self.assertIn("after its end", g.refuse("evidence/y/a.png", PNG[:-12]))

    def test_tag_messages_and_malformed_records(self):
        repo = self.root / "t"
        run("git", "init", "-q", str(repo), cwd=self.root)
        commit(repo, {"a.md": "a\n"})
        run("git", *ME, "tag", "-a", "-m", "ask someone@gmail.com", "v1", cwd=repo)
        tag = run("git", "rev-parse", "v1", cwd=repo).stdout.strip()
        self.assertTrue(any("e-mail" in b for b in mg.identities(repo, [], [tag])))
        with mock.patch.object(mg, "git", return_value=b"abc\0only two\x01"):
            self.assertTrue(any("did not give whole" in b for b in mg.identities(repo, ["abc"], [])))

    def test_only_pinned_bytes_are_allowed(self):
        g = self.guard()
        # A pin lifts the rules for exactly its bytes at exactly its path.
        self.assertIsNone(g.refuse("evidence/probe/jt.ow", b"ours\n"))
        self.assertIsNone(g.refuse("bin/overrust.exe", MZ))
        changed = g.refuse("evidence/probe/jt.ow", b"ours, changed\n")
        self.assertIn("listed in OFFSITE-ALLOW.txt but its SHA-256 is not pinned there", changed)
        self.assertIn("not pinned", g.refuse("bin/overrust.exe", MZ + b"\0"))
        self.assertIn("not listed", g.refuse("evidence/elsewhere/jt.ow", b"ours\n"))
        self.assertIsNotNone(g.refuse("Evidence/Probe/JT.ow", b"ours\n"))
        # A pattern alone lifts nothing.
        self.allow("evidence/y/*\n")
        self.assertIn("not pinned", self.guard().refuse("evidence/y/a.ow", b"ours\n"))
        # Pinned competitor bytes, or their text with whitespace changed, stay refused.
        data = (self.comp / "opy-corpus" / "mode.opy").read_bytes()
        short = SHORT.replace("\n", "\r\n").encode()
        self.allow(pins=[("evidence/probe/m.ow", data), ("evidence/probe/s.ow", short)])
        g = self.guard()
        self.assertIn("identical", g.refuse("evidence/probe/m.ow", data))
        self.assertIn("whitespace changed", g.refuse("evidence/probe/s.ow", short))
        # So do pinned e-mail addresses.
        mail = b"rule notes: someone@gmail.com\n"
        self.allow(pins=[("evidence/probe/e.ow", mail)])
        self.assertIn("e-mail", self.guard().refuse("evidence/probe/e.ow", mail))

    def test_a_garbled_pin_passes_nothing(self):
        self.allow("sha256:abc  evidence/probe/jt.ow\n")
        with self.assertRaisesRegex(mg.PolicyError, "cannot read the pin"):
            self.guard()

    def test_pins_are_given_by_content(self):
        us = mirror_pin.Ours(self.ours)
        g = self.guard()
        self.assertEqual(us.why(g, "evidence/y/a.ow", (OUR_LINE + "\n").encode()), "history")
        self.assertEqual(us.why(g, "evidence/y/t.ovr.txt",
                                b"Simulated 10.00 s (625 ticks) with 4 players.\n"), "output")
        self.assertIsNone(us.why(g, "evidence/y/w.ow", WORKSHOP.encode()))
        self.assertIsNone(us.why(g, "bin/x.exe", MZ))
        build = MZ + b"\0" + b"crates/overrust-compiler/src/lib.rs\0" * 12
        self.assertEqual(us.why(g, "bin/x.exe", build), "build")
        self.assertIsNone(us.why(g, "bin/x.exe", build + b"\0someone@gmail.com\0"))

    def test_rule_names_do_not_make_a_program_ours(self):
        # A translation of someone else's program keeps its rule names and
        # rewrites every line: English rule names prove nothing.
        commit(self.ours, {"docs/rules.md": "Count kills and show the score.\n"})
        us = mirror_pin.Ours(self.ours)
        text = 'rule "Count kills" on kill {\n    score += 1;\n}\nrule "Show the score" { }\n'
        self.assertIsNone(us.why(self.guard(), "evidence/y/t.ovr", text.encode()))

    def test_output_is_ours_only_when_every_line_is(self):
        commit(self.ours, {"tests/checks.ovr": "global n: Number = 0;\n"})
        us = mirror_pin.Ours(self.ours)
        g = self.guard()
        run_ = ("Simulated 1.00 s (62 ticks) with 4 players; player events fire about every 2 s\n"
                "work: 10 actions and 20 values evaluated (0.2 and 0.3 per tick)\n"
                "busiest tick: 4 actions, 9 values\n\n"
                "   0.016s  Small Message({}, FAIL x)   [checks.ovr:3 via checks.ovr:9]\n\n"
                "global variables at the end:\n    n = {1, 2}\n    s = a3b\n")
        self.assertEqual(us.why(g, "evidence/y/r.txt", run_.encode()), "output")
        tests = "running 2 tests\ntest a ... ok\ntest b ... ok (0.03 s)\n\ntest result: ok. 2 passed; 0 failed\n"
        self.assertEqual(us.why(g, "evidence/y/t.txt", tests.encode()), "output")
        # A first line of output does not make the rest of the file ours.
        self.assertIsNone(us.why(g, "evidence/y/t.txt", (tests + WORKSHOP).encode()))
        # A value line counts only under the variables it belongs to.
        self.assertIsNone(us.why(g, "evidence/y/v.txt", b"running 1 test\n    n = 1\n"))
        # A run of a program that is not ours is not ours.
        foreign = run_.replace("checks.ovr", "mode.ow")
        self.assertIsNone(us.why(g, "evidence/y/r.txt", foreign.encode()))
        self.assertTrue(mirror_pin.tool_output_problems(foreign, us.sources))

    def test_output_cannot_carry_a_program(self):
        commit(self.ours, {"tests/checks.ovr": "global n: Number = 0;\n"})
        us = mirror_pin.Ours(self.ours)
        g = self.guard()
        diag = "error[E0501]: bad\n  --> tests/checks.ovr:1:1\n   |\n 1 | global n\n   | ^\n"
        self.assertEqual(us.why(g, "evidence/y/d.txt", diag.encode()), "output")
        body = diag.replace("   |\n 1 | global n\n   | ^\n", '   | rule "x" { }\n' * 500)
        self.assertIsNone(us.why(g, "evidence/y/d.txt", body.encode()))
        # The program a diagnostic points at must be ours.
        self.assertIsNone(us.why(g, "evidence/y/d.txt", diag.replace("checks.ovr", "mode.ow").encode()))
        # No line of output is long.
        self.assertIsNone(us.why(g, "evidence/y/t.txt", ("running 1 test\nerror: " + "x" * 300 + "\n").encode()))

    def test_the_user_profile_path_is_refused(self):
        with mock.patch.dict(os.environ, {"USERPROFILE": "C:\\Users\\someone"}):
            g = self.guard()
            for form in ("C:\\Users\\someone\\x", "c:/USERS/Someone/x", "/c/Users/someone/x",
                         "file:///c%3A/Users/someone/AppData"):
                self.assertIn("user-profile", g.refuse("evidence/y/log.txt", form.encode() + b"\n") or "", form)
                self.assertTrue(mirror_pin.names_profile(g, ("\ufeff" + form).encode("utf-16")))
            for other in ("C:\\Users\\someone2\\x", "C:\\Users\\Public\\x", "someone wrote this"):
                self.assertIsNone(g.refuse("evidence/y/log.txt", other.encode() + b"\n"), other)
        with mock.patch.dict(os.environ, {"USERPROFILE": ""}):
            with self.assertRaisesRegex(mg.PolicyError, "USERPROFILE"):
                self.guard()

    def test_a_garbled_accept_line_is_an_error(self):
        f = self.root / "accept.txt"
        good = "evidence/y/a.ow\t" + "a" * 64 + "\tour probe\n"
        f.write_text("# note\n\n" + good, encoding="utf-8")
        self.assertEqual(mirror_pin.accepted(f), {("evidence/y/a.ow", "a" * 64): "our probe"})
        for bad in ("evidence/y/a.ow " + "a" * 64 + " our probe\n", "evidence/y/a.ow\tabc\tour probe\n",
                    "evidence/y/a.ow\t" + "a" * 64 + "\t \n", "\t" + "a" * 64 + "\tx\n"):
            f.write_text(good + bad, encoding="utf-8")
            with self.assertRaises(mg.PolicyError, msg=bad):
                mirror_pin.accepted(f)

    def test_a_build_naming_a_user_profile_is_kept_local(self):
        us = mirror_pin.Ours(self.ours)
        build = MZ + b"\0" + b"crates/overrust-compiler/src/lib.rs\0" * 12
        for path in (b"C:\\Users\\someone\\.cargo\\registry\\src\\x.rs",
                     "C:\\Users\\someone\\x.pdb".encode("utf-16-le"),
                     "C:\\Users\\someone\\x.pdb".encode("utf-16-be")):
            self.assertIsNone(us.why(self.guard(), "bin/x.exe", build + b"\0" + path + b"\0"))

    def test_git_does_not_follow_replace_objects(self):
        self.assertEqual(mg.ENV.get("GIT_NO_REPLACE_OBJECTS"), "1")


class HookSetup(Setup):
    def setUp(self):
        super().setUp()
        self.remote = self.root / "remote.git"
        run("git", "init", "-q", "--bare", str(self.remote), cwd=self.root)
        self.clone = self.root / "clone"
        run("git", "clone", "-q", str(self.remote), str(self.clone), cwd=self.root)
        run("git", "symbolic-ref", "HEAD", "refs/heads/main", cwd=self.clone)
        mg.install(self.clone, self.store, self.comp, self.ours)

    def push(self, *refs, cwd=None, first=False, force=False):
        return run("git", "push", "-q", *(["--force"] if force else []), "origin",
                   *(refs or ("HEAD:refs/heads/main",)), cwd=cwd or self.clone, check=False,
                   env={mg.FIRST_PUSH: "1"} if first else {mg.FIRST_PUSH: ""})

    def assertRefused(self, why, *refs):
        r = self.push(*refs)
        self.assertNotEqual(r.returncode, 0, r.stderr)
        self.assertIn(why, r.stderr)


class Hook(HookSetup):
    def test_a_push_of_restricted_files_is_refused(self):
        commit(self.clone, {"evidence/probe/jt.ow": "ours\n", "README.md": "store\n"})
        self.assertEqual(self.push(first=True).returncode, 0)
        commit(self.clone, {"evidence/x/outputs/61.ow": "compiled from the corpus\n"})
        self.assertRefused("listed in LOCAL-ONLY.txt")
        # Removing it again in a later commit does not help: history is pushed.
        run("git", "rm", "-q", "evidence/x/outputs/61.ow", cwd=self.clone)
        run("git", *ME, "commit", "-q", "-m", "rm", cwd=self.clone)
        self.assertRefused("listed in LOCAL-ONLY.txt")

    def test_a_file_added_in_a_merge_is_seen(self):
        commit(self.clone, {"README.md": "store\n"})
        self.assertEqual(self.push(first=True).returncode, 0)
        run("git", "checkout", "-q", "-b", "side", cwd=self.clone)
        commit(self.clone, {"side.md": "side\n"})
        run("git", "checkout", "-q", "-", cwd=self.clone)
        commit(self.clone, {"main.md": "main\n"})
        run("git", *ME, "merge", "-q", "--no-commit", "side", cwd=self.clone)
        write(self.clone, {"BENCH/Competitors/x.txt": "x\n", "evidence/secret/a.txt": "y\n"})
        run("git", "add", "-A", cwd=self.clone)
        run("git", *ME, "commit", "-q", "-m", "merge", cwd=self.clone)
        r = self.push()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("BENCH/Competitors/x.txt", r.stderr)
        self.assertIn("evidence/secret/a.txt", r.stderr)

    def test_identities(self):
        commit(self.clone, {"README.md": "store\n"}, who=["-c", "user.name=Real Name", "-c", "user.email=me@gmail.com"])
        r = self.push(first=True)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("not the mirror's identity", r.stderr)
        run("git", "-c", "user.name=Other", "-c", "user.email=o@gmail.com", "tag", "-a", "-m", "t", "v1",
            cwd=self.clone)
        tag = run("git", "rev-parse", "v1", cwd=self.clone).stdout.strip()
        self.assertTrue(any("tagger" in b for b in mg.identities(self.clone, [], [tag])))

    def test_the_mirror_only_grows(self):
        commit(self.clone, {"README.md": "store\n"})
        # A first push needs saying so.
        self.assertRefused("first push needs")
        self.assertEqual(self.push(first=True).returncode, 0)
        # No other branch or tag, and main is never deleted.
        run("git", *ME, "tag", "-a", "-m", "t", "v1", cwd=self.clone)
        self.assertRefused("only refs/heads/main", "refs/tags/v1")
        self.assertRefused("only refs/heads/main", "HEAD:refs/heads/other")
        self.assertRefused("delete the backup", ":refs/heads/main")
        # A rewound or replaced main is refused, a fast-forward is not.
        commit(self.clone, {"b.md": "b\n"})
        self.assertEqual(self.push().returncode, 0)
        run("git", "reset", "-q", "--hard", "HEAD~1", cwd=self.clone)
        commit(self.clone, {"c.md": "c\n"})
        r = self.push(force=True)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("not a fast-forward", r.stderr)
        run("git", "checkout", "-q", "--orphan", "root", cwd=self.clone)
        commit(self.clone, {"d.md": "d\n"})
        r = self.push("HEAD:refs/heads/main", force=True)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("not a fast-forward", r.stderr)

    def test_the_guard_is_pinned(self):
        commit(self.clone, {"README.md": "store\n"})
        tools = self.store / "tools" / "mirror_guard.py"
        tools.write_bytes(tools.read_bytes() + b"\n# changed\n")
        r = self.push(first=True)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("not the guard the hook was installed with", r.stderr)

    def test_the_hook_fails_closed(self):
        commit(self.clone, {"README.md": "store\n"})
        (self.store / mg.LOCAL_ONLY).unlink()
        self.assertRefused("is missing")
        (self.store / mg.LOCAL_ONLY).write_text("x/*\n", encoding="utf-8")
        os.rename(self.comp, self.root / "moved")
        self.assertRefused("cannot rule out licensed")

    def test_malformed_input_is_refused(self):
        commit(self.clone, {"README.md": "store\n"})
        pin = hashlib.sha256(Path(mg.__file__).read_bytes()).hexdigest()
        r = run(sys.executable, "-I", mg.__file__, "pre-push", "--pin", pin, "--repo", str(self.clone), "--store",
                str(self.store), "--competitors", str(self.comp), "--ours", str(self.ours), "origin", "x",
                cwd=self.clone, check=False, data="garbage\n")
        self.assertEqual(r.returncode, 2)
        self.assertIn("cannot read the pre-push line", r.stderr)

    def test_the_hook_works_in_a_bare_clone(self):
        # Git runs hooks of a bare repository with GIT_DIR=. set; the
        # guard's own git calls in other repositories must not inherit it.
        commit(self.clone, {"evidence/probe/jt.ow": "ours\n"})
        self.assertEqual(self.push(first=True).returncode, 0)
        bare = self.root / "bare.git"
        run("git", "clone", "-q", "--bare", str(self.remote), str(bare), cwd=self.root)
        mg.install(bare, self.store, self.comp, self.ours)
        commit(self.clone, {"evidence/probe/jt2.ow": "ours too\n"})
        run("git", "push", "-q", str(bare), "HEAD:refs/heads/main", cwd=self.clone)
        self.assertEqual(self.push("main", cwd=bare).returncode, 0)
        commit(self.clone, {"evidence/x/outputs/61.ow": "compiled from the corpus\n"})
        # Staging only: the clone's own hook would refuse this push.
        run("git", "push", "-q", "--no-verify", str(bare), "HEAD:refs/heads/main", cwd=self.clone)
        r = self.push("main", cwd=bare)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("listed in LOCAL-ONLY.txt", r.stderr)

    def test_install(self):
        self.assertTrue((self.store / "tools" / "mirror_guard.py").is_file())
        hook = mg.hook_path(self.clone)
        self.assertIn(mg.HOOK_MARK, hook.read_text(encoding="utf-8"))
        if os.name != "nt":  # Windows has no executable bit
            self.assertTrue(hook.stat().st_mode & stat.S_IXUSR)
        self.assertTrue(mg.hook_active(self.clone))
        # Another hook is never replaced.
        other = self.root / "other"
        run("git", "init", "-q", str(other), cwd=self.root)
        mine = mg.hook_path(other)
        mine.parent.mkdir(parents=True, exist_ok=True)
        mine.write_text("#!/bin/sh\necho mine\n", encoding="utf-8")
        with self.assertRaisesRegex(mg.PolicyError, "another pre-push hook"):
            mg.install(other, self.store, self.comp, self.ours)
        self.assertIn("echo mine", mine.read_text(encoding="utf-8"))
        # core.hooksPath moves the hook out of the clone: the guard is not
        # active there, and is not installed into a shared folder.
        run("git", "config", "core.hooksPath", str(self.root / "shared-hooks"), cwd=self.clone)
        self.assertFalse(mg.hook_active(self.clone))
        with self.assertRaisesRegex(mg.PolicyError, "outside the clone"):
            mg.install(self.clone, self.store, self.comp, self.ours)
        self.assertFalse((self.root / "shared-hooks" / "pre-push").exists())


class Backup(HookSetup):
    def mirror(self):
        # backup.py takes bench/competitors from the main checkout.
        with mock.patch.object(backup, "main_checkout", return_value=self.ours):
            backup.github_mirror(self.store, self.clone)

    def test_only_offsite_files_are_pushed(self):
        commit(self.clone, {"README.md": "store\n"})
        self.assertEqual(self.push(first=True).returncode, 0)
        write(self.store, {"evidence/probe/a.ow": "ours\n", "evidence/x/outputs/1.ow": "corpus\n",
                           "evidence/y/notes.md": "notes\n", "evidence/y/[n]otes.md": "brackets\n"})
        self.mirror()
        files = run("git", "ls-tree", "-r", "--name-only", "origin/main", cwd=self.clone).stdout.split()
        self.assertIn("evidence/probe/a.ow", files)
        self.assertIn("evidence/y/notes.md", files)
        self.assertIn("evidence/y/[n]otes.md", files)
        self.assertNotIn("evidence/x/outputs/1.ow", files)
        self.assertNotIn(mg.LOCAL_ONLY, files)

    def test_backup_fails_closed(self):
        commit(self.clone, {"README.md": "store\n"})
        self.assertEqual(self.push(first=True).returncode, 0)
        # Changes in the clone that no backup made: nothing is committed.
        write(self.clone, {"stray.txt": "stray\n"})
        with self.assertRaisesRegex(SystemExit, "changes that no backup made"):
            self.mirror()
        (self.clone / "stray.txt").unlink()
        (self.store / mg.LOCAL_ONLY).unlink()
        with self.assertRaisesRegex(SystemExit, "nothing mirrored"):
            self.mirror()
        (self.store / mg.LOCAL_ONLY).write_text("x/*\n", encoding="utf-8")
        with mock.patch.object(backup.mirror_guard, "hook_active", return_value=False):
            with self.assertRaisesRegex(SystemExit, "nothing mirrored"):
                self.mirror()


if __name__ == "__main__":
    unittest.main()
