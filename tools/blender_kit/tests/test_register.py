"""Tests of the texture register (WP11.8a). Standard library only.

    python -I -m unittest discover -s tools/blender_kit/tests
"""
import copy
import json
import os
import re
import sys
import tempfile
import unittest

KIT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
REPO = os.path.join(KIT, "..", "..")
sys.path.insert(0, KIT)

import bk_register  # noqa: E402

# The register as it is committed, as literals: a changed hash, a renamed id or a lost entry has to
# be a deliberate edit of this table too.
PINNED = {
    "ph_rusty_metal_02_diff_1k": "adaf094391518b6afe787a123942110aa88ef521c844f970b124420f5ed5d3d9",
    "acg_rust004_color_1k": "0ba114773b4be1e6e35e175425910b127b7ad17ee582c648650a2dfdb0157ee7",
    "acg_ground103_color_1k": "22650b378d43e7f62bf32c23aebf39a735c5e978ac27fac39827e142e6bd9ddf",
    "ph_grass_ground_diff_2k": "711341bcef8c1e7317a70e6bb39e1e63878e3946e26c93b78e3835f26bd26620",
    "ph_grass_ground_disp_2k": "536f0c619ba74e3b29c9d38b7e9dcdcc2d8f597acb6cf297a6c752ec9e90e082",
    "ph_gravel_road_diff_2k": "a726578e0e085302b4a80c0e273f48d3b6cb0019fef95e4b7532293ee9ed7471",
    "ph_gravel_road_disp_2k": "5dec89f740f9bb15e88f081aa33a21782bc5baf50abfe7036017574e2d49017a",
    "ph_rock_boulder_cracked_diff_2k": "4cbb4b82b00f54074762f2b2fcc85d4c6b156e065adee3c1a74164fc5a0828d5",
    "ph_rock_boulder_cracked_disp_2k": "57d1a87355a85a5171e5e9d2f14013c03ee89878863b70bd8b380fad1c1fca2d",
    "ph_wood_floor_deck_diff_2k": "26d81fce9114b9d653770382a76c3abc9a48af0f0f3c06ae5dce53855424f278",
    "ph_wood_floor_deck_disp_2k": "bac01d56e356669057626dc7374ed512249e4334dabe644e4305a83ad00df612",
    "ph_red_laterite_soil_stones_diff_2k": "5c307a4a880ac51cf0c637ded61cd6d40d51c1d5b6cb968d3a8a60505b4d49b5",
    "ph_red_laterite_soil_stones_disp_2k": "3f0369cd6cc03ae4974e0053683818800dc775823f042767e780246998480793",
    "mh_mpfb2_2_0_18_source": "a40865ba247e1a1887df44c7f9f1dfa33c511275581997292d480a71d9144822",
    "mh_system_assets_cc0": "b542127a8e25547c7c29c19f2d1d2adb9a664c80396ecd694095dbc8028a0107",
}


def shipped():
    with open(bk_register.REGISTER_PATH, encoding="utf-8") as f:
        return json.load(f)


class RegisterFile(unittest.TestCase):
    def test_the_shipped_register_is_valid_and_pinned(self):
        reg = bk_register.load_register()
        self.assertEqual({k: v["sha256"] for k, v in reg.items()}, PINNED)

    def test_every_entry_names_a_licence_a_source_and_an_author(self):
        for e in bk_register.load_register().values():
            self.assertTrue(e["licence"] and e["url"] and e["author"], e["id"])
        # The two ambientCG textures name no author; the register says so instead of inventing one.
        reg = bk_register.load_register()
        self.assertEqual(reg["acg_rust004_color_1k"]["author"], "not named")
        self.assertEqual(reg["ph_gravel_road_diff_2k"]["author"], "Amal Kumar")
        self.assertEqual(reg["ph_grass_ground_diff_2k"]["licence"], "CC0 1.0")

    def test_each_tool_is_listed_for_its_inputs(self):
        reg = bk_register.load_register()
        used = {}
        for e in reg.values():
            for t in e["used_by"]:
                used.setdefault(t, []).append(e["id"])
        self.assertEqual(sorted(used["vehicles"]), ["acg_ground103_color_1k", "acg_rust004_color_1k", "ph_rusty_metal_02_diff_1k"])
        # WP11.10a: grass, road, rock, bridge and the ore ground, a diffuse and a height map each.
        self.assertEqual(len(used["terrain"]), 10)
        self.assertEqual(sorted(used["makehuman"]), ["mh_mpfb2_2_0_18_source", "mh_system_assets_cc0"])

    def test_the_vehicle_sheet_uses_register_ids_only(self):
        sheet = json.load(open(os.path.join(REPO, "tools", "vehicles", "sheets", "meridian_heavy_tank.json"), encoding="utf-8"))
        reg = bk_register.load_register()
        ids = [s["id"] for s in sheet["textures"]["sources"]]
        self.assertEqual(ids, ["ph_rusty_metal_02_diff_1k", "acg_rust004_color_1k", "acg_ground103_color_1k"])
        for i in ids:
            self.assertIn("vehicles", reg[i]["used_by"])
            self.assertIn("sha256", reg[i])

    def test_the_terrain_script_takes_its_hashes_from_the_register(self):
        # Since WP11.10a tools/terrain/build_tiles.py keeps no hash of its own: it names each source,
        # reads the ids ph_<src>_diff_2k and ph_<src>_disp_2k and checks them through bk_register.
        src = open(os.path.join(REPO, "tools", "terrain", "build_tiles.py"), encoding="utf-8").read()
        self.assertEqual(re.findall(r"[0-9a-f]{64}", src), [])
        self.assertIn("bk_register.resolve(", src)
        sources = set(re.findall(r'"src": "([a-z0-9_]+)"', src))
        self.assertEqual(sources, {"grass_ground", "gravel_road", "rock_boulder_cracked", "wood_floor_deck", "red_laterite_soil_stones"})
        reg = bk_register.load_register()
        wanted = {"ph_%s_%s_2k" % (s, k) for s in sources for k in ("diff", "disp")}
        terrain = {i for i, e in reg.items() if "terrain" in e["used_by"]}
        self.assertEqual(wanted, terrain)


