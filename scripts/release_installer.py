#!/usr/bin/env python3
"""Build the per-release installer and checksums from a staged release directory."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import tarfile

ROOT = Path(__file__).resolve().parents[1]
TARGETS = ("macos-arm64", "macos-x86_64", "linux-arm64", "linux-x86_64")
FILES = ("emela-lint", "emela-lint-0.29", "THIRD-PARTY-NOTICES.txt")


def metadata():
    raw = subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--offline", "--locked", "--format-version", "1"],
        cwd=ROOT,
    )
    package = next(p for p in json.loads(raw)["packages"] if p["name"] == "emela-lint")
    pins = {}
    for dep in package["dependencies"]:
        if dep["name"] == "emela-driver":
            key = "STABLE" if dep["rename"] == "emela-driver-029" else "NEXT"
            pins[key] = dep["source"].split("?rev=")[-1]
    if set(pins) != {"STABLE", "NEXT"} or not all(
        re.fullmatch("[0-9a-f]{40}", pin) for pin in pins.values()
    ):
        raise ValueError("Expected the two pinned Emela drivers")
    return package["version"], pins


def sha256(path):
    if path.is_symlink() or not path.is_file():
        raise ValueError(f"Expected a regular file: {path}")
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def check_members(path, prefix):
    required = {f"{prefix}/dist/{name}" for name in FILES}
    seen = set()
    with tarfile.open(path, "r:gz") as archive:
        for member in archive:
            parts = PurePosixPath(member.name).parts
            if (not parts or parts[0] != prefix or ".." in parts
                    or member.name != "/".join(parts) or member.name in seen
                    or not (member.isfile() or member.isdir()) or member.mode & 0o6000):
                raise ValueError(f"Unexpected archive member: {member.name}")
            seen.add(member.name)
            if member.name in required:
                if not member.isfile() or member.size == 0:
                    raise ValueError(f"Expected a nonempty file: {member.name}")
                required.remove(member.name)
    if required:
        raise ValueError(f"Missing archive members: {sorted(required)}")


def render(directory, version, pins):
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Expected a release version")
    prefix = f"emela-lint-{version}"
    template = (ROOT / "scripts/install.sh.in").read_text(encoding="utf-8")
    replacements = {"VERSION": version, **pins}
    for target in TARGETS:
        archive = directory / f"{prefix}-{target}.tar.gz"
        digest = sha256(archive)
        check_members(archive, prefix)
        replacements[target.upper().replace("-", "_")] = digest
    for key, value in replacements.items():
        placeholder = "@" + key + "@"
        if template.count(placeholder) != 1:
            raise ValueError(f"Expected one {placeholder} in the installer template")
        template = template.replace(placeholder, value)
    if re.search(r"@[A-Z0-9_]+@", template):
        raise ValueError("Unresolved installer template field")
    subprocess.run(["sh", "-n"], input=template.encode(), check=True)
    return template


def build(directory):
    version, pins = metadata()
    template = render(directory, version, pins)
    prefix = f"emela-lint-{version}"
    names = [f"{prefix}-{target}.tar.gz" for target in TARGETS]
    names += [
        f"{prefix}-source.tar.gz", f"{prefix}-darwin-arm64.vsix",
        f"{prefix}-universal.vsix", f"emela-cases-{version}.zip",
    ]
    digests = {name: sha256(directory / name) for name in names}
    digests["install.sh"] = hashlib.sha256(template.encode()).hexdigest()
    outputs = {"install.sh": template, "SHA256SUMS": "".join(
        f"{digest}  {name}\n" for name, digest in sorted(digests.items())
    )}
    for name, text in outputs.items():
        path = directory / name
        if path.is_symlink() or (path.exists() and path.read_bytes() != text.encode()):
            raise ValueError(f"Refusing to overwrite {path}. Stage the release in a fresh directory.")
    for name, text in outputs.items():
        path = directory / name
        if not path.exists():
            with path.open("xb") as stream:
                stream.write(text.encode())
    print(f"Prepared install.sh and SHA256SUMS for Emela Lint {version} ({len(digests)} files)")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="staged release with all eight original assets")
    build(parser.parse_args().directory)
