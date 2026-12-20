#!/usr/bin/env python3
"""Unit tests for WP0.113: selective assets/ routing, default --base, and cargo_slot.py."""

import io
import os
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

SCRIPTS = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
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

    def test_scenarios_routes_to_sf_headless_and_match_ron_adds_sf_data(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _make_fake_ws(
                tmp,
                {
                    "crates/sf_sim/src/lib.rs": 'pub const A: &str = "assets";\n',
                    "crates/sf_headless/src/lib.rs": 'pub const A: &str = "assets";\n',
                    "crates/sf_data/src/lib.rs": 'pub const A: &str = "assets";\n',
                },
            )
            touched, _, _ = pick_tests.touched_packages(ws, ["assets/scenarios/foo.ron"])
            self.assertEqual(touched, {"sf_headless"})
            touched_match, _, _ = pick_tests.touched_packages(
                ws, ["assets/scenarios/demo/match.ron"]
            )
            self.assertEqual(touched_match, {"sf_headless", "sf_data"})

    def test_config_unions_path_and_basename_matches(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _make_fake_ws(
                tmp,
                {
                    "crates/crate_a/src/lib.rs": 'pub const A: &str = "config/foo.ron";\n',
                    "crates/crate_b/src/lib.rs": 'pub const B: &str = "foo.ron";\n',
                    "crates/sf_sim/src/lib.rs": 'pub const R: &str = "assets";\n',
                },
            )
            touched, _, _ = pick_tests.touched_packages(ws, ["assets/config/foo.ron"])
            self.assertEqual(touched, {"crate_a", "crate_b"})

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

    def test_audio_routes_by_subdirectory(self):
        with tempfile.TemporaryDirectory() as tmp:
            ws = _make_fake_ws(
                tmp,
                {
                    "crates/sf_sim/src/lib.rs": 'pub const A: &str = "assets";\n',
                    "crates/sf_audio/src/lib.rs": "pub fn a() {}\n",
                    "crates/sf_game/src/lib.rs": "pub fn g() {}\n",
                    "crates/sf_sound_gen/src/lib.rs": "pub fn s() {}\n",
                    "crates/sf_music_gen/src/lib.rs": "pub fn m() {}\n",
                    "crates/sf_voice_gen/src/lib.rs": "pub fn v() {}\n",
                    "crates/sf_cutscene/src/lib.rs": "pub fn c() {}\n",
                },
            )
            cases = (
                ("assets/audio/sfx/boom.ogg", {"sf_audio", "sf_game", "sf_sound_gen"}),
                ("assets/audio/music/theme.ogg", {"sf_audio", "sf_game", "sf_music_gen"}),
                ("assets/audio/voice/briefing/m1.ogg", {"sf_audio", "sf_game", "sf_cutscene"}),
                ("assets/audio/voice/unit/ok.ogg", {"sf_audio", "sf_game", "sf_voice_gen"}),
                ("assets/audio/bank.ron", {"sf_audio", "sf_game", "sf_music_gen"}),
            )
            for path, expected in cases:
                with self.subTest(path=path):
                    touched, _, _ = pick_tests.touched_packages(ws, [path])
                    self.assertEqual(touched, expected)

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
        captured = {}
        orig_parse = pick_tests.argparse.ArgumentParser.parse_args

        def spy_parse(self, *args, **kwargs):
            ns = orig_parse(self, *args, **kwargs)
            captured["base"] = ns.base
            raise SystemExit(0)

        with mock.patch.object(pick_tests.argparse.ArgumentParser, "parse_args", spy_parse):
            with self.assertRaises(SystemExit):
                pick_tests.main([])
        self.assertEqual(captured.get("base"), "origin/main")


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
                f.write(f"/some/other/worktree\n{sha1}\n0")

            buf = io.StringIO()
            cargo_slot.slot_guard(repo, "a", target_root=target_root, out=buf, check_size=False)

            self.assertGreater(os.path.getmtime(os.path.join(repo, "crates/a/src/lib.rs")), old_mtime + 10)
            self.assertAlmostEqual(os.path.getmtime(os.path.join(repo, "docs/readme.md")), old_mtime, delta=1)
            self.assertAlmostEqual(os.path.getmtime(os.path.join(repo, "assets/icons/foo.png")), old_mtime, delta=1)

            with open(os.path.join(slot_dir, ".sf-worktree"), encoding="utf-8") as f:
                saved_top, saved_sha, saved_dirty = cargo_slot.parse_marker(f.read())
            self.assertTrue(saved_top)
            self.assertEqual(saved_sha, _git(repo, "rev-parse", "HEAD"))
            self.assertFalse(saved_dirty)

    def test_legacy_single_line_marker_works_safely(self):
        with tempfile.TemporaryDirectory() as repo, tempfile.TemporaryDirectory() as target_root:
            self._init_repo(repo)
            slot_dir = os.path.join(target_root, "a")
            os.makedirs(slot_dir, exist_ok=True)
            with open(os.path.join(slot_dir, ".sf-worktree"), "w", encoding="utf-8") as f:
                f.write("/legacy/worktree/path")

            old_mtime = time.time() - 3600
            lib_rs = os.path.join(repo, "crates/a/src/lib.rs")
            os.utime(lib_rs, (old_mtime, old_mtime))

            buf = io.StringIO()
            cargo_slot.slot_guard(repo, "a", target_root=target_root, out=buf, check_size=False)
            self.assertIn("touching", buf.getvalue())
            self.assertIn("all tracked build inputs", buf.getvalue())
            self.assertGreater(os.path.getmtime(lib_rs), old_mtime + 10)

    def test_legacy_two_line_marker_falls_back_to_all_build_inputs(self):
        with tempfile.TemporaryDirectory() as repo, tempfile.TemporaryDirectory() as target_root:
            sha1 = self._init_repo(repo)
            slot_dir = os.path.join(target_root, "a")
            os.makedirs(slot_dir, exist_ok=True)
            with open(os.path.join(slot_dir, ".sf-worktree"), "w", encoding="utf-8") as f:
                f.write(f"/legacy/worktree/path\n{sha1}")

            old_mtime = time.time() - 3600
            lib_rs = os.path.join(repo, "crates/a/src/lib.rs")
            os.utime(lib_rs, (old_mtime, old_mtime))

            buf = io.StringIO()
            cargo_slot.slot_guard(repo, "a", target_root=target_root, out=buf, check_size=False)
            self.assertIn("all tracked build inputs", buf.getvalue())
            self.assertGreater(os.path.getmtime(lib_rs), old_mtime + 10)

    def test_dirty_worktree_switch_at_same_commit_touches_all_build_inputs(self):
        with tempfile.TemporaryDirectory() as wt1, tempfile.TemporaryDirectory() as wt2, tempfile.TemporaryDirectory() as target_root:
            c1 = self._init_repo(wt1)
            _git(wt1, "worktree", "add", "--detach", wt2, c1)
            try:
                # Dirty a build-input file in wt1 without committing.
                with open(os.path.join(wt1, "crates/a/src/lib.rs"), "w", encoding="utf-8") as f:
                    f.write("pub fn a() { let _ = 42; }\n")

                buf1 = io.StringIO()
                cargo_slot.slot_guard(wt1, "a", target_root=target_root, out=buf1, check_size=False)

                marker = os.path.join(target_root, "a", ".sf-worktree")
                with open(marker, encoding="utf-8") as f:
                    _, saved_sha, saved_dirty = cargo_slot.parse_marker(f.read())
                self.assertEqual(saved_sha, c1)
                self.assertTrue(saved_dirty)

                # Switch to clean wt2 at the exact same commit C1.
                old_mtime = time.time() - 3600
                wt2_lib = os.path.join(wt2, "crates/a/src/lib.rs")
                os.utime(wt2_lib, (old_mtime, old_mtime))

                buf2 = io.StringIO()
                cargo_slot.slot_guard(wt2, "a", target_root=target_root, out=buf2, check_size=False)
                self.assertIn("all tracked build inputs", buf2.getvalue())
                self.assertGreater(os.path.getmtime(wt2_lib), old_mtime + 10)
            finally:
                subprocess.run(["git", "worktree", "remove", "--force", wt2], cwd=wt1, capture_output=True)

    def test_same_worktree_updates_marker_sha_after_commit(self):
        with tempfile.TemporaryDirectory() as wt1, tempfile.TemporaryDirectory() as wt2, tempfile.TemporaryDirectory() as target_root:
            self._init_repo(wt1)
            foo_rel = "crates/a/src/foo.rs"
            with open(os.path.join(wt1, foo_rel), "w", encoding="utf-8") as f:
                f.write("pub fn foo() { let _ = 1; }\n")
            _git(wt1, "add", foo_rel)
            _git(wt1, "commit", "-m", "add foo.rs")
            c1 = _git(wt1, "rev-parse", "HEAD")

            _git(wt1, "worktree", "add", "--detach", wt2, c1)
            try:
                # First run in wt1 at C1.
                cargo_slot.slot_guard(wt1, "a", target_root=target_root, out=io.StringIO(), check_size=False)

                # Commit C2 in wt1 modifying foo.rs and run again on the same slot.
                with open(os.path.join(wt1, foo_rel), "w", encoding="utf-8") as f:
                    f.write("pub fn foo() { let _ = 2; }\n")
                _git(wt1, "add", foo_rel)
                _git(wt1, "commit", "-m", "update foo.rs")
                c2 = _git(wt1, "rev-parse", "HEAD")

                buf_same = io.StringIO()
                cargo_slot.slot_guard(wt1, "a", target_root=target_root, out=buf_same, check_size=False)
                self.assertIn("same worktree, no touch", buf_same.getvalue())

                marker = os.path.join(target_root, "a", ".sf-worktree")
                with open(marker, encoding="utf-8") as f:
                    _, saved_sha, saved_dirty = cargo_slot.parse_marker(f.read())
                self.assertEqual(saved_sha, c2)
                self.assertFalse(saved_dirty)

                # Switch to wt2 at C1: foo.rs must be touched and lib.rs must remain untouched.
                old_mtime = time.time() - 3600
                wt2_foo = os.path.join(wt2, foo_rel)
                wt2_lib = os.path.join(wt2, "crates/a/src/lib.rs")
                os.utime(wt2_foo, (old_mtime, old_mtime))
                os.utime(wt2_lib, (old_mtime, old_mtime))

                buf2 = io.StringIO()
                cargo_slot.slot_guard(wt2, "a", target_root=target_root, out=buf2, check_size=False)
                self.assertIn(f"diff from {c2[:8]}", buf2.getvalue())
                self.assertGreater(os.path.getmtime(wt2_foo), old_mtime + 10)
                self.assertAlmostEqual(os.path.getmtime(wt2_lib), old_mtime, delta=1)
            finally:
                subprocess.run(["git", "worktree", "remove", "--force", wt2], cwd=wt1, capture_output=True)

    def test_embedded_asset_marks_dirty_and_is_touched_on_diff_switch(self):
        with tempfile.TemporaryDirectory() as repo, tempfile.TemporaryDirectory() as target_root:
            sha1 = self._init_repo(repo)
            m1_rel = "assets/matches/m1.ron"
            m1_full = os.path.join(repo, m1_rel)
            os.makedirs(os.path.dirname(m1_full), exist_ok=True)
            with open(m1_full, "w", encoding="utf-8") as f:
                f.write("(match: 1)\n")
            _git(repo, "add", m1_rel)
            _git(repo, "commit", "-m", "add embedded match")

            # Modifying the embedded asset marks dirty=1.
            with open(m1_full, "w", encoding="utf-8") as f:
                f.write("(match: 2)\n")
            self.assertTrue(cargo_slot.is_dirty_build_inputs(repo))

            _git(repo, "add", m1_rel)
            _git(repo, "commit", "-m", "update embedded match")
            self.assertFalse(cargo_slot.is_dirty_build_inputs(repo))

            old_mtime = time.time() - 3600
            os.utime(m1_full, (old_mtime, old_mtime))

            slot_dir = os.path.join(target_root, "a")
            os.makedirs(slot_dir, exist_ok=True)
            with open(os.path.join(slot_dir, ".sf-worktree"), "w", encoding="utf-8") as f:
                f.write(f"/some/other/worktree\n{sha1}\n0")

            buf = io.StringIO()
            cargo_slot.slot_guard(repo, "a", target_root=target_root, out=buf, check_size=False)
            self.assertIn(f"diff from {sha1[:8]}", buf.getvalue())
            self.assertGreater(os.path.getmtime(m1_full), old_mtime + 10)

    def test_parse_marker_preserves_internal_empty_lines(self):
        self.assertEqual(cargo_slot.parse_marker("/wt\n\n1"), ("/wt", "", True))
        self.assertEqual(cargo_slot.parse_marker("/wt\n\n0"), ("/wt", "", False))
        self.assertEqual(cargo_slot.parse_marker("/wt\nabc1234\n\n"), ("/wt", "abc1234", True))
        self.assertEqual(cargo_slot.parse_marker("/wt\n"), ("/wt", "", True))
        self.assertEqual(cargo_slot.parse_marker("\n\n"), ("", "", True))

    def test_unborn_head_marker_and_switch_from_clean_commit(self):
        with tempfile.TemporaryDirectory() as repo, tempfile.TemporaryDirectory() as orphan, tempfile.TemporaryDirectory() as target_root:
            sha1 = self._init_repo(repo)
            # Run on clean committed repo first.
            cargo_slot.slot_guard(repo, "a", target_root=target_root, out=io.StringIO(), check_size=False)
            marker = os.path.join(target_root, "a", ".sf-worktree")
            with open(marker, encoding="utf-8") as f:
                _, saved_sha, saved_dirty = cargo_slot.parse_marker(f.read())
            self.assertEqual(saved_sha, sha1)
            self.assertFalse(saved_dirty)

            # Create an orphan (unborn HEAD) repo with a tracked and an untracked build input.
            _git(orphan, "init")
            _git(orphan, "config", "user.email", "test@example.com")
            _git(orphan, "config", "user.name", "Test")
            untracked_rel = "crates/u/src/lib.rs"
            untracked_full = os.path.join(orphan, untracked_rel)
            os.makedirs(os.path.dirname(untracked_full), exist_ok=True)
            with open(untracked_full, "w", encoding="utf-8") as f:
                f.write("pub fn u() {}\n")
            old_mtime = time.time() - 3600
            os.utime(untracked_full, (old_mtime, old_mtime))

            buf = io.StringIO()
            cargo_slot.slot_guard(orphan, "a", target_root=target_root, out=buf, check_size=False)
            self.assertIn("all tracked build inputs", buf.getvalue())
            self.assertGreater(os.path.getmtime(untracked_full), old_mtime + 10)

            with open(marker, encoding="utf-8") as f:
                raw = f.read()
            saved_top, saved_sha, saved_dirty = cargo_slot.parse_marker(raw)
            self.assertTrue(saved_top)
            self.assertEqual(saved_sha, "")
            self.assertTrue(saved_dirty)

    def test_check_slot_size_warns_before_file_limit(self):
        with tempfile.TemporaryDirectory() as target:
            for name, size in (("a.bin", 1024), ("b.bin", 1024)):
                with open(os.path.join(target, name), "wb") as f:
                    f.write(b"\0" * size)
            buf = io.StringIO()
            with mock.patch.object(cargo_slot, "SLOT_WARN_BYTES", 512), mock.patch.object(
                cargo_slot, "SIZE_CHECK_MAX_FILES", 1
            ):
                cargo_slot._check_slot_size(target, "a", buf)
            self.assertIn("WARNING: slot a", buf.getvalue())


if __name__ == "__main__":
    unittest.main()
