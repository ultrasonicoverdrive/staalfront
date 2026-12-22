"""Tests of scripts/check_ci_groups.py (WP0.114): the shipped ci.yml against a fake workspace, and
one broken copy per rule."""

import os
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, os.path.dirname(HERE))
import check_ci_groups as cg  # noqa: E402
import pick_tests as pt  # noqa: E402

with open(os.path.join(ROOT, cg.WORKFLOW), encoding="utf-8") as _f:
    SHIPPED = _f.read()

PACKAGES = {
    "sf_math": ("crates/sf_math", ["tests/golden.rs"]),
    "sf_render": ("crates/sf_render", ["tests/gpu/main.rs"]),
    "sf_model_gen": ("tools/sf_model_gen", ["tests/pins/main.rs"]),
    "sf_game": ("crates/sf_game", ["tests/gpu/main.rs", "tests/sim_thread.rs"]),
    "sf_headless": ("tools/sf_headless", ["tests/save_economy.rs", "tests/save_game.rs", "tests/pinned.rs"]),
}


def workspace(extra=None):
    packages = []
    for name, (d, tests) in {**PACKAGES, **(extra or {})}.items():
        base = os.path.join(ROOT, d)
        targets = [
            {"kind": ["lib"], "name": name, "src_path": os.path.join(base, "src", "lib.rs")},
            {"kind": ["bin"], "name": name, "src_path": os.path.join(base, "src", "main.rs")},
        ]
        for t in tests:
            parts = t.split("/")
            stem = parts[1] if len(parts) == 3 else parts[1][:-3]
            targets.append({"kind": ["test"], "name": stem, "src_path": os.path.join(base, *parts)})
        packages.append(
            {"name": name, "manifest_path": os.path.join(base, "Cargo.toml"), "dependencies": [], "targets": targets}
        )
    return pt.Workspace({"packages": packages, "workspace_root": ROOT}, ROOT)


