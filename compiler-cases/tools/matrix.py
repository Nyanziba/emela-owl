#!/usr/bin/env python3
"""Join complete verify.py reports into a stable, path-free TSV, using filenames as column names."""

import argparse
from collections import Counter
import csv
import json
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import verify


def column(report, cases):
    if Counter(report["targets"]) != Counter(verify.BACKENDS):
        raise ValueError("use --targets all for a matrix")
    match = re.match(r"emela (\d+)\.(\d+)\.", report["emela"])
    if not match:
        raise ValueError("unknown compiler version")
    version = tuple(map(int, match.groups()))
    excluded = {case.path for case in cases if not case.applies(version)}
    if (Counter(report["excluded_by_version"]) != Counter(excluded)
            or len(cases) - len(excluded) != report["cases"]):
        raise ValueError("the report is for a different set of cases")
    rows = {(row["file"], row["stage"]): row for row in report["results"]}
    if len(rows) != len(report["results"]) or len(rows) != report["steps"]:
        raise ValueError("a stage is duplicated or missing")
    counts = Counter(r["status"] for r in rows.values())
    if (counts["error"] or report.get("errors", 0) or counts["pass"] != report["passed"]
            or counts["fail"] != report["failed"]
            or counts["pass"] + counts["fail"] != len(rows)):
        raise ValueError("unexpected status, infrastructure error or inconsistent counts")
    values = {}
    for case in cases:
        for stage in verify.stages(case):
            key = (case.path, stage)
            if case.path in excluded:
                values[key] = "n/a"
            elif stage != "check" and values[case.path, "check"].startswith("fail"):
                values[key] = "blocked"
            else:
                row = rows.pop(key, None)
                if not row or row["mode"] != case.mode or row["issue"] != (int(case.issue) if case.issue else None):
                    raise ValueError(f"case or stage changed: {case.path} {stage}")
                want = verify.outcome(case, stage, 0, True)["expected"]
                if row["expected"] != want or row["spec"] != case.section:
                    raise ValueError(f"contract changed: {case.path} {stage}")
                code = row["exit_code"]
                if code is None and stage == "suggest" and row["status"] == "fail":
                    # No edit could be applied, so a second check was never run.
                    result = "fail(no-edit)"
                elif type(code) is int:
                    result = "ok" if row["status"] == "pass" else f"fail({code})"
                else:
                    raise ValueError(f"invalid exit code: {case.path} {stage}")
                diagnostics = row.get("diagnostics", [])
                if diagnostics:
                    result += " " + ",".join(sorted(diagnostics))
                values[key] = result
    if rows or sum(v == "blocked" for v in values.values()) != report["skipped"]:
        raise ValueError("unexpected or unaccounted stages")
    return values


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("reports", type=Path, nargs="+")
    args = parser.parse_args()
    names = [p.stem for p in args.reports]
    if len(set(names)) != len(names) or set(names) & {"file", "issue", "stage"}:
        parser.error("report filenames must be distinct and cannot use file, issue or stage")
    try:
        cases = sorted(verify.read_cases(), key=lambda case: case.path)
        columns = [column(json.loads(p.read_text(encoding="utf-8")), cases) for p in args.reports]
    except (KeyError, OSError, TypeError, ValueError) as error:
        parser.error(str(error))
    writer = csv.writer(sys.stdout, delimiter="\t", lineterminator="\n")
    writer.writerow(["file", "issue", "stage", *names])
    for case in cases:
        for stage in verify.stages(case):
            writer.writerow([case.path, case.issue or "-", stage, *(col[case.path, stage] for col in columns)])


if __name__ == "__main__":
    main()
