"""Tests of scripts/ci_times.py (WP0.114) on a small job log with known seconds and counts."""

import io
import os
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import ci_times as ct  # noqa: E402
import pick_tests as pt  # noqa: E402

RESULT = "test result: ok. {} passed; 0 failed; {} ignored; 0 measured; 0 filtered out; finished in {}s"


def log(*lines, image="ubuntu-24.04"):
    """A job log from `(second, text)` pairs, with the BOM and the 7-digit fractions of the real one."""
    out = [(0, f"Image: {image}")] + list(lines)
    return "\ufeff" + "\n".join(f"2026-12-20T18:{34 + s // 60:02}:{s % 60:02}.5000000Z {t}" for s, t in out) + "\n"


LINUX = log(
    (0, "##[group]Run actions/checkout@v5"),
    (0, "##[endgroup]"),
    (20, "##[group]Run cargo test --no-fail-fast --workspace -- --nocapture"),
    (20, "shell: /usr/bin/bash -e {0}"),
    (20, "##[endgroup]"),
    (80, "\x1b[1m\x1b[92m    Finished\x1b[0m `test` profile [optimized + debuginfo] target(s) in 1m 00s"),
    (80, "\x1b[1m\x1b[92m     Running\x1b[0m unittests src/lib.rs (target/debug/deps/sf_sim-0123456789abcdef)"),
    (80, "running 3 tests"),
    (81, "test rules::a ... ok"),
    # Cargo's line for the next program overtakes the end of this one's output.
    (85, "\x1b[1m\x1b[92m     Running\x1b[0m tests/golden.rs (target/debug/deps/golden-0123456789abcdef)"),
    (85, "test rules::b ... ok"),
    (85, RESULT.format(2, 1, "5.00")),
    (85, "running 1 test"),
    (95, "test deep::name ... ok"),
    (95, RESULT.format(1, 0, "10.00")),
    (95, "     Running unittests src/bin/tool.rs (target/debug/deps/tool-0123456789abcdef)"),
    (95, "running 0 tests"),
    (95, RESULT.format(0, 0, "0.00")),
    (95, "     Running tests/logic/main.rs (target/debug/deps/logic-0123456789abcdef)"),
    (95, "running 4 tests"),
    (98, "test hud::one ... ok"),
    (99, "a line a test printed"),
    (99, "test menu::one - should panic ... ok"),
    (104, "test hud::two ... ok"),
    (104, "test menu::two ... ignored, by hand"),
    (104, RESULT.format(3, 1, "9.00")),
    (104, "   Doc-tests sf_sim"),
    (104, "running 0 tests"),
    (104, RESULT.format(0, 0, "0.00")),
    (110, "##[group]Run cargo test --release -p sf_sim"),
    (110, "##[endgroup]"),
    (140, "    Finished `release` profile [optimized] target(s) in 30.00s"),
    (140, "     Running tests/golden.rs (target/release/deps/golden-0123456789abcdef)"),
    (140, "running 1 test"),
    (142, "test deep::name ... ok"),
    (142, RESULT.format(1, 0, "2.00")),
    (145, "Post job cleanup."),
    (150, "running 9 tests"),
)
WINDOWS = log(
    (0, "##[group]Run cargo test -p sf_sim --test golden"),
    (0, "##[endgroup]"),
    (10, "     Running tests\\golden.rs (target\\debug\\deps\\golden-0123456789abcdef.exe)"),
    (10, "running 1 test"),
    (30, "test deep::name ... ok"),
    (30, RESULT.format(1, 0, "20.00")),
    (31, "Post job cleanup."),
    image="windows-2025-vs2026",
)


