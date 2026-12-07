"""Tests of bench/mirror_guard.py and the mirror part of bench/backup.py:
python -I bench/test_mirror_guard.py"""

import codecs
import gzip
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

CORPUS_LINE = "Description: \"a third-party mode, licensed for testing only, 1\""
OUR_LINE = "Max Spectators: 7 and some more text to pass the minimum length"
NAME, MAIL = next(iter(mg.IDENTITIES))
ME = ["-c", f"user.name={NAME}", "-c", f"user.email={MAIL}"]


def corpus(n: int, start: int = 0) -> str:
    return "\n".join(CORPUS_LINE.replace("1", str(i)) for i in range(start, start + n))


def run(*args, cwd, check=True, data=None):
    r = subprocess.run(args, cwd=cwd, capture_output=True, text=True, input=data)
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
        (self.store / mg.OFFSITE_ALLOW).write_text("# ours\nevidence/probe/*.ow\nbin/*.exe\n", encoding="utf-8")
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
        # UTF-16 copies of the corpus are read as text, also when allowed.
        self.assertIn("shares", g.refuse("evidence/probe/a.ow", cases["utf16-bom"]))
        # Line breaks of any kind count.
        self.assertIn("shares", g.refuse("evidence/y/cr.txt", text.replace("\n", "\r").encode()))
        # Images and listed binaries pass; so does UTF-8 with a stray byte.
        self.assertIsNone(g.refuse("evidence/y/shot.jpg", b"\xff\xd8\xff\xe0\0\x10JFIF\0"))
        self.assertIsNone(g.refuse("evidence/y/shot.png", b"\x89PNG\r\n\x1a\n\0\0"))
        self.assertIsNone(g.refuse("bin/overrust.exe", b"MZ\x90\0\x03\0"))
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
        self.assertIsNone(g.refuse("evidence/probe/jt.ow", b"rule(\"ours\")\n"))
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


class HookSetup(Setup):
    def setUp(self):
        super().setUp()
        self.remote = self.root / "remote.git"
        run("git", "init", "-q", "--bare", str(self.remote), cwd=self.root)
        self.clone = self.root / "clone"
        run("git", "clone", "-q", str(self.remote), str(self.clone), cwd=self.root)
        run("git", "symbolic-ref", "HEAD", "refs/heads/main", cwd=self.clone)
        mg.install(self.clone, self.store, self.comp, self.ours)

    def push(self, *refs, cwd=None):
        return run("git", "push", "-q", "origin", *(refs or ("HEAD:refs/heads/main",)),
                   cwd=cwd or self.clone, check=False)

    def assertRefused(self, why, *refs):
        r = self.push(*refs)
        self.assertNotEqual(r.returncode, 0, r.stderr)
        self.assertIn(why, r.stderr)


class Hook(HookSetup):
    def test_a_push_of_restricted_files_is_refused(self):
        commit(self.clone, {"evidence/probe/jt.ow": "ours\n", "README.md": "store\n"})
        self.assertEqual(self.push().returncode, 0)
        commit(self.clone, {"evidence/x/outputs/61.ow": "compiled from the corpus\n"})
        self.assertRefused("listed in LOCAL-ONLY.txt")
        # Removing it again in a later commit does not help: history is pushed.
        run("git", "rm", "-q", "evidence/x/outputs/61.ow", cwd=self.clone)
        run("git", *ME, "commit", "-q", "-m", "rm", cwd=self.clone)
        self.assertRefused("listed in LOCAL-ONLY.txt")

    def test_a_file_added_in_a_merge_is_seen(self):
        commit(self.clone, {"README.md": "store\n"})
        self.assertEqual(self.push().returncode, 0)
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

    def test_identities_and_tags(self):
        commit(self.clone, {"README.md": "store\n"}, who=["-c", "user.name=Real Name", "-c", "user.email=me@gmail.com"])
        self.assertRefused("not the mirror's identity")
        clone2 = self.root / "clone2"
        run("git", "clone", "-q", str(self.remote), str(clone2), cwd=self.root)
        mg.install(clone2, self.store, self.comp, self.ours)
        commit(clone2, {"README.md": "store\n"})
        self.assertEqual(self.push(cwd=clone2).returncode, 0)
        run("git", "-c", "user.name=Other", "-c", "user.email=o@gmail.com", "tag", "-a", "-m", "t", "v1",
            cwd=clone2)
        r = self.push("refs/tags/v1", cwd=clone2)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("tagger", r.stderr)
        run("git", *ME, "tag", "-f", "-a", "-m", "t", "v1", cwd=clone2)
        self.assertEqual(self.push("refs/tags/v1", cwd=clone2).returncode, 0)
        # Deleting a ref sends nothing and passes.
        self.assertEqual(self.push(":refs/tags/v1", cwd=clone2).returncode, 0)

    def test_the_hook_fails_closed(self):
        commit(self.clone, {"README.md": "store\n"})
        (self.store / mg.LOCAL_ONLY).unlink()
        self.assertRefused("is missing")
        (self.store / mg.LOCAL_ONLY).write_text("x/*\n", encoding="utf-8")
        os.rename(self.comp, self.root / "moved")
        self.assertRefused("cannot rule out licensed")

    def test_malformed_input_is_refused(self):
        commit(self.clone, {"README.md": "store\n"})
        r = run(sys.executable, "-I", mg.__file__, "pre-push", "--repo", str(self.clone), "--store",
                str(self.store), "--competitors", str(self.comp), "--ours", str(self.ours), "origin", "x",
                cwd=self.clone, check=False, data="garbage\n")
        self.assertEqual(r.returncode, 2)
        self.assertIn("cannot read the pre-push line", r.stderr)

    def test_the_hook_works_in_a_bare_clone(self):
        # Git runs hooks of a bare repository with GIT_DIR=. set; the
        # guard's own git calls in other repositories must not inherit it.
        commit(self.clone, {"evidence/probe/jt.ow": "ours\n"})
        self.assertEqual(self.push().returncode, 0)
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
        # core.hooksPath moves the hook: the guard is no longer active there.
        run("git", "config", "core.hooksPath", str(self.root / "shared-hooks"), cwd=self.clone)
        self.assertFalse(mg.hook_active(self.clone))
        mg.install(self.clone, self.store, self.comp, self.ours)
        self.assertTrue(mg.hook_active(self.clone))
        self.assertTrue((self.root / "shared-hooks" / "pre-push").is_file())


class Backup(HookSetup):
    def mirror(self):
        # backup.py takes bench/competitors from the main checkout.
        with mock.patch.object(backup, "main_checkout", return_value=self.ours):
            backup.github_mirror(self.store, self.clone)

    def test_only_offsite_files_are_pushed(self):
        commit(self.clone, {"README.md": "store\n"})
        self.assertEqual(self.push().returncode, 0)
        write(self.store, {"evidence/probe/a.ow": "ours\n", "evidence/x/outputs/1.ow": "corpus\n",
                           "evidence/y/notes.md": "notes\n"})
        self.mirror()
        files = run("git", "ls-tree", "-r", "--name-only", "origin/main", cwd=self.clone).stdout.split()
        self.assertIn("evidence/probe/a.ow", files)
        self.assertIn("evidence/y/notes.md", files)
        self.assertNotIn("evidence/x/outputs/1.ow", files)
        self.assertNotIn(mg.LOCAL_ONLY, files)

    def test_backup_fails_closed(self):
        commit(self.clone, {"README.md": "store\n"})
        self.assertEqual(self.push().returncode, 0)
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