class CiGroups(unittest.TestCase):
    def offences(self, old=None, new=None, extra=None):
        text = SHIPPED
        if old is not None:
            self.assertIn(old, text)
            text = text.replace(old, new, 1)
        return cg.check(workspace(extra), text)

    def test_the_shipped_workflow_passes(self):
        self.assertEqual(self.offences(), [])

    def test_new_crates_and_test_programs_land_in_one_group(self):
        extra = {
            "sf_new": ("crates/sf_new", ["tests/a.rs"]),
            "sf_game": ("crates/sf_game", ["tests/gpu/main.rs", "tests/new/main.rs"]),
            "sf_headless": ("tools/sf_headless", PACKAGES["sf_headless"][1] + ["tests/new.rs"]),
        }
        self.assertEqual(self.offences(extra=extra), [])

    def test_an_excluded_package_without_a_group_fails(self):
        out = self.offences(" --exclude sf_model_gen", " --exclude sf_model_gen --exclude sf_math")
        self.assertIn("sf_math lib sf_math must run in exactly one group, runs in: none", out)

    def test_a_package_with_a_group_that_is_not_excluded_fails(self):
        out = self.offences(" --exclude sf_render", "")
        self.assertIn("sf_render test gpu must run in exactly one group, runs in: rest, render", out)

    def test_a_package_that_does_not_exist_fails(self):
        out = self.offences("--exclude sf_render", "--exclude sf_rendr")
        self.assertTrue(any(o.startswith("no package sf_rendr in the workspace") for o in out), out)

    def test_two_lib_halves_with_different_filters_fail(self):
        out = self.offences("--skip runner::", "--skip run::")
        self.assertEqual(
            out,
            [
                "sf_game lib sf_game must run in exactly one group, "
                "runs in: game-lib-runner (only runner::), game-lib-rest (skip run::)"
            ],
        )

    def test_one_lib_half_alone_fails(self):
        out = self.offences("--lib -- --nocapture --skip runner::", "--doc")
        self.assertTrue(any(o.startswith("sf_game lib sf_game must run in exactly one group") for o in out), out)

    def test_tests_flag_is_not_taken_for_the_integration_tests(self):
        # `--tests` runs the lib tests too: an argument the script does not know is an offence.
        out = self.offences("--bins --examples --test '*'", "--tests")
        self.assertTrue(any(o.startswith("unknown argument --tests") for o in out), out)

    def test_a_headless_test_program_outside_the_loop_fails(self):
        extra = {"sf_headless": ("tools/sf_headless", PACKAGES["sf_headless"][1] + ["tests/big/main.rs"])}
        out = self.offences(extra=extra)
        self.assertEqual(out, ["sf_headless test big must run in exactly one group, runs in: none"])

    def test_a_headless_test_skipped_by_the_loop_only_fails(self):
        out = self.offences("save_economy|save_game) ;;", "save_economy|save_game|pinned) ;;")
        self.assertEqual(out, ["sf_headless test pinned must run in exactly one group, runs in: none"])

    def test_a_group_without_a_step_and_a_step_without_a_group_fail(self):
        out = self.offences("if: matrix.group == 'render'", "if: matrix.group == 'rendr'")
        self.assertIn("a step names the group rendr, which the matrix does not have", out)
        self.assertIn("the group render has no step", out)

    def test_any_other_step_condition_fails(self):
        shipped = "if: matrix.group == 'render'"
        for cond in (
            "matrix.group == 'render' && runner.os == 'Linux'",
            "false && matrix.group == 'render'",
            "${{ !cancelled() && matrix.group == 'render' && runner.os == 'Linux' }}",
            "matrix.group == 'render' && github.event_name == 'push'",
        ):
            out = self.offences(shipped, f"if: {cond}")
            self.assertEqual(out, [f"a step condition may only name groups and !cancelled(): {cond}"])
        # The driver step's own condition is no way out for a step that runs cargo.
        out = self.offences(shipped, "if: runner.os == 'Linux'")
        self.assertIn("a step condition may only name groups and !cancelled(): runner.os == 'Linux'", out)

    def test_a_condition_on_the_whole_job_fails(self):
        name = "    name: test (${{ matrix.os }}, ${{ matrix.group }})\n"
        out = self.offences(name, name + "    if: github.event_name == 'push'\n")
        self.assertEqual(
            out, ["a condition on the whole job is not allowed in the job `test`: if: github.event_name == 'push'"]
        )

    def test_continue_on_error_fails_on_the_job_and_on_a_step(self):
        name = "    name: test (${{ matrix.os }}, ${{ matrix.group }})\n"
        step = "        if: matrix.group == 'render'\n"
        for old, new in ((name, name + "    continue-on-error: true\n"), (step, step + "        continue-on-error: true\n")):
            out = self.offences(old, new)
            self.assertEqual(out, ["continue-on-error is not allowed in the job `test`: continue-on-error: true"])

    def test_a_matrix_exclude_fails(self):
        line = "          - { group: headless-rest, cache: headless-rest, save: true }\n"
        out = self.offences(line, line + "        exclude:\n          - { os: windows-latest, group: render }\n")
        self.assertEqual(out, ["a matrix exclude is not allowed in the job `test`: exclude:"])

    def test_every_release_and_smoke_command_must_be_there(self):
        for line in cg.REQUIRED:
            broken = "\n".join(
                x.replace(line, "true") if x.strip() in (line, "run: " + line) else x for x in SHIPPED.split("\n")
            )
            self.assertNotEqual(broken, SHIPPED)
            out = cg.check(workspace(), broken)
            self.assertEqual(out, [f"this command line is gone from the job `test`: {line}"])

    def test_the_driver_step_goes_through_the_retry_script(self):
        # WP0.114d: a plain `apt-get install` is back; one slow mirror held three groups 8 to 15 min.
        old = "scripts/ci-apt-install.sh mesa-vulkan-drivers"
        self.assertTrue(self.offences() == [])
        found = self.offences(old, "sudo apt-get install -y mesa-vulkan-drivers")
        self.assertTrue(any("ci-apt-install.sh" in o for o in found), found)

    def test_the_retry_script_limits_every_attempt_and_fails_when_all_fail(self):
        with open(os.path.join(ROOT, "scripts", "ci-apt-install.sh"), encoding="utf-8") as f:
            script = f.read()
        self.assertIn('sudo timeout "$LIMIT" apt-get', script)  # a slow transfer is cut by wall clock
        self.assertIn("ATTEMPTS=3", script)
        self.assertIn("archive.ubuntu.com", script)  # the last attempt leaves the runner's mirror
        self.assertTrue(script.rstrip().endswith("exit 1"))  # never a silent skip
        self.assertNotIn("|| true\nexit", script)

    def test_a_command_over_two_lines_is_an_offence(self):
        out = self.offences("cargo test --no-fail-fast -p sf_render -- --nocapture", "cargo test -p sf_render \\")
        self.assertIn("a cargo test command must stand whole on one line: cargo test -p sf_render \\", out)

    def test_a_cache_without_a_saver_fails(self):
        out = self.offences("cache: workspace, save: true", "cache: workspace, save: false")
        self.assertEqual(out, ["cache workspace: exactly one group must save it, found 0"])


if __name__ == "__main__":
    unittest.main()
