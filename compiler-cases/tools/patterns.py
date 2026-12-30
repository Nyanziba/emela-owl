#!/usr/bin/env python3
"""Compare Emela's match and escape diagnostics with explicit sets of covered values."""

import argparse
from itertools import product
import random
import sys

from generated import Sample, add_options, run

FAMILIES = ("flag", "constants", "option", "enum", "tuple", "gate", "list", "catch", "nested", "product")
BOOL = ("False", "True")
BITS = BOOL + ("_",)
PAIRS = tuple(product(BOOL, repeat=2))


def matches(value, pattern):
    return pattern == "_" or pattern == value


def domain(kind):
    """Each pattern denotes a subset of a finite domain, including omitted record fields."""
    header = ""
    if kind in ("tuple", "gate", "catch"):
        name = "Gate" if kind == "gate" else "Oops"
        ty = "(Bool, Bool)" if kind == "tuple" else name
        if kind != "tuple":
            header = ("type" if kind == "gate" else "error") + f" {name}(a: Bool, b: Bool)\n"
        if kind == "catch":
            header += "fn source(ex: Oops) -> Int fails Oops { fail ex }\n"
        sets = {}
        for a, b in product(BITS, repeat=2):
            subset = {i for i, (x, y) in enumerate(PAIRS) if matches(x, a) and matches(y, b)}
            ctor = "" if kind == "tuple" else name
            sets[f"{ctor}({a}, {b})"] = subset
            if kind != "tuple":
                if b == "_":
                    sets[f"{name}(a: {a}, ..)"] = subset
                if a == "_":
                    sets[f"{name}(b: {b}, ..)"] = subset
                sets[f"{name}(b: {b}, a: {a})"] = subset
        size = 4
    elif kind == "list":
        # No pattern inspects the third element. The four length >= 2 classes
        # therefore represent lists of arbitrary length with these first two bits.
        ty, size = "List[Bool]", 7
        sets = {"[]": {0}, "[False]": {1}, "[True]": {2}, "[_]": {1, 2}}
        for n in (1, 2):
            for prefix in product(BITS, repeat=n):
                subset = {i + 3 for i, pair in enumerate(PAIRS)
                          if all(matches(x, p) for x, p in zip(pair, prefix))}
                if n == 1:
                    subset.update(i + 1 for i, x in enumerate(BOOL) if matches(x, prefix[0]))
                sets["[" + ", ".join(prefix) + ", ..tail]"] = subset
    elif kind in ("option", "enum"):
        ty, empty, ctor = "Option[Bool]", "None", "Some"
        if kind == "enum":
            ty, empty, ctor = "Switch", "Off", "Value"
            header = "enum Switch { Off, Value(bit: Bool) }\n"
        sets, size = {empty: {0}}, 3
        for bit in BITS:
            subset = {i + 1 for i, x in enumerate(BOOL) if matches(x, bit)}
            sets[f"{ctor}({bit})"] = subset
            if kind == "enum":
                sets[f"Value(bit: {bit})"] = subset
    elif kind == "nested":
        # A constructor, an optional value and a constructor inside that option.
        header = "enum Pairing { Unset, Pick(bit: Option[Bool]) }\n"
        ty, size = "Pairing", 4
        sets = {"Unset": {0}}
        for pat, indices in domain("option")[2].items():
            for label in ("", "bit: "):
                sets[f"Pick({label}{pat})"] = {i + 1 for i in indices}
    elif kind == "product":
        ty, size = "(Option[Bool], Option[Bool])", 9
        parts = domain("option")[2]
        sets = {f"({a}, {b})": {i * 3 + j for i in parts[a] for j in parts[b]}
                for a, b in product(parts, repeat=2)}
    elif kind == "constants":
        header = "const T_ON: Bool = True\nconst T_OFF: Bool = False\n"
        ty, size = "Bool", 2
        sets = {"T_ON": {0}, "T_OFF": {1}, "True": {0}, "False": {1}}
    elif kind == "flag":
        ty, size = "Bool", 2
        sets = {"True": {0}, "False": {1}}
    else:
        raise ValueError(kind)
    sets["_"] = set(range(size))
    return header, ty, sets


def sequences(kind, keys, samples):
    """Exercise single arms and guard order before the seeded multi-arm cases."""
    for pattern in keys:
        yield [(pattern, False)]
        if kind != "catch" or pattern != "_":
            yield [(pattern, True), (pattern, False)]
            yield [(pattern, False), (pattern, True), ("_", False)]
    rng = random.Random("pattern:" + kind)
    for i in range(samples):
        seq = []
        for _ in range(rng.randint(1, 7)):
            p = rng.choice(keys)
            seq.append((p, rng.randrange(4) == 0 and not (kind == "catch" and p == "_")))
        if i % 3 == 0:
            seq.append(("_", False))
        yield seq


def sample(kind, name, seq):
    header, ty, sets = domain(kind)
    escape = kind == "catch"
    lines = header.splitlines() + [f"fn choose(v: {ty}, enabled: Bool) -> Int {{",
                                  "  source(v) escape {" if escape else "  v match {"]
    covered, redundant = set(), []
    wildcard = False
    for i, (p, guard) in enumerate(seq):
        # [error.escape] distinguishes the first catch-all from an arm for
        # the same tag. It is not W3201 either: the original E contains Oops.
        if wildcard or (sets[p] <= covered and not (escape and p == "_")):
            redundant.append(len(lines) + 1)
        if not guard:
            covered.update(sets[p])
            wildcard |= p == "_"
        lines.append(f"    {p}" + (" where enabled" if guard else "") + f" -> {i}")
    codes = ["W3101"] * len(redundant)
    if covered != sets["_"]:
        codes.append("E3201" if escape else "E3102")
    source = "\n".join(lines + ["  }", "}", ""])
    return Sample(name, source, ",".join(sorted(codes)) or "ok", tuple(redundant))


def generate(kind, samples=100, pairs=False):
    seen = set()
    keys = list(domain(kind)[2])
    for seq in sequences(kind, keys, samples):
        if tuple(seq) not in seen:
            seen.add(tuple(seq))
            yield sample(kind, f"{kind}_{len(seen) - 1}", seq)
    if pairs:
        for a, b in product(keys, repeat=2):
            seq = ((a, False), (b, False))
            if seq not in seen:
                seen.add(seq)
                yield sample(kind, f"{kind}_{len(seen) - 1}", seq)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    add_options(parser)
    parser.add_argument("--family", choices=FAMILIES)
    parser.add_argument("--samples", type=int, default=100, help="additional sequences per family")
    parser.add_argument("--pairs", action="store_true", help="include all ordered pairs without guards")
    args = parser.parse_args()
    if args.samples < 0:
        parser.error("expected --samples >= 0")
    groups = [args.family] if args.family else FAMILIES
    cases = [case for kind in groups for case in generate(kind, args.samples, args.pairs)]
    return run(parser, args, cases, samples=args.samples, pairs=args.pairs)


if __name__ == "__main__":
    sys.exit(main())
