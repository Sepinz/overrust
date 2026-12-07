"""Tests of bench/mirror_guard.py: python -m unittest bench/test_mirror_guard.py"""

import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import mirror_guard as mg  # noqa: E402

CORPUS_LINE = "Description: \"a third-party mode, licensed for testing only, 1\""
OUR_LINE = "Max Spectators: 7 and some more text to pass the minimum length"


def run(*args, cwd, check=True, data=None):
    r = subprocess.run(args, cwd=cwd, capture_output=True, text=True, input=data)
    if check and r.returncode:
        raise AssertionError(f"{args} failed: {r.stdout}{r.stderr}")
    return r


def commit(repo: Path, files: dict[str, str], msg: str = "c") -> None:
    for rel, text in files.items():
        p = repo / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(text, encoding="utf-8", newline="\n")
    run("git", "add", "-A", cwd=repo)
    run("git", "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", msg, cwd=repo)


class Setup(unittest.TestCase):
    def setUp(self):
        d = tempfile.TemporaryDirectory()
        self.addCleanup(d.cleanup)
        self.root = Path(d.name)
        old = os.environ.get("LOCALAPPDATA")
        os.environ["LOCALAPPDATA"] = str(self.root / "cache")
        self.addCleanup(lambda: os.environ.__setitem__("LOCALAPPDATA", old) if old
                        else os.environ.pop("LOCALAPPDATA", None))
        self.store = self.root / "store"
        self.store.mkdir()
        (self.store / mg.LOCAL_ONLY).write_text("evidence/x/outputs/*\n", encoding="utf-8")
        (self.store / mg.OFFSITE_ALLOW).write_text("# ours\nevidence/probe/*.ow\n", encoding="utf-8")
        self.comp = self.root / "competitors"
        corpus = self.comp / "opy-corpus"
        corpus.mkdir(parents=True)
        for i in range(mg.MIN_COMPETITOR_FILES):
            (corpus / f"{i}.opy").write_text(f"filler {i}\n", encoding="utf-8")
        lines = [CORPUS_LINE.replace("1", str(i)) for i in range(10)] + [OUR_LINE]
        (corpus / "mode.opy").write_text("\n".join(lines) + "\n", encoding="utf-8")
        self.ours = self.root / "ours"
        self.ours.mkdir()
        run("git", "init", "-q", cwd=self.ours)
        commit(self.ours, {"docs/a.md": OUR_LINE + "\n"})
        for ref in ("refs/remotes/origin/main", "refs/remotes/origin/phase2/main"):
            run("git", "update-ref", ref, "HEAD", cwd=self.ours)

    def guard(self, **kw) -> mg.Guard:
        return mg.Guard(self.store, self.comp, self.ours, **kw)


class Rules(Setup):
    def test_without_local_only_nothing_passes(self):
        (self.store / mg.LOCAL_ONLY).unlink()
        with self.assertRaises(mg.PolicyError):
            self.guard()

    def test_without_competitors_nothing_passes(self):
        with self.assertRaises(mg.PolicyError):
            mg.Guard(self.store, self.root / "missing", self.ours)
        with self.assertRaises(mg.PolicyError):
            self.guard(min_files=10**6)

    def test_refusals(self):
        g = self.guard()
        corpus = (self.comp / "opy-corpus" / "mode.opy").read_bytes()
        cases = {
            "evidence/x/outputs/61.ow": "LOCAL-ONLY",
            "evidence/y/out.ow": "a program",
            "evidence/y/out.OPY": "a program",
            "scratch/corpus/a.txt": "corpus folder",
            "evidence/y/copy.txt": "identical",
        }
        for rel, why in cases.items():
            data = corpus if rel.endswith("copy.txt") else b"x\n"
            self.assertIn(why, g.refuse(rel, data) or "", rel)
        extract = "\n".join(CORPUS_LINE.replace("1", str(i)) for i in range(6)).encode()
        self.assertIn("shares 6", g.refuse("scratch/o.txt", extract))

    def test_what_passes(self):
        g = self.guard()
        self.assertIsNone(g.refuse("evidence/probe/jt.ow", b"rule(\"ours\")\n"))
        self.assertIsNone(g.refuse("evidence/y/notes.md", b"plain notes\n"))
        # Lines OverRust's own history has do not count as the corpus's.
        self.assertIsNone(g.refuse("evidence/y/settings.txt", (OUR_LINE + "\n").encode() * 9))
        # A few shared lines in a long file of our own are not an extract.
        own = "\n".join(f"our own long line of text number {i:04}" for i in range(400))
        few = own + "\n" + "\n".join(CORPUS_LINE.replace("1", str(i)) for i in range(5))
        self.assertIsNone(g.refuse("evidence/y/observed.txt", few.encode()))

    def test_cache_gives_the_same_answers(self):
        a, b = self.guard(), self.guard()
        self.assertEqual(a.licensed, b.licensed)
        self.assertEqual(a.corpus_lines, b.corpus_lines)
        self.assertNotIn(OUR_LINE.encode(), a.corpus_lines)


class Hook(Setup):
    def setUp(self):
        super().setUp()
        self.remote = self.root / "remote.git"
        run("git", "init", "-q", "--bare", str(self.remote), cwd=self.root)
        self.clone = self.root / "clone"
        run("git", "clone", "-q", str(self.remote), str(self.clone), cwd=self.root)
        mg.install(self.clone, self.store, self.comp, self.ours)

    def push(self):
        return run("git", "push", "-q", "origin", "HEAD:refs/heads/main", cwd=self.clone, check=False)

    def test_a_push_of_restricted_files_is_refused(self):
        commit(self.clone, {"evidence/probe/jt.ow": "ours\n", "README.md": "store\n"})
        self.assertEqual(self.push().returncode, 0)
        commit(self.clone, {"evidence/x/outputs/61.ow": "compiled from the corpus\n"})
        r = self.push()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("listed in LOCAL-ONLY.txt", r.stderr)
        # Removing it again in a later commit does not help: history is pushed.
        run("git", "rm", "-q", "evidence/x/outputs/61.ow", cwd=self.clone)
        run("git", "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "-m", "rm", cwd=self.clone)
        self.assertNotEqual(self.push().returncode, 0)

    def test_the_hook_fails_closed(self):
        commit(self.clone, {"README.md": "store\n"})
        (self.store / mg.LOCAL_ONLY).unlink()
        r = self.push()
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("is missing", r.stderr)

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
        r = run("git", "push", "-q", "origin", "main", cwd=bare, check=False)
        self.assertEqual(r.returncode, 0, r.stderr)
        commit(self.clone, {"evidence/x/outputs/61.ow": "compiled from the corpus\n"})
        # Staging only: the clone's own hook would refuse this push.
        run("git", "push", "-q", "--no-verify", str(bare), "HEAD:refs/heads/main", cwd=self.clone)
        r = run("git", "push", "-q", "origin", "main", cwd=bare, check=False)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("listed in LOCAL-ONLY.txt", r.stderr)

    def test_install_copies_the_guard_into_the_store(self):
        self.assertTrue((self.store / "tools" / "mirror_guard.py").is_file())
        hook = Path(run("git", "rev-parse", "--git-path", "hooks/pre-push", cwd=self.clone).stdout.strip())
        self.assertIn("pre-push", (self.clone / hook).read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
