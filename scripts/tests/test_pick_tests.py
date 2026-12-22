"""Tests of scripts/pick_tests.py (WP0.10): changed paths -> selected test targets, and --check.

Run: python -I -m unittest discover -s scripts/tests -v
A small fake workspace (files on disk plus fake `cargo metadata`) mirrors the shape of the real
one: sf_sim under sf_headless and sf_game, sf_render under sf_game and (dev) sf_model_gen.
"""

import io
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stdout

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import pick_tests as pt  # noqa: E402

# package -> (dir, deps, {file: text}, has_bin)
PACKAGES = {
    "sf_math": ("crates/sf_math", [], {"src/lib.rs": "pub fn f() {}"}, False),
    "sf_sim": (
        "crates/sf_sim",
        ["sf_math"],
        {"src/lib.rs": "mod rules;", "src/rules.rs": "", "tests/golden.rs": "#[test] fn g() {}"},
        False,
    ),
    "sf_data": (
        "crates/sf_data",
        ["sf_math"],
        {
            "src/lib.rs": 'const A: &str = "assets/config";\nmod ai;',
            "src/ai.rs": 'const N: &str = include_str!("../../../tools/sf_headless/tests/fixtures/normal_old.ron");',
            "tests/buildings.rs": '#[test] fn t() { let _ = format!("content/missions/{m}.md"); }',
        },
        False,
    ),
    "sf_render": (
        "crates/sf_render",
        ["sf_data", "sf_math"],
        {
            "src/lib.rs": "mod terrain_look;",
            "src/terrain_look.rs": 'const P: &str = "assets/config/terrain_look.ron";',
            "tests/look_data.rs": "#[test] fn t() {}",
            "tests/terrain_look_screenshot.rs": "fn r() { let _ = GpuOptions::software(); }",
            "tests/gpu_guard.rs": "//! Every test names GpuOptions::software(), never a literal.\n#[test] fn t() {}",
            "tests/readability.rs": '#[test] fn t() { let _ = "assets/set_v6"; }',
        },
        False,
    ),
    "sf_headless": (
        "tools/sf_headless",
        ["sf_sim", "sf_data"],
        {
            "src/lib.rs": "",
            "src/main.rs": "fn main() {}",
            "tests/scen.rs": "#[test] fn t() {}",
            "tests/save_game.rs": '#[test] fn t() { let _ = "tests/fixtures/raid.sfsave"; }',
            "tests/fixtures/raid.sfsave": "",
            "tests/fixtures/normal_old.ron": "",
        },
        True,
    ),
    "sf_game": (
        "crates/sf_game",
        ["sf_sim", "sf_render", "sf_headless"],
        {
            "src/lib.rs": "",
            "tests/sim_thread.rs": "// see docs/progress.md\n#[test] fn t() { let s = std::time::Instant::now(); s.elapsed(); }",
            "tests/bench_scene.rs": '#[test] fn t() { include_str!("../../../docs/bench/README.md"); }',
            "tests/fog_screenshot.rs": "mod common;\n#[test] fn t() { common::r(); }",
            "tests/common/mod.rs": "pub fn r() { Renderer::headless(); }",
            # A test program (WP0.12): one target, one unit per module with tests.
            "tests/gpu/main.rs": "//! program\nmod helper;\nmod ai_screenshot;\nmod cursor_screenshot;\n",
            "tests/gpu/helper.rs": "pub fn r() { Renderer::headless(); }",
            "tests/gpu/ai_screenshot.rs": "#[test] fn t() { crate::helper::r(); }",
            "tests/gpu/cursor_screenshot.rs": "#[test] fn t() { Renderer::headless(); }",
        },
        False,
    ),
    "sf_asset_check": (
        "tools/sf_asset_check",
        ["sf_data", "sf_render"],
        {"src/lib.rs": "", "tests/rust_painter.rs": "#[test] fn t() {}"},
        False,
    ),
    "sf_model_gen": (
        "tools/sf_model_gen",
        ["sf_render", "sf_asset_check"],
        {
            "src/lib.rs": "mod paint;",
            "src/main.rs": 'fn main() { let _ = "assets/set_v6"; }',
            "src/paint/mod.rs": "mod brush;",
            "src/paint/brush.rs": "",
            "tests/paint.rs": "#[test] fn t() {}",
            "tests/shade.rs": "#[test] fn t() {}",
            "tests/props_v6.rs": '#[test] fn t() { let _ = "assets/set_v6"; }',
        },
        True,
    ),
}

TABLE = """# comment
crate\ttarget\ttier\tflags\twhy
sf_sim\tgolden\tfast\t-\t-
sf_data\tbuildings\tfast\t-\t-
sf_render\tlook_data\tfast\t-\t-
sf_render\tterrain_look_screenshot\tgpu\t-\t-
sf_render\tgpu_guard\tfast\tcpu,scan-tests\tsource scan
sf_render\treadability\tlong\tlook\tslow
sf_headless\tscen\tfast\t-\t-
sf_headless\tsave_game\tlong\t-\tslow
sf_game\tsim_thread\tfast\ttiming\t-
sf_game\tbench_scene\tfast\t-\t-
sf_game\tfog_screenshot\tgpu\t-\t-
sf_game\tgpu::ai_screenshot\tgpu\t-\t-
sf_game\tgpu::cursor_screenshot\tgpu\t-\t-
sf_asset_check\trust_painter\tfast\t-\t-
sf_model_gen\tpaint\tfast\t-\t-
sf_model_gen\tshade\tlong\tpin\tslow
sf_model_gen\tprops_v6\tlong\tpin\tslow
"""


