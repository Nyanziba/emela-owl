#!/usr/bin/env python3
"""Network-free tests for release packaging and the installer templates."""
from pathlib import Path
import io
import os
import shutil
import struct
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch
import zipfile
from package_release import unix_package, windows_package
from release_installer import TARGETS, FILES, WINDOWS_EXES, check_members, render, render_windows

PINS = {"NEXT": "a" * 40, "STABLE": "b" * 40}


def executable(path, contents):
    path.write_text("#!/bin/sh\nset -eu\n" + contents + "\n")
    path.chmod(0o755)


def archive(directory, version, broken=False, link=False, bad_alias=False):
    prefix = "emela-owl-" + version
    path = directory / f"{prefix}-{TARGETS[0]}.tar.gz"
    with tarfile.open(path, "w:gz") as tar:
        versions = (f"0.30.0 {PINS['NEXT']}", f"0.29.3 {PINS['STABLE']}")
        for i, name in enumerate(FILES):
            data = b"Third party notices\n"
            if i < 2:
                data = ("#!/bin/sh\ncase \"$0\" in *emela-owl*) name=emela-owl;; *) name=emela-lint;; esac\n"
                        f'echo "$name {version} (Emela {versions[i]})"\n').encode()
                if broken and i == 1:
                    data += b"exit 1\n"
            member = tarfile.TarInfo(f"{prefix}/dist/{name}")
            member.size = len(data)
            if link and i == 1:
                member.type = tarfile.SYMTYPE
                member.linkname = "../bad"
                member.size = 0
            tar.addfile(member, io.BytesIO(data))
        for suffix in ("", "-0.29"):
            alias = tarfile.TarInfo(f"{prefix}/dist/emela-lint{suffix}")
            alias.type = tarfile.LNKTYPE
            alias.linkname = "../outside" if bad_alias else f"{prefix}/dist/emela-owl{suffix}"
            tar.addfile(alias)
    for target in TARGETS[1:]:
        shutil.copyfile(path, directory / f"{prefix}-{target}.tar.gz")
    return render(directory, version, PINS)


