"""Regression tests for release planning; no GitHub token required."""
import importlib.util
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("lidb_release_version", ROOT / "scripts/release/version.py")
assert spec is not None and spec.loader is not None
version = importlib.util.module_from_spec(spec)
spec.loader.exec_module(version)


class VersionTests(unittest.TestCase):
    def test_patch_default_and_fix(self):
        self.assertEqual(version.commit_bump("feat(core): add CPU panel"), "patch")
        self.assertEqual(version.commit_bump("docs: update README"), "patch")
        self.assertEqual(version.commit_bump("fix(net): repair parser"), "patch")
        self.assertEqual(version.commit_bump("Merge pull request #7"), "patch")

    def test_minor_feature(self):
        self.assertEqual(version.commit_bump("feat(core): add CPU panel\n\nRelease-Bump: minor"), "minor")
        self.assertEqual(version.increment((0, 0, 9), "minor"), (0, 1, 0))

    def test_patch_increment_stays_in_patch_lane(self):
        self.assertEqual(version.increment((0, 0, 9), "patch"), (0, 0, 10))
        self.assertEqual(version.increment((0, 0, 34222420), "patch"), (0, 0, 34222421))

    def test_major_breaking(self):
        self.assertEqual(version.commit_bump("feat(core)!: redesign socket API"), "major")
        self.assertEqual(version.commit_bump("refactor: schemas\n\nBREAKING CHANGE: incompatible schema"), "major")
        self.assertEqual(version.increment((0, 9, 2), "major"), (1, 0, 0))

    def test_explicit_overrides(self):
        self.assertEqual(version.commit_bump("chore: migration\n\nRelease-Bump: major"), "major")
        self.assertEqual(version.commit_bump("feat: small change\n\nRelease-Bump: patch"), "patch")
        self.assertEqual(version.commit_bump("feat: change\n\nRelease-Bump: minor"), "minor")

    def test_highest_wins(self):
        self.assertEqual(version.highest_bump(["fix: bug", "feat: new", "chore!: break"]), "major")
        self.assertEqual(version.highest_bump(["docs: a", "feat: b"]), "patch")
        self.assertEqual(version.highest_bump(["docs: a", "feat: b\n\nRelease-Bump: minor"]), "minor")

    def test_version_zero_and_empty(self):
        self.assertEqual(version.build_plan([], None)["publish"], False)
        self.assertEqual(version.build_plan(["fix: bug"], None)["tag"], "v0.0.1")
        self.assertEqual(version.build_plan(["feat: new"], "v0.0.9")["tag"], "v0.0.10")
        self.assertEqual(version.build_plan(["chore: update"], "v0.0.34222420")["tag"], "v0.0.34222421")
        self.assertEqual(version.build_plan(["feat!: breaking"], "v0.0.45")["tag"], "v1.0.0")

    def test_tag_validation(self):
        self.assertEqual(version.parse_version("v1.2.3"), (1, 2, 3))
        for bad in ("v01.2.3", "1.2.3", "v1.2.3+1", "v1.2.3-beta"):
            with self.assertRaises(ValueError):
                version.parse_version(bad)

    def test_release_notes(self):
        plan = version.build_plan(["feat: hello", "fix: bug"], None)
        notes = version.render_notes(["feat: hello", "fix: bug"], plan)
        self.assertIn("Updates and improvements", notes)
        self.assertIn("v0.0.1", notes)

    def test_release_workflow_publishes_latest_release(self):
        workflow = (ROOT / ".github/workflows/release.yml").read_text(encoding="utf-8")
        match = re.search(r"gh release create\b[^\n]*(?:\n\s+--[^\n]+)*", workflow)
        self.assertIsNotNone(match)
        command = match.group(0)
        self.assertIn("--latest", command)
        self.assertNotIn("--prerelease", command)


if __name__ == "__main__":
    unittest.main()