class FakeWorkspace(unittest.TestCase):
    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="pick_tests_")
        self.addCleanup(shutil.rmtree, self.root, True)
        for _, (d, _, files, _) in PACKAGES.items():
            for rel, text in files.items():
                self.write(f"{d}/{rel}", text)
        self.write("scripts/test-tiers.tsv", TABLE)
        self.ws = self.workspace()

    def write(self, rel, text):
        path = os.path.join(self.root, rel)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)

    def metadata(self):
        pkgs = []
        for name, (d, deps, files, has_bin) in PACKAGES.items():
            base = os.path.join(self.root, d)
            targets = [{"kind": ["lib"], "name": name, "src_path": os.path.join(base, "src", "lib.rs")}]
            if has_bin:
                targets.append({"kind": ["bin"], "name": name, "src_path": os.path.join(base, "src", "main.rs")})
            for rel in sorted(files):
                parts = rel.split("/")
                if parts[0] == "tests" and len(parts) == 2:
                    targets.append(
                        {"kind": ["test"], "name": parts[1][:-3], "src_path": os.path.join(base, *parts)}
                    )
                if parts[0] == "tests" and len(parts) == 3 and parts[2] == "main.rs":
                    targets.append({"kind": ["test"], "name": parts[1], "src_path": os.path.join(base, *parts)})
            pkgs.append(
                {
                    "name": name,
                    "manifest_path": os.path.join(base, "Cargo.toml"),
                    "dependencies": [{"name": x, "kind": None} for x in deps]
                    + [{"name": "serde", "kind": None}],
                    "targets": targets,
                }
            )
        return {"packages": pkgs, "workspace_root": self.root}

    def workspace(self):
        return pt.Workspace(self.metadata(), self.root)

    def plan(self, paths, also=()):
        rows, errors = pt.parse_table(TABLE)
        self.assertEqual(errors, [])
        return pt.select(self.ws, rows, paths, also)

    def selected(self, plan):
        return {f"{p}/{t}" for p, t in plan["selected"]}

    def libs(self, plan):
        return {p for p, a in plan["commands"] if "--lib" in a}

    def docs(self, plan):
        return {p for p, a in plan["commands"] if a == ["--doc"]}

    def skipped(self, plan):
        return {f"{p}/{t}" for p, t, _ in plan["skipped"]}

    def output(self, plan):
        buf = io.StringIO()
        pt.print_plan(plan, 2, out=buf)
        return buf.getvalue()


