#!/usr/bin/env python3
"""Unit tests for WP0.113: selective assets/ routing, default --base, and cargo_slot.py."""

import io
import os
import subprocess
import sys
import tempfile
import time
import unittest

SCRIPTS = os.path.dirname(os.path.abspath(__file__))
if SCRIPTS not in sys.path:
    sys.path.insert(0, SCRIPTS)

import cargo_slot  # noqa: E402
import pick_tests  # noqa: E402


def _make_fake_ws(tmp, files, deps=None):
    """Build a minimal Workspace backed by files written inside `tmp`."""
    deps = deps or {}
    pkgs = sorted({p.split("/")[1] for p in files if p.startswith("crates/")})
    for rel, content in files.items():
        full = os.path.join(tmp, rel)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w", encoding="utf-8", newline="\n") as f:
            f.write(content)
    meta = {
        "workspace_root": tmp,
        "packages": [
            {
                "name": p,
                "manifest_path": os.path.join(tmp, "crates", p, "Cargo.toml"),
                "dependencies": [{"name": d} for d in deps.get(p, ())],
                "targets": [
                    {
                        "kind": ["lib"],
                        "name": p,
                        "src_path": os.path.join(tmp, "crates", p, "src", "lib.rs"),
                    }
                ],
            }
            for p in pkgs
        ],
    }
    return pick_tests.Workspace(meta, tmp)


def _git(cwd, *args):
    return subprocess.run(
        ["git", *args], cwd=cwd, check=True, capture_output=True
    ).stdout.decode("utf-8").strip()


