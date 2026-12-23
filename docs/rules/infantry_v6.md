# Infantry of art set v6

WP11.13a. The rifleman of both factions, painted, in one ready stance: `assets/set_v6/meridian_rifleman.glb` and
`veyran_rifleman.glb`. Presentation only: size, footprint, speed and every checksum are those of before. The other infantry
roles still use set v3.

- **Data.** `assets/design/infantry_v6.ron` holds everything: the named joints of the stance, the parts, the palettes and
  the paint. `tools/sf_model_gen/src/v6/infantry` reads and checks it. Write the files with
  `cargo run -p sf_model_gen -- --set v6 --only infantry` (`--check` compares).
- **A bad file is refused with the field named** (`fast::infantry::a_bad_infantry_file_is_refused_with_the_field_named`):
  no figure, a stem or a kit twice, a palette that lacks a material or has a key that is none; a material twice, more
  than 255 of them, a surface that is none, the material `team` without the surface `team` or the other way round; a
  part name twice, a node that is none, a kit nobody wears, corners other than 0 or 3 to 24, fewer than two rings at a
  level that is drawn, `boxy` outside 0 to 1000, an `up` that is zero or lies along the path, a ring frame that turns
  more than 45 degrees from one ring to the next (the turn of the path itself not counted; the largest in the file is
  22), two rings in a row on one centre, a path that folds back, a ring with an unknown joint or material, half sizes
  outside 1 to 600 or a level over 2; a joint or a ring centre over 2 m from the origin (the offset is checked before
  it is added, so a huge one cannot wrap), a `muzzle` that is no joint, `grow` outside 1000 to 1400; and the ranges of
  the paint (`side`, `mask_steps`, `crease_cos_permille`, `ao_reach_mm`, `ao_offset_mm` below the reach, `ao_strength`,
  `low`, the team paint). The test has 42 cases and asserts that number.
- **No skin crosses itself.** `up` is the direction the first half size of a ring is measured along, made square to
  the path at each ring. Where the path bends in the plane of `up`, that direction passes through the path and the
  skin turns through itself (the pack straps of the first files, 160 degrees on the shoulder): give such a part an
  `up` square to the plane it bends in. A ring tilted against the next one does the same on a small scale (the
  Meridian brim of the first files: its first ring stood 5 mm forward of the second). The two triangles of a quad are
  wound together, because a quad stretched at a sharp bend is not flat.
  `fast::infantry::no_triangle_of_any_part_faces_inward` walks every part at all three levels (1 886 triangles) and
  fails when an edge is walked twice in the same direction.
- **No open end shows.** The game culls back faces, so an end that is not closed is a hole the camera looks through.
  Every end the camera can see into is closed at every level that draws the part: `far_caps` on the arms (shoulder
  and hand), the boots (heel and toe) and the bed roll, beside the ones that had them. A cap has the material of the
  first or last ring of the part in the file, also where a level drops that ring: the shoulder of an arm is cloth at
  level 1, though the first ring kept there is the team patch
  (`fast::infantry::a_far_cap_has_the_material_of_the_end_ring`).
  `fast::infantry::no_open_end_shows_to_the_game_camera` looks at both figures at the three levels from pitches 45,
  52.6 and 60 degrees over eight headings: per 10 mm cell the nearest triangle, back faces included. Back-face cells
  are at most 2 per mille of the figure (measured: 1.59 at the worst, a Veyran man at level 1 from 45 degrees; 43 before
  the ends were closed), and no part has more than 5 of them. Named exceptions, with their own
  limits: the muzzle of the rifle and the hip tops of the legs stay open (level 2 is full at 60 triangles and both
  are all but hidden), and the Veyran neck skirt is a sheet with one skin.
- **A part is a loft**: a skin over rings along a path. A ring names its joint, an offset, two half sizes, the last level
  that keeps it and the material up to the next ring. A limb is one bent tube, so knees and elbows have no gap or ball.