class Selection(FakeWorkspace):
    def test_terrain_colour_in_sf_render_source(self):
        p = self.plan(["crates/sf_render/src/terrain_look.rs"])
        self.assertEqual(p["touched"], ["sf_render"])
        self.assertEqual(p["rdeps"], ["sf_game", "sf_asset_check", "sf_model_gen"])
        self.assertEqual(
            self.selected(p),
            {
                "sf_render/look_data",
                "sf_render/gpu_guard",
                "sf_game/sim_thread",
                "sf_game/bench_scene",
                "sf_asset_check/rust_painter",
                "sf_model_gen/paint",
            },
        )
        self.assertEqual(self.libs(p), {"sf_render", "sf_game", "sf_asset_check", "sf_model_gen"})
        self.assertEqual(self.docs(p), {"sf_render"})
        # GPU and long targets are not run by themselves, and say so.
        for t in ("sf_render/terrain_look_screenshot", "sf_game/fog_screenshot", "sf_model_gen/shade"):
            self.assertIn(t, self.skipped(p))
        out = self.output(p)
        self.assertIn("cargo test --no-fail-fast -j 2 -p sf_render --lib --test gpu_guard --test look_data", out)
        self.assertIn("SKIPPED (CI runs them):", out)
        self.assertIn("sf_render/terrain_look_screenshot\tgpu", out)
        self.assertIn("selected 6 of 17 targets", out)

    def test_terrain_colour_with_its_screenshot_named_by_also(self):
        p = self.plan(["crates/sf_render/src/terrain_look.rs"], also=[("sf_render", "terrain_look_screenshot")])
        self.assertIn("sf_render/terrain_look_screenshot", self.selected(p))
        self.assertEqual(p["reasons"][("sf_render", "terrain_look_screenshot")], "--also")

    def test_terrain_colour_in_the_ron_file_selects_the_crates_that_name_assets(self):
        p = self.plan(["assets/config/terrain_look.ron"])
        self.assertEqual(p["touched"], ["sf_render"])
        self.assertTrue(any("terrain_look.ron" in n and "sf_render" in n for n in p["notes"]))
        self.assertIn("sf_render/look_data", self.selected(p))
        self.assertNotIn("sf_render/terrain_look_screenshot", self.selected(p))

    def test_painter_change_in_sf_model_gen(self):
        p = self.plan(["tools/sf_model_gen/src/paint/brush.rs"])
        self.assertEqual(p["touched"], ["sf_model_gen"])
        self.assertEqual(p["rdeps"], [])
        # The generator's pin targets run with it, although they are tier long (D5).
        self.assertEqual(self.selected(p), {"sf_model_gen/paint", "sf_model_gen/shade", "sf_model_gen/props_v6"})
        self.assertEqual(p["reasons"][("sf_model_gen", "shade")], "its generator changed")

    def test_sf_sim_rule_change(self):
        p = self.plan(["crates/sf_sim/src/rules.rs"])
        self.assertEqual(p["touched"], ["sf_sim"])
        self.assertEqual(p["rdeps"], ["sf_headless", "sf_game"])
        self.assertEqual(self.selected(p), {"sf_sim/golden", "sf_headless/scen", "sf_game/sim_thread", "sf_game/bench_scene"})
        self.assertEqual(self.libs(p), {"sf_sim", "sf_headless", "sf_game"})
        self.assertEqual(self.docs(p), {"sf_sim"})
        self.assertIn("sf_headless/save_game", self.skipped(p))
        self.assertIn("sf_game/fog_screenshot", self.skipped(p))
        self.assertNotIn("sf_render", self.libs(p))

    def test_docs_only_change_runs_nothing_and_lists_everything_skipped(self):
        p = self.plan(["docs/progress.md", "PLAN.md", ".claude/agents/bouwer-sonnet.md", ".github/workflows/ci.yml"])
        self.assertEqual(p["commands"], [])
        self.assertEqual(self.selected(p), set())
        self.assertEqual(len(p["skipped"]), 17)
        out = self.output(p)
        self.assertIn("no Rust change: nothing to test", out)
        self.assertIn("SKIPPED (CI runs them):", out)
        self.assertIn("selected 0 of 17 targets", out)

    def test_a_doc_file_read_by_a_test_selects_that_test_only(self):
        p = self.plan(["docs/bench/README.md", "docs/progress.md"])
        self.assertEqual(p["touched"], [])
        self.assertEqual(self.selected(p), {"sf_game/bench_scene"})
        self.assertEqual(p["reasons"][("sf_game", "bench_scene")], "it names a changed file")
        self.assertEqual(p["commands"], [("sf_game", ["--test", "bench_scene"])])

    def test_a_doc_file_read_by_library_code_touches_that_crate(self):
        self.write("tools/sf_model_gen/src/lib.rs", 'mod paint;\nconst S: &str = "docs/screenshots/wp1/a.png";')
        p = self.plan(["docs/screenshots/wp1/a.png"])
        self.assertEqual(p["touched"], ["sf_model_gen"])
        self.assertIn("sf_model_gen/paint", self.selected(p))

    def test_a_readme_inside_a_crate_counts_as_that_crate(self):
        p = self.plan(["crates/sf_sim/README.md"])
        self.assertEqual(p["touched"], ["sf_sim"])

    def test_unknown_path_selects_every_crate_with_a_warning(self):
        p = self.plan(["rustfmt.toml"])
        self.assertEqual(set(p["touched"]), set(PACKAGES))
        self.assertEqual(p["warnings"], ["unmapped path rustfmt.toml: every package"])
        self.assertEqual(self.libs(p), set(PACKAGES))
        self.assertEqual(
            self.selected(p),
            {
                "sf_sim/golden",
                "sf_data/buildings",
                "sf_render/look_data",
                "sf_render/gpu_guard",
                "sf_headless/scen",
                "sf_game/sim_thread",
                "sf_game/bench_scene",
                "sf_asset_check/rust_painter",
                "sf_model_gen/paint",
            },
        )
        self.assertIn("WARNING: unmapped path rustfmt.toml", self.output(p))

    def test_cargo_lock_selects_every_crate(self):
        rows, _ = pt.parse_table(TABLE)
        p = pt.select(self.ws, rows, ["Cargo.lock"], lock_diff='name = "serde"')
        self.assertEqual(set(p["touched"]), set(PACKAGES))
        self.assertEqual(p["warnings"], [])

    def test_a_changed_gpu_test_file_is_selected(self):
        p = self.plan(["crates/sf_render/tests/terrain_look_screenshot.rs"])
        self.assertIn("sf_render/terrain_look_screenshot", self.selected(p))
        self.assertEqual(p["reasons"][("sf_render", "terrain_look_screenshot")], "its sources changed")

    def test_a_changed_helper_module_selects_the_target_that_uses_it(self):
        p = self.plan(["crates/sf_game/tests/common/mod.rs"])
        self.assertIn("sf_game/fog_screenshot", self.selected(p))

    def test_config_flags_reach_the_cargo_line(self):
        line = pt.cargo_line("sf_sim", ["--lib"], 2, ["profile.dev.opt-level=1"])
        self.assertEqual(
            line,
            ["cargo", "test", "--config", "profile.dev.opt-level=1", "--no-fail-fast", "-j", "2", "-p", "sf_sim", "--lib"],
        )

    # ---- fix round 1 of #251 (sweep defects D1-D7 and the smaller points)

    def test_d2_a_mission_file_selects_the_test_that_builds_its_path(self):
        p = self.plan(["content/missions/F1-M03.md"])
        self.assertIn("sf_data", p["touched"])
        self.assertIn("sf_data/buildings", self.selected(p))
        self.assertNotIn("no Rust change", self.output(p))

    def test_d3_a_golden_inside_a_package_selects_the_gpu_test_that_reads_its_directory(self):
        self.write("crates/sf_render/tests/terrain_look_screenshot.rs", 'fn r() { GpuOptions::software(); let _ = "tests/golden"; }')
        p = self.plan(["crates/sf_render/tests/golden/terrain_256.png"])
        self.assertIn("sf_render/terrain_look_screenshot", self.selected(p))
        self.assertEqual(p["reasons"][("sf_render", "terrain_look_screenshot")], "it names a changed file")

    def test_d3_a_fixture_selects_the_long_test_that_names_it(self):
        p = self.plan(["tools/sf_headless/tests/fixtures/raid.sfsave"])
        self.assertIn("sf_headless/save_game", self.selected(p))

    def test_d3_a_fixture_read_by_another_crates_lib_touches_that_crate(self):
        p = self.plan(["tools/sf_headless/tests/fixtures/normal_old.ron"])
        self.assertIn("sf_data", p["touched"])
        self.assertIn("sf_data", self.libs(p))

    def test_d4_the_guard_runs_when_any_test_file_changes(self):
        p = self.plan(["crates/sf_game/tests/sim_thread.rs"])
        self.assertIn("sf_render/gpu_guard", self.selected(p))
        self.assertEqual(p["reasons"][("sf_render", "gpu_guard")], "a .rs file under tests/ changed")

    def test_d5_a_generated_asset_selects_the_pin_that_names_its_family(self):
        p = self.plan(["assets/set_v6/props/crate.glb"])
        self.assertIn("sf_model_gen/props_v6", self.selected(p))
        self.assertNotIn("sf_model_gen/shade", self.selected(p))

    def test_d5_an_unnamed_family_selects_every_pin(self):
        p = self.plan(["assets/set_v9/a.glb"])
        self.assertTrue({"sf_model_gen/props_v6", "sf_model_gen/shade"} <= self.selected(p))

    def test_d6_render_inputs_warn_with_the_count_and_the_also_hint(self):
        for path in ("assets/shaders/terrain.wgsl", "assets/config/terrain_look.ron", "crates/sf_render/src/terrain_look.rs"):
            p = self.plan([path])
            w = [x for x in p["warnings"] if "render inputs changed" in x]
            self.assertEqual(len(w), 1, path)
            self.assertIn("5 gpu/look targets are skipped", w[0])
            self.assertIn("--also", w[0])
            self.assertIn("WARNING: render inputs changed", self.output(p))

    def test_d6_a_wgpu_bump_in_cargo_lock_warns(self):
        rows, _ = pt.parse_table(TABLE)
        p = pt.select(self.ws, rows, ["Cargo.lock"], lock_diff='-name = "wgpu"\n-version = "24.0.0"')
        self.assertTrue(any("render inputs changed (Cargo.lock)" in w for w in p["warnings"]))

    def test_d6_no_warning_when_the_look_targets_are_named(self):
        also = [("sf_render", "terrain_look_screenshot"), ("sf_render", "readability"), ("sf_game", "fog_screenshot"), ("sf_game", "gpu")]
        p = self.plan(["assets/shaders/terrain.wgsl"], also=also)
        self.assertEqual([x for x in p["warnings"] if "render inputs" in x], [])

    def test_n1_other_render_inputs_warn(self):
        for path in (
            "crates/sf_ui/src/lib.rs",
            "crates/sf_game/src/lib.rs",
            "assets/config/model_paint.ron",
            "assets/config/team_palette.ron",
            "assets/fx/smoke.png",
            "assets/terrain/grass.png",
            "assets/set_v6/props/crate.glb",
            "crates/sf_cutscene/src/lib.rs",
            "tools/sf_model_gen/src/lib.rs",
            "assets/icons/tank.png",
            "assets/fonts/body.ttf",
            "assets/ui/frame.png",
        ):
            p = self.plan([path])
            self.assertTrue(any("render inputs changed" in x for x in p["warnings"]), path)
        p = self.plan(["assets/config/units.ron"])
        self.assertFalse(any("render inputs changed" in x for x in p["warnings"]))

    def test_n2_a_fixture_selects_no_target_of_another_crate_by_directory(self):
        # sf_headless/save_game names `tests/fixtures/` of its own crate, not sf_data's.
        p = self.plan(["crates/sf_data/tests/fixtures/foo.ron"])
        self.assertNotIn("sf_headless/save_game", self.selected(p))

    def test_n2_a_golden_selects_no_gpu_target_of_another_crate_by_directory(self):
        self.write("crates/sf_game/tests/fog_screenshot.rs", 'mod common;\n#[test] fn t() { common::r(); let _ = "tests/golden"; }')
        self.ws = self.workspace()
        p = self.plan(["crates/sf_render/tests/golden/terrain_256.png"])
        self.assertNotIn("sf_game/fog_screenshot", self.selected(p))

    def test_content_directory_rule_selects_a_long_reader(self):
        table = TABLE.replace("sf_data\tbuildings\tfast\t-\t-", "sf_data\tbuildings\tlong\t-\tslow")
        rows, errors = pt.parse_table(table)
        self.assertEqual(errors, [])
        p = pt.select(self.ws, rows, ["content/missions/F1-M03.md"])
        self.assertIn("sf_data/buildings", self.selected(p))
        self.assertEqual(p["reasons"][("sf_data", "buildings")], "it names a changed file")

    def test_cargo_lock_with_an_unknown_diff_warns(self):
        rows, _ = pt.parse_table(TABLE)
        p = pt.select(self.ws, rows, ["Cargo.lock"], lock_diff=None)
        self.assertTrue(any("render inputs changed (Cargo.lock)" in w for w in p["warnings"]))
        p = pt.select(self.ws, rows, ["Cargo.lock"], lock_diff='-name = "serde"')
        self.assertFalse(any("render inputs changed" in w for w in p["warnings"]))

    def test_p3_a_changed_module_runs_only_that_module_of_its_program(self):
        p = self.plan(["crates/sf_game/tests/gpu/cursor_screenshot.rs"])
        self.assertEqual(self.selected(p) & {"sf_game/gpu::ai_screenshot", "sf_game/gpu::cursor_screenshot"}, {"sf_game/gpu::cursor_screenshot"})
        self.assertIn(("sf_game", ["--test", "gpu", "--", "cursor_screenshot::"]), p["commands"])
        self.assertIn("sf_game/gpu::ai_screenshot\tgpu", self.output(p))

    def test_p3_a_changed_helper_or_main_runs_the_whole_program(self):
        for path in ("crates/sf_game/tests/gpu/helper.rs", "crates/sf_game/tests/gpu/main.rs"):
            p = self.plan([path])
            self.assertTrue({"sf_game/gpu::ai_screenshot", "sf_game/gpu::cursor_screenshot"} <= self.selected(p), path)
            args = [a for q, a in p["commands"] if q == "sf_game" and "--lib" in a][0]
            self.assertIn("gpu", [args[i + 1] for i, a in enumerate(args) if a == "--test"])
            self.assertFalse(any("--" in a for q, a in p["commands"] if q == "sf_game"), path)

    def test_p3_also_takes_a_module_by_its_old_name_a_unit_or_a_program(self):
        p = self.plan([], also=[("sf_game", "ai_screenshot")])
        self.assertEqual(self.selected(p), {"sf_game/gpu::ai_screenshot"})
        self.assertEqual(p["commands"], [("sf_game", ["--test", "gpu", "--", "ai_screenshot::"])])
        p = self.plan([], also=[("sf_game", "gpu::cursor_screenshot")])
        self.assertEqual(self.selected(p), {"sf_game/gpu::cursor_screenshot"})
        p = self.plan([], also=[("sf_game", "gpu")])
        self.assertEqual(p["commands"], [("sf_game", ["--test", "gpu"])])

    def test_an_unknown_also_target_is_an_error(self):
        with self.assertRaises(SystemExit):
            self.plan([], also=[("sf_render", "nope")])