class RegisterValidation(unittest.TestCase):
    def refused(self, mutate, fragment):
        reg = copy.deepcopy(shipped())
        mutate(reg)
        with self.assertRaises(bk_register.RegisterError) as cm:
            bk_register.validate_register(reg)
        self.assertIn(fragment, str(cm.exception))

    def test_an_unknown_key_is_refused(self):
        self.refused(lambda r: r["entries"][0].update(colour="red"), "unknown key 'colour'")
        self.refused(lambda r: r.update(extra=1), "unknown top-level key")

    def test_a_missing_field_is_refused(self):
        for field in bk_register.REQUIRED:
            self.refused(lambda r, f=field: r["entries"][0].pop(f), f"missing field '{field}'")

    def test_a_duplicate_id_is_refused(self):
        self.refused(lambda r: r["entries"][1].update(id=r["entries"][0]["id"]), "duplicate id")

    def test_a_bad_hash_kind_tool_or_url_is_refused(self):
        self.refused(lambda r: r["entries"][0].update(sha256="ABC"), "sha256")
        self.refused(lambda r: r["entries"][0].update(sha256="A" * 64), "sha256")
        self.refused(lambda r: r["entries"][0].update(kind="model"), "kind")
        self.refused(lambda r: r["entries"][0].update(used_by=["blender"]), "used_by")
        self.refused(lambda r: r["entries"][0].update(used_by=[]), "used_by")
        self.refused(lambda r: r["entries"][0].update(url="http://x"), "https://")
        self.refused(lambda r: r["entries"][0].update(file="../x.jpg"), "relative path")
        self.refused(lambda r: r["entries"][0].update(checked="2026-12-01"), "dd-mm-yyyy")
        self.refused(lambda r: r["entries"][0].update(author=""), "non-empty string")


class RegisterResolve(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.addCleanup(self.dir.cleanup)
        self.reg = {
            "t": {"id": "t", "site": "Nowhere", "url": "https://example.org/t.jpg", "file": "sub/t.jpg",
                  "used_by": ["vehicles"], "sha256": "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"},
        }

    def test_a_file_with_the_registered_hash_resolves(self):
        os.makedirs(os.path.join(self.dir.name, "sub"))
        with open(os.path.join(self.dir.name, "sub", "t.jpg"), "wb") as f:
            f.write(b"test")  # SHA-256 of b"test" is the registered value
        path = bk_register.resolve(self.reg, "t", self.dir.name, tool="vehicles")
        self.assertTrue(path.endswith("t.jpg"))

    def test_a_changed_file_is_refused(self):
        os.makedirs(os.path.join(self.dir.name, "sub"))
        with open(os.path.join(self.dir.name, "sub", "t.jpg"), "wb") as f:
            f.write(b"tampered")
        with self.assertRaises(bk_register.RegisterError) as cm:
            bk_register.resolve(self.reg, "t", self.dir.name)
        self.assertIn("is not the registered", str(cm.exception))

    def test_a_missing_file_names_the_url(self):
        with self.assertRaises(bk_register.RegisterError) as cm:
            bk_register.resolve(self.reg, "t", self.dir.name)
        self.assertIn("https://example.org/t.jpg", str(cm.exception))

    def test_an_unknown_id_or_another_tool_is_refused(self):
        with self.assertRaises(bk_register.RegisterError):
            bk_register.resolve(self.reg, "nope", self.dir.name)
        with self.assertRaises(bk_register.RegisterError) as cm:
            bk_register.resolve(self.reg, "t", self.dir.name, tool="terrain")
        self.assertIn("not for 'terrain'", str(cm.exception))


if __name__ == "__main__":
    unittest.main()
