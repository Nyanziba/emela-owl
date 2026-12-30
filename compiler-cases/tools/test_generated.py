"""Offline tests for generated-case selection, summaries and formatter probes."""

from contextlib import redirect_stderr, redirect_stdout
import io
import json
import subprocess
import sys
import unittest
from unittest.mock import patch

import generated
import keywords
import layouts
import patterns


class Families(unittest.TestCase):
    def test_ordered_pairs_and_unique_source(self):
        for kind in patterns.FAMILIES:
            keys = patterns.domain(kind)[2]
            rows = list(patterns.generate(kind, samples=0, pairs=True))
            sources = {r.source for r in rows}
            self.assertEqual(len({r.name for r in rows}), len(rows))
            self.assertEqual(len(sources), len(rows))
            for a in keys:
                for b in keys:
                    text = patterns.sample(kind, "expected", [(a, False), (b, False)]).source
                    self.assertIn(text, sources)

    def test_nested_patterns_distinguish_outer_and_inner_absence(self):
        rows = [("Pick(None)", False), ("Pick(Some(_))", False)]
        self.assertEqual(patterns.sample("nested", "", rows).expected, "E3102")
        self.assertEqual(patterns.sample("nested", "", rows + [("Unset", False)]).expected, "ok")
        self.assertEqual(patterns.sample("nested", "", rows + [("Pick(bit: _)", False)]).expected,
                         "E3102,W3101")
        _, _, cells = patterns.domain("product")
        self.assertEqual(len(cells["_"]), 9)
        self.assertEqual(cells["(None, _)"] & cells["(_, Some(True))"], cells["(None, Some(True))"])

    def test_keyword_vocabulary_respects_position_and_edition(self):
        cases = list(keywords.generate("reserved"))
        self.assertEqual(len(cases), len(keywords.TEMPLATES) * len(keywords.WORDS))
        self.assertEqual(len({r.name for r in cases}), len(cases))
        self.assertEqual(len({r.source for r in cases}), len(cases))
        for term in keywords.WORDS:
            self.assertEqual(keywords.expectation(term, "attribute", "reserved"), "ok")
        self.assertEqual(keywords.expectation("ensure", "field", "pre-1663"), "W1001,W1001")
        self.assertEqual(keywords.expectation("ensure", "field", "0.29"), "ok")
        self.assertEqual(keywords.expectation("ensure", "field", "reserved"), "syntax")
        self.assertEqual(keywords.expectation("yield", "field", "0.29"), "syntax")
        self.assertEqual(keywords.expectation("self", "lambda", "reserved"), "E2108@1:21")
        self.assertEqual(len(list(keywords.generate("reserved", "function", "uses"))), 1)

    def test_syntax_error_must_come_from_the_front_end(self):
        row = next(keywords.generate("reserved", "function", "return"))
        for code, msg, expected in [(1, "error[E1101]: bad", None), (1, "error[E2101]: missing", "fail"),
                                    (101, "panic", "fail"), (0, "", "fail"),
                                    (1, "error[E1101]: bad\nerror[E9001]: missing", "error")]:
            with patch.object(generated.verify, "invoke", return_value=(code, "", msg)):
                result = generated.inspect(row, "cli")
            self.assertEqual(result and result["status"], expected)


class Format(unittest.TestCase):
    def test_comments_are_not_inserted_inside_strings_or_operators(self):
        cases = [*layouts.comments(), *layouts.wrapping()]
        self.assertEqual(len({r.name for r in cases}), len(cases))
        self.assertEqual(len({r.source for r in cases}), len(cases))
        for row in layouts.comments():
            self.assertEqual(len(layouts.COMMENT.findall(row.source)), 1)
            if row.name.startswith("string_"):
                self.assertIn('"prefix #{x} end"', row.source)
            if row.name.startswith("pipeline_"):
                self.assertEqual(row.source.count("|>"), 3)

    def test_formatter_can_only_exclude_a_clean_first_pass_syntax_error(self):
        row = next(layouts.comments())
        syntax = (1, "error[E1101]: expected name", "")
        ok = (0, "", "")
        with patch.object(generated.verify, "invoke", return_value=syntax):
            self.assertEqual(layouts.probe(row, "cli")["status"], "excluded")
        with patch.object(generated.verify, "invoke", side_effect=[ok, syntax]):
            result = layouts.probe(row, "cli")
        self.assertEqual((result["status"], result["stage"]), ("fail", "second"))
        with patch.object(generated.verify, "invoke", return_value=(1, "error: internal error", "")):
            self.assertEqual(layouts.probe(row, "cli")["status"], "fail")
        with patch.object(generated.verify, "invoke", side_effect=subprocess.TimeoutExpired("fmt", 3)):
            self.assertEqual(layouts.probe(row, "cli")["status"], "error")

    def test_formatting_detects_a_lost_comment_or_second_pass_change(self):
        row = next(layouts.comments())

        def probe_with(outputs):
            files = iter(outputs)

            def fmt(_exe, args, cwd, _timeout):
                (cwd / args[-1]).write_text(next(files), encoding="utf-8")
                return 0, "", ""

            with patch.object(generated.verify, "invoke", side_effect=fmt):
                return layouts.probe(row, "cli")

        self.assertIsNone(probe_with([row.source, row.source]))
        self.assertEqual(probe_with(["fn demo() {}\n"])["stage"], "first")
        self.assertEqual(probe_with([row.source, row.source + "\n"])["stage"], "second")

    def test_cli_json_counts_exclusions_separately_and_reports_errors(self):
        rows = [generated.Sample(f"probe_{i}", "text", "ok") for i in range(4)]
        data = {"probe_0": None, "probe_1": "excluded", "probe_2": "fail", "probe_3": "error"}

        def probe(case, _exe):
            status = data[case.name]
            return {"case": case.name, "status": status, "detail": ""} if status else None

        def invoke():
            args = ["layouts.py", "--json"]
            out = io.StringIO()
            with (patch.object(sys, "argv", args), patch.object(layouts, "comments", return_value=rows),
                  patch.object(layouts, "wrapping", return_value=[]), patch.object(layouts, "probe", probe),
                  patch.object(generated.shutil, "which", return_value="/fake/emela"),
                  patch.object(generated.verify, "invoke", return_value=(0, "emela 0.30.0", "")),
                  redirect_stdout(out), redirect_stderr(io.StringIO())):
                code = layouts.main()
            return code, json.loads(out.getvalue())

        code, result = invoke()
        self.assertEqual(code, 2)
        self.assertEqual([result[k] for k in ("passed", "failed", "errors", "excluded")], [1, 1, 1, 1])
        self.assertEqual(len(result["results"]), 2)
        data["probe_3"] = None
        self.assertEqual(invoke()[0], 1)
        data["probe_2"] = None
        self.assertEqual(invoke()[0], 0)
        data.update({s: "excluded" for s in data})
        with self.assertRaises(SystemExit):
            invoke()


if __name__ == "__main__":
    unittest.main()
