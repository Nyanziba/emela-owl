#!/usr/bin/env python3
"""Check lower-case reserved and contextual words in 16 independent syntactic positions."""

import argparse
import sys

from generated import Sample, add_options, run

# [kw.reserved], [kw.future] and [kw.contextual]. Self is an upper name, so these
# lower-name positions would reject it even if it were not reserved.
RESERVED = """fn type enum error const trait impl effect handler layer import pub opaque suspend
if else match where fail escape use with assert loop for break self as""".split()
FUTURE = """var return while let mut in do try catch throw async defer macro mod finally
continue null nil typeof ensure instead""".split()
IDENTIFIERS = "fails uses derive init release of by pure dyn provide yield until then value".split()
WORDS = (*RESERVED, *FUTURE, *IDENTIFIERS)
TRANSITION = {"finally", "continue", "null", "nil", "typeof", "ensure", "instead"}

TEMPLATES = {
    "function": "fn NAME() -> Int { 1 }",
    "parameter": "fn id(NAME: Int) -> Int { NAME }",
    "binding": "fn one() -> Int {\n  NAME = 1\n  NAME\n}",
    "lambda": "fn one() -> Int { (|NAME| NAME + 5)(2) }",
    "field": "type Value(NAME: Int)\nfn one(v: Value) -> Int { v.NAME }",
    "argument": "fn f(NAME: Int) -> Int { NAME }\nfn one() -> Int { f(NAME: 1) }",
    "pattern": "fn one(x: Int) -> Int { x match { NAME -> NAME } }",
    "loop": "fn one() -> Int { loop go(NAME: 3) { NAME } }",
    "handler": "effect Bag { fn NAME() -> Int }\nhandler Source: Bag { fn NAME() { 1 } }",
    "alias": "effect Bag { fn fetch() -> Int }\nfn one() -> Int uses { Bag } {\n  NAME <- Bag\n  NAME.fetch()\n}",
    "trait": "trait Label { fn NAME(self) -> Int }\ntype Val(n: Int)\nimpl Val: Label { fn NAME(self) { self.n } }",
    "recursion": "fn f() -> Int { loop NAME(n: 2) { if n > 0 { NAME(n - 1) } else { n } } }",
    "operation": "effect Bag { fn NAME() -> Int }",
    "local": "fn f() -> Int {\n  fn NAME() -> Int { 4 }\n  NAME()\n}",
    "attribute": 'type Row(@key("NAME") word: Int)',
    "opaque": "pub opaque type Value(NAME: Int)",
}


def expectation(word, position, profile):
    if position == "attribute":
        return "ok"  # A string literal, not an identifier.
    if position == "lambda" and word == "self":
        # [diag.list] E2108 covers a misplaced receiver. Its first token is in column 21.
        return "E2108@1:21"
    if profile == "0.29":
        if word == "yield":
            return "syntax"
        if word in ("ensure", "instead"):
            return "ok"
    if (profile != "reserved" and word in TRANSITION) or (profile == "0.29" and word in ("for", "break")):
        return ",".join(["W1001"] * TEMPLATES[position].count("NAME"))
    return "ok" if word in IDENTIFIERS else "syntax"


def generate(profile, position=None, word=None):
    for kind, template in TEMPLATES.items():
        if position and kind != position:
            continue
        for term in WORDS:
            if not word or term == word:
                yield Sample(f"{kind}_{term}", template.replace("NAME", term) + "\n",
                             expectation(term, kind, profile))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    add_options(parser)
    parser.add_argument("--profile", choices=("reserved", "pre-1663", "0.29"), default="reserved",
                        help="reserved (from #1663), pre-1663 (0.30 dev), or 0.29 (0.29.3)")
    parser.add_argument("--position", choices=TEMPLATES)
    parser.add_argument("--word", choices=WORDS)
    args = parser.parse_args()
    cases = list(generate(args.profile, args.position, args.word))
    return run(parser, args, cases, profile=args.profile)


if __name__ == "__main__":
    sys.exit(main())
