"""Tests of scripts/ci-min-tests.sh (WP0.114f): the output of `cargo test` passes through unchanged and the
script fails when fewer than N tests passed (a name filter that matched nothing). Needs bash and awk: always
there on the Linux runner, where a missing one is a failure; elsewhere the tests skip without them."""

import os
import shutil
import subprocess
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
SCRIPT = os.path.join(ROOT, "scripts", "ci-min-tests.sh").replace("\\", "/")
BASH = shutil.which("bash")

ONE = "running 2 tests\ntest a ... ok\ntest b ... ok\n\ntest result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s\n"
NONE = "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 12 filtered out; finished in 0.00s\n"


@unittest.skipIf(BASH is None and not sys.platform.startswith("linux"), "no bash")
class MinTests(unittest.TestCase):
    def run_script(self, text, *args):
        self.assertIsNotNone(BASH, "bash is missing on Linux")
        return subprocess.run(
            [BASH, SCRIPT, *args], input=text, capture_output=True, text=True, timeout=60, encoding="utf-8"
        )

    def test_enough_passed_tests_pass_and_the_output_is_unchanged(self):
        text = NONE + ONE + NONE  # several programs: the counts add up
        r = self.run_script(text, "2")
        self.assertEqual((r.returncode, r.stderr), (0, ""))
        self.assertEqual(r.stdout.replace("\r\n", "\n"), text)

    def test_a_filter_that_matches_nothing_fails(self):
        r = self.run_script(NONE + NONE, "1")
        self.assertEqual(r.returncode, 1)
        self.assertIn("0 test(s) passed, at least 1 expected", r.stderr)
        self.assertEqual(r.stdout.replace("\r\n", "\n"), NONE + NONE)  # still printed

    def test_fewer_than_the_minimum_fails(self):
        self.assertEqual(self.run_script(ONE, "3").returncode, 1)
        self.assertEqual(self.run_script(ONE, "2").returncode, 0)

    def test_a_missing_or_bad_minimum_is_a_usage_error(self):
        for args in ((), ("0",), ("x",), ("-1",), ("1.5",)):
            r = self.run_script(ONE, *args)
            self.assertEqual(r.returncode, 2, args)
            self.assertIn("usage:", r.stderr)


if __name__ == "__main__":
    unittest.main()
