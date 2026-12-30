"""Test the independent coverage model and its diagnostic comparison without Emela."""

from contextlib import redirect_stdout
import io
import sys
import unittest
from unittest.mock import patch

import generated
import patterns as model


def case(kind, *arms):
    return model.sample(kind, "probe", [(p, False) if isinstance(p, str) else p for p in arms])


class Coverage(unittest.TestCase):
    def test_identical_values_with_different_spelling_overlap(self):
        result = case("constants", "False", "T_OFF", "T_ON", "True")
        self.assertEqual(result.expected, "W3101,W3101")
        self.assertEqual(result.redundant, (6, 8))
        self.assertEqual(case("enum", "Off", "Value(False)", "Value(bit: True)").expected, "ok")

    def test_guard_may_fail_but_is_unreachable_after_an_unconditional_arm(self):
        self.assertEqual(case("flag", ("True", True), "False").expected, "E3102")
        self.assertEqual(case("flag", ("True", True), "True", "False").expected, "ok")
        self.assertEqual(case("flag", "True", ("True", True)).expected, "E3102,W3101")
        self.assertEqual(case("option", ("_", True), "None", "Some(_)").expected, "ok")

    def test_record_coverage_is_by_field_name(self):
        result = case("gate", "Gate(a: True, ..)", "Gate(b: False, a: True)", "Gate(False, _)")
        self.assertEqual(result.expected, "W3101")
        self.assertEqual(result.redundant, (5,))
        self.assertEqual(case("tuple", "(_, False)", "(True, _)", "(False, True)").expected, "ok")

    def test_list_classes_include_empty_singleton_and_any_longer_tail(self):
        self.assertEqual(case("list", "[]", "[_]", "[_, _, ..tail]").expected, "ok")
        self.assertEqual(case("list", "[]", "[_, _, ..tail]").expected, "E3102")
        self.assertEqual(case("list", "[]", "[_, ..tail]", "[True]").expected, "W3101")
        self.assertEqual(case("list", "[True, ..tail]", "[False, ..tail]").expected, "E3102")

    def test_first_error_catch_all_is_distinct_from_covering_one_tag(self):
        result = case("catch", "Oops(True, _)", "Oops(False, _)", "_", "_", "Oops(_, False)")
        self.assertEqual(result.expected, "W3101,W3101")
        self.assertEqual(result.redundant, (8, 9))
        self.assertEqual(case("catch", "Oops(True, _)").expected, "E3201")
        self.assertEqual(case("gate", "Gate(_, _)", "_").expected, "W3101")

    def test_named_cases_are_deterministic_and_replayable_offline(self):
        for kind in model.FAMILIES:
            rows = list(model.generate(kind, 10))
            self.assertEqual(rows, list(model.generate(kind, 10)))
            self.assertEqual(len(rows), len({row.source for row in rows}))
            self.assertTrue({row.name for row in rows}.issubset(r.name for r in model.generate(kind, 20)))
        with patch.object(sys, "argv", ["patterns.py", "--show", "list_0", "--samples", "0"]), \
                patch.object(generated.shutil, "which", side_effect=AssertionError), redirect_stdout(io.StringIO()) as out:
            self.assertEqual(model.main(), 0)
            self.assertEqual(out.getvalue(), next(model.generate("list", 0)).source)

    def test_correct_warning_on_wrong_line_is_a_failure(self):
        row = case("flag", "_", "True")
        log = "warning[W3101]: unreachable\n   ╭─[ pattern.emel:4:5 ]\n"
        with patch.object(generated.verify, "invoke", return_value=(0, "", log)):
            self.assertIsNone(generated.inspect(row, "cli"))
        with patch.object(generated.verify, "invoke", return_value=(0, "", log.replace("4:5", "3:5"))):
            result = generated.inspect(row, "cli")
        self.assertEqual((result["status"], result["observed_lines"]), ("fail", (3,)))
        with patch.object(generated.verify, "invoke", side_effect=OSError("cannot run")):
            self.assertEqual(generated.inspect(row, "cli")["status"], "error")


if __name__ == "__main__":
    unittest.main()
