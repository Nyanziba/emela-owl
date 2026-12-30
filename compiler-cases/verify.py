#!/usr/bin/env python3
"""Run small Emela contracts in isolation. Requires Python 3.9+ and an Emela CLI."""

import argparse
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
import csv
from dataclasses import asdict, dataclass, fields
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parent
HOSTS = {"js": "EMELA_JS_HOST", "wasm": "EMELA_WASMTIME", "native": "EMELA_CC"}
BACKENDS = tuple(HOSTS)
MISSING = {"missing-test": "test", "missing-run": "run"}
MODES = {"test", "check", "fmt", "suggest", "build", "defect", *MISSING}
TOOL_ERRORS = {"E9001", "E9002", "E9003", "E9101"}
CODE = re.compile(r"^(?:error|warning)\[([EW]\d{4})\]:", re.M)
LOCATION = re.compile(CODE.pattern + r"[^\n]*\n[^\n]*?\.emelx?:(\d+):(\d+)\b", re.M)
DIAG = r"[EW]\d{4}"
POSITION = r"@[1-9]\d*:[1-9]\d*"
SUMMARY = re.compile(r"^test result: ok\. (\d+) passed; 0 failed; 0 filtered out$", re.M)
COLOR = re.compile(r"\x1b\[[0-9;]*m")


@dataclass(frozen=True)
class Case:
    path: str
    section: str
    mode: str
    expected: str
    flags: str
    issue: str
    versions: str = "all"

    def applies(self, version):
        if self.versions == "0.29":
            return version == (0, 29)
        if self.versions == "0.30+":
            return version >= (0, 30)
        return True

    def options(self, version):
        return ["--experimental-" + s for s in self.flags.split(",")
                if s and (s != "unsigned-int" or version == (0, 29))]


def read_cases(root=ROOT):
    with (root / "suite.tsv").open(encoding="utf-8", newline="") as src:
        reader = csv.DictReader(src, delimiter="\t", strict=True)
        if reader.fieldnames != [f.name for f in fields(Case)]:
            raise ValueError("invalid header in suite.tsv")
        cases = []
        for row in reader:
            if None in row or not all(row.values()):
                raise ValueError(f"wrong column count or empty field in suite.tsv:{reader.line_num}")
            cases.append(Case(**{k: "" if v == "-" else v for k, v in row.items()}))
    for case in cases:
        if (not re.fullmatch(r"[a-z][a-z0-9.-]*(,[a-z][a-z0-9.-]*)*", case.section)
                or case.mode not in MODES):
            raise ValueError(f"invalid case {case}")
        if case.mode == "test" and not re.fullmatch(r"[1-9][0-9]*", case.expected):
            raise ValueError(f"expected a positive test count in {case.path}")
        if case.mode == "suggest" and not re.fullmatch("E3110" + POSITION, case.expected):
            raise ValueError(f"expected an E3110 position in {case.path}")
        if case.mode in ("check", "fmt"):
            valid = case.mode == "check" and case.expected == "reject"
            if not valid and not all(valid_codes(option) for option in case.expected.split("|")):
                raise ValueError(f"invalid diagnostic contract in {case.path}")
        if case.mode in MISSING and case.expected != "E9101":
            raise ValueError(f"missing tool tests must expect E9101 in {case.path}")
        if not case.expected or (case.mode == "build" and case.expected != "ok"):
            raise ValueError(f"invalid expectation in {case.path}")
        if case.flags and not re.fullmatch(r"[a-z][a-z0-9-]*(,[a-z][a-z0-9-]*)*", case.flags):
            raise ValueError(f"invalid feature flag in {case.path}")
        if case.issue and not re.fullmatch(r"[1-9][0-9]*", case.issue):
            raise ValueError(f"invalid issue number in {case.path}")
        if case.versions not in ("all", "0.29", "0.30+"):
            raise ValueError(f"invalid version selector in {case.path}")
    entries = Counter(c.path for c in cases)
    sources = {p.relative_to(root).as_posix() for group in ("regressions", "controls", "language", "diagnostics")
               for p in (root / group).rglob("*.emel*") if p.suffix in (".emel", ".emelx")}
    if Counter(sources) != entries:
        raise ValueError(f"unlisted sources {sorted(sources - entries.keys())}, "
                         f"duplicate or absent files {list(entries - Counter(sources))}")
    return cases


