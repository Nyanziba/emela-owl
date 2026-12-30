#!/usr/bin/env python3
"""Exercise comment placement and line wrapping. Report unstable or lossy formatting."""

import argparse
import difflib
from pathlib import Path
import re
import subprocess
import sys
import tempfile

from generated import Sample, add_options, run, verify

# Each snippet is independent. These are formatter inputs, including migration
# syntax. Only the fixed subset in suite.tsv is also required to type-check.
SNIPPETS = {
    "with": """effect Fetch { fn n() -> Int }
handler Real: Fetch { fn n() { 5 } }
fn work() -> Int { with (r = Real, s = Real) { r.n() + s.n() } }""",
    "arguments": """fn sum(a: Int, b: Int, c: Int) -> Int { a+b+c }
fn f() -> Int { sum(c: 1, a: 2, b: 3) }""",
    "external": """@external(js, "./math.mjs", "times")
fn times(x: Int) -> Int uses {}""",
    "pattern": """fn pick(x: Option[Int]) -> Int { x match {
 Some(n) where n > 0 -> n
 Some(_) -> 0
 None -> -1
} }""",
    "guard": """fn pick(x: Option[Int]) -> Int { x match {
 Some(n) if n > 0 -> n
 Some(_) -> 0
 None -> -1
} }""",
    "impl": """trait Add { fn add(self, other: Int) -> Int }
type Count(v: Int)
impl Count: Add { fn add(self,k) { self.v + k } }""",
    "handler": """effect Fetch[A] { fn get(x: A) -> Int }
handler Live[A](n: Int): Fetch[A] { init(n: Int) { Self(n:) }
 fn get(x) { self.n } }""",
    "pipeline": "fn pick(xs: List[Int]) -> Int { xs |> List.map(|x| x + 1) |> List.filter(|x| x > 0) |> List.length() }",
    "nested": """fn pick(xs: List[Int]) -> Int { xs |> List.head() match {
 Some(x) -> x
 None -> 0
} }""",
    "local": """fn read(x: Int) -> Int { fn double(n: Int) -> Int { n+n }
  double(x)
}""",
    "lambda": "fn sum(xs: List[Int]) -> Int { List.fold(xs, 0, |total, v| { total + v }) }",
    "migration": """fn f(x: Int) -> Int { a = fn(y) { (y + 1) * 2 }
 a(x) }""",
    "signature": """error Missing
fn stop[A](x: Option[A]) -> A fails Missing uses {} { x.or_fail(Missing) }""",
    "iteration": """import Std.Seq
fn display(xs: List[Int]) { for x <- Seq.from_list(xs) {
  _ = dbg(x)
} }""",
    "loop": "fn sum(n: Int) -> Int { loop go(i: 0, v: 0) { if i == n { v } else { go(i+1, v+i) } } }",
    "update": """type Store(a: Int, b: String)
fn rewrite(s: Store) -> Store { Store(a: 42, ..s) }""",
    "import": """import Std.Process.{Args, Process, Stdout}
fn main() { with Process() {
 a <- Args
 out <- Stdout
 out.print_line(a.get(0).or(""))
} }""",
    "expression": "fn calc(x: Int, y: Int) -> Int { if x == 0 || (y == 4 && x % 3 == 2) { x } else { y } }",
    "enum": "enum Flag { One, Two(v: Int), Other(String) } derive Eq, Show",
    "spread": "fn f(xs: List[String]) -> List[String] { [\"a\", \"b\", ..xs] }",
    "string": 'fn f(x: String) -> String { "prefix #{x} end" }',
}
# The controlled inputs above have no escaped quotes. Keep whole strings and
# multi-character operators intact when choosing an insertion point.
PIECE = re.compile(r'"[^"\n]*"|\w+|->|<-|\|>|\.\.|\|\||==|&&|\S')
COMMENT = re.compile(r"#{1,2} [^\n]+$", re.M)


def comments():
    for key, src in SNIPPETS.items():
        for i, m in enumerate(PIECE.finditer(src)):
            right = src[m.end():].lstrip(" ")
            if right:
                for label, prefix in (("line", "#"), ("doc", "##")):
                    text = src[:m.end()] + f" {prefix} marker\n" + right + "\n"
                    yield Sample(f"{key}_{i}_{label}", text, "stable")


