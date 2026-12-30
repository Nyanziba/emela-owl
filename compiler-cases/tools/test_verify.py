"""Contracts for the compiler runner. No installed compiler or network required."""

from contextlib import redirect_stderr, redirect_stdout
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify as cli


def sample(mode="test", expected="1", **kwargs):
    return cli.Case("language/probe.emel", "fn.loop", mode, expected, "", "", **kwargs)


class Contracts(unittest.TestCase):
    def test_diagnostic_multiplicity_and_exit_status(self):
        err = "error[E3001]: a\n"
        warn = "warning[W3101]: b\n"
        self.assertTrue(cli.diagnostic_matches("W3101,E3001", 1, err + warn))
        self.assertTrue(cli.diagnostic_matches("W3101", 0, warn))
        self.assertFalse(cli.diagnostic_matches("E3001", 1, err * 2))
        self.assertFalse(cli.diagnostic_matches("E3001", 0, err))
        self.assertFalse(cli.diagnostic_matches("ok", 0, warn))
        self.assertFalse(cli.diagnostic_matches("ok", 0, "unparsed output"))
        self.assertFalse(cli.diagnostic_matches("reject", 101, "program panicked"))
        self.assertFalse(cli.diagnostic_matches("reject", 1, "error[E9101]: missing"))
        self.assertTrue(cli.diagnostic_matches("reject", 1, "error[E2101]: missing"))

    def test_guard_migration(self):
        key = "W1401|E1406"
        self.assertTrue(cli.diagnostic_matches(key, 0, "warning[W1401]: old"))
        self.assertTrue(cli.diagnostic_matches(key, 1, "error[E1406]: new"))
        self.assertFalse(cli.diagnostic_matches(key, 0, ""))
        self.assertFalse(cli.diagnostic_matches(key, 1, "error[E1406]: new\nwarning[W1401]: old"))

    def test_exact_locations_respect_multiplicity_and_bind_to_their_own_heading(self):
        first = "error[E4405]: outside\n   ╭─[ sample.emel:4:12 ]\n"
        second = "error[E3005]: unknown\n   ╭─[ sample.emel:3:22 ]\n"
        both = "E3005@3:22,E4405@4:12"
        self.assertTrue(cli.diagnostic_matches(both, 1, first + second))
        self.assertFalse(cli.diagnostic_matches(both, 1, first.replace("4:12", "4:10") + second))
        self.assertFalse(cli.diagnostic_matches(both, 1, first + second + "error[E2101]: extra\n"))
        self.assertFalse(cli.diagnostic_matches("E4405@4:12", 1, "error[E4405]: bad\n\nsample.emel:4:12"))
        self.assertTrue(cli.valid_codes(both))
        for bad in ("E3005@0:22", "E3005@3:0", "E3005@3:22,W3101", "E3005@3", "E3005,"):
            self.assertFalse(cli.valid_codes(bad))

    def test_result_must_have_exactly_one_complete_summary(self):
        ok = "test result: ok. 1 passed; 0 failed; 0 filtered out\n"
        self.assertTrue(cli.backend_matches(sample(), "wasm", 0, ok))
        for bad in ("", ok * 2, ok.replace("1 passed", "0 passed"),
                    ok.replace("0 filtered", "1 filtered"), ok.replace("0 failed", "1 failed")):
            self.assertFalse(cli.backend_matches(sample(), "wasm", 0, bad))
        self.assertFalse(cli.backend_matches(sample(), "js", 1, ok))

    def test_compiler_panic_does_not_count_as_an_expected_runtime_defect(self):
        case = sample("defect", "first")
        self.assertTrue(cli.backend_matches(case, "native", 101, "defect: first\n"))
        for bad in ("panic", "defect: second", "defect: first\ndefect: second", "defect: first extra"):
            self.assertFalse(cli.backend_matches(case, "native", 101, bad))

    def test_version_gates_and_feature_flags(self):
        case = cli.Case("x.emel", "api.uint", "test", "1", "unsigned-int", "")
        self.assertEqual(case.options((0, 29)), ["--experimental-unsigned-int"])
        self.assertEqual(case.options((0, 30)), [])
        self.assertFalse(sample(versions="0.30+").applies((0, 29)))
        self.assertFalse(sample(versions="0.29").applies((0, 30)))
        self.assertTrue(sample(versions="0.30+").applies((0, 30)))

    def test_missing_host_needs_the_right_advice(self):
        log = "error[E9101]: tool not found\n   = note: set EMELA_JS_HOST"
        case = sample("missing-test", "E9101")
        self.assertTrue(cli.backend_matches(case, "js", 1, log))
        self.assertFalse(cli.backend_matches(case, "wasm", 1, log))
        self.assertFalse(cli.backend_matches(case, "js", 1, log + " EMELA_WASMTIME"))
        self.assertEqual(cli.outcome(sample(), "js", 1, False, log)["status"], "error")
        self.assertEqual(cli.outcome(case, "wasm", 1, False, log)["status"], "fail")

    def test_registry_rejects_orphans_duplicates_bad_columns_and_invalid_codes(self):
        header = "path\tsection\tmode\texpected\tflags\tissue\tversions\n"
        row = "language/probe.emel\tfn.loop\ttest\t1\t-\t-\tall\n"
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            (base / "language").mkdir()
            (base / "language/probe.emel").touch()
            registry = base / "suite.tsv"
            registry.write_text(header + row)
            self.assertEqual(cli.read_cases(base), [sample()])
            for bad in (header, header + row * 2, header + row.replace("test\t1", "test\t0"),
                        header + row.replace("test\t1", "check\tE1"),
                        header + row.replace("probe", "absent"), header + row.replace("all", ""),
                        header + row.replace("all", "all\textra"), row):
                registry.write_text(bad)
                with self.assertRaises(ValueError):
                    cli.read_cases(base)

    def test_suite_covers_sources_and_counts_real_tests(self):
        for case in cli.read_cases():
            with self.subTest(path=case.path):
                if case.path.startswith("regressions/"):
                    self.assertTrue(case.issue)
                if case.mode == "test":
                    text = (cli.ROOT / case.path).read_text(encoding="utf-8")
                    self.assertEqual(text.splitlines().count("@test"), int(case.expected))

    def test_logs_do_not_publish_private_paths_or_rust_backtraces(self):
        work = Path("/unrelated/workdir")
        log = f"running `node {work}/x`\nthread 'main' (9123) panicked at {work}/main.rs\n"
        log += f"{Path.home()}/projects\nstack backtrace:\nbase details\n"
        cleaned = cli.clean_log(log, work)
        self.assertEqual(cleaned, "thread 'main' panicked at <temp>/main.rs\n~/projects")