def clean_log(log, work):
    # Keep a concise reason in JSON without leaking local paths or process ids.
    lines = []
    for line in log.splitlines():
        if not line or line.startswith("running `"):
            continue
        if line.startswith("stack backtrace:"):
            break
        line = line.replace(str(work), "<temp>").replace(str(ROOT), "<suite>")
        line = line.replace(str(Path.home()), "~")
        lines.append(re.sub(r"^(thread '[^']+') \(\d+\)", r"\1", line))
    return "\n".join(lines[:12])[:1400]


def invoke(exe, args, cwd, timeout, override=None):
    env = dict(os.environ, NO_COLOR="1", EMELA_POMEPROXY="off", RUST_BACKTRACE="1")
    for key in ("EMELA_LIB_DIR", "EMELA_POMEPRIVATE"):
        env.pop(key, None)
    if override:
        env.update(override)
    p = subprocess.run([exe, *args], cwd=cwd, env=env, stdin=subprocess.DEVNULL, text=True,
                       capture_output=True, encoding="utf-8", errors="replace", timeout=timeout)
    return p.returncode, COLOR.sub("", p.stdout), COLOR.sub("", p.stderr)


def check_expected(case):
    return case.expected if case.mode in ("check", "fmt", "suggest") else "ok"


def stages(case, targets=BACKENDS):
    if case.mode == "check":
        return ("check",)
    if case.mode in ("fmt", "suggest"):
        return ("check", case.mode)
    return ("check", *targets)


def outcome(case, stage, code, ok, log="", error=False):
    expected = {"check": check_expected(case), "fmt": "stable",
                "suggest": "both suggestions type-check"}.get(stage, case.expected)
    if stage in HOSTS and case.mode in MISSING:
        expected += " " + HOSTS[stage]
    if not ok and case.mode not in MISSING and TOOL_ERRORS.intersection(CODE.findall(log)):
        error = True
    return {"file": case.path, "spec": case.section, "issue": int(case.issue) if case.issue else None,
            "mode": case.mode, "stage": stage, "expected": expected,
            "exit_code": code, "status": "error" if error else "pass" if ok else "fail",
            "detail": log if not ok else ""}


def valid_codes(option):
    # If positions are requested, require one for every diagnostic, even duplicates.
    pattern = DIAG + (POSITION if "@" in option else "")
    return option == "ok" or all(re.fullmatch(pattern, item) for item in option.split(","))


def diagnostic_matches(expected, code, log):
    if "|" in expected:
        return any(diagnostic_matches(option, code, log) for option in expected.split("|"))
    codes = sorted(CODE.findall(log))
    if expected == "reject":
        # Some invalid declarations have no assigned diagnostic code.
        return code == 1 and any(c.startswith("E") and c not in TOOL_ERRORS for c in codes)
    wanted = [] if expected == "ok" else sorted(expected.split(","))
    if code != int(any(c.startswith("E") for c in wanted)):
        return False
    if "@" in expected:
        located = sorted(f"{c}@{line}:{col}" for c, line, col in LOCATION.findall(log))
        return len(codes) == len(located) and located == wanted
    return codes == wanted and (bool(wanted) or not log.strip())


