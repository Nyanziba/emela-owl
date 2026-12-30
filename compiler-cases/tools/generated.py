"""CLI, replay and isolated type checking for generated Emela examples."""

from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify


@dataclass(frozen=True)
class Sample:
    name: str
    source: str
    expected: str
    redundant: tuple = ()


def inspect(case, exe):
    with tempfile.TemporaryDirectory(prefix="emela-sample-") as tmp:
        work = Path(tmp)
        try:
            (work / "sample.emel").write_text(case.source, encoding="utf-8")
            code, out, err = verify.invoke(exe, ["check", "sample.emel"], work, 30)
            log = out + err
            actual = tuple(sorted(int(line) for tag, line, _ in verify.LOCATION.findall(log)
                                  if tag == "W3101"))
            if case.expected == "syntax":
                tags = verify.CODE.findall(log)
                ok = (code == 1 and any(d.startswith("E1") for d in tags)
                      and not verify.TOOL_ERRORS.intersection(tags))
            else:
                ok = verify.diagnostic_matches(case.expected, code, log) and actual == case.redundant
            if ok:
                return None
            problem = "error" if verify.TOOL_ERRORS.intersection(verify.CODE.findall(log)) else "fail"
            return {"case": case.name, "status": problem, "exit_code": code, "expected": case.expected,
                    "expected_lines": case.redundant, "observed_lines": actual,
                    "diagnostics": verify.CODE.findall(log), "detail": verify.clean_log(log, work)}
        except (OSError, subprocess.TimeoutExpired) as e:
            return {"case": case.name, "status": "error", "detail": verify.clean_log(str(e), work)}


def add_options(parser):
    parser.add_argument("--emela", default="emela")
    parser.add_argument("--jobs", type=int, default=2)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--json", action="store_true")
    mode.add_argument("--show", metavar="CASE", help="print a case without running a compiler")


def run(parser, args, cases, probe=inspect, **metadata):
    if args.jobs < 1 or not cases:
        parser.error("expected --jobs >= 1 and at least one case")
    if args.show:
        for case in cases:
            if case.name == args.show:
                sys.stdout.write(case.source)
                return 0
        parser.error("no such case in this selection")
    exe = shutil.which(args.emela)
    if not exe:
        parser.error(f"cannot find {args.emela}")
    exe = str(Path(exe).resolve())
    try:
        code, version, err = verify.invoke(exe, ["--version"], verify.ROOT, 30)
    except (OSError, subprocess.TimeoutExpired) as e:
        parser.error(str(e))
    if code or not version.startswith("emela "):
        parser.error(f"could not read Emela version: {err or version}")
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        results = [r for r in pool.map(lambda c: probe(c, exe), cases) if r]
    failures = [r for r in results if r["status"] != "excluded"]
    excluded = len(results) - len(failures)
    if excluded == len(cases):
        parser.error("all generated inputs were excluded")
    errors = sum(r["status"] == "error" for r in failures)
    result = {"emela": version.strip(), **metadata, "cases": len(cases),
              "families": Counter(c.name.split("_")[0] for c in cases),
              "passed": len(cases) - len(results), "excluded": excluded, "failed": len(failures) - errors,
              "errors": errors, "results": failures}
    if args.json:
        print(json.dumps(result, indent=2, ensure_ascii=False))
    else:
        for failure in failures:
            print(failure["case"], failure["status"], failure["detail"])
        print(("{emela} — {cases} cases, {passed} passed, {failed} failed, "
               "{excluded} excluded, {errors} errors").format(**result))
    return 2 if errors else int(bool(failures))
