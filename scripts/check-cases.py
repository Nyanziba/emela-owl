#!/usr/bin/env python3
"""Check the fixtures with the matching official compiler and demonstrate EL601.

Only the bundled fixtures and generated examples are compiled and executed.
The linter itself does not execute target code.
"""
import argparse
import json
import os
from pathlib import Path
import re
import subprocess
import tempfile

CASES = Path(__file__).resolve().parent.parent / "cases"


def run(*argv, expected=0):
    env = dict(os.environ, EMELA_POMEPROXY="off", NO_COLOR="1")
    for key in ["EMELA_LIB_DIR", "EMELA_POMEPRIVATE"]:
        env.pop(key, None)
    result = subprocess.run(argv, env=env, text=True, capture_output=True, timeout=90)
    output = result.stdout + result.stderr
    if result.returncode != expected:
        raise SystemExit(f"{argv} returned {result.returncode}\n{output[-1600:]}")
    return output


def fixtures(emela, version, work):
    groups = [
        "common/valid", "common/findings", "common/near_miss", "common/legacy.emel",
        f"{version}/valid", f"{version}/findings",
    ]
    for suite in ("review", "advanced"):
        groups += [f"{suite}/{case}" for case in (
            "findings", "near_miss", version, "diff/base", "diff/changed", "diff/kept",
        )]
    groups += ["advanced/policy", "advanced/policy_ok"]
    total = 0
    for i, group in enumerate(groups):
        source = CASES / group
        run(emela, "fmt", "--check", source)
        run(emela, "check", source)
        output = run(emela, "test", "--out-dir", work / f"fixture-{i}", source)
        total += sum(int(n) for n in re.findall(r"test result: ok\. (\d+) passed", output))
    print(f"{len(groups)} groups passed fmt --check, check and test ({total} tests)")


def mutation(emela, lint, work):
    for factor in (2, 3):
        for direct in (False, True):
            check = "assert fee(3) == 6" if direct else (
                "_ = fee(3)\n  expected = 6\n  assert expected == 6"
            )
            source = work / "sample.emel"
            source.write_text(
                f"fn fee(n: Int) {{ n * {factor} }}\n"
                f"@test\nfn fee_case() {{\n  {check}\n}}\n",
                encoding="utf-8",
            )
            run(emela, "check", source)
            mismatch = direct and factor == 3
            output = run(
                emela, "test", "--out-dir", work / f"result-{factor}-{direct}", source,
                expected=1 if mismatch else 0,
            )
            marker = "1 failed" if mismatch else "1 passed"
            if marker not in output:
                raise SystemExit(f"Expected {marker}\n{output}")
            result = json.loads(run(lint, "--review", "--json", source))
            ids = [d["id"] for d in result["diagnostics"]]
            if not result["complete"] or ids != ([] if direct else ["EL601"]):
                raise SystemExit(f"Unexpected findings {ids}")
            print(f"n * {factor}, direct={direct}, {marker}, lint={ids}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--emela", required=True, type=Path, help="path to the official Emela CLI")
    parser.add_argument("--lint", required=True, type=Path, help="path to emela-lint")
    parser.add_argument("--mutation-only", action="store_true")
    args = parser.parse_args()
    compiler, lint = args.emela.resolve(), args.lint.resolve()
    version = run(lint, "--version").strip()
    official = run(compiler, "--version").strip()
    fingerprint = re.search(r"\(Emela (\S+) ([0-9a-f]{40})\)", version)
    if not fingerprint or fingerprint[1] not in official:
        raise SystemExit(f"Expected matching versions, got {official} and {version}")
    revision = re.search(r"\+([0-9a-f]{7,40})", official)
    if revision and not fingerprint[2].startswith(revision[1]):
        raise SystemExit(f"Mismatched revisions {official} and {version}")
    print(official, version, flush=True)
    with tempfile.TemporaryDirectory(prefix="emela-lint-") as directory:
        work = Path(directory)
        if not args.mutation_only:
            fixtures(compiler, "v029" if fingerprint[1] == "0.29.3" else "next", work)
        mutation(compiler, lint, work)


if __name__ == "__main__":
    main()