def check_suggestions(case, log, src, exe, args, timeout):
    """Recheck both E3110 edits for a single, zero-argument method on a named value."""
    line, col = map(int, case.expected.split("@")[1].split(":"))
    lines = src.read_text(encoding="utf-8").splitlines(keepends=True)
    text = lines[line - 1] if line <= len(lines) else ""
    receiver = re.search(r"\b([a-z]\w*)\.$", text[:col - 1])
    method = re.match(r"([a-z]\w*)\(\)", text[col - 1:])
    help_text = re.findall(r"= help: write `([^`\n]+)` or `([^`\n]+)`", log)
    if not receiver or not method or len(help_text) != 1 or len(set(help_text[0])) != 2:
        return outcome(case, "suggest", None, False, "expected a method call and two distinct E3110 edits")
    # Only accept a (possibly qualified) call with the original receiver as its sole argument.
    call = rf"(?:[A-Z]\w*\.)*{method[1]}\({receiver[1]}\)"
    if not all(re.fullmatch(call, edit) for edit in help_text[0]):
        return outcome(case, "suggest", None, False, "unexpected call in E3110 help")
    failures = []
    for edit in help_text[0]:
        lines[line - 1] = text[:receiver.start()] + edit + text[col - 1 + method.end():]
        src.write_text("".join(lines), encoding="utf-8")
        code, out, err = invoke(exe, args, src.parent, timeout)
        if not diagnostic_matches("ok", code, out + err):
            failures.append((code, edit + "\n" + clean_log(out + err, src.parent)))
    return outcome(case, "suggest", failures[0][0] if failures else 0, not failures,
                   "\n".join(detail for _, detail in failures))


def backend_matches(case, target, code, log):
    if case.mode in MISSING:
        return (diagnostic_matches(case.expected, code, log) and HOSTS[target] in log
                and not any(name in log for key, name in HOSTS.items() if key != target))
    if case.mode == "test":
        return code == 0 and SUMMARY.findall(log) == [case.expected]
    if case.mode == "defect":
        defects = [s for s in log.splitlines() if s.startswith("defect:")]
        return code == 101 and defects == ["defect: " + case.expected]
    return case.mode == "build" and code == 0


