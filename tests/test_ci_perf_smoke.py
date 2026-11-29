"""The performance smoke's CI job and its local entry point stay wired up."""
import json
import os
import re
import unittest
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[1]


class PerfSmokeCi(unittest.TestCase):
    def setUp(self):
        self.workflow = yaml.safe_load((ROOT / ".github/workflows/platforms.yml").read_text())
        self.job = self.workflow["jobs"]["perf-smoke"]

    def test_runs_on_the_web_release_build_after_the_builds(self):
        self.assertEqual(self.job["needs"], "build")
        self.assertEqual(self.job["runs-on"], "ubuntu-24.04")
        downloads = [s for s in self.job["steps"] if s.get("uses", "").startswith("actions/download-artifact@")]
        self.assertEqual([s["with"]["name"] for s in downloads], ["frontend-web-release"])
        run = "\n".join(s.get("run", "") for s in self.job["steps"])
        self.assertIn("scripts/run-perf-smoke.sh --bundle", run)
        self.assertIn("google-chrome", run, "the runner's own Chrome; no browser download")
        # Both variables reach the script: one command, continued line by line.
        self.assertRegex(run, r"PLAYWRIGHT_MODULE=[^\n]* \\\n\s*CHROME_BINARY=[^\n]* \\\n\s*scripts/run-perf-smoke\.sh ")

    def test_uses_no_secrets_and_saves_no_caches(self):
        text = yaml.safe_dump(self.job)
        self.assertNotIn("secrets.", text)
        self.assertNotIn("vars.", text)
        for step in self.job["steps"]:
            self.assertFalse(step.get("uses", "").startswith("actions/cache"), step)

    def test_pinned_playwright_and_current_action_versions(self):
        run = "\n".join(s.get("run", "") for s in self.job["steps"])
        self.assertRegex(run, r"playwright-core@\d+\.\d+\.\d+")
        for step in self.job["steps"]:
            uses = step.get("uses", "")
            self.assertNotRegex(uses, r"@v4$", uses)

    def test_local_script_checks_against_the_stored_baseline(self):
        script = ROOT / "scripts/run-perf-smoke.sh"
        self.assertTrue(os.access(script, os.X_OK))
        self.assertIn("perf-smoke.mjs --check", script.read_text())
        baseline = json.loads((ROOT / "scripts/perf/baseline.json").read_text())
        harness = (ROOT / "scripts/perf/perf-smoke.mjs").read_text()
        declared = set(re.findall(r"^  (?:async )?'?([a-z0-9-]+)'?(?:\(browser|: precacheScenario\()", harness, re.M))
        self.assertEqual(declared, set(baseline["scenarios"]), "every scenario has a baseline")
        for kind in ("idle", "hidden"):
            self.assertIn(kind, baseline["ceilings"])


if __name__ == "__main__":
    unittest.main()
