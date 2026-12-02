"""Tests of the design-sheet validator (WP11.8a). Standard library only.

    python -I -m unittest discover -s tools/blender_kit/tests
"""
import copy
import json
import os
import sys
import unittest

KIT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
REPO = os.path.join(KIT, "..", "..")
sys.path.insert(0, KIT)

import bk_register  # noqa: E402
import bk_sheet  # noqa: E402

SHEETS = os.path.join(REPO, "tools", "vehicles", "sheets")
SCHEMA = json.load(open(os.path.join(REPO, "tools", "vehicles", "sheet_schema.json"), encoding="utf-8"))
REGISTER = bk_register.load_register()


def sheet():
    return copy.deepcopy(json.load(open(os.path.join(SHEETS, "meridian_heavy_tank.json"), encoding="utf-8")))


class ShippedSheets(unittest.TestCase):
    def test_every_shipped_sheet_fits_its_schema_and_the_register(self):
        names = sorted(n for n in os.listdir(SHEETS) if n.endswith(".json"))
        self.assertEqual(names, ["meridian_heavy_tank.json"])
        for n in names:
            bk_sheet.validate_sheet(json.load(open(os.path.join(SHEETS, n), encoding="utf-8")), SCHEMA, REGISTER)


class Refusals(unittest.TestCase):
    def refused(self, mutate, fragment, register=REGISTER):
        s = sheet()
        mutate(s)
        with self.assertRaises(bk_sheet.SheetError) as cm:
            bk_sheet.validate_sheet(s, SCHEMA, register)
        self.assertIn(fragment, str(cm.exception))

    def test_an_unknown_key_is_refused_at_every_depth(self):
        self.refused(lambda s: s.update(colour="red"), "$: unknown key 'colour'")
        self.refused(lambda s: s["hull"]["track"].update(width=1.0), "$.hull.track: unknown key 'width'")
        self.refused(lambda s: s["lod"][1].update(wings=2), "$.lod[1]: unknown key 'wings'")
        self.refused(lambda s: s["paint"]["palette"].update(pink=[1, 2, 3]), "$.paint.palette: unknown key 'pink'")

    def test_a_missing_field_is_refused_at_every_depth(self):
        self.refused(lambda s: s.pop("barrel"), "$: missing field 'barrel'")
        self.refused(lambda s: s["hull"]["track"].pop("r"), "$.hull.track: missing field 'r'")
        self.refused(lambda s: s["lod"][2].pop("budget"), "$.lod[2]: missing field 'budget'")
        self.refused(lambda s: s["textures"]["sources"][0].pop("id"), "missing field 'id'")

    def test_a_wrong_type_or_size_is_refused(self):
        self.refused(lambda s: s["hull"]["track"].update(r="big"), "$.hull.track.r: must be a number")
        self.refused(lambda s: s["hull"]["track"].update(r=True), "$.hull.track.r: must be a number")
        self.refused(lambda s: s["paint"].update(seed=1.5), "$.paint.seed: must be an integer")
        self.refused(lambda s: s["lod"][0].update(fender="yes"), "$.lod[0].fender: must be true or false")
        self.refused(lambda s: s["lod"].pop(), "$.lod: must have 3 items, has 2")
        self.refused(lambda s: s["hull"]["stations"][0].pop(), "$.hull.stations[0]: must have 5 items, has 4")
        self.refused(lambda s: s["hull"].update(stations=[]), "$.hull.stations: must have at least 2 items")
        self.refused(lambda s: s["turret"].update(pivot=[0, 1]), "$.turret.pivot: must have 3 items")
        self.refused(lambda s: s["paint"]["palette"]["sand"].__setitem__(0, 256), "above the maximum 255")
        self.refused(lambda s: s["lod"][0].update(skirts="plates"), "is not one of ['panels', 'merged', 'none']")
        self.refused(lambda s: s["lod"][0].update(budget=0), "below the minimum 1")
        self.refused(lambda s: s.update(hull=[]), "$.hull: must be an object")

    def test_every_problem_is_listed_not_only_the_first(self):
        def mutate(s):
            s["hull"]["track"].pop("r")
            s["barrel"].update(radius="thin")
            s.update(colour="red")
        s = sheet()
        mutate(s)
        with self.assertRaises(bk_sheet.SheetError) as cm:
            bk_sheet.validate_sheet(s, SCHEMA, REGISTER)
        msg = str(cm.exception)
        for part in ("missing field 'r'", "$.barrel.radius", "unknown key 'colour'"):
            self.assertIn(part, msg)

    def test_a_texture_id_must_be_in_the_register(self):
        self.refused(lambda s: s["textures"]["sources"][0].update(id="made_up"), "texture id 'made_up' is not in the register")
        # Without a register only the type is checked.
        s = sheet()
        s["textures"]["sources"][0]["id"] = "made_up"
        bk_sheet.validate_sheet(s, SCHEMA, None)

    def test_a_team_band_needs_the_fields_of_its_kind(self):
        self.refused(lambda s: s["team_bands"][0].pop("rx"), "missing field 'rx'")
        self.refused(lambda s: s["team_bands"][1].pop("z"), "missing field 'z'")
        self.refused(lambda s: s["team_bands"][1].update(cx=0.0), "unknown key 'cx'")
        self.refused(lambda s: s["team_bands"][0].update(z=[0, 1]), "unknown key 'z'")
        self.refused(lambda s: s["team_bands"][0].update(kind="star"), "$.team_bands[0].kind: 'star' is not one of")

    def test_a_comment_key_is_free_but_must_be_text(self):
        s = sheet()
        s["hull"]["_note"] = "a remark"
        bk_sheet.validate_sheet(s, SCHEMA, REGISTER)
        self.refused(lambda s: s["hull"].update(_note=3), "a comment key must hold a string")

    def test_an_optional_field_may_be_left_out(self):
        s = sheet()
        del s["paint"]["panel_lines"]
        bk_sheet.validate_sheet(s, SCHEMA, REGISTER)

    def test_a_schema_with_an_unknown_type_says_so(self):
        with self.assertRaises(bk_sheet.SheetError) as cm:
            bk_sheet.validate_sheet({"a": 1}, {"type": "obj", "fields": {"a": "float"}}, None)
        self.assertIn("unknown type 'float'", str(cm.exception))


if __name__ == "__main__":
    unittest.main()
