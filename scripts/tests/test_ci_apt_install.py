"""Runs scripts/ci-apt-install.sh (WP0.114d) with stub `sudo`, `apt-get`, `dpkg` and `dpkg-query`
on PATH: nothing is installed. The stub apt-get logs its phase (update, download, install) and
stalls, fails or works as the test says. Needs bash and coreutils `timeout`: always there on the
Linux runner, where a missing one is a failure; on Windows (Git Bash) the tests skip without it.
The three tests that wait for a limit of 1 to 3 s run on Linux only: on a busy Windows machine the
stubs alone took longer than that."""

import os
import shutil
import subprocess
import tempfile
import time
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCRIPT = os.path.join(ROOT, "scripts", "ci-apt-install.sh").replace("\\", "/")
STALL = 20  # seconds; far more than any limit below

STUBS = {
    "sudo": 'exec "$@"',
    # STUB_PLAN holds words like `download1=stall`: the first download stalls. No word: it works.
    "apt-get": """
case " $* " in
  *" update "*) phase=update ;;
  *" --download-only "*) phase=download ;;
  *" --no-download "*) phase=install ;;
  *) phase=unlimited-download ;;
esac
echo "$phase" >> "$STUB_LOG"
n=0
while read -r line; do [ "$line" = "$phase" ] && n=$((n + 1)); done < "$STUB_LOG"
case " $STUB_PLAN " in
  *" $phase$n=stall "*) exec sleep $STUB_STALL ;;
  *" $phase$n=deaf "*) trap '' TERM; sleep $STUB_STALL ;;
  *" $phase$n=fail "*) exit 100 ;;
esac
""",
    # `dpkg1=fail`: the first repair fails.
    "dpkg": """
echo "dpkg $*" >> "$STUB_LOG"
n=0
while read -r line; do case "$line" in dpkg*) n=$((n + 1)) ;; esac; done < "$STUB_LOG"
case " $STUB_PLAN " in *" dpkg$n=fail "*) exit 1 ;; esac
""",
    "dpkg-query": 'echo "apt: stub 1.0"',
}


def find_bash():
    bash = shutil.which("bash")
    # Windows ships a System32 bash.exe that only starts WSL.
    if bash and os.name == "nt" and "system32" in bash.lower():
        return None
    return bash


BASH = find_bash()
NO_BASH = os.name == "nt" and not (BASH and shutil.which("timeout", path=os.path.dirname(BASH)))
CLOCK = unittest.skipIf(os.name == "nt", "limits of seconds: stubs start too slowly on Windows; CI lint (Linux) runs this")