class SelectiveAssetsRoutingTests(unittest.TestCase):
    def test_config_routes_to_naming_crate_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _make_fake_ws(
                tmp,
                {
                    "crates/sf_sim/src/lib.rs": 'pub const ROOT: &str = "assets";\n',
                    "crates/sf_data/src/lib.rs": 'pub const TW: &str = include_str!("../../../assets/config/terrain_weights.ron");\n',
                    "crates/sf_render/src/lib.rs": 'pub const R: &str = "assets";\n',
                },
                deps={"sf_render": ["sf_data"]},
            )
            touched, notes, warnings = pick_tests.touched_packages(
                ws, ["assets/config/terrain_weights.ron"]
            )
            self.assertEqual(touched, {"sf_data"})
            self.assertEqual(warnings, [])
            self.assertTrue(any("terrain_weights.ron" in n for n in notes))

    def test_config_ignores_comment_only_match(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _make_fake_ws(
                tmp,
                {
                    "crates/sf_sim/src/lib.rs": '// see assets/config/terrain_weights.ron\npub fn f() {}\n',
                    "crates/sf_data/src/lib.rs": 'pub const TW: &str = "config/terrain_weights.ron";\n',
                },
            )
            touched, _, _ = pick_tests.touched_packages(
                ws, ["assets/config/terrain_weights.ron"]
            )
            self.assertEqual(touched, {"sf_data"})

    def test_scenarios_routes_to_sf_headless(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _make_fake_ws(
                tmp,
                {
                    "crates/sf_sim/src/lib.rs": 'pub const A: &str = "assets";\n',
                    "crates/sf_headless/src/lib.rs": 'pub const A: &str = "assets";\n',
                },
            )
            touched, _, _ = pick_tests.touched_packages(ws, ["assets/scenarios/foo.ron"])
            self.assertEqual(touched, {"sf_headless"})

    def test_shaders_routes_to_naming_crate_not_sf_sim(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _make_fake_ws(
                tmp,
                {
                    "crates/sf_sim/src/lib.rs": 'pub const A: &str = "assets";\n',
                    "crates/sf_render/src/lib.rs": 'pub const A: &str = "assets";\n',
                    "crates/sf_ui/src/lib.rs": 'pub const S: &str = include_str!("../../../assets/shaders/ui.wgsl");\n',
                },
            )
            touched, _, _ = pick_tests.touched_packages(ws, ["assets/shaders/ui.wgsl"])
            self.assertEqual(touched, {"sf_ui"})
            self.assertNotIn("sf_sim", touched)

    def test_audio_routes_to_sf_audio_and_sf_game(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _make_fake_ws(
                tmp,
                {
                    "crates/sf_sim/src/lib.rs": 'pub const A: &str = "assets";\n',
                    "crates/sf_audio/src/lib.rs": 'pub fn a() {}\n',
                    "crates/sf_game/src/lib.rs": 'pub fn g() {}\n',
                },
            )
            touched, _, _ = pick_tests.touched_packages(ws, ["assets/audio/bank.ron"])
            self.assertEqual(touched, {"sf_audio", "sf_game"})

    def test_unknown_asset_falls_back_to_assets_packages(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _make_fake_ws(
                tmp,
                {
                    "crates/sf_sim/src/lib.rs": '// assets in comment only\npub fn f() {}\n',
                    "crates/sf_data/src/lib.rs": 'pub const A: &str = "assets";\n',
                },
            )
            touched, notes, _ = pick_tests.touched_packages(ws, ["assets/misc/unknown_thing.bin"])
            self.assertEqual(touched, {"sf_data"})
            self.assertNotIn("sf_sim", touched)
            self.assertTrue(any("packages whose sources name 'assets'" in n for n in notes))


class DefaultBaseTests(unittest.TestCase):
    def test_default_base_is_origin_main(self):
        src = open(os.path.join(SCRIPTS, "pick_tests.py"), encoding="utf-8").read()
        self.assertIn('default="origin/main"', src)
        self.assertNotIn('default="origin/join/look-v2"', src)


class CargoSlotTests(unittest.TestCase):
    def _init_repo(self, path):
        _git(path, "init")
        _git(path, "config", "user.email", "test@example.com")
        _git(path, "config", "user.name", "Test")
        for rel, body in (
            ("crates/a/src/lib.rs", "pub fn a() {}\n"),
            ("docs/readme.md", "hello\n"),
            ("assets/icons/foo.png", "png1\n"),
        ):
            full = os.path.join(path, rel)
            os.makedirs(os.path.dirname(full), exist_ok=True)
            with open(full, "w", encoding="utf-8") as f:
                f.write(body)
        _git(path, "add", ".")
        _git(path, "commit", "-m", "initial")
        return _git(path, "rev-parse", "HEAD")

    def test_slot_guard_narrows_touch_to_build_input_diff(self):
        with tempfile.TemporaryDirectory() as repo, tempfile.TemporaryDirectory() as target_root:
            sha1 = self._init_repo(repo)
            with open(os.path.join(repo, "crates/a/src/lib.rs"), "w", encoding="utf-8") as f:
                f.write("pub fn a() { let _ = 1; }\n")
            with open(os.path.join(repo, "docs/readme.md"), "w", encoding="utf-8") as f:
                f.write("changed\n")
            with open(os.path.join(repo, "assets/icons/foo.png"), "w", encoding="utf-8") as f:
                f.write("png2\n")
            _git(repo, "add", ".")
            _git(repo, "commit", "-m", "second")

            old_mtime = time.time() - 3600
            for rel in ("crates/a/src/lib.rs", "docs/readme.md", "assets/icons/foo.png"):
                os.utime(os.path.join(repo, rel), (old_mtime, old_mtime))

            slot_dir = os.path.join(target_root, "a")
            os.makedirs(slot_dir, exist_ok=True)
            with open(os.path.join(slot_dir, ".sf-worktree"), "w", encoding="utf-8") as f:
                f.write(f"/some/other/worktree\n{sha1}")

            buf = io.StringIO()
            cargo_slot.slot_guard(repo, "a", target_root=target_root, out=buf, check_size=False)

            self.assertGreater(os.path.getmtime(os.path.join(repo, "crates/a/src/lib.rs")), old_mtime + 10)
            self.assertAlmostEqual(os.path.getmtime(os.path.join(repo, "docs/readme.md")), old_mtime, delta=1)
            self.assertAlmostEqual(os.path.getmtime(os.path.join(repo, "assets/icons/foo.png")), old_mtime, delta=1)

            with open(os.path.join(slot_dir, ".sf-worktree"), encoding="utf-8") as f:
                saved_top, saved_sha = cargo_slot.parse_marker(f.read())
            self.assertTrue(saved_top)
            self.assertEqual(saved_sha, _git(repo, "rev-parse", "HEAD"))

    def test_legacy_single_line_marker_works_safely(self):
        with tempfile.TemporaryDirectory() as repo, tempfile.TemporaryDirectory() as target_root:
            self._init_repo(repo)
            slot_dir = os.path.join(target_root, "a")
            os.makedirs(slot_dir, exist_ok=True)
            with open(os.path.join(slot_dir, ".sf-worktree"), "w", encoding="utf-8") as f:
                f.write("/legacy/worktree/path")

            buf = io.StringIO()
            cargo_slot.slot_guard(repo, "a", target_root=target_root, out=buf, check_size=False)
            self.assertIn("touching", buf.getvalue())
            self.assertIn("all tracked build inputs", buf.getvalue())


if __name__ == "__main__":
    unittest.main()