- **Levels.** 1500 / 320 / 60 triangles at most (level 1 was 250 until WP11.13a; the figures have 1312 / 264 / 60 and
  1282 / 262 / 60, pinned in `fast::infantry::every_level_is_inside_the_infantry_budget`). The start zoom (0.30) shows level 1, about 35 px a man; level 0 comes in
  closer. Pouches, straps, belt, canteen, magazine, nose and chin strap are level 0 only. Level 2 keeps the body, the
  legs, the helmet, the pack and the rifle; the arms are gone.
- **Widths.** A pixel at the start zoom is about 50 mm, so no arm or leg is thinner than 100 mm at level 1. That is
  measured on the lofted mesh, not on the half sizes in the data: every stretch between two rings is seen along its own
  length and both of its rings must be 100 mm at the narrowest
  (`fast::infantry::no_limb_is_thinner_than_two_pixels_at_play_distance`; the thinnest is a hand, 103.1 mm). Two rules
  of the loft make the data mean what it says:
  a ring of four corners is the rectangle of its two half sizes, whatever `boxy` is and without `grow` (as a circle of
  four its flats were at 0.71 of the half size, 77 mm for a ring of 50), and at a bend such a ring is stretched along
  the bend, so the tube is as wide seen along either stretch (a plain mitre is thinner by the cosine of half the bend).
  Rings of more corners are not stretched: at level 0 a sharp elbow is thinner than its rings say, which shows only
  closer than the start zoom. The rifle is thicker than life on purpose.
- **Muzzle.** Every level has an empty node `muzzle` at the barrel tip. The data names the joint (`muzzle: "tip"`), the
  last ring of the rifle stands on the same joint. The rifle flash starts there instead of at the fallback of
  `effects.ron`; `fast::infantry::the_engine_loads_both_and_the_checker_passes_them` loads the written files with the
  engine's loader and finds the anchor at (0.98, 1.165, 0.045) m at every level.
- **Factions.** Meridian: sand tunic, green-grey trousers, light webbing, olive helmet with a round brim, a bed roll. Veyran: slate cloth, dark
  webbing, a darker flat-topped helmet with a neck skirt, a canister under the pack.
- **Team colour.** Worn paint on the helmet band, both shoulder patches, the pack flap and the top of the pack (the
  pack's last ring is team material, so its top cap is too; at level 2 that cap is the only team surface left), nowhere
  else. The Meridian band is 90 mm high, the Veyran one 54: the Meridian red is the quieter colour at the start zoom. The mask is
  carried 8 texels into the gaps between the charts, so the small mips of the start zoom keep it. At levels 0 and 1 it is
  7 to 12 % of what the camera sees, over eight headings (`fast::infantry::the_team_mask_shows_from_above`): 11.3 /
  11.0 % for Meridian and 10.5 / 11.3 % for Veyran at levels 0 / 1, 4.8 % for both at level 2. From straight above at
  level 2 the checker allows 40 %; the Meridian figure is close under it, so the top of the pack is 76 mm deep, not 80.
- **Image.** One image of 256 x 256 per figure (the plan's size; 512 looked the same in the game at the start zoom and
  at zoom 0.05). The files are 263 328 and 257 492 bytes.
- **Readability.** The Veyran cloth is as light as it may be: four levels lighter and the figure is under 12 on water
  in the day's structure shadow. The Meridian cloth lies between two grounds: a warmer or lighter cloth comes too close to the cracked
  earth (limit 12, now 12.85 at the worst), a greener one to the hazed grass. On the empty ore field (the same earth
  as a tile, `ore0_tile`) it keeps 12.52 in the open, but in a structure's shadow it is under 12 in every case by day
  and in neutral light (9.02 at the worst): pinned as measured in `terrain_readability`, and open for the palette. Measure with `terrain_readability` after
  every change of the palette.
- **Not there yet.** No skeleton and no clips: the figure slides when it walks and does not fall when it dies.
