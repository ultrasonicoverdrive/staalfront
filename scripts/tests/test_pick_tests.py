"""Tests of scripts/pick_tests.py (WP0.10): changed paths -> selected test targets, and --check.

Run: python -I -m unittest discover -s scripts/tests -v
A small fake workspace (files on disk plus fake `cargo metadata`) mirrors the shape of the real
one: sf_sim under sf_headless and sf_game, sf_render under sf_game and (dev) sf_model_gen.
"""

import io
import os
import shutil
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
    "sf_data": ("crates/sf_data", ["sf_math"], {"src/lib.rs": 'const A: &str = "assets/config";'}, False),
    "sf_render": (
        "crates/sf_render",
        ["sf_data", "sf_math"],
        {
            "src/lib.rs": "mod terrain_look;",
            "src/terrain_look.rs": 'const P: &str = "assets/config/terrain_look.ron";',
            "tests/look_data.rs": "#[test] fn t() {}",
            "tests/terrain_look_screenshot.rs": "fn r() { let _ = GpuOptions::software(); }",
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
            "tests/save_game.rs": "#[test] fn t() {}",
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
        },
        True,
    ),
}

TABLE = """# comment
crate\ttarget\ttier\tflags
sf_sim\tgolden\tfast\t-
sf_render\tlook_data\tfast\t-
sf_render\tterrain_look_screenshot\tgpu\t-
sf_headless\tscen\tfast\t-
sf_headless\tsave_game\tlong\t-
sf_game\tsim_thread\tfast\ttiming
sf_game\tbench_scene\tfast\t-
sf_game\tfog_screenshot\tgpu\t-
sf_asset_check\trust_painter\tfast\t-
sf_model_gen\tpaint\tfast\t-
sf_model_gen\tshade\tlong\t-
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
        self.assertIn("cargo test --no-fail-fast -j 2 -p sf_render --lib --test look_data", out)
        self.assertIn("SKIPPED (CI runs them):", out)
        self.assertIn("sf_render/terrain_look_screenshot\tgpu", out)
        self.assertIn("selected 5 of 11 targets", out)

    def test_terrain_colour_with_its_screenshot_named_by_also(self):
        p = self.plan(["crates/sf_render/src/terrain_look.rs"], also=[("sf_render", "terrain_look_screenshot")])
        self.assertIn("sf_render/terrain_look_screenshot", self.selected(p))
        self.assertEqual(p["reasons"][("sf_render", "terrain_look_screenshot")], "--also")

    def test_terrain_colour_in_the_ron_file_selects_the_crates_that_name_assets(self):
        p = self.plan(["assets/config/terrain_look.ron"])
        self.assertEqual(p["touched"], ["sf_data", "sf_render", "sf_model_gen"])
        self.assertTrue(any("assets/ changed" in n and "sf_render" in n for n in p["notes"]))
        self.assertIn("sf_render/look_data", self.selected(p))
        self.assertNotIn("sf_render/terrain_look_screenshot", self.selected(p))

    def test_painter_change_in_sf_model_gen(self):
        p = self.plan(["tools/sf_model_gen/src/paint/brush.rs"])
        self.assertEqual(p["touched"], ["sf_model_gen"])
        self.assertEqual(p["rdeps"], [])
        self.assertEqual(self.selected(p), {"sf_model_gen/paint"})
        self.assertIn(("sf_model_gen", ["--lib", "--bins", "--test", "paint"]), p["commands"])
        self.assertIn("sf_model_gen/shade", self.skipped(p))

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
        self.assertEqual(len(p["skipped"]), 11)
        out = self.output(p)
        self.assertIn("no Rust change: nothing to test", out)
        self.assertIn("SKIPPED (CI runs them):", out)
        self.assertIn("selected 0 of 11 targets", out)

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
                "sf_render/look_data",
                "sf_headless/scen",
                "sf_game/sim_thread",
                "sf_game/bench_scene",
                "sf_asset_check/rust_painter",
                "sf_model_gen/paint",
            },
        )
        self.assertIn("WARNING: unmapped path rustfmt.toml", self.output(p))

    def test_cargo_lock_selects_every_crate(self):
        p = self.plan(["Cargo.lock"])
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

    def test_an_unknown_also_target_is_an_error(self):
        with self.assertRaises(SystemExit):
            self.plan([], also=[("sf_render", "nope")])


class Check(FakeWorkspace):
    def check(self, table=TABLE):
        return pt.check(self.ws, table)

    def test_the_fake_table_passes(self):
        self.assertEqual(self.check(), [])

    def test_a_missing_row_fails(self):
        out = self.check(TABLE.replace("sf_model_gen\tpaint\tfast\t-\n", ""))
        self.assertEqual(len(out), 1)
        self.assertIn("missing row for sf_model_gen/paint", out[0])

    def test_an_extra_row_fails(self):
        out = self.check(TABLE + "sf_game\tgone\tfast\t-\n")
        self.assertEqual(out, ["line 14: sf_game/gone is not a test target of the workspace"])

    def test_a_duplicate_row_fails(self):
        out = self.check(TABLE + "sf_sim\tgolden\tfast\t-\n")
        self.assertIn("listed twice", out[0])

    def test_a_gpu_file_tagged_fast_fails(self):
        out = self.check(TABLE.replace("sf_render\tterrain_look_screenshot\tgpu", "sf_render\tterrain_look_screenshot\tfast"))
        self.assertEqual(len(out), 1)
        self.assertIn("uses the GPU", out[0])

    def test_a_gpu_marker_in_a_helper_module_counts(self):
        out = self.check(TABLE.replace("sf_game\tfog_screenshot\tgpu", "sf_game\tfog_screenshot\tlong"))
        self.assertIn("uses the GPU", out[0])

    def test_a_cpu_file_tagged_gpu_fails(self):
        out = self.check(TABLE.replace("sf_sim\tgolden\tfast", "sf_sim\tgolden\tgpu"))
        self.assertIn("no GPU marker", out[0])

    def test_the_timing_flag_must_match_elapsed(self):
        out = self.check(TABLE.replace("sim_thread\tfast\ttiming", "sim_thread\tfast\t-"))
        self.assertIn("no 'timing' flag", out[0])
        out = self.check(TABLE.replace("sf_headless\tscen\tfast\t-", "sf_headless\tscen\tfast\ttiming"))
        self.assertIn("no .elapsed()", out[0])

    def test_an_unknown_tier_fails(self):
        out = self.check(TABLE.replace("sf_sim\tgolden\tfast", "sf_sim\tgolden\tslow"))
        self.assertTrue(any("tier 'slow'" in o for o in out))

    def test_an_unreachable_test_file_fails(self):
        self.write("crates/sf_game/tests/orphan/helper.rs", "pub fn x() {}")
        out = self.check()
        self.assertEqual(out, ["crates/sf_game/tests/orphan/helper.rs is under tests/ but no test target of sf_game reaches it"])

    def test_the_main_entry_point_reports_failure(self):
        self.write("scripts/test-tiers.tsv", TABLE.replace("sf_model_gen\tpaint\tfast\t-\n", ""))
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


if __name__ == "__main__":
    unittest.main()
