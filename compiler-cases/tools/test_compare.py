"""Regression deltas must not silently accept a changed failure, missing row or version mismatch."""

import csv
from pathlib import Path
import tempfile
import unittest

import compare
import verify


class Compare(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.table = Path(tmp.name) / "baseline.tsv"
        self.case = verify.Case("probe.emel", "fn.match", "test", "1", "", "1678")
        self.rows = [verify.outcome(self.case, stage, 0, True) for stage in verify.stages(self.case)]

    def write(self, statuses):
        with self.table.open("w", newline="") as file:
            writer = csv.writer(file, delimiter="\t")
            writer.writerow(["file", "issue", "stage", "old"])
            for stage, status in zip(verify.stages(self.case), statuses):
                writer.writerow([self.case.path, self.case.issue, stage, status])

    def compare(self, **overrides):
        report = {"emela": "emela 0.30.0", "targets": list(verify.BACKENDS),
                  "excluded_by_version": [], "cases": 1, "results": self.rows,
                  "steps": len(self.rows), "skipped": len(verify.stages(self.case)) - len(self.rows),
                  "passed": sum(row["status"] == "pass" for row in self.rows),
                  "failed": sum(row["status"] == "fail" for row in self.rows)}
        return compare.compare({**report, **overrides}, self.table, "old", [self.case])

    def test_incomplete_measurement_cannot_look_like_a_pass(self):
        self.write(["ok"] * 4)
        for options in ({"errors": 1}, {"targets": ["js", "js", "wasm", "native"]},
                        {"targets": ["js"]}, {"excluded_by_version": ["probe.emel"]}):
            with self.subTest(options=options), self.assertRaises(ValueError):
                self.compare(**options)
        self.rows[1]["exit_code"] = None
        with self.assertRaises(ValueError):
            self.compare()

    def test_unusable_suggestion_has_no_second_exit_code(self):
        self.case = verify.Case("probe.emel", "trait.call", "suggest", "E3110@1:8", "", "1676")
        self.rows = [verify.outcome(self.case, "check", 1, True),
                     verify.outcome(self.case, "suggest", None, False)]
        self.write(["ok", "fail(1)"])
        result = self.compare()
        self.assertEqual(result["changes"][0]["after"], "fail(no-edit)")
        self.assertEqual(result["unexpected"], 1)
        self.write(["ok", "fail(no-edit)"])
        self.assertEqual(self.compare()["unchanged_failures"], 1)

    def test_identical_failure_is_kept_and_recovery_is_visible(self):
        self.write(["ok", "fail(1)", "fail(101)", "ok"])
        self.rows[1] = verify.outcome(self.case, "js", 1, False)
        report = self.compare()
        self.assertEqual(report["unchanged_failures"], 1)
        self.assertEqual(report["unexpected"], 0)
        self.assertEqual(report["counts"], {"recovered": 1})

    def test_failing_check_is_counted_once_and_newly_executed_failure_is_visible(self):
        self.write(["ok"] * 4)
        execution = self.rows
        self.rows = [verify.outcome(self.case, "check", 1, False)]
        self.assertEqual(self.compare()["counts"], {"new_failure": 1, "blocked": 3})
        self.write(["fail(1)", "blocked", "blocked", "blocked"])
        self.rows = execution
        self.rows[1] = verify.outcome(self.case, "js", 1, False)
        self.assertEqual(self.compare()["counts"], {"recovered": 1, "new_failure": 1, "unblocked": 2})

    def test_a_failure_changing_to_a_panic_is_unexpected(self):
        self.write(["ok", "fail(1)", "ok", "ok"])
        self.rows[1] = verify.outcome(self.case, "js", 101, False)
        result = self.compare()
        self.assertEqual(result["unexpected"], 1)
        self.assertEqual(result["changes"][0]["kind"], "changed_failure")

    def test_malformed_or_incompatible_baseline(self):
        for values in (["ok"], ["ok", "bad", "ok", "ok"], ["n/a"] * 4,
                       ["ok", "blocked", "ok", "ok"], ["ok", "n/a", "ok", "ok"],
                       ["blocked"] * 4, ["fail(1)", "ok", "blocked", "blocked"]):
            self.write(values)
            with self.assertRaises(ValueError):
                self.compare()
        self.write(["ok"] * 4)
        with self.table.open("a") as src:
            src.write("probe.emel\t1678\tcheck\tok\n")
        with self.assertRaises(ValueError):
            self.compare()
