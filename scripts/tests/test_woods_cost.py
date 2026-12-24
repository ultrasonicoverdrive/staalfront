"""Tests of scripts/woods_cost.py (WP11.20w-1) on summaries with known numbers; no game is started."""

import os
import re
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.dirname(HERE))
import woods_cost as wc  # noqa: E402

SUMMARY = """\
summary: frame ms avg 5.000 p99 7.000 max 9.000 (900 samples)
summary: GPU frame ms avg {frame} p99 {p99} max 9.000 (870 samples) (first 30 skipped)
summary: GPU shadow ms avg {shadow} p99 0.900 max 1.000 (870 samples) (first 30 skipped)
summary: GPU scene ms avg {scene} p99 3.500 max 4.000 (870 samples) (first 30 skipped)
summary: last frame 212 models (levels [9, 200, 3, 0], 60000 triangles, 40 draw calls), 0 icons (0 draw call)
"""


def run(frame, shadow="0.700", scene="3.000", p99="6.500"):
    return wc.parse(SUMMARY.format(frame=frame, shadow=shadow, scene=scene, p99=p99))


class WoodsCost(unittest.TestCase):
    def test_the_summary_is_read(self):
        got = run("6.100")
        self.assertEqual(got["frame"], (6.1, 6.5))
        self.assertEqual(got["shadow"], (0.7, 0.9))
        self.assertEqual(got["scene"], (3.0, 3.5))

    def test_a_run_that_measured_nothing_is_refused(self):
        with self.assertRaises(ValueError):
            wc.parse("summary: GPU frame ms n/a (0 samples) (first 30 skipped)\n")
        good = SUMMARY.format(frame="6.100", shadow="0.700", scene="3.000", p99="6.500")
        wc.parse(good)
        for bad in (good.replace("212 models", "0 models"), good.replace("870", "299"), good.split("summary: last")[0]):
            with self.assertRaises(ValueError):
                wc.parse(bad)

    def test_the_rounds_alternate_and_play_every_list_as_often(self):
        runs = wc.order(["none", "taps", "all"], 4)
        self.assertEqual(runs[:6], ["none", "taps", "all", "all", "taps", "none"])
        self.assertEqual({n: runs.count(n) for n in runs}, {"none": 4, "taps": 4, "all": 4})

    def test_the_lists_name_the_cures_of_the_game(self):
        with open(os.path.join(HERE, "../../crates/sf_game/src/woods.rs"), encoding="utf8") as f:
            names = re.search(r"pub const NAMES: \[&str; \d+\] = \[(.*?)\];", f.read())[1]
        self.assertEqual(re.findall(r'"(\w+)"', names), wc.CURES)
        self.assertEqual(wc.lists("single"), ["none", *wc.CURES, "all"])
        self.assertEqual(wc.lists("without")[1], "skip,shadow,taps,order")
        self.assertEqual(wc.lists("none/levels,taps"), ["none", "levels,taps"])

    def test_only_the_fight_has_waves(self):
        self.assertIn(wc.WAVES, wc.command("g", "fight", "all", 5, 0.3))
        self.assertNotIn(wc.WAVES, wc.command("g", "wood", "all", 5, 0.3))
        self.assertIn("--reveal", wc.command("g", "bare", "all", 5, 0.3))
        for f in (wc.MATCH, wc.WAVES):
            self.assertTrue((wc.ROOT / f).is_file(), f)

    def test_the_table_gives_means_spread_and_difference(self):
        text = wc.table({"none": [run("6.000"), run("6.200")], "taps": [run("5.500", p99="7.250")]}, "none")
        rows = text.split("\n")[2:]
        self.assertEqual(rows[0], "| `none` | 2 | 0.70 | 3.00 | 6.10 | 0.20 | +0.00 | 6.50 |")
        self.assertEqual(rows[1], "| `taps` | 1 | 0.70 | 3.00 | 5.50 | 0.00 | -0.60 | 7.25 |")


if __name__ == "__main__":
    unittest.main()