@unittest.skipIf(NO_BASH, "no Git Bash with coreutils `timeout` on PATH; CI lint (Linux) runs these tests")
class CiAptInstall(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = tmp.name
        self.bin = os.path.join(self.dir, "bin")
        self.etc = os.path.join(self.dir, "etc")
        os.mkdir(self.bin)
        os.mkdir(self.etc)
        for name, body in STUBS.items():
            path = os.path.join(self.bin, name)
            with open(path, "w", encoding="utf-8", newline="\n") as f:
                f.write(f"#!/bin/sh\n{body}\n")
            os.chmod(path, 0o755)
        self.log = os.path.join(self.dir, "log")
        self.mirrors = os.path.join(self.etc, "apt-mirrors.txt")
        with open(self.mirrors, "w", encoding="utf-8", newline="\n") as f:
            f.write("http://azure.archive.ubuntu.com/ubuntu/\tpriority:1\n")
        # Some runners have an EC2 mirror (seen in the mirror list); here in the other file.
        os.mkdir(os.path.join(self.etc, "sources.list.d"))
        self.sources = os.path.join(self.etc, "sources.list.d", "ubuntu.sources")
        with open(self.sources, "w", encoding="utf-8", newline="\n") as f:
            f.write("URIs: http://us-west-2.ec2.archive.ubuntu.com/ubuntu/\nURIs: http://security.ubuntu.com/ubuntu/\n")

    def run_script(self, plan="", packages=("pkg-a", "pkg-b"), **limits):
        """(exit code, output, the logged phases, seconds)"""
        env = {
            **os.environ,
            "PATH": os.pathsep.join([self.bin, os.path.dirname(BASH), os.environ["PATH"]]),
            "STUB_LOG": self.log.replace("\\", "/"),
            "STUB_PLAN": plan,
            "STUB_STALL": str(STALL),
            "CI_APT_ETC": self.etc.replace("\\", "/"),
            "CI_APT_KILL_SECONDS": "1",
            **limits,
        }
        start = time.monotonic()
        out = subprocess.run(
            [BASH, SCRIPT, *packages], env=env, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=60
        )
        seconds = time.monotonic() - start
        phases = []
        if os.path.exists(self.log):
            with open(self.log, encoding="utf-8") as f:
                phases = f.read().splitlines()
        return out.returncode, out.stdout, phases, seconds

    def read(self, path):
        with open(path, encoding="utf-8") as f:
            return f.read()

    @CLOCK
    def test_a_stalled_download_is_cut_and_the_second_attempt_works(self):
        code, out, phases, seconds = self.run_script("download1=stall", CI_APT_ATTEMPT_SECONDS="2")
        self.assertEqual(code, 0, out)
        self.assertEqual(phases, ["update", "download", "update", "download", "install"], out)
        self.assertLess(seconds, STALL / 2)
        self.assertIn("azure", self.read(self.mirrors))  # attempt 2 is a new connection to the same mirror

    def test_all_failing_is_an_error_and_the_last_attempt_uses_the_main_archive(self):
        code, out, phases, _ = self.run_script("download1=fail download2=fail download3=fail")
        self.assertEqual(code, 1, out)
        self.assertEqual(phases, ["update", "download"] * 3, out)
        self.assertEqual(self.read(self.mirrors), "http://archive.ubuntu.com/ubuntu/\tpriority:1\n")
        want = "URIs: http://archive.ubuntu.com/ubuntu/\nURIs: http://security.ubuntu.com/ubuntu/\n"
        self.assertEqual(self.read(self.sources), want)
        self.assertIn("apt-mirrors.txt now names the main Ubuntu archive", out)
        self.assertIn("ubuntu.sources now names the main Ubuntu archive", out)

    def test_a_mirror_switch_that_changes_nothing_says_so(self):
        os.remove(self.mirrors)
        os.remove(self.sources)
        code, out, _, _ = self.run_script(CI_APT_MAIN_FROM="1")
        self.assertEqual(code, 0, out)
        self.assertIn("no source file changed", out)
        self.assertNotIn("now names", out)

    @CLOCK
    def test_a_stalled_install_is_repaired_before_the_retry(self):
        # The short fetch limit does not hold for the install: only its own limit cuts it.
        code, out, phases, _ = self.run_script("install1=stall", CI_APT_INSTALL_SECONDS="2")
        self.assertEqual(code, 0, out)
        want = ["update", "download", "install", "dpkg --configure -a", "update", "download", "install"]
        self.assertEqual(phases, want, out)

    def test_a_failed_repair_is_tried_again(self):
        code, out, phases, _ = self.run_script("install1=fail dpkg1=fail download2=fail")
        self.assertEqual(code, 0, out)
        repair = "dpkg --configure -a"
        want = ["update", "download", "install", repair, "update", "download", repair, "update", "download", "install"]
        self.assertEqual(phases, want, out)

    @CLOCK
    def test_the_budget_holds_for_a_command_that_ignores_term(self):
        code, out, phases, seconds = self.run_script("download1=deaf", CI_APT_TOTAL_SECONDS="3")
        self.assertEqual(code, 1, out)
        self.assertEqual(phases, ["update", "download"], out)  # nothing starts without time left
        self.assertIn("no time left", out)
        self.assertLess(seconds, STALL / 2)

    def test_no_arguments_is_an_error(self):
        code, out, phases, _ = self.run_script(packages=())
        self.assertEqual((code, phases), (2, []), out)


if __name__ == "__main__":
    unittest.main()
