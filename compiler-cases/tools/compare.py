#!/usr/bin/env python3
"""Show changes from a measured column, distinguishing known failures from new ones."""

import argparse
from collections import Counter
import csv
import json
from pathlib import Path
import re
import sys

from matrix import column, verify


def baseline(path, name, issues):
    values = {}
    with path.open(encoding="utf-8", newline="") as src:
        reader = csv.DictReader(src, delimiter="\t", strict=True)
        header = reader.fieldnames or []
        if (header[:3] != ["file", "issue", "stage"] or len(set(header)) != len(header)
                or name not in header[3:]):
            raise ValueError(f"unknown or invalid matrix column {name}")
        for row in reader:
            key = row["file"], row["stage"]
            if key in values or key not in issues or row["issue"] != issues[key]:
                raise ValueError(f"duplicate or incompatible matrix row {key}")
            value = row[name]
            if None in row or None in row.values():
                raise ValueError(f"wrong matrix column count for {key}")
            no_edit = row["stage"] == "suggest" and value == "fail(no-edit)"
            if not no_edit and not re.fullmatch(
                    r"n/a|blocked|(?:ok|fail\(-?\d+\))(?: [EW]\d{4}(?:,[EW]\d{4})*)?", value):
                raise ValueError(f"invalid result for {key} in {name}")
            values[key] = value
    if set(values) != set(issues):
        raise ValueError("matrix does not cover every registered stage")
    for (file, stage), value in values.items():
        check = values[file, "check"]
        if ((check == "n/a") != (value == "n/a")
                or (value == "blocked") != (stage != "check" and check.startswith("fail"))):
            raise ValueError(f"inconsistent prerequisite for {file} {stage}")
    return values


def compare(report, path, name, cases):
    actual = column(report, cases)
    issues = {(case.path, stage): case.issue or "-" for case in cases for stage in verify.stages(case)}
    before = baseline(path, name, issues)
    changes = []
    unchanged_failures = 0
    for key, value in sorted(actual.items()):
        old = before[key]
        if value == old:
            unchanged_failures += int(value.startswith("fail"))
            continue
        if "n/a" in (value, old):
            raise ValueError("version exclusions differ, select a baseline for the same language version")
        if value.startswith("fail"):
            kind = "changed_failure" if old.startswith("fail") else "new_failure"
        elif value == "blocked":
            kind = "blocked"
        elif old.startswith("fail"):
            kind = "recovered"
        elif old == "blocked":
            kind = "unblocked"
        else:
            kind = "accepted_change"
        changes.append({"file": key[0], "issue": int(issues[key]) if issues[key] != "-" else None,
                        "stage": key[1], "kind": kind, "before": old, "after": value})
    counts = Counter(row["kind"] for row in changes)
    return {"emela": report["emela"], "column": name, "no_opt": report.get("no_opt", False),
            "unchanged_failures": unchanged_failures,
            "unexpected": counts["new_failure"] + counts["changed_failure"],
            "counts": counts, "changes": changes}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path, help="full verify.py --targets all --json output")
    parser.add_argument("--column", required=True, help="reference column, for example next-rel")
    parser.add_argument("--matrix", type=Path, default=verify.ROOT / "MATRIX.tsv")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    try:
        report = json.loads(args.report.read_text(encoding="utf-8"))
        result = compare(report, args.matrix, args.column, verify.read_cases())
    except (KeyError, OSError, TypeError, ValueError, csv.Error) as error:
        parser.error(str(error))
    if args.json:
        print(json.dumps(result, indent=2, ensure_ascii=False))
    else:
        for row in result["changes"]:
            issue = f" #{row['issue']}" if row["issue"] else ""
            print(f"{row['kind']} {row['file']} [{row['stage']}]{issue} {row['before']} -> {row['after']}")
        print(("{emela} vs {column} — {changes_count} changes, {unexpected} new or changed failures, "
               "{unchanged_failures} unchanged failures").format(**result, changes_count=len(result["changes"])))
    return int(result["unexpected"] > 0)


if __name__ == "__main__":
    sys.exit(main())
