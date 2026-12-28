"""Offline release checks. No executable, network or signing credentials required."""
import json
import os
import tempfile
from contextlib import chdir
from unittest.mock import patch
import unittest
from pathlib import Path

import distribution as d

SHA = "a" * 40
REPO = "example/app"
RECORD = f"Approval: approved\nRun: 45\nCommit: {SHA}\nManifest-SHA256: {'b' * 64}\n"


class DistributionTests(unittest.TestCase):
    def test_channels(self):
        for tag, version, pre in [("v1.2.3", "1.2.3", False), ("v0.9.0", "0.9.0", True),
                                  (f"dev-45-{SHA}", "1.2.3", True)]:
            self.assertEqual(d.review(tag, version, SHA, RECORD), ("45", "b"*64, pre))

    def test_bad_approval_or_tag(self):
        for record in ("", RECORD * 2, RECORD.replace("approved", "pending"),
                       RECORD.replace(SHA, "c"*40), RECORD.replace("b"*64, "bad")):
            with self.assertRaises(ValueError):
                d.review("v1.0.0", "1.0.0", SHA, record)
        for tag in ["v1.0.1", "v1.0.0-rc", f"dev-46-{SHA}", "dev-45-" + "c"*40]:
            with self.assertRaises(ValueError):
                d.review(tag, "1.0.0", SHA, RECORD)

    def test_provenance(self):
        run = dict(id=45, repository=dict(full_name=REPO), head_repository=dict(full_name=REPO),
                   head_sha=SHA, head_branch="main", event="push", status="completed",
                   conclusion="success", path=".github/workflows/ci.yml")
        d.check_run(run, REPO, SHA, "45")
        for key, value in [("id", 1), ("event", "pull_request"), ("head_sha", "c"*40),
                           ("head_branch", "feature"), ("path", "other"), ("conclusion", "failure")]:
            with self.assertRaises(ValueError):
                d.check_run({**run, key: value}, REPO, SHA, "45")

    def test_reviewed_bytes_only(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            for name in d.FILES:
                (folder / name).write_bytes(b"fixture")
            (folder / "BUILD.txt").write_text(
                f"Commit: {SHA}\nRun: 45\nVersion: 1.0.0\nhost: x86_64-pc-windows-msvc\n")
            sums = folder / d.CHECKSUMS
            sums.write_bytes(d.manifest(folder))
            args = (folder, d.checksum(sums), SHA, "45", "1.0.0")
            d.check_files(*args)
            (folder / d.SETUP).write_bytes(b"modified")
            with self.assertRaises(ValueError):
                d.check_files(*args)
            sums.write_bytes(d.manifest(folder))
            with self.assertRaises(ValueError):
                d.check_files(*args)

    def test_promote_reviewed_run_without_rebuilding(self):
        env = dict(GITHUB_REPOSITORY=REPO, GITHUB_REF_NAME="v1.0.0", GITHUB_SHA=SHA,
                   GITHUB_RUN_ID="45", GITHUB_RUN_ATTEMPT="2", GITHUB_OUTPUT="out.txt")
        with tempfile.TemporaryDirectory() as work, chdir(work), patch.dict(os.environ, env):
            Path("Cargo.toml").write_text('[package]\nversion = "1.0.0"\n')
            Path("Cargo.lock").write_text("example")
            Path("target/release").mkdir(parents=True)
            Path("dist").mkdir()
            Path("target/release/subloader.exe").write_bytes(b"portable fixture")
            Path("dist/SubLoader-v1.0.0-Setup-x64.exe").write_bytes(b"installer fixture")
            with patch.object(d, "output", side_effect=["host: x86_64-pc-windows-msvc", "cargo"]):
                d.package()
            self.assertFalse((d.OUT / "subloader.exe").exists())
            d.OUT.rename("original")
            digest = d.checksum(Path("original") / d.CHECKSUMS)
            Path("docs").mkdir()
            Path("docs/release-clearance-v1.0.0.md").write_text(RECORD.replace("b"*64, digest))
            Path("docs/release-v1.0.0.md").write_text("Notes")
            run = dict(id=45, repository=dict(full_name=REPO), head_repository=dict(full_name=REPO),
                       head_sha=SHA, head_branch="main", event="workflow_dispatch", status="completed",
                       conclusion="success", path=".github/workflows/ci.yml")

            def command(args, check):
                self.assertTrue(check)
                if args[0] == "git":
                    self.assertEqual(args[1], "merge-base")
                else:
                    self.assertEqual(args[:4], ["gh", "run", "download", "45"])
                    for file in Path("original").iterdir():
                        (d.OUT / file.name).write_bytes(file.read_bytes())

            history = [SHA, SHA, Path("Cargo.toml").read_text(), json.dumps(run)]
            with patch.object(d, "output", side_effect=history), patch.object(d.subprocess, "run", command):
                d.verify()
            for file in Path("original").iterdir():
                self.assertEqual((d.OUT / file.name).read_bytes(), file.read_bytes())
            self.assertEqual((d.OUT / "notes.md").read_text(), "Notes")
            self.assertIn("prerelease=false", Path("out.txt").read_text())
