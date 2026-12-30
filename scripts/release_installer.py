#!/usr/bin/env python3
"""Build the per-release installer and checksums from a staged release directory."""
import argparse
import hashlib
import json
from pathlib import Path, PurePosixPath
import re
import struct
import subprocess
import tarfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
TARGETS = ("macos-arm64", "macos-x86_64", "linux-arm64", "linux-x86_64")
FILES = ("emela-owl", "emela-owl-0.29", "THIRD-PARTY-NOTICES.txt")
WINDOWS_EXES = ("emela-owl.exe", "emela-owl-0.29.exe", "emela-lint.exe", "emela-lint-0.29.exe")


def metadata():
    raw = subprocess.check_output(
        ["cargo", "metadata", "--no-deps", "--offline", "--locked", "--format-version", "1"],
        cwd=ROOT,
    )
    package = next(p for p in json.loads(raw)["packages"] if p["name"] == "emela-owl")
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
    aliases = {f"{prefix}/dist/emela-lint{s}": f"{prefix}/dist/emela-owl{s}"
               for s in ("", "-0.29")}
    seen = set()
    with tarfile.open(path, "r:gz") as archive:
        for member in archive:
            parts = PurePosixPath(member.name).parts
            # GNU/BSD tar can unpack the two old names without downloading
            # another copy of either executable. No other links are permitted.
            alias = (member.islnk() and member.linkname in seen
                     and aliases.get(member.name) == member.linkname)
            if (not parts or parts[0] != prefix or ".." in parts
                    or member.name != "/".join(parts) or member.name in seen
                    or not (member.isfile() or member.isdir() or alias) or member.mode & 0o6000):
                raise ValueError(f"Unexpected archive member: {member.name}")
            if member.name in aliases and not alias:
                raise ValueError(f"Unexpected compatibility command: {member.name}")
            seen.add(member.name)
            if member.name in required:
                if not member.isfile() or member.size == 0:
                    raise ValueError(f"Expected a nonempty file: {member.name}")
                required.remove(member.name)
    required.update(aliases.keys() - seen)
    if required:
        raise ValueError(f"Missing archive members: {sorted(required)}")


def check_windows_exe(data):
    """Reject wrong-target binaries and COFF symbols containing build paths."""
    if len(data) < 64 or data[:2] != b"MZ":
        raise ValueError("Expected a Windows executable")
    offset = struct.unpack_from("<I", data, 60)[0]
    if offset < 64 or offset + 26 > len(data):
        raise ValueError("Missing PE header")
    signature, machine, _, _, _, symbols, _, flags, magic = struct.unpack_from(
        "<4sHHIIIHHH", data, offset
    )
    if (signature != b"PE\0\0" or machine != 0x8664 or magic != 0x20B
            or not flags & 0x0002 or flags & 0x2000):
        raise ValueError("Expected a Windows x64 executable")
    # MinGW import symbols can retain the build directory even with
    # --remap-path-prefix and strip=debuginfo.
    if symbols:
        raise ValueError("Strip COFF symbols before packaging Windows builds")


def check_windows(path, prefix):
    expected = {f"{prefix}/dist/{n}" for n in (*WINDOWS_EXES, FILES[2])}
    seen = set()
    with zipfile.ZipFile(path) as archive:
        for member in archive.infolist():
            name = member.filename.rstrip("/")
            parts = PurePosixPath(name).parts
            if (not parts or parts[0] != prefix or ".." in parts or "\\" in name
                    or ":" in name or name != "/".join(parts) or name.casefold() in seen
                    or member.external_attr >> 28 not in (0, 4, 8)):
                raise ValueError(f"Unexpected ZIP member: {name}")
            seen.add(name.casefold())
            if name in expected and not member.is_dir() and member.file_size:
                expected.remove(name)
        if expected:
            raise ValueError(f"Missing Windows files: {sorted(expected)}")
        for suffix in ("", "-0.29"):
            new = archive.read(f"{prefix}/dist/emela-owl{suffix}.exe")
            old = archive.read(f"{prefix}/dist/emela-lint{suffix}.exe")
            check_windows_exe(new)
            if new != old:
                raise ValueError("Windows aliases must be identical native executables")
        if archive.testzip() is not None:
            raise ValueError("Damaged Windows archive")


def fill(filename, replacements):
    template = (ROOT / "scripts" / filename).read_text(encoding="utf-8")
    for key, value in replacements.items():
        placeholder = "@" + key + "@"
        if template.count(placeholder) != 1:
            raise ValueError(f"Expected one {placeholder} in the installer template")
        template = template.replace(placeholder, value)
    if re.search(r"@[A-Z0-9_]+@", template):
        raise ValueError("Unresolved installer template field")
    return template


def prefix_for(version):
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("Expected a release version")
    return f"emela-owl-{version}"


def render(directory, version, pins):
    prefix = prefix_for(version)
    replacements = {"VERSION": version, **pins}
    for target in TARGETS:
        archive = directory / f"{prefix}-{target}.tar.gz"
        digest = sha256(archive)
        check_members(archive, prefix)
        replacements[target.upper().replace("-", "_")] = digest
    template = fill("install.sh.in", replacements)
    subprocess.run(["sh", "-n"], input=template.encode(), check=True)
    return template


def render_windows(directory, version, pins):
    prefix = prefix_for(version)
    archive = directory / f"{prefix}-windows-x86_64.zip"
    digest = sha256(archive)
    check_windows(archive, prefix)
    return fill("install.ps1.in", {"VERSION": version, "WINDOWS_X86_64": digest, **pins})


def build(directory):
    version, pins = metadata()
    prefix = prefix_for(version)
    names = [f"{prefix}-{target}.tar.gz" for target in TARGETS]
    names += [
        f"{prefix}-windows-x86_64.zip", f"{prefix}-win32-x64.vsix",
        f"{prefix}-source.tar.gz", f"{prefix}-darwin-arm64.vsix",
        f"{prefix}-universal.vsix", f"emela-owl-cases-{version}.zip",
    ]
    digests = {name: sha256(directory / name) for name in names}
    outputs = {"install.sh": render(directory, version, pins),
               "install.ps1": render_windows(directory, version, pins)}
    for name, content in outputs.items():
        digests[name] = hashlib.sha256(content.encode()).hexdigest()
    outputs["SHA256SUMS"] = "".join(
        f"{digest}  {name}\n" for name, digest in sorted(digests.items())
    )
    for name, text in outputs.items():
        path = directory / name
        if path.is_symlink() or (path.exists() and path.read_bytes() != text.encode()):
            raise ValueError(f"Refusing to overwrite {path}. Stage the release in a fresh directory.")
    for name, text in outputs.items():
        path = directory / name
        if not path.exists():
            with path.open("xb") as stream:
                stream.write(text.encode())
    print(f"Prepared both installers and SHA256SUMS for Emela Owl {version} ({len(digests)} files)")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path, help="staged archives, VSIX packages and cases")
    build(parser.parse_args().directory)