# The fake sim change: sf_game's lib alone is over any 15 minute budget.
COSTS = """# comment
crate\tunit\tlinux_s\twindows_s
sf_sim\tlib\t20.0\t30.0
sf_sim\tgolden\t10.0\t11.0
sf_headless\tscen\t2.0\t-
sf_game\tlib\t550.0\t1135.0
sf_game\tsim_thread\t15.0\t17.0
"""
JUDGE_TABLE = TABLE.replace("scen\tfast\t-", "scen\tfast\tjudge").replace("golden\tfast\t-", "golden\tfast\tjudge")


class Budget(FakeWorkspace):
    SIM = ["crates/sf_sim/src/rules.rs"]
    # The changed paths of the Selection tests.
    FIXTURES = (
        ["crates/sf_render/src/terrain_look.rs"],
        ["assets/config/terrain_look.ron"],
        ["tools/sf_model_gen/src/paint/brush.rs"],
        ["crates/sf_sim/src/rules.rs"],
        ["docs/progress.md", "PLAN.md"],
        ["docs/bench/README.md", "docs/progress.md"],
        ["crates/sf_sim/README.md"],
        ["rustfmt.toml"],
        ["crates/sf_render/tests/terrain_look_screenshot.rs"],
        ["crates/sf_game/tests/common/mod.rs"],
        ["crates/sf_game/tests/gpu/ai_screenshot.rs"],
        ["tools/sf_headless/tests/fixtures/raid.sfsave"],
        ["assets/set_v6/tank.glb"],
    )

    def budget_plan(self, paths, budget, also=(), table=JUDGE_TABLE, costs=COSTS):
        rows, errors = pt.parse_table(table)
        self.assertEqual(errors, [])
        costs, errors = pt.parse_costs(costs)
        self.assertEqual(errors, [])
        return pt.select(self.ws, rows, paths, also, budget=budget, costs=costs)

    def cut(self, plan):
        return [f"{p}/{u}" for p, u, _ in plan["over_budget"]]

    def test_budget_zero_is_the_plan_without_a_budget(self):
        for paths in self.FIXTURES:
            old = self.plan(paths)
            new = self.budget_plan(paths, 0)
            for key in ("touched", "rdeps", "commands", "selected", "reasons", "skipped", "notes", "warnings"):
                self.assertEqual(new[key], old[key], f"{key} of {paths}")
            self.assertEqual(new["over_budget"], [])
        out = self.output(self.budget_plan(self.SIM, 0))
        self.assertNotIn("over budget", out)
        self.assertEqual(out.splitlines()[-1], "estimated run 20.8 min (no budget); 0 units left to CI")

    def test_a_sim_change_leaves_the_sf_game_lib_to_ci(self):
        p = self.budget_plan(self.SIM, 15)
        self.assertEqual(self.selected(p), {"sf_sim/golden", "sf_headless/scen", "sf_game/sim_thread", "sf_game/bench_scene"})
        self.assertEqual(self.libs(p), {"sf_sim", "sf_headless"})
        self.assertEqual(self.docs(p), {"sf_sim"})
        self.assertEqual(p["over_budget"], [("sf_game", "lib", 1139.0)])
        self.assertIn(("sf_game", ["--test", "bench_scene", "--test", "sim_thread"]), p["commands"])
        out = self.output(p).splitlines()
        i = out.index("SKIPPED (over budget, CI runs them):")
        self.assertEqual(out[i + 1], "  sf_game/lib\test. 1139 s")
        # Counted by hand: sf_sim lib 34, doc 5, golden 15; scen 6, sf_headless lib 9 and bins 9;
        # bench_scene 9, sim_thread 21 = 108 s.
        self.assertEqual(out[-1], "estimated run 1.8 min of budget 15; 1 units left to CI")

    def test_a_unit_that_is_never_cut_stays_when_it_alone_is_over_the_budget(self):
        # Touched crate, --also, and a judge unit of a dependent crate; everything else goes.
        p = self.budget_plan(self.SIM, 0.1, also=[("sf_game", "fog_screenshot")])
        self.assertEqual(self.selected(p), {"sf_sim/golden", "sf_headless/scen", "sf_game/fog_screenshot"})
        self.assertEqual(self.libs(p), {"sf_sim"})
        self.assertEqual(self.docs(p), {"sf_sim"})
        self.assertEqual(
            sorted(self.cut(p)),
            ["sf_game/bench_scene", "sf_game/lib", "sf_game/sim_thread", "sf_headless/bins", "sf_headless/lib"],
        )
        p = self.budget_plan(["crates/sf_game/src/lib.rs"], 15)
        self.assertEqual(self.libs(p), {"sf_game"})
        self.assertEqual(p["over_budget"], [])

    def test_only_the_judge_flag_keeps_a_dependent_unit(self):
        p = self.budget_plan(self.SIM, 0.1, table=TABLE)
        self.assertIn("sf_headless/scen", self.cut(p))

    def test_a_unit_with_changed_sources_is_never_cut(self):
        p = self.budget_plan(self.SIM + ["crates/sf_game/tests/sim_thread.rs", "docs/bench/README.md"], 0.1)
        self.assertLessEqual({"sf_game/sim_thread", "sf_game/bench_scene"}, self.selected(p))

    def test_the_sf_sim_lib_is_never_cut_when_a_dependency_changes(self):
        p = self.budget_plan(["crates/sf_math/src/lib.rs"], 0.1)
        self.assertEqual(p["touched"], ["sf_math"])
        self.assertEqual(self.libs(p), {"sf_math", "sf_sim"})
        self.assertNotIn("sf_sim/lib", self.cut(p))
        self.assertIn("sf_data/lib", self.cut(p))
        # Counted once: sf_math lib 9 and doc 5, sf_sim lib 34, golden 15, scen 6 = 69 s.
        self.assertEqual(p["seconds"], 69.0)
        # A change that sf_sim does not depend on does not select it.
        self.assertNotIn("sf_sim", self.libs(self.budget_plan(["crates/sf_render/src/lib.rs"], 0.1)))

    def test_nearest_dependent_first_then_cheapest(self):
        # sf_sim lib 34 + doc 5 + golden 15 + scen 6 = 60 s; the budget leaves room for 20 s.
        costs = COSTS + "sf_game\tbench_scene\t0.0\t0.0\nsf_headless\tlib\t3.0\t3.0\n"
        p = self.budget_plan(self.SIM, 80 / 60, costs=costs)
        # sf_headless (lib 7, bins 9) before the cheaper bench_scene (4) of sf_game, one step more away.
        self.ws.deps["sf_game"].remove("sf_sim")
        far = self.budget_plan(self.SIM, 76 / 60, costs=costs)
        self.assertEqual(self.libs(far), {"sf_sim", "sf_headless"})
        self.assertIn("sf_game/bench_scene", self.cut(far))
        self.assertIn("sf_game/bench_scene", self.selected(p))

    def test_two_runs_give_the_same_output(self):
        a = self.output(self.budget_plan(["crates/sf_math/src/lib.rs"], 1))
        b = self.output(self.budget_plan(["crates/sf_math/src/lib.rs"], 1))
        self.assertIn("over budget", a)
        self.assertEqual(a, b)

    def test_part_of_a_program_can_be_cut(self):
        table = JUDGE_TABLE.replace("ai_screenshot\tgpu", "ai_screenshot\tfast").replace("cursor_screenshot\tgpu", "cursor_screenshot\tfast")
        costs = COSTS + "sf_game\tgpu::cursor_screenshot\t900.0\t900.0\n"
        p = self.budget_plan(self.SIM, 15, table=table, costs=costs)
        self.assertIn(("sf_game", ["--test", "gpu", "--", "ai_screenshot::"]), p["commands"])
        self.assertIn("sf_game/gpu::cursor_screenshot", self.cut(p))
        self.assertNotIn("sf_game/gpu::cursor_screenshot", self.skipped(p))

    def test_the_command_line_default_is_15_minutes(self):
        self.write("scripts/test-costs.tsv", COSTS)
        meta = os.path.join(self.root, "meta.json")
        import json

        with open(meta, "w", encoding="utf-8") as f:
            json.dump(self.metadata(), f)
        for args, last in (
            ([], "estimated run 1.8 min of budget 15; 1 units left to CI"),
            (["--budget", "0"], "estimated run 20.8 min (no budget); 0 units left to CI"),
        ):
            buf = io.StringIO()
            with redirect_stdout(buf):
                rc = pt.main(["--metadata", meta, "--root", self.root, "--paths", *self.SIM, *args])
            self.assertEqual(rc, 0)
            self.assertEqual(buf.getvalue().splitlines()[-1], last, buf.getvalue())

    def test_a_broken_cost_table_is_an_error(self):
        for text in ("crate\tunit\n", COSTS + "sf_sim\tx\tfast\t1\n", COSTS + "sf_sim\tx\t-\t-\n"):
            self.assertEqual(len(pt.parse_costs(text)[1]), 1, text)

    def test_the_shipped_judge_units(self):
        root = os.path.dirname(os.path.dirname(HERE))
        with open(os.path.join(root, pt.TABLE), encoding="utf-8") as f:
            rows, errors = pt.parse_table(f.read())
        self.assertEqual(errors, [])
        judges = {(c, t) for c, t, _, flags, _, _ in rows if "judge" in flags}
        self.assertEqual(judges, {("sf_headless", "pinned"), ("sf_sim", "golden"), ("sf_sim", "determinism")})


