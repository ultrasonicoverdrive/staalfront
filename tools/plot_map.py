#!/usr/bin/env python3
"""Top-down plot of a map from its files: one square per cell, coloured by terrain type, with the start
sites of a match file marked (WP15.1b-1, docs/rules/maps.md). Needs Pillow.

    python3 tools/plot_map.py assets/maps/m5 assets/matches/m5_ai.ron docs/screenshots/wp15.1b-1/m5.png
"""

import re
import sys
from pathlib import Path

from PIL import Image, ImageDraw

# Plot colours by terrain id (assets/config/terrain_types.ron): grass, road, water, rock, ore, bridge. Only
# this picture uses them.
COLOURS = [(96, 110, 60), (190, 165, 120), (50, 90, 120), (130, 130, 125), (215, 120, 30), (110, 60, 40)]
START = (240, 240, 255)
SCALE = 4  # pixels per cell
CENTRE = 4  # side of a construction centre in cells


def main() -> int:
    if len(sys.argv) != 4:
        print(__doc__, file=sys.stderr)
        return 2
    map_dir, match_file, out = (Path(a) for a in sys.argv[1:])
    terrain = Image.open(map_dir / "terrain.png")
    if terrain.mode != "L":
        print(f"{map_dir}/terrain.png is not an 8-bit grey picture", file=sys.stderr)
        return 1
    width, height = terrain.size
    picture = Image.new("RGB", (width, height))
    picture.putdata([COLOURS[i] for i in terrain.tobytes()])
    picture = picture.resize((width * SCALE, height * SCALE), Image.NEAREST)

    text = match_file.read_text(encoding="utf-8")
    starts = re.findall(r'role:\s*"construction_center",\s*cell:\s*\((\d+),\s*(\d+)\)', text)
    draw = ImageDraw.Draw(picture)
    for number, (x, y) in enumerate(starts):
        x0, y0 = int(x) * SCALE, int(y) * SCALE
        side = CENTRE * SCALE - 1
        draw.rectangle([x0, y0, x0 + side, y0 + side], fill=START)
        draw.text((x0 + 5, y0 + 2), str(number), fill=(0, 0, 0))

    out.parent.mkdir(parents=True, exist_ok=True)
    picture.quantize(16).save(out, optimize=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