def verify(case, exe, targets, timeout, version, no_opt=False):
    results = []
    stage = "check"
    with tempfile.TemporaryDirectory(prefix="emela-check-") as tmp:
        work = Path(tmp)
        src = work / Path(case.path).name
        try:
            shutil.copyfile(ROOT / case.path, src)
            args = ["check", *case.options(version), src.name]
            code, out, err = invoke(exe, args, work, timeout)
            log = out + err
            expected = check_expected(case)
            ok = diagnostic_matches(expected, code, log)
            results.append(outcome(case, stage, code, ok,
                                   clean_log(log, work) or "no diagnostic was emitted"))
            results[-1]["diagnostics"] = CODE.findall(log)
            if not ok or case.mode == "check":
                return results
            if case.mode == "suggest":
                stage = "suggest"
                results.append(check_suggestions(case, log, src, exe, args, timeout))
                return results
            if case.mode == "fmt":
                # Formatting works on a disposable copy. Verify both passes reparse.
                stage = "fmt"
                first = None
                for _ in range(2):
                    code, out, err = invoke(exe, ["fmt", src.name], work, timeout)
                    if code:
                        results.append(outcome(case, stage, code, False, clean_log(out + err, work)))
                        return results
                    code, out, err = invoke(exe, args, work, timeout)
                    if not diagnostic_matches("ok", code, out + err):
                        results.append(outcome(case, stage, code, False, "after fmt: " + clean_log(out + err, work)))
                        return results
                    current = src.read_bytes()
                    if first is None:
                        first = current
                results.append(outcome(case, stage, code, first == current, "the second formatting pass changed the file"))
                return results
            for target in targets:
                stage = target
                action = "run" if case.mode == "defect" else MISSING.get(case.mode, case.mode)
                override = None
                if case.mode in MISSING:
                    override = {HOSTS[target]: str(work / "absent-tool")}
                args = [action, "--target", target, "--out-dir", str(work / target), *case.options(version)]
                if no_opt:
                    args.append("--no-opt")
                if action == "test":
                    args.extend(["--reporter", "agent"])
                try:
                    code, out, err = invoke(exe, [*args, src.name], work, timeout, override)
                except subprocess.TimeoutExpired:
                    results.append(outcome(case, target, None, False, "timeout", error=True))
                    continue
                log = out + err
                ok = backend_matches(case, target, code, log)
                reason = clean_log(log, work) or "no output was emitted"
                results.append(outcome(case, stage, code, ok, reason))
            return results
        except (OSError, subprocess.TimeoutExpired) as e:
            results.append(outcome(case, stage, None, False, clean_log(str(e), work), error=True))
            return results


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("filters", nargs="*", help="select case paths by substring")
    parser.add_argument("--issue", type=int, help="limit to a GitHub issue number")
    parser.add_argument("--section", help="limit to an exact spec section, e.g. fn.loop")
    parser.add_argument("--emela", default="emela", help="Emela executable")
    parser.add_argument("--targets", default="js", help="js,wasm,native or all")
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--timeout", type=float, default=60.0, help="seconds per command")
    parser.add_argument("--no-opt", action="store_true", help="disable Emela IR optimisation on build, run and test")
    parser.add_argument("--json", action="store_true", help="write a single report to stdout")
    parser.add_argument("--list", action="store_true", help="list selected cases without invoking Emela")
    args = parser.parse_args()
    targets = BACKENDS if args.targets == "all" else tuple(args.targets.split(","))
    if not set(targets) <= set(BACKENDS) or len(targets) != len(set(targets)):
        parser.error("expected distinct targets chosen from js, wasm and native")
    if args.jobs <= 0 or args.timeout <= 0 or not math.isfinite(args.timeout):
        parser.error("--jobs and --timeout must be positive")
    try:
        cases = [c for c in read_cases()
                 if (not args.filters or any(s in c.path for s in args.filters))
                 and (args.issue is None or str(args.issue) == c.issue)
                 and (args.section is None or args.section in c.section.split(","))]
    except (OSError, ValueError, TypeError, csv.Error) as e:
        parser.error(str(e))
    if not cases:
        parser.error("no cases matched")
    if args.list:
        if args.json:
            print(json.dumps([asdict(c) for c in cases], indent=2))
        else:
            for c in cases:
                print(c.path, c.section, c.mode, c.expected, ("#" + c.issue) if c.issue else "-", c.versions)
        return 0
    exe = shutil.which(args.emela)
    if not exe:
        parser.error(f"no Emela executable at {args.emela}")
    exe = str(Path(exe).resolve())
    try:
        code, out, err = invoke(exe, ["--version"], ROOT, args.timeout)
    except (OSError, subprocess.TimeoutExpired) as e:
        parser.error(str(e))
    match = re.match(r"emela (\d+)\.(\d+)\.", out)
    if code or not match:
        parser.error(f"could not get Emela version: {err or out}")
    version = tuple(map(int, match.groups()))
    if version < (0, 29):
        parser.error("these inputs target the Emela 0.29 and 0.30 series")
    excluded = [c.path for c in cases if not c.applies(version)]
    cases = [c for c in cases if c.applies(version)]
    if not cases:
        parser.error(f"no selected cases apply to {out.strip()}")
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        groups = pool.map(lambda c: verify(c, exe, targets, args.timeout, version, args.no_opt), cases)
        results = [r for group in groups for r in group]
    counts = Counter(r["status"] for r in results)
    exit_code = 2 if counts["error"] else int(counts["fail"] > 0)
    planned = sum(len(stages(c, targets)) for c in cases)
    report = {"emela": out.strip(), "targets": targets, "no_opt": args.no_opt,
              "cases": len(cases), "steps": len(results),
              "excluded_by_version": excluded, "skipped": planned - len(results),
              "tests_passed": sum(int(r["expected"]) for r in results if r["mode"] == "test"
                                  and r["stage"] in targets and r["status"] == "pass"),
              "passed": counts["pass"], "failed": counts["fail"], "errors": counts["error"],
              "exit_code": exit_code, "results": results}
    if args.json:
        print(json.dumps(report, ensure_ascii=False, indent=2))
    else:
        if excluded:
            print("Excluded by version: " + ", ".join(excluded))
        for r in results:
            if r["status"] != "pass":
                issue = f" (#{r['issue']})" if r["issue"] else ""
                print(f"{r['status'].upper()} {r['file']} [{r['stage']}]{issue}: "
                      f"expected {r['expected']}, exit {r['exit_code']}\n{r['detail']}")
        print(("{emela} — {cases} files, {steps} steps, {passed} passed, {failed} failed, "
               "{errors} errors, {skipped} skipped, {tests_passed} tests in passing runs").format(**report))
    return exit_code


if __name__ == "__main__":
    sys.exit(main())
