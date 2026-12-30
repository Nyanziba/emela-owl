"""The saved matrix must not silently drop a failure or import incompatible results."""

from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import matrix
import verify


class Matrix(unittest.TestCase):
    def setUp(self):
        self.case = verify.Case("example.emel", "fn.match", "test", "1", "", "1634")
        self.check = verify.outcome(self.case, "check", 1, False)
        self.data = {
            "emela": "emela 0.30.0-dev+abcdef0",
            "cases": 1,
            "targets": ["js", "wasm", "native"],
            "results": [self.check],
            "steps": 1,
            "skipped": 3,
            "passed": 0,
            "failed": 1,
            "excluded_by_version": [],
        }

    def test_excluded_and_failed_check_are_distinct(self):
        old = verify.Case("old.emel", "effect.state", "test", "2", "", "", "0.29")
        self.data["excluded_by_version"] = ["old.emel"]
        column = matrix.column(self.data, [self.case, old])
        self.assertEqual(column["example.emel", "check"], "fail(1)")
        self.assertEqual(column["example.emel", "native"], "blocked")
        self.assertEqual(column["old.emel", "native"], "n/a")

    def test_missing_and_duplicate_stages_invalidate_the_matrix(self):
        for edits in ({"results": [self.check, self.check]}, {"targets": ["js"]},
                      {"skipped": 2}, {"passed": 1}, {"cases": 2},
                      {"results": [], "steps": 0, "failed": 0}):
            with self.assertRaises(ValueError):
                matrix.column(dict(self.data, **edits), [self.case])

    def test_wrong_summary_or_changed_expectation_is_rejected(self):
        for edits in ({"expected": "E3102"}, {"issue": 999}, {"status": "error"}):
            with self.assertRaises(ValueError):
                matrix.column(dict(self.data, results=[dict(self.check, **edits)]), [self.case])


if __name__ == "__main__":
    unittest.main()
