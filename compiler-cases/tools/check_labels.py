#!/usr/bin/env python3
"""Compare named arguments in Emela's bundled API tables and public function declarations."""

import argparse
import json
from pathlib import Path
import re
import sys


SOURCE = re.compile(r"`((?:std|core)/[a-z0-9_/]+\.emel)`")
DEFINITION = re.compile(r"^pub\s+(?:(?:suspend|pure)\s+)?fn\s+([a-z_]\w*)(?:\[[^]]*\])?\s*\(", re.M)
SIGNATURE = re.compile(r"(?:(?P<name>[a-z_]\w*)(?:\[[^]]*\])?)?\s*\(")


def labels(text):
    """Read one parameter list, skipping nested function, record and tuple types."""
    start = 0
    depth = 0
    result = []
    for i, char in enumerate(text):
        if depth == 0 and char in ",)":
            part = text[start:i].strip()
            if part:
                match = re.fullmatch(r"([a-z_]\w*)\s*:\s*.+", part, re.S)
                if not match:
                    return None
                result.append(match[1])
            if char == ")":
                return result
            start = i + 1
        elif char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
    return None


def declarations(source):
    text = re.sub(r"#[^\n]*", "", source)
    for match in DEFINITION.finditer(text):
        names = labels(text[match.end():])
        if names is not None:
            yield match[1], (names, text.count("\n", 0, match.start()) + 1)


def documented(row):
    columns = re.split(r"(?<!\\)\|", row)
    if len(columns) < 5:
        return
    keys = re.findall(r"`([a-z_]\w*)`", columns[1])
    signatures = re.findall(r"`([^`]+)`", columns[2])
    for sig in signatures:
        match = SIGNATURE.match(sig)
        if not match:
            continue
        name = match["name"]
        names = labels(sig[match.end():])
        if names is None:
            continue
        # Some rows give a separate signature for each function. Others, e.g.
        # Shape.description/pattern/format, give a single shared fn(...).
        if name in keys:
            yield name, names
        elif name in ("fn", None) and len(signatures) == 1:
            for key in keys:
                yield key, names


def compare(repo):
    table = repo / "spec/library/api.md"
    lib = repo / "crates/emela-core/lib"
    matched = set()
    differences = []
    functions = {}
    for number, row in enumerate(table.read_text(encoding="utf-8").splitlines(), 1):
        if row.startswith("### "):
            functions = {}
            match = SOURCE.search(row)
            if match:
                source = match[1]
                functions = dict(declarations((lib / source).read_text(encoding="utf-8")))
        elif row.startswith("| `") and functions:
            for key, documented_names in documented(row):
                if key not in functions:
                    continue
                actual, line = functions[key]
                if (source, key) in matched:
                    continue
                matched.add((source, key))
                if actual != documented_names:
                    differences.append({"file": source, "line": line, "spec_line": number,
                                        "name": key, "documented": documented_names, "actual": actual})
    return {"compared": len(matched), "modules": len({f for f, _ in matched}),
            "differences": differences}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo", type=Path, help="Emela source checkout with its matching spec directory")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    try:
        report = compare(args.repo)
    except (OSError, ValueError) as e:
        parser.error(str(e))
    if not report["compared"]:
        parser.error("no API signatures could be matched")
    if args.json:
        print(json.dumps(report, indent=2))
    else:
        print("{compared} matched functions in {modules} modules".format(**report))
        for row in report["differences"]:
            print("{file}:{line} {name} {actual} != api.md:{spec_line} {documented}".format(**row))
    return int(bool(report["differences"]))


if __name__ == "__main__":
    sys.exit(main())