class Check(FakeWorkspace):
    def check(self, table=TABLE):
        return pt.check(self.ws, table)

    def test_the_fake_table_passes(self):
        self.assertEqual(self.check(), [])

    def test_a_missing_row_fails(self):
        out = self.check(TABLE.replace("sf_model_gen\tpaint\tfast\t-\t-\n", ""))
        self.assertEqual(len(out), 1)
        self.assertIn("missing row for sf_model_gen/paint", out[0])

    def test_an_extra_row_fails(self):
        out = self.check(TABLE + "sf_game\tgone\tfast\t-\t-\n")
        self.assertEqual(out, ["line 20: sf_game/gone is not a test target of the workspace"])

    def test_a_duplicate_row_fails(self):
        out = self.check(TABLE + "sf_sim\tgolden\tfast\t-\t-\n")
        self.assertIn("listed twice", out[0])

    def test_a_gpu_file_tagged_fast_fails(self):
        out = self.check(TABLE.replace("sf_render\tterrain_look_screenshot\tgpu", "sf_render\tterrain_look_screenshot\tfast"))
        self.assertEqual(len(out), 1)
        self.assertIn("uses the GPU", out[0])

    def test_a_gpu_marker_in_a_helper_module_counts(self):
        out = self.check(TABLE.replace("sf_game\tfog_screenshot\tgpu", "sf_game\tfog_screenshot\tfast"))
        self.assertIn("uses the GPU", out[0])

    def test_a_cpu_file_tagged_gpu_fails(self):
        out = self.check(TABLE.replace("sf_sim\tgolden\tfast", "sf_sim\tgolden\tgpu"))
        self.assertIn("no GPU marker", out[0])

    def test_the_timing_flag_must_match_elapsed(self):
        out = self.check(TABLE.replace("sim_thread\tfast\ttiming\t", "sim_thread\tfast\t-\t"))
        self.assertIn("no 'timing' flag", out[0])
        out = self.check(TABLE.replace("sf_headless\tscen\tfast\t-\t", "sf_headless\tscen\tfast\ttiming\t"))
        self.assertIn("no .elapsed()", out[0])

    def test_an_unknown_tier_fails(self):
        out = self.check(TABLE.replace("sf_sim\tgolden\tfast", "sf_sim\tgolden\tslow"))
        self.assertTrue(any("tier 'slow'" in o for o in out))

    def test_an_unreachable_test_file_fails(self):
        self.write("crates/sf_game/tests/orphan/helper.rs", "pub fn x() {}")
        out = self.check()
        self.assertEqual(out, ["crates/sf_game/tests/orphan/helper.rs is under tests/ but no test target of sf_game reaches it"])

    def test_p3_a_module_without_a_mod_line_is_unreachable(self):
        self.write("crates/sf_game/tests/gpu/haze_gpu.rs", "#[test] fn t() { Renderer::headless(); }")
        out = self.check()
        self.assertEqual(out, ["crates/sf_game/tests/gpu/haze_gpu.rs is under tests/ but no test target of sf_game reaches it"])

    def test_p3_a_new_module_needs_its_row(self):
        self.write("crates/sf_game/tests/gpu/main.rs", "mod helper;\nmod ai_screenshot;\nmod cursor_screenshot;\nmod haze_gpu;\n")
        self.write("crates/sf_game/tests/gpu/haze_gpu.rs", "#[test] fn t() { Renderer::headless(); }")
        self.ws = self.workspace()
        out = self.check()
        self.assertEqual(len(out), 1)
        self.assertIn("missing row for sf_game/gpu::haze_gpu", out[0])
        self.assertIn("sf_game\tgpu::haze_gpu\tgpu", out[0])

    def test_wp013_a_test_in_a_program_root_fails(self):
        # Sweep-256 probe D: a `#[test]` in main.rs is in no unit, so no row checks it.
        self.write(
            "crates/sf_game/tests/gpu/main.rs",
            "//! program, no #[test] in a comment counts\nmod helper;\nmod ai_screenshot;\nmod cursor_screenshot;\n#[test] fn root() {}\n",
        )
        self.ws = self.workspace()
        out = self.check()
        self.assertEqual(len(out), 1)
        self.assertIn("crates/sf_game/tests/gpu/main.rs", out[0])
        self.assertIn("root of the test program sf_game/gpu holds a #[test]", out[0])

    def test_wp013_a_comment_naming_test_in_a_program_root_is_fine(self):
        self.write(
            "crates/sf_game/tests/gpu/main.rs",
            "//! no #[test] here\n/* #[test] */\nmod helper;\nmod ai_screenshot;\nmod cursor_screenshot;\n",
        )
        self.ws = self.workspace()
        self.assertEqual(self.check(), [])

    def test_wp013_a_helper_with_a_test_makes_the_root_test_fail(self):
        # Sweep-256 probe C: a standalone target whose helper gains a test becomes a program;
        # the root's own test then has no row and must be reported.
        self.write("crates/sf_game/tests/common/mod.rs", "pub fn r() { Renderer::headless(); }\n#[test] fn h() {}")
        self.ws = self.workspace()
        table = TABLE.replace("sf_game\tfog_screenshot\tgpu\t-\t-\n", "sf_game\tfog_screenshot::common\tgpu\t-\t-\n")
        out = self.check(table)
        self.assertEqual(len(out), 1)
        self.assertIn("root of the test program sf_game/fog_screenshot holds a #[test]", out[0])

    def test_wp013_a_commented_out_mod_line_reaches_nothing(self):
        # Sweep-256 probes A/B: a `mod` line in a block comment or under #[cfg(any())] is compiled out.
        for main in (
            "mod helper;\nmod ai_screenshot;\n/* taken out:\nmod cursor_screenshot;\n*/\n",
            "mod helper;\nmod ai_screenshot;\n#[cfg(any())]\nmod cursor_screenshot;\n",
            "mod helper;\nmod ai_screenshot;\n#[cfg(any())] mod cursor_screenshot;\n",
            "mod helper;\nmod ai_screenshot;\n#[cfg(any())]\n#[path = \"cursor_screenshot.rs\"]\nmod cursor;\n",
        ):
            with self.subTest(main=main):
                self.write("crates/sf_game/tests/gpu/main.rs", main)
                self.ws = self.workspace()
                out = self.check()
                self.assertIn(
                    "crates/sf_game/tests/gpu/cursor_screenshot.rs is under tests/ but no test target of sf_game reaches it",
                    out,
                )
                self.assertIn("line 15: sf_game/gpu::cursor_screenshot is not a test target of the workspace", out)

    def test_wp013_a_live_mod_line_with_attributes_still_counts(self):
        self.write(
            "crates/sf_game/tests/gpu/main.rs",
            "mod helper;\nmod ai_screenshot;\n#[cfg(test)]\n#[path = \"cursor_screenshot.rs\"]\nmod cursor_screenshot;\n",
        )
        self.ws = self.workspace()
        self.assertEqual(self.check(), [])
        self.write(
            "crates/sf_game/tests/gpu/main.rs",
            "mod helper;\nmod ai_screenshot;\n#[allow(dead_code)] mod cursor_screenshot;\n",
        )
        self.ws = self.workspace()
        self.assertEqual(self.check(), [])

    def test_p3_a_program_has_no_row_of_its_own(self):
        out = self.check(TABLE + "sf_game\tgpu\tgpu\t-\t-\n")
        self.assertEqual(len(out), 1)
        self.assertIn("sf_game/gpu is a test program", out[0])

    def test_p3_one_program_one_tier(self):
        out = self.check(TABLE.replace("gpu::cursor_screenshot\tgpu\t-\t-", "gpu::cursor_screenshot\tfast\tcpu\tbecause"))
        self.assertEqual(out, ["sf_game/gpu: the modules of one test program must share a tier, found fast, gpu"])

    def test_p3_a_timing_module_needs_its_own_target(self):
        self.write("crates/sf_game/tests/gpu/cursor_screenshot.rs", "#[test] fn t() { Renderer::headless(); x.elapsed(); }")
        self.ws = self.workspace()
        out = self.check(TABLE.replace("gpu::cursor_screenshot\tgpu\t-", "gpu::cursor_screenshot\tgpu\ttiming"))
        self.assertEqual(len(out), 1)
        self.assertIn("needs a [[test]] target of its own", out[0])

    def test_d4_the_cpu_flag_exempts_a_marker_in_a_comment(self):
        out = self.check(TABLE.replace("gpu_guard\tfast\tcpu,scan-tests", "gpu_guard\tfast\tscan-tests"))
        self.assertEqual(len(out), 1)
        self.assertIn("sf_render/gpu_guard uses the GPU", out[0])

    def test_the_cpu_flag_cannot_be_tier_gpu(self):
        out = self.check(TABLE.replace("gpu_guard\tfast\tcpu", "gpu_guard\tgpu\tcpu"))
        self.assertTrue(any("'cpu' flag cannot be tier gpu" in o for o in out))

    def test_d4_the_cpu_flag_needs_a_reason(self):
        out = self.check(TABLE.replace("cpu,scan-tests\tsource scan", "cpu,scan-tests\t-"))
        self.assertTrue(any("'cpu' flag needs a reason" in o for o in out))

    def test_a_long_row_without_a_reason_fails(self):
        out = self.check(TABLE.replace("save_game\tlong\t-\tslow", "save_game\tlong\t-\t-"))
        self.assertEqual(out, ["line 10: sf_headless/save_game: a long row needs a reason in column 'why'"])

    def test_an_unknown_flag_fails(self):
        out = self.check(TABLE.replace("tier\tflags", "tier\tflags").replace("shade\tlong\tpin", "shade\tlong\tpinned"))
        self.assertTrue(any("flag 'pinned'" in o for o in out))

    def test_the_judge_flag_needs_tier_fast(self):
        out = self.check(TABLE.replace("save_game\tlong\t-", "save_game\tlong\tjudge"))
        self.assertEqual(len(out), 1)
        self.assertIn("the 'judge' flag needs tier fast", out[0])

    def test_the_main_entry_point_reports_failure(self):
        self.write("scripts/test-tiers.tsv", TABLE.replace("sf_model_gen\tpaint\tfast\t-\t-\n", ""))
        meta = os.path.join(self.root, "meta.json")
        import json

        with open(meta, "w", encoding="utf-8") as f:
            json.dump(self.metadata(), f)
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = pt.main(["--check", "--metadata", meta, "--root", self.root])
        self.assertEqual(rc, 1)
        self.assertIn("missing row for sf_model_gen/paint", buf.getvalue())
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = pt.main(["--metadata", meta, "--root", self.root, "--paths", "docs/a.md"])
        self.assertEqual(rc, 0)
        self.assertIn("no Rust change: nothing to test", buf.getvalue())


