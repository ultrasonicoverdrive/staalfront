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

# The sf_game test programs of the shipped `game-tests` line, plus `gpu` (group `game-gpu`).
GAME_TESTS = (
    "gpu/main.rs logic/main.rs anim_bench.rs announcements.rs effects_screenshot.rs fog_screenshot.rs fx_events.rs "
    "harvest_minimap_cost.rs props_view.rs replay_exact.rs save_sim_thread.rs sidebar_cost.rs sim_thread.rs"
).split()

PACKAGES = {
    "sf_math": ("crates/sf_math", ["tests/golden.rs"]),
    "sf_data": ("crates/sf_data", ["tests/golden.rs"]),
    "sf_sim": ("crates/sf_sim", ["tests/golden.rs"]),
    "sf_render": ("crates/sf_render", ["tests/gpu/main.rs"]),
    "sf_model_gen": ("tools/sf_model_gen", ["tests/pins/main.rs", "tests/fast/main.rs"]),
    "sf_game": ("crates/sf_game", ["tests/" + t for t in GAME_TESTS]),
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


class Base(unittest.TestCase):
    def offences(self, old=None, new=None, extra=None):
        text = SHIPPED
        if old is not None:
            self.assertIn(old, text)
            text = text.replace(old, new, 1)
        return cg.check(workspace(extra), text)


class CiGroups(Base):
    def test_the_shipped_workflow_passes(self):
        self.assertEqual(self.offences(), [])

    def test_new_crates_and_test_programs_land_in_one_group(self):
        extra = {
            "sf_new": ("crates/sf_new", ["tests/a.rs"]),
            "sf_headless": ("tools/sf_headless", PACKAGES["sf_headless"][1] + ["tests/new.rs"]),
        }
        self.assertEqual(self.offences(extra=extra), [])

    def test_a_new_sf_game_test_program_must_be_named_in_a_group(self):
        # WP0.114f: `game-tests` names its programs (`--test '*'` would run `gpu` twice), so a new one fails the lint.
        extra = {"sf_game": ("crates/sf_game", ["tests/" + t for t in GAME_TESTS] + ["tests/new/main.rs"])}
        self.assertEqual(self.offences(extra=extra), ["sf_game test new must run in exactly one group, runs in: none"])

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
        out = self.offences("--bins --examples --test logic", "--tests --test logic")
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

    def test_packages_are_only_installed_by_the_retry_script(self):
        # WP0.114d: one slow mirror held the plain `apt-get install` for 493 to 530 s in three groups.
        driver = "scripts/ci-apt-install.sh mesa-vulkan-drivers"
        found = self.offences(driver, "sudo apt-get install -y mesa-vulkan-drivers")
        self.assertTrue(any(o.startswith("this command line is gone") and "ci-apt-install.sh" in o for o in found), found)
        # Next to the script, and in the other jobs, it is refused as well.
        for old in ("run: " + driver, "run: scripts/ci-apt-install.sh libasound2-dev"):
            for plain in ("apt-get install", "apt-get -y install", "apt install"):
                found = self.offences(old, old.replace("run: ", f"run: sudo {plain} jq && "))
                self.assertIn(f"install packages with scripts/ci-apt-install.sh, not: {plain}", found)

    def test_a_command_over_two_lines_is_an_offence(self):
        out = self.offences("cargo test --no-fail-fast -p sf_render -- --nocapture", "cargo test -p sf_render \\")
        self.assertIn("a cargo test command must stand whole on one line: cargo test -p sf_render \\", out)

    def test_a_cache_without_a_saver_fails(self):
        out = self.offences("cache: workspace, save: true", "cache: workspace, save: false")
        self.assertEqual(out, ["cache workspace: exactly one group must save it, found 0"])


class Wp0114f(Base):
    """The cuts of WP0.114f and the drills that must fail (each is one broken copy of the shipped file)."""

    STRUCTURES = "cargo test --no-fail-fast -p sf_model_gen -- --nocapture structures_ | bash scripts/ci-min-tests.sh 50"
    SKIP = "cargo test --no-fail-fast -p sf_model_gen -- --nocapture --skip structures_ | bash scripts/ci-min-tests.sh 100"
    GPU_A = "damage_screenshot:: hud_draw_calls:: rifleman_screenshot:: | bash scripts/ci-min-tests.sh 5"
    GPU_B_FIRST = "props_screenshot:: defences_screenshot::"

    def test_the_shipped_halves_of_sf_model_gen_run_every_target_once(self):
        # Both halves run the lib, bins, test programs and doc tests, each test in exactly one of them.
        ws = workspace()
        a, part_a, _ = cg.covered(ws, "cargo test --no-fail-fast -p sf_model_gen -- --nocapture structures_", "")
        b, part_b, _ = cg.covered(ws, "cargo test --no-fail-fast -p sf_model_gen -- --nocapture --skip structures_", "")
        self.assertEqual(sorted(a), sorted(b))
        self.assertIn(("sf_model_gen", "test", "pins"), a)
        self.assertEqual((part_a, part_b), (("only", "structures_"), ("skip", "structures_")))

    def test_a_wrong_filter_in_one_half_fails(self):
        out = self.offences("-- --nocapture structures_ |", "-- --nocapture structure_ |")
        self.assertIn(
            "sf_model_gen test pins must run in exactly one group, "
            "runs in: model-gen-structures (only structure_), model-gen (skip structures_)",
            out,
        )

    def test_a_half_that_is_gone_fails(self):
        out = self.offences(self.SKIP, "true")
        self.assertIn("sf_model_gen test pins must run in exactly one group, runs in: model-gen-structures (only structures_)", out)

    def test_a_filter_without_the_guard_fails(self):
        out = self.offences(" | bash scripts/ci-min-tests.sh 50", "")
        self.assertEqual(len(out), 1, out)
        self.assertTrue(out[0].startswith("a name filter needs `| bash scripts/ci-min-tests.sh N`"), out)

    def test_a_guard_with_no_minimum_or_zero_fails(self):
        for n in ("0", "", "x"):
            out = self.offences(" | bash scripts/ci-min-tests.sh 50", f" | bash scripts/ci-min-tests.sh {n}")
            self.assertTrue(any(o.startswith("a name filter needs") or o.startswith("unknown") for o in out), (n, out))

    def test_a_guard_without_shell_bash_fails(self):
        out = self.offences(
            "        shell: bash\n        run: " + self.STRUCTURES, "        run: " + self.STRUCTURES
        )
        self.assertEqual(len(out), 1, out)
        self.assertTrue(out[0].startswith("a step that ends in scripts/ci-min-tests.sh needs `shell: bash`"), out)

    def test_the_gpu_program_in_two_groups_fails(self):
        # Drill: name a program twice. `--test '*'` in game-tests would run gpu a second time.
        out = self.offences("--test logic --test anim_bench", "--test logic --test gpu --test anim_bench")
        self.assertEqual(out, ["sf_game test gpu runs whole in one group and by module in another"])

    def test_a_program_removed_from_a_group_fails(self):
        # Drill: remove a program.
        out = self.offences(" --test sidebar_cost", "")
        self.assertEqual(out, ["sf_game test sidebar_cost must run in exactly one group, runs in: none"])
        # The three parts of the gpu program: part A gone, its modules run in none (the rest skips them).
        gone = "cargo test --no-fail-fast -p sf_game --test gpu -- --nocapture " + self.GPU_A
        out = self.offences(gone, "true")
        self.assertEqual(
            [o.split(" must")[0] for o in out],
            [f"sf_game test gpu module {m}" for m in ("damage_screenshot", "hud_draw_calls", "rifleman_screenshot")],
        )

    # WP0.114f-2: the gpu program of sf_game in three groups, by module.
    def gpu_modules(self):
        return [m for m in cg.modules_of(workspace(), "sf_game", "test", "gpu")]

    def test_the_shipped_gpu_cut_runs_every_module_once(self):
        mods = self.gpu_modules()
        self.assertIn("damage_screenshot", mods)
        self.assertIn("hud_pictures", mods)
        self.assertEqual(cg.check(workspace(), SHIPPED), [])

    def test_a_new_gpu_module_lands_in_the_group_of_the_rest(self):
        ws = workspace()
        read = ws.read
        ws.read = lambda rel: (read(rel) + "mod brand_new_screenshot;\n") if rel.endswith("tests/gpu/main.rs") else read(rel)
        self.assertEqual(cg.check(ws, SHIPPED), [])

    def test_a_module_dropped_from_a_filter_runs_in_none(self):
        # Dropped from part A's list it is still skipped by the rest; the module falls out.
        out = self.offences(" rifleman_screenshot:: | bash scripts/ci-min-tests.sh 5", " | bash scripts/ci-min-tests.sh 5")
        self.assertEqual(out, ["sf_game test gpu module rifleman_screenshot must run in exactly one group, runs in: none"])

    def test_a_module_in_two_filters_runs_twice(self):
        out = self.offences(self.GPU_B_FIRST, self.GPU_B_FIRST + " damage_screenshot::")
        self.assertEqual(
            out, ["sf_game test gpu module damage_screenshot must run in exactly one group, runs in: game-gpu-a, game-gpu-b"]
        )

    def test_a_module_missing_from_the_skip_list_runs_twice(self):
        out = self.offences(" --skip sidebar_screenshot::", "")
        self.assertEqual(
            out, ["sf_game test gpu module sidebar_screenshot must run in exactly one group, runs in: game-gpu-b, game-gpu"]
        )

    def test_a_misspelt_filter_matches_no_module(self):
        out = self.offences("damage_screenshot:: hud", "damage_screenshotx:: hud")
        self.assertTrue(any("the filter damage_screenshotx:: in the group game-gpu-a matches no module" in o for o in out), out)
        self.assertTrue(any("module damage_screenshot must run" in o for o in out), out)

    def test_a_filter_without_the_module_colons_is_not_a_module_cut(self):
        # `damage_screenshot` without `::` is read like any name filter: not a proof for the modules.
        out = self.offences("damage_screenshot:: hud", "damage_screenshot hud")
        self.assertTrue(out, out)

    def test_a_group_may_not_mix_only_and_skip_filters(self):
        out = self.offences("--nocapture damage_screenshot::", "--nocapture --skip x:: damage_screenshot::")
        self.assertTrue(any("not both" in o for o in out), out)

    def test_shell_bash_with_the_placeholder_is_not_bash(self):
        # `bash {0}` is GitHub's shell without pipefail: a failed cargo behind the pipe would be green.
        old = "        shell: bash\n        run: |\n          " + "cargo test --no-fail-fast -p sf_game --test gpu -- --nocapture damage"
        out = self.offences(old, old.replace("shell: bash", "shell: bash {0}"))
        self.assertEqual(len(out), 1, out)
        self.assertTrue(out[0].startswith("a step that ends in scripts/ci-min-tests.sh needs `shell: bash`"), out)

    def test_the_os_line_of_the_test_job_is_pinned(self):
        line = "        os: ${{ fromJSON(github.event_name == 'pull_request' && '[\"ubuntu-latest\"]' || '[\"ubuntu-latest\",\"windows-latest\"]') }}"
        self.assertIn(line, SHIPPED)
        for new in (line.replace("windows-latest", "macos-latest"), line.replace("pull_request", "push"), "        os: [ubuntu-latest]"):
            # The same line is in the job `lint`: the second one is the job `test`.
            head, _, tail = SHIPPED.rpartition(line)
            out = cg.check(workspace(), head + new + tail)
            self.assertEqual(len(out), 1, out)
            self.assertTrue(out[0].startswith("the job `test` must have this line"), out)

    def test_the_two_save_groups_each_run_their_program(self):
        out = self.offences("-p sf_headless --test save_game\n", "-p sf_headless --test save_economy\n")
        self.assertEqual(
            out, ["sf_headless test save_economy must run in exactly one group, runs in: save-economy, save-game",
                  "sf_headless test save_game must run in exactly one group, runs in: none"]
        )

    def test_a_release_step_gone_from_the_headless_job_fails(self):
        for line in cg.REQUIRED_HEADLESS:
            broken = "\n".join(
                x.replace(line, "true") if x.strip() == "run: " + line else x for x in SHIPPED.split("\n")
            )
            self.assertNotEqual(broken, SHIPPED)
            self.assertEqual(
                cg.check(workspace(), broken), [f"this command line is gone from the job `headless`: {line}"]
            )

    def test_a_release_step_left_in_rest_does_not_count(self):
        # The old place: the job `test`. A command there is not the one in `headless`.
        moved = "        run: cargo test --release -p sf_math\n"
        broken = SHIPPED.replace(moved, "        run: true\n", 1)
        broken = broken.replace(
            "      - name: sf_render tests\n", "      - name: x\n        if: matrix.group == 'rest'\n" + moved + "      - name: sf_render tests\n", 1
        )
        self.assertEqual(
            cg.check(workspace(), broken), ["this command line is gone from the job `headless`: cargo test --release -p sf_math"]
        )

    def test_a_release_step_of_the_headless_job_on_one_system_fails(self):
        old = "      - name: sf_math golden hashes in release mode\n        if: ${{ !cancelled() }}\n"
        out = self.offences(old, old.replace("!cancelled()", "!cancelled() && runner.os == 'Linux'"))
        self.assertEqual(
            out, ["a cargo test step of the job `headless` may only have the condition !cancelled(): ${{ !cancelled() && runner.os == 'Linux' }}"]
        )
        out = self.offences("        os: [ubuntu-latest, windows-latest]\n    steps:", "        os: [ubuntu-latest]\n    steps:")
        self.assertEqual(out, ["the job `headless` must run on both systems: `os: [ubuntu-latest, windows-latest]`"])

    def test_a_release_command_for_a_missing_package_fails(self):
        out = self.offences("cargo test --release -p sf_sim", "cargo test --release -p sf_simm")
        self.assertTrue(any(o.startswith("no package sf_simm in the workspace") for o in out), out)

    def test_a_one_line_run_with_a_colon_and_a_space_fails(self):
        # `runner:: | bash ..` made the first version of this file invalid YAML: no job started (run 51239927053).
        old = "        run: |\n          cargo test --no-fail-fast -p sf_game --lib -- --nocapture runner:: |"
        out = self.offences(old, "        run: cargo test --no-fail-fast -p sf_game --lib -- --nocapture runner:: |")
        self.assertEqual(len(out), 1, out)
        self.assertTrue(out[0].startswith("in the job `test` a one-line `run:` holds `: `"), out)

    def test_each_cache_family_has_one_saver_and_render_and_model_gen_have_their_own(self):
        rows = dict((g, (c, sv)) for g, c, sv in cg.INCLUDE_RE.findall(cg.test_job(SHIPPED)))
        self.assertEqual(rows["render"], ("render", "true"))
        self.assertEqual(rows["model-gen"], ("model-gen", "true"))
        self.assertEqual(rows["model-gen-structures"], ("model-gen", "false"))
        self.assertEqual({c for c, _ in rows.values()}, {"workspace", "render", "model-gen", "game", "headless-rest"})
        out = self.offences("cache: render, save: true", "cache: render, save: false")
        self.assertEqual(out, ["cache render: exactly one group must save it, found 0"])


if __name__ == "__main__":
    unittest.main()
