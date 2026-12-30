#!/usr/bin/env python3
"""Check the fixtures, a test mutation and all automatic edits with the official compiler.

Only the bundled fixtures and generated examples are compiled and executed.
The linter itself does not execute target code.
"""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile

CASES = Path(__file__).resolve().parent.parent / "cases"


def run(*argv, expected=0):
    env = dict(os.environ, EMELA_POMEPROXY="off", NO_COLOR="1")
    for key in list(env):
        if key.startswith("GIT_"):
            del env[key]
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
    groups += [f"integration/{name}" for name in (
        "clean", "official", "audit", "api/base", "api/changed", "api/kept",
    )]
    total = 0
    for i, group in enumerate(groups):
        source = CASES / group
        run(emela, "fmt", "--check", source)
        run(emela, "check", source)
        output = run(emela, "test", "--out-dir", work / f"fixture-{i}", source)
        total += sum(int(n) for n in re.findall(r"test result: ok\. (\d+) passed", output))
    print(f"{len(groups)} groups passed fmt --check, check and test ({total} tests)")


def integration(lint, stable, work):
    examples = CASES / "integration"

    def inspect(source, expected, *args):
        result = json.loads(run(lint, "--json", *args, source))
        ids = sorted(d["id"] for d in result["diagnostics"])
        if sorted(expected) != ids:
            raise SystemExit(f"Expected {expected}, found {ids} in {source} with {args}")
        return result

    inspect(examples / "clean", [], "--official", "--review")
    report = inspect(examples / "official", ["EL601"] if stable else ["EL601", "W3003"],
                     "--official", "--review")
    if report["official"]["mode"] != ("check" if stable else "lint"):
        raise SystemExit("Unexpected official warning stage")
    audit = examples / "audit"
    for policy, expected in [("approved", []), ("expired", ["EL701", "EL702", "EL703", "EL704"])]:
        r = inspect(audit, expected, "--ignore", "EL001", "--config", audit / f"{policy}.toml")
        if r["audit"]["suppressed"] != 2:
            raise SystemExit("Suppression counts changed")

    api = examples / "api"
    project = work / "migration"
    shutil.copytree(api / "base", project, ignore=shutil.ignore_patterns(".git", "target"))
    git = ["git", "-C", project, "-c", f"core.hooksPath={os.devnull}",
           "-c", "commit.gpgsign=false", "-c", "user.name=case", "-c", "user.email=case@example.org"]
    run(*git, "init", "-q")
    run(*git, "add", "Pome.toml", "Pome.lock", "src")
    run(*git, "commit", "-qm", "Original API")
    for tree, expected in [("changed", ["EL516", "EL517", "EL518"]), ("kept", [])]:
        for file in (api / tree / "src").glob("*.emel"):
            shutil.copyfile(file, project / "src" / file.name)
        r = inspect(project, expected, "--diff", "HEAD", "--only", "EL507,EL516,EL517,EL518")
        if r["api_replay"]["failed"] != int(bool(expected)) or r["api_replay"]["unassessed"]:
            raise SystemExit("Historical client check did not match the checked examples")
    print("Official warnings, audit counts and historical API clients matched the expected results.")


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


def simplifications(emela, lint, work):
    source = work / "simplify.emel"
    original = (CASES.parent / "examples" / source.name).read_bytes()
    source.write_bytes(original)
    run(emela, "fmt", "--check", source)

    def verify_test(output_dir):
        result = run(emela, "test", "--out-dir", work / output_dir, source)
        if "test result: ok. 1 passed" not in result:
            raise SystemExit(f"Expected the checkout test to run\n{result}")

    verify_test("unmodified")
    preview = json.loads(run(lint, "--fix-dry-run", "--json", source))
    expected = ["EL207", "EL619", "EL619", "EL309", "EL619"]
    if source.read_bytes() != original or [d["id"] for d in preview["diagnostics"]] != expected:
        raise SystemExit("Unexpected preview or byte changes during dry run")
    applied = json.loads(run(lint, "--fix", "--deny-review", "--json", source))
    changes = applied["fixes"]
    if not changes["applied"] or changes["changes"] != len(expected):
        raise SystemExit("Expected all five simplifications to be applied")
    if changes["patch"] != preview["fixes"]["patch"]:
        raise SystemExit("Applied edits differ from the preview")
    if source.read_bytes().partition(b"@test")[2] != original.partition(b"@test")[2]:
        raise SystemExit("The tests were changed")
    verify_test("simplified")
    second = json.loads(run(lint, "--fix-dry-run", "--json", source))
    if second["fixes"]["changes"] != 0 or second["diagnostics"]:
        raise SystemExit("A second pass should be clean")
    print("Five edits matched the preview. Tests passed before and after. No edits remain.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--emela", required=True, type=Path, help="path to the official Emela CLI")
    parser.add_argument("--lint", required=True, type=Path, help="path to emela-lint")
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--mutation-only", action="store_true", help="only demonstrate EL601")
    group.add_argument("--fix-only", action="store_true", help="only edit and test a temporary copy")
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
        if not (args.mutation_only or args.fix_only):
            fixtures(compiler, "v029" if fingerprint[1] == "0.29.3" else "next", work)
            integration(lint, fingerprint[1] == "0.29.3", work)
        if not args.fix_only:
            mutation(compiler, lint, work)
        if not args.mutation_only:
            simplifications(compiler, lint, work)


if __name__ == "__main__":
    main()
