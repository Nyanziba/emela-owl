#!/usr/bin/env python3
"""Package a clean checkout, prebuilt CLIs, license notices and VSIX files."""
import argparse
import gzip
import io
import json
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import time
import xml.etree.ElementTree as ET
import zipfile

import release_installer as release

WINDOWS = "windows-x86_64"
BUNDLES = {"macos-arm64": "darwin-arm64", WINDOWS: "win32-x64"}


def git(*args):
    return subprocess.check_output(["git", *args], cwd=release.ROOT)


def payload(artifacts, target):
    suffix = ".exe" if target == WINDOWS else ""
    names = [name + suffix for name in release.FILES[:2]]
    return {**{name: artifacts / target / name for name in names},
            release.FILES[2]: artifacts / release.FILES[2]}


def check_extension(path, version, platform, files):
    with zipfile.ZipFile(path) as archive:
        meta = json.loads(archive.read("extension/package.json"))
        identity = ET.fromstring(archive.read("extension.vsixmanifest")).find(".//{*}Identity")
        if (identity is None or identity.get("TargetPlatform") != platform
                or identity.get("Version") != version or meta["version"] != version
                or meta["displayName"] != "Emela Owl"
                or (meta["publisher"], meta["name"]) != ("emela-lint", "emela-lint")):
            raise ValueError(f"Wrong extension metadata in {path}")
        bins = [n for n in archive.namelist() if n.startswith("extension/bin/")]
        if sorted(bins) != sorted("extension/bin/" + key for key in files):
            raise ValueError(f"Unexpected bundled files in {path}")
        for key, file in files.items():
            if archive.read("extension/bin/" + key) != file.read_bytes():
                raise ValueError(f"Extension does not match {file}")
        if archive.testzip() is not None:
            raise ValueError(f"Damaged extension: {path}")


def unix_package(dest, source, prefix, files, stamp):
    # Append binaries to the exact git archive, including its commit ID.
    data = io.BytesIO(source)
    with tarfile.open(fileobj=data, mode="a") as archive:
        for name, path in files.items():
            info = tarfile.TarInfo(f"{prefix}/dist/{name}")
            info.mode = 0o755 if name in release.FILES[:2] else 0o644
            info.size = path.stat().st_size
            info.mtime = stamp
            with path.open("rb") as stream:
                archive.addfile(info, stream)
            if name in release.FILES[:2]:
                link = tarfile.TarInfo(info.name.replace("/dist/emela-owl", "/dist/emela-lint"))
                link.linkname = info.name
                link.type = tarfile.LNKTYPE
                link.mode, link.mtime = info.mode, stamp
                archive.addfile(link)
    with dest.open("xb") as stream:
        with gzip.GzipFile(filename="", fileobj=stream, mode="wb", mtime=stamp) as output:
            output.write(data.getbuffer())


def windows_package(dest, revision, prefix, files, stamp):
    git("archive", "--format=zip", f"--prefix={prefix}/", "-o", str(dest), revision)
    with zipfile.ZipFile(dest, "a") as archive:
        # Explorer can extract both names without depending on link support.
        for name, path in files.items():
            names = [name]
            if name.endswith(".exe"):
                names.append(name.replace("emela-owl", "emela-lint"))
            for entry in names:
                item = zipfile.ZipInfo(f"{prefix}/dist/{entry}", time.gmtime(stamp)[:6])
                item.external_attr = 0o100644 << 16
                archive.writestr(item, path.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)


def package(artifacts, out):
    if git("status", "--porcelain"):
        raise ValueError("Commit the source before packaging a release")
    version, _ = release.metadata()
    prefix = release.prefix_for(version)
    revision = git("rev-parse", "HEAD").decode().strip()
    stamp = int(git("log", "-1", "--format=%ct", revision))
    source = git("archive", "--format=tar", f"--prefix={prefix}/", revision)
    (out / f"{prefix}-source.tar.gz").write_bytes(gzip.compress(source, mtime=stamp))
    git("archive", "--format=zip", "-o", str(out / f"emela-owl-cases-{version}.zip"),
        revision, "cases")
    for target in (None, *BUNDLES):
        platform = BUNDLES.get(target)
        name = f"{prefix}-{platform or 'universal'}.vsix"
        check_extension(artifacts / name, version, platform,
                        payload(artifacts, target) if target else {})
        shutil.copyfile(artifacts / name, out / name)
    for target in (*release.TARGETS, WINDOWS):
        files = payload(artifacts, target)
        for platform in ("universal", BUNDLES.get(target)):
            if platform:
                name = f"{prefix}-{platform}.vsix"
                files[name] = out / name
        if target == WINDOWS:
            windows_package(out / f"{prefix}-{target}.zip", revision, prefix, files, stamp)
        else:
            unix_package(out / f"{prefix}-{target}.tar.gz", source, prefix, files, stamp)
    release.build(out)
    print(f"Source commit {revision}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifacts", type=Path, help="one subdirectory per target, notices and VSIX files")
    parser.add_argument("output", type=Path, help="new release directory")
    args = parser.parse_args()
    if args.output.exists() or args.output.is_symlink():
        parser.error("use a fresh output directory")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=args.output.parent) as stage:
        target = Path(stage).resolve() / "release"
        target.mkdir()
        package(args.artifacts.resolve(), target)
        target.rename(args.output)