class CiTimes(unittest.TestCase):
    def setUp(self):
        self.jobs = [ct.parse_log(LINUX), ct.parse_log(WINDOWS)]

    def test_steps_have_their_seconds(self):
        steps = [(s.title, s.seconds, s.compile) for s in self.jobs[0].steps]
        self.assertEqual(
            steps,
            [
                ("actions/checkout@v5", 20.0, 0.0),
                ("cargo test --no-fail-fast --workspace -- --nocapture", 90.0, 60.0),
                ("cargo test --release -p sf_sim", 35.0, 30.0),
            ],
        )

    def test_programs_have_their_crate_seconds_and_counts(self):
        got = [(p.crate, p.unit, p.seconds, p.passed, p.ignored) for p in self.jobs[0].steps[1].programs]
        self.assertEqual(
            got,
            [
                ("sf_sim", "lib", 5.0, 2, 1),
                ("sf_sim", "golden", 10.0, 1, 0),
                ("sf_sim", "bins", 0.0, 0, 0),
                ("sf_sim", "logic", 9.0, 3, 1),
                ("sf_sim", "doc", 0.0, 0, 0),
            ],
        )

    def test_totals_per_system(self):
        self.assertEqual(ct.totals(self.jobs), {"linux": [7, 0, 2], "windows": [1, 0, 0]})

    def test_a_program_split_over_two_jobs_is_one_line_of_the_counts(self):
        got = ct.counts(self.jobs + [ct.parse_log(WINDOWS)])
        self.assertEqual(got[("windows", "dev", "sf_sim", "golden")], [2, 0])
        self.assertEqual(got[("linux", "release", "sf_sim", "golden")], [1, 0])

    def test_costs_split_a_program_by_module_and_leave_release_out(self):
        got = ct.costs(self.jobs)
        self.assertEqual(got[("sf_sim", "golden")], {"linux": 10.0, "windows": 20.0})
        self.assertEqual(got[("sf_sim", "logic::hud")], {"linux": 8.0})
        self.assertEqual(got[("sf_sim", "logic::menu")], {"linux": 1.0})
        self.assertNotIn(("sf_sim", "logic"), got)

    def test_the_cost_rows_are_what_the_picker_reads(self):
        costs, errors = pt.parse_costs(ct.costs_text(self.jobs, "1"))
        self.assertEqual(errors, [])
        self.assertEqual(costs[("sf_sim", "golden")], 20.0)
        self.assertEqual(costs[("sf_sim", "logic::hud")], 8.0)

    def test_output_that_comes_before_cargos_line_is_counted_for_that_program(self):
        # The stdout of `src/main.rs` (0 tests) reaches the log before cargo's `Running` line for it, and
        # the `Running` lines of the next two programs come before their output: without this rule
        # every count after it is one program off (seen in the sf_model_gen job of PR 298).
        text = log(
            (0, "##[group]Run cargo test --no-fail-fast -p sf_x -- --nocapture"),
            (0, "##[endgroup]"),
            (1, "     Running unittests src/lib.rs (target/debug/deps/sf_x-0123456789abcdef)"),
            (1, "running 2 tests"),
            (1, RESULT.format(2, 0, "0.00")),
            (1, "running 0 tests"),
            (1, RESULT.format(0, 0, "0.00")),
            (1, "     Running unittests src/main.rs (target/debug/deps/sf_x-fedcba9876543210)"),
            (1, "     Running tests/a.rs (target/debug/deps/a-0123456789abcdef)"),
            (2, "running 4 tests"),
            (3, RESULT.format(4, 0, "1.00")),
            (3, "   Doc-tests sf_x"),
            (3, "running 0 tests"),
            (3, RESULT.format(0, 0, "0.00")),
            (4, "Post job cleanup."),
        )
        got = [(p.unit, p.passed) for p in ct.parse_log(text).steps[0].programs]
        self.assertEqual(got, [("lib", 2), ("bins", 0), ("a", 4), ("doc", 0)])

    def test_a_program_without_a_result_line_is_reported(self):
        # A crash: the next program's `running` line comes before a result line.
        text = LINUX.replace(RESULT.format(2, 1, "5.00"), "signal: 11, SIGSEGV")
        with tempfile.TemporaryDirectory() as tmp:
            path = os.path.join(tmp, "job.log")
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)
            out, err = io.StringIO(), io.StringIO()
            with redirect_stdout(out), redirect_stderr(err):
                rc = ct.main(["--totals", path])
        self.assertEqual(rc, 1)
        self.assertEqual(err.getvalue(), "no result line for: sf_sim/lib\n")
        self.assertEqual(out.getvalue(), "linux: 5 passed, 0 failed, 1 ignored\n")


if __name__ == "__main__":
    unittest.main()