class Execution(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.base = Path(temp.name)
        self.path = self.base / "language/probe.emel"
        self.path.parent.mkdir()
        self.path.write_text("before\n")
        root = patch.object(cli, "ROOT", self.base)
        root.start()
        self.addCleanup(root.stop)

    def test_fmt_only_modifies_copy_and_rechecks_both_passes(self):
        count = 0

        def change(_exe, args, cwd, _timeout):
            nonlocal count
            if args[0] == "fmt":
                count += 1
                (cwd / args[-1]).write_text("after " + str(count))
            return 0, "", ""

        with patch.object(cli, "invoke", side_effect=change) as invoked:
            rows = cli.verify(sample("fmt", "ok"), "cli", ["js"], 5, (0, 30))
        self.assertEqual([r["status"] for r in rows], ["pass", "fail"])
        self.assertEqual(invoked.call_count, 5)
        self.assertEqual(self.path.read_text(), "before\n")

    def test_a_failing_check_prevents_execution(self):
        with patch.object(cli, "invoke", return_value=(1, "", "error[E3001]: bad")) as run:
            rows = cli.verify(sample(), "cli", cli.BACKENDS, 5, (0, 30))
        self.assertEqual(run.call_count, 1)
        self.assertEqual([(r["stage"], r["status"]) for r in rows], [("check", "fail")])

    def test_both_suggestions_are_applied_to_the_original_copy(self):
        self.path.write_text("  value.show()\n")
        case = sample("suggest", "E3110@1:9")
        log = ("error[E3110]: ambiguous\n   ╭─[ probe.emel:1:9 ]\n"
               "   = help: write `Probe.show(value)` or `Show.show(value)`\n")
        seen = []

        def run(_exe, args, cwd, _timeout):
            self.assertEqual(args, ["check", "probe.emel"])
            text = (cwd / args[-1]).read_text()
            seen.append(text)
            if "value.show()" in text:
                return 1, "", log
            if "Probe." in text:
                return 1, "", "error[E2101]: unknown module"
            return 0, "", ""

        with patch.object(cli, "invoke", side_effect=run):
            rows = cli.verify(case, "cli", cli.BACKENDS, 5, (0, 30))
            self.assertEqual([r["status"] for r in rows], ["pass", "fail"])
            self.assertIn("E2101", rows[1]["detail"])
            self.assertEqual(seen, ["  value.show()\n", "  Probe.show(value)\n", "  Show.show(value)\n"])
            log = log.replace("Probe.show", "show")
            rows = cli.verify(case, "cli", cli.BACKENDS, 5, (0, 30))
            self.assertEqual([r["status"] for r in rows], ["pass", "pass"])
            self.assertEqual(cli.stages(case), ("check", "suggest"))
        self.assertEqual(self.path.read_text(), "  value.show()\n")

    def test_unrecognized_or_duplicate_help_does_not_create_a_success(self):
        self.path.write_text("value.show()\n")
        case = sample("suggest", "E3110@1:7")
        for help_text in ("", "show(value)` or `show(value)", "other(value)` or `Show.show(value)",
                          "show(x)` or `Show.show(value)", "show(value)` or `something()"):
            log = "error[E3110]: ambiguous\n  ╭─[ probe.emel:1:7 ]\n = help: write `" + help_text + "`"
            with patch.object(cli, "invoke", return_value=(1, "", log)) as invoked:
                rows = cli.verify(case, "cli", cli.BACKENDS, 5, (0, 30))
            self.assertEqual([r["status"] for r in rows], ["pass", "fail"])
            self.assertEqual(invoked.call_count, 1)

    def test_timeout_on_one_target_does_not_hide_another(self):
        with patch.object(cli, "invoke", side_effect=[
            (0, "", ""), subprocess.TimeoutExpired("js", 2),
            (0, "test result: ok. 1 passed; 0 failed; 0 filtered out\n", ""),
        ]):
            rows = cli.verify(sample(), "cli", ["js", "wasm"], 2, (0, 30))
        self.assertEqual([r["status"] for r in rows], ["pass", "error", "pass"])

    def test_no_opt_is_only_forwarded_to_codegen_steps(self):
        for mode, expected, command in (("test", "1", "test"), ("defect", "oops", "run"),
                                        ("build", "ok", "build")):
            with patch.object(cli, "invoke", return_value=(0, "", "")) as invoked:
                cli.verify(sample(mode, expected), "cli", ["js"], 5, (0, 30), no_opt=True)
            check, execute = (c.args[1] for c in invoked.call_args_list)
            self.assertNotIn("--no-opt", check)
            self.assertEqual(execute[0], command)
            self.assertEqual(execute.count("--no-opt"), 1)

    def test_json_reports_excluded_and_skipped_separately(self):
        out = io.StringIO()
        argv = ["verify.py", "--json", "--targets", "all"]
        with (patch.object(cli, "read_cases", return_value=[sample(), sample(versions="0.29")]),
              patch.object(cli.shutil, "which", return_value="/fake/emela"),
              patch.object(cli, "invoke", side_effect=[(0, "emela 0.30.0-dev+abc", ""),
                                                       (1, "", "error[E3001]: mismatch")]),
              patch.object(sys, "argv", argv), redirect_stdout(out)):
            self.assertEqual(cli.main(), 1)
        report = json.loads(out.getvalue())
        self.assertEqual(report["cases"], 1)
        self.assertEqual(report["skipped"], 3)
        self.assertEqual(report["excluded_by_version"], ["language/probe.emel"])
        self.assertEqual(report["tests_passed"], 0)

    def test_bad_settings_do_not_produce_empty_success(self):
        for opts in (["--targets", "js,js"], ["--jobs", "0"], ["--timeout", "nan"],
                     ["--issue", "99999999"], ["--section", "absent"]):
            with patch.object(sys, "argv", ["verify.py", *opts]), redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit) as stop:
                    cli.main()
                self.assertEqual(stop.exception.code, 2)


if __name__ == "__main__":
    unittest.main()