class Installer(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(prefix="emela lint test ")
        self.addCleanup(tmp.cleanup)
        self.work = Path(tmp.name).resolve()
        self.home = self.work / "temporary home"
        self.home.mkdir()
        self.bin = self.home / ".local/bin"
        self.store = self.bin / ".emela-lint"
        self.mock = self.work / "mock commands"
        self.mock.mkdir()
        self.env = {
            "PATH": str(self.mock) + os.pathsep + os.environ["PATH"],
            "HOME": str(self.home),
            "RELEASES": str(self.work),
        }
        executable(self.mock / "curl", r"""
            test "$1" = -qfsSL
            test "$2" = --proto && test "$3" = '=https'
            test "$4" = --proto-redir && test "$5" = '=https'
            while [ "$1" != -o ]; do shift; done
            printf '%s\n' "$3" > "$RELEASES/request"
            case "$3" in
              https://github.com/Nyanziba/emela-owl/releases/download/v*) ;;
              *) exit 1 ;;
            esac
            if [ "${FAIL_NETWORK:-}" ]; then exit 22; fi
            cp "$RELEASES/${3##*/}" "$2"
            if [ "${CORRUPT:-}" ]; then printf x >> "$2"; fi
        """)
        self.script = archive(self.work, "0.5.0")

    def install(self, source=None, ok=True, **env):
        result = subprocess.run(["sh"], input=self.script if source is None else source,
                                cwd=self.work, env={**self.env, **env}, capture_output=True,
                                text=True, timeout=20)
        self.assertEqual(result.returncode == 0, ok, result.stderr)
        return result

    def verify(self, version, directory=None):
        directory = directory or self.bin
        state = directory / ".emela-lint"
        for name in (*FILES[:2], "emela-lint", "emela-lint-0.29"):
            self.assertTrue((directory / name).is_symlink())
            line = subprocess.check_output([directory / name, "--version"], text=True)
            command = name.removesuffix("-0.29")
            frontend = f"0.29.3 {PINS['STABLE']}" if name.endswith("-0.29") else f"0.30.0 {PINS['NEXT']}"
            self.assertEqual(line.strip(), f"{command} {version} (Emela {frontend})")
            self.assertEqual((directory / name).resolve().parent, (state / "current").resolve())
        self.assertTrue((state / "current" / FILES[2]).is_file())
        self.assertFalse((directory / ".emela-lint.install.lock").exists())
        self.assertFalse(list(state.glob(".stage.*")))

    def test_upgrade_reinstall_rollback_and_relative_bin(self):
        self.install()
        self.install()
        self.verify("0.5.0")
        new = archive(self.work, "0.6.0")
        self.install(new)
        self.verify("0.6.0")
        self.install()
        self.verify("0.5.0")
        self.install(EMELA_LINT_INSTALL_DIR="local bin")
        self.verify("0.5.0", self.work / "local bin")
        self.install(EMELA_OWL_INSTALL_DIR="owl bin", EMELA_LINT_INSTALL_DIR="unused")
        self.verify("0.5.0", self.work / "owl bin")
        self.assertFalse((self.work / "unused").exists())
        self.assertFalse((self.home / ".profile").exists())

    def test_download_corruption_failed_version_check_and_failed_switch_keep_both(self):
        self.install()
        new = archive(self.work, "0.6.0")
        for flag in ["FAIL_NETWORK", "CORRUPT"]:
            self.install(new, ok=False, **{flag: "1"})
            self.verify("0.5.0")
        self.install(archive(self.work, "0.6.1", broken=True), ok=False)
        self.verify("0.5.0")
        executable(self.mock / "mv", """
            case "$1" in -f*) exit 42 ;; esac
            exec /bin/mv "$@"
        """)
        self.install(new, ok=False)
        self.verify("0.5.0")
        (self.mock / "mv").unlink()
        self.install(new)
        self.verify("0.6.0")

    def test_failed_second_link_cleans_first_public_name(self):
        executable(self.mock / "ln", """
            case "$3" in */emela-lint-0.29) exit 42 ;; esac
            exec /bin/ln "$@"
        """)
        self.install(ok=False)
        self.assertFalse(os.path.lexists(self.bin / "emela-lint"))
        self.assertFalse(os.path.lexists(self.bin / "emela-owl"))
        self.assertFalse(os.path.lexists(self.bin / "emela-owl-0.29"))
        self.assertFalse(os.path.lexists(self.store / "current"))
        (self.mock / "ln").unlink()
        self.install()
        self.verify("0.5.0")

    def test_concurrent_install_unowned_paths_and_tampered_slot(self):
        self.bin.mkdir(parents=True)
        lock = self.bin / ".emela-lint.install.lock"
        lock.mkdir()
        self.install(ok=False)
        self.assertTrue(lock.is_dir())
        lock.rmdir()
        for name in ("emela-owl", "emela-owl-0.29", "emela-lint", "emela-lint-0.29", ".emela-lint"):
            path = self.bin / name
            path.write_text("existing")
            self.install(ok=False)
            self.assertEqual(path.read_text(), "existing")
            path.unlink()
            path.symlink_to(self.work / "missing")
            self.install(ok=False)
            self.assertTrue(path.is_symlink())
            path.unlink()
            path.mkdir()
            self.install(ok=False)
            path.rmdir()
        self.install()
        stable = self.store / "current" / "emela-lint-0.29"
        stable.write_text("modified")
        self.install(ok=False)
        self.assertEqual(stable.read_text(), "modified")

    def test_platform_selection_translation_and_unsupported_target(self):
        executable(self.mock / "uname", """
            if [ "$1" = -s ]; then echo "$OS"; else echo "$ARCH"; fi
        """)
        executable(self.mock / "sysctl", 'echo "$ROSETTA"')
        for system, arch, translated, target in [
            ("Linux", "x86_64", "0", "linux-x86_64"),
            ("Linux", "aarch64", "0", "linux-arm64"),
            ("Darwin", "arm64", "0", "macos-arm64"),
            ("Darwin", "x86_64", "0", "macos-x86_64"),
            ("Darwin", "x86_64", "1", "macos-arm64"),
        ]:
            self.install(ok=False, OS=system, ARCH=arch, ROSETTA=translated, FAIL_NETWORK="1")
            self.assertTrue((self.work / "request").read_text().endswith(f"/emela-owl-0.5.0-{target}.tar.gz\n"))
        (self.work / "request").unlink()
        self.install(ok=False, OS="Linux", ARCH="i386")
        self.install(ok=False, OS="SunOS", ARCH="x86_64")
        self.assertFalse((self.work / "request").exists())

    def test_cut_script_and_unsafe_archive_do_not_install(self):
        self.install(self.script.split("    download\n")[0], ok=False)
        self.install(self.script.rsplit('main "$@"', 1)[0])
        self.assertFalse(self.bin.exists())
        with self.assertRaises(ValueError):
            archive(self.work, "1.0.0", link=True)
        with self.assertRaises(ValueError):
            archive(self.work, "1.0.0", bad_alias=True)

    def test_pre_rename_layout_survives_failed_switch_and_can_be_upgraded(self):
        self.install()
        for name in FILES[:2]:
            (self.bin / name).unlink()
        previous = os.readlink(self.store / "current")
        new = archive(self.work, "0.6.0")
        executable(self.mock / "mv", """
            case "$1" in -f*) exit 42 ;; esac
            exec /bin/mv "$@"
        """)
        self.install(new, ok=False)
        self.assertEqual(os.readlink(self.store / "current"), previous)
        for name in FILES[:2]:
            self.assertFalse(os.path.lexists(self.bin / name))
        for name in ("emela-lint", "emela-lint-0.29"):
            out = subprocess.check_output([self.bin / name, "--version"], text=True)
            self.assertIn("0.5.0", out)
        (self.mock / "mv").unlink()
        self.install(new)
        self.verify("0.6.0")


def windows_stub(label, machine=0x8664, symbols=0):
    header = b"MZ" + bytes(58) + struct.pack("<I", 64)
    return header + struct.pack(
        "<4sHHIIIHHH", b"PE\0\0", machine, 1, 0, 0, symbols, 240, 2, 0x20B
    ) + label


class Packages(unittest.TestCase):
    def test_tar_aliases_share_the_original_files_and_preserve_the_source(self):
        prefix = "emela-owl-0.6.0"
        source = io.BytesIO()
        with tarfile.open(fileobj=source, mode="w") as archive:
            readme = tarfile.TarInfo(prefix + "/README.md")
            readme.size = 5
            archive.addfile(readme, io.BytesIO(b"hello"))
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            files = {name: root / name for name in FILES}
            for name, file in files.items():
                file.write_bytes(name.encode())
            output = root / "test.tar.gz"
            unix_package(output, source.getvalue(), prefix, files, 1700000000)
            check_members(output, prefix)
            with tarfile.open(output) as tar:
                self.assertEqual(tar.extractfile(readme.name).read(), b"hello")
                for name in FILES[:2]:
                    alias = prefix + "/dist/" + name.replace("owl", "lint")
                    self.assertTrue(tar.getmember(alias).islnk())
                    self.assertEqual(tar.extractfile(alias).read(), name.encode())
                    self.assertTrue(tar.getmember(prefix + "/dist/" + name).mode & 0o111)

    def test_windows_packaging_uses_standalone_copies(self):
        prefix = "emela-owl-0.6.0"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            output = root / (prefix + "-windows-x86_64.zip")
            with zipfile.ZipFile(output, "w") as archive:
                archive.writestr(prefix + "/README.md", b"hello")
            files = {name: root / name for name in (*WINDOWS_EXES[:2], FILES[2])}
            for name, file in files.items():
                file.write_bytes(windows_stub(name.encode()))
            with patch("package_release.git"):
                windows_package(output, "HEAD", prefix, files, 1700000000)
            render_windows(root, "0.6.0", PINS)
            with zipfile.ZipFile(output) as archive:
                self.assertEqual(archive.read(prefix + "/README.md"), b"hello")
                for name in WINDOWS_EXES:
                    self.assertEqual(archive.read(prefix + "/dist/" + name),
                                     windows_stub(name.replace("lint", "owl").encode()))

    def test_windows_template_is_pinned_and_rejects_mismatched_aliases(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            archive = root / "emela-owl-0.6.0-windows-x86_64.zip"
            for mode in ("ok", "missing", "mismatch", "case", "escape", "arm", "symbols", "short"):
                with zipfile.ZipFile(archive, "w") as z:
                    start = "emela-owl-0.6.0/dist/"
                    z.writestr(start + FILES[2], b"notices")
                    for i, name in enumerate(WINDOWS_EXES):
                        if i == 3 and mode == "missing":
                            continue
                        image = windows_stub(bytes([i if mode == "mismatch" else i % 2]),
                                             0xAA64 if mode == "arm" else 0x8664,
                                             12 if mode == "symbols" else 0)
                        z.writestr(start + name, image[:65] if mode == "short" else image)
                    if mode == "case":
                        z.writestr(start + "EMELA-OWL.EXE", b"MZ")
                    if mode == "escape":
                        z.writestr(start + "../outside", b"danger")
                if mode == "ok":
                    script = render_windows(root, "0.6.0", PINS)
                    self.assertIn(f"0.30.0 {PINS['NEXT']}", script)
                    self.assertIn(f"0.29.3 {PINS['STABLE']}", script)
                    self.assertNotIn("@WINDOWS_X86_64@", script)
                else:
                    with self.assertRaises(ValueError, msg=mode):
                        render_windows(root, "0.6.0", PINS)


if __name__ == "__main__":
    unittest.main()
