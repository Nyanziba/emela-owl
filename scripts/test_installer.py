#!/usr/bin/env python3
"""Network-free tests for the exact shell template shipped in Releases."""
from pathlib import Path
import io
import os
import shutil
import subprocess
import tarfile
import tempfile
import unittest
from release_installer import TARGETS, FILES, render

PINS = {"NEXT": "a" * 40, "STABLE": "b" * 40}


def executable(path, contents):
    path.write_text("#!/bin/sh\nset -eu\n" + contents + "\n")
    path.chmod(0o755)


def archive(directory, version, broken=False, link=False):
    prefix = "emela-lint-" + version
    path = directory / f"{prefix}-{TARGETS[0]}.tar.gz"
    with tarfile.open(path, "w:gz") as tar:
        versions = (f"0.30.0-dev {PINS['NEXT']}", f"0.29.3 {PINS['STABLE']}")
        for i, name in enumerate(FILES):
            data = b"Third party notices\n"
            if i < 2:
                data = f"#!/bin/sh\necho 'emela-lint {version} (Emela {versions[i]})'\n".encode()
                if broken and i == 1:
                    data += b"exit 1\n"
            member = tarfile.TarInfo(f"{prefix}/dist/{name}")
            member.size = len(data)
            if link and i == 1:
                member.type = tarfile.SYMTYPE
                member.linkname = "../bad"
                member.size = 0
            tar.addfile(member, io.BytesIO(data))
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
              https://github.com/Nyanziba/emela-lint/releases/download/v*) ;;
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
        for name in FILES[:2]:
            self.assertTrue((directory / name).is_symlink())
            line = subprocess.check_output([directory / name, "--version"], text=True)
            self.assertTrue(line.startswith(f"emela-lint {version} (Emela "))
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
        for name in ("emela-lint", "emela-lint-0.29", ".emela-lint"):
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
            self.assertTrue((self.work / "request").read_text().endswith(f"/emela-lint-0.5.0-{target}.tar.gz\n"))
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


if __name__ == "__main__":
    unittest.main()