def wrapping():
    block = """effect Left { fn left() -> Int }
effect Right { fn right() -> Int }
handler One: Left { fn left() { 1 } }
handler Two: Right { fn right() { 2 } }
fn add(a: Int, b: Int) -> Int { a + b }

fn read() -> Int {
  BODY
}
"""
    forms = {
        "argument": "add(\n    with (One, Two) # provide both\n    { 1 },\n    2,\n  )",
        "tail": "with (One, Two) # provide both\n  { 1 }",
        "named": "with (x = One, y = Two) # providers\n  { x.left() + y.right() }",
        "inside": "with (\n    x = One,\n    y = Two, # providers\n  ) { x.left() + y.right() }",
        "prefix": "# providers\n  with (x = One, y = Two) { x.left() + y.right() }",
    }
    for key, body in forms.items():
        yield Sample(f"with_{key}", block.replace("BODY", body), "stable")

    for count in range(2, 9):
        values = ["1" * n for n in range(8, 8 - count, -1)] + ["7777777"]
        for kind, cmp, op, ns in [("or", "==", "||", values), ("and", "!=", "&&", values),
                                  ("expr", "==", "||", [*range(10000, 10000 + count), 0])]:
            guard = (" " + op + " ").join(f"n {cmp} {x}" for x in ns)
            for label, end in (("line", " # limit\n     "), ("bare", " ")):
                text = ("fn flag(x: Int) -> Int {\n  x match {\n    n where " + guard + end
                        + "-> 1\n    _ -> 2\n  }\n}\n")
                yield Sample(f"guard_{kind}_{count}_{label}", text, "stable")

    for width in range(1, 20):
        expressions = {
            "fold": f"xs |> List.map(|v| v + {width}) |> List.filter(|x| x > 1000000) |> List.fold(0, |m, n| m + n)",
            "pipe": "xs" + " |> List.reverse()" * width + " |> List.length()",
            "string": 'String.length("' + ("a" * width + " ") * 6 + 'work")',
            "args": "List.length([" + "42, " * width + "1, 2, 3, 4, 5])",
        }
        for kind, expr in expressions.items():
            yield Sample(f"wide_{kind}_{width}", """fn pick(opt: Option[Int], xs: List[Int]) -> Int {
  opt match {
    Some(102030) -> 1
    None -> EXPR
    Some(_) -> 3
  }
}
""".replace("EXPR", expr), "stable")


def probe(case, exe):
    def issue(stage, detail, status="fail"):
        return {"case": case.name, "stage": stage, "status": status, "detail": detail}

    with tempfile.TemporaryDirectory(prefix="emela-layout-") as tmp:
        work = Path(tmp)
        src = work / "sample.emel"
        stage = "first"
        try:
            src.write_text(case.source, encoding="utf-8")
            for stage in ("first", "second"):
                code, out, err = verify.invoke(exe, ["fmt", src.name], work, 30)
                text = src.read_bytes().decode("utf-8")
                if code:
                    tags = verify.CODE.findall(out + err)
                    detail = verify.clean_log(out + err, work)
                    if verify.TOOL_ERRORS.intersection(tags):
                        return issue(stage, detail, "error")
                    # Inserting a comment also inserts a newline, which can end
                    # a declaration. Count a clean syntax rejection separately.
                    if (stage == "first" and code == 1 and text == case.source and "internal error" not in detail
                            and any(tag.startswith("E1") for tag in tags)):
                        return issue(stage, detail, "excluded")
                    return issue(stage, detail or f"exit {code}")
                if not text.strip() or COMMENT.findall(text) != COMMENT.findall(case.source):
                    return issue(stage, "empty output or comments changed")
                if stage == "first":
                    first = text
                elif first != text:
                    diff = difflib.unified_diff(first.splitlines(), text.splitlines(), "once", "twice", lineterm="")
                    return issue(stage, "\n".join(diff)[:1400])
        except (OSError, UnicodeDecodeError, subprocess.TimeoutExpired) as e:
            return issue(stage, verify.clean_log(str(e), work), "error")
    return None


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    add_options(parser)
    parser.add_argument("--group", choices=("comments", "wrapping"))
    args = parser.parse_args()
    cases = []
    if args.group != "wrapping":
        cases.extend(comments())
    if args.group != "comments":
        cases.extend(wrapping())
    return run(parser, args, cases, probe=probe, group=args.group or "all")


if __name__ == "__main__":
    sys.exit(main())