class Git(unittest.TestCase):
    """changed_paths and the slot guard on a real (temporary) git repository."""

    def setUp(self):
        self.root = tempfile.mkdtemp(prefix="pick_git_")
        self.addCleanup(shutil.rmtree, self.root, True)
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.email", "t@example.invalid")
        self.git("config", "user.name", "t")
        os.makedirs(os.path.join(self.root, "crates", "a", "src"))
        with open(os.path.join(self.root, "crates", "a", "src", "x.rs"), "w") as f:
            f.write("pub fn x() {}\n" * 20)
        self.git("add", "-A")
        self.git("commit", "-q", "-m", "base")

    def git(self, *a):
        return subprocess.run(["git", *a], cwd=self.root, check=True, capture_output=True, text=True).stdout

    def test_s2_a_moved_file_lists_both_paths_and_spaces_survive(self):
        os.makedirs(os.path.join(self.root, "crates", "b"))
        self.git("mv", "crates/a/src/x.rs", "crates/b/x.rs")
        with open(os.path.join(self.root, "my notes.txt"), "w") as f:
            f.write("n")
        self.git("commit", "-q", "-am", "move")
        paths = pt.changed_paths(self.root, "HEAD~1")
        self.assertIn("crates/a/src/x.rs", paths)
        self.assertIn("crates/b/x.rs", paths)
        self.assertIn("my notes.txt", paths)

    def test_an_uncommitted_revert_of_a_committed_change_is_listed(self):
        # Committed on the branch, then reverted in the working tree: `git diff <merge base>` is
        # empty for it, only `git diff HEAD` lists it (the work in progress differs from HEAD).
        x = os.path.join(self.root, "crates", "a", "src", "x.rs")
        with open(x, "a") as f:
            f.write("pub fn y() {}\n")
        self.git("commit", "-q", "-am", "change")
        self.git("checkout", "HEAD~1", "--", "crates/a/src/x.rs")
        self.assertIn("crates/a/src/x.rs", pt.changed_paths(self.root, "HEAD~1"))

    def test_d1_run_starts_cargo_directly_with_the_slot_target_dir(self):
        # No bash in between: a --config value with double quotes reaches cargo unchanged.
        calls = []

        class Done:
            returncode = 0

        def fake_run(cmd, **kw):
            if cmd[0] == "git":
                return real_run(cmd, **kw)
            calls.append((cmd, kw))
            return Done()

        real_run = subprocess.run
        target_root = os.path.join(self.root, "slots")
        os.environ["SF_TARGET_ROOT"] = target_root
        self.addCleanup(os.environ.pop, "SF_TARGET_ROOT", None)
        pt.subprocess.run = fake_run
        self.addCleanup(setattr, pt.subprocess, "run", real_run)
        fw = FakeWorkspace("setUp")
        fw.setUp()
        self.addCleanup(fw.doCleanups)
        real_run(["git", "init", "-q"], cwd=fw.root, check=True)
        meta = os.path.join(self.root, "meta.json")
        import json

        with open(meta, "w", encoding="utf-8") as f:
            json.dump(fw.metadata(), f)
        flag = 'profile.dev.package."*".opt-level=2'
        buf = io.StringIO()
        with redirect_stdout(buf):
            rc = pt.main(["--metadata", meta, "--root", fw.root, "--paths", "crates/sf_sim/src/rules.rs", "--run", "--slot", "a", "--config", flag])
        self.assertEqual(rc, 0, buf.getvalue())
        self.assertTrue(calls)
        for cmd, kw in calls:
            self.assertEqual(cmd[0], "cargo")
            self.assertEqual(cmd[cmd.index("--config") + 1], flag)
            self.assertIn("-p", cmd)
            self.assertEqual(kw["env"]["CARGO_TARGET_DIR"], os.path.join(target_root, "a").replace(os.sep, "/"))
            self.assertTrue(kw["env"]["SF_ASSETS"].endswith("/assets"))

    def test_sf_assets_for_a_slot_run(self):
        own = "C:/w/assets"
        self.assertEqual(pt.assets_env(None, "C:/w"), (own, "SF_ASSETS=" + own))
        self.assertEqual(pt.assets_env("", "C:/w"), (own, "SF_ASSETS=" + own))
        self.assertEqual(pt.assets_env(own + "/", "C:/w")[1], "SF_ASSETS=" + own + "/")
        v, note = pt.assets_env("D:/other/assets", "C:/w")
        self.assertEqual(v, "D:/other/assets")
        self.assertTrue(note.startswith("WARNING:"))

    def test_d1_the_slot_guard_touches_once_then_not_again(self):
        path = os.path.join(self.root, "crates", "a", "src", "x.rs")
        os.utime(path, (1_000_000, 1_000_000))
        buf = io.StringIO()
        target, _ = pt.slot_guard(self.root, "a", target_root=os.path.join(self.root, "slots"), out=buf)
        self.assertGreater(os.path.getmtime(path), 1_000_000)
        self.assertIn("all tracked build inputs", buf.getvalue())
        os.utime(path, (1_000_000, 1_000_000))
        buf = io.StringIO()
        pt.slot_guard(self.root, "a", target_root=os.path.join(self.root, "slots"), out=buf)
        self.assertEqual(os.path.getmtime(path), 1_000_000)
        self.assertIn("same worktree, no touch", buf.getvalue())
        with self.assertRaises(SystemExit):
            pt.slot_guard(self.root, "a b", target_root=os.path.join(self.root, "slots"))


if __name__ == "__main__":
    unittest.main()
