# Infantry of art set v6

WP11.13a, WP11.13c. The rifleman of both factions, painted, on a skeleton with four clips (stand, jog, fire, fall): `assets/set_v6/meridian_rifleman.glb` and
`veyran_rifleman.glb`. Presentation only: size, footprint, speed and every checksum are those of before. The other infantry
roles still use set v3.

## Which roles move

Every infantry role is to stand, jog, fire (if armed) and fall on a skeleton (owner, 23-12-2026). A package that gives a
role its skeleton moves the role in this list.

| Moves | Does not move yet |
|---|---|
| `rifleman` (WP11.13c) | `rocket_trooper`, `engineer`, `scout`, `sniper`, `medic`, `demolition_team`, `combat_engineer`, `civilian`, `technician` (WP11.13b); `heavy_gun_team` (a package of its own after it) |

## The rules

- **Data.** `assets/design/infantry_v6.ron` holds the figure: the named joints of the stance, the skeleton, the parts, the palettes and
  the paint; `assets/design/infantry_clips_v6.ron` holds the clips. `tools/sf_model_gen/src/v6/infantry` reads and checks it. Write the files with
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
  `low`, the team paint); a skeleton that is not the 17 bones the clips move, on what they hang on, a bone on no joint, a limb
  with two bones in one place, `blend_mm` outside 1 to 200, a part on no bone, on one that is none or on a chain that does
  not hang together. The test has 50 cases and asserts that number.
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
  are at most 2 per mille of the figure (measured: 0.93 at the worst, a Veyran man at level 1 from 45 degrees; 43 before
  the ends were closed), and no part has more than 5 of them. Named exceptions, each for one level with its own
  limit (`OPEN_BY_NAME`): the hip tops of the legs at level 1, the muzzle of the rifle at level 2 (full at 60 triangles),
  and the Veyran neck skirt, a sheet with one skin. Do not close the hip tops: the lids are hidden, but
  `terrain_readability` does not know what hides what and counts them as body (12.34 instead of 12.85 on cracked earth).
- **A moving man shows more ends.** The lying man turns the foot of his jacket and pack to the camera, so `mid_caps` closes
  the ends of a part at level 1 only (jacket, pack, flap, and the muzzle). `fast::infantry_rig::no_open_end_shows_in_any_clip`
  looks at every third frame of every clip (every fifteenth of `idle`): at most 1 / 2 / 3 per mille at levels 0 / 1 / 2, and in the fall 8 at level 1
  (measured 6.5, the Veyran skirt from inside and the open butt of the rifle; that is the mean of eight headings at the
  52.6 degrees of the game, a single view from 45 degrees has up to 18, a third of it the butt) and 70 at level 2 (measured 63: there is no triangle left for a lid).
- **A part is a loft**: a skin over rings along a path. A ring names its joint, an offset, two half sizes, the last level
  that keeps it and the material up to the next ring. A limb is one bent tube, so knees and elbows have no gap or ball.
- **Levels.** 1500 / 320 / 60 triangles at most (level 1 was 250 until WP11.13a; the figures have 1312 / 274 / 60 and
  1282 / 272 / 60, pinned in `fast::infantry::every_level_is_inside_the_infantry_budget`). The start zoom (0.30) shows level 1, about 35 px a man; level 0 comes in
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
  at zoom 0.05). The files are 445 136 and 437 344 bytes; the clips and weights are about 180 KB of that.
- **Readability.** The Veyran cloth is as light as it may be: four levels lighter and the figure is under 12 on water
  in the day's structure shadow. The Meridian cloth lies between two grounds: a warmer or lighter cloth comes too close to the cracked
  earth (limit 12, now 12.85 at the worst), a greener one to the hazed grass. On the empty ore field (the same earth
  as a tile, `ore0_tile`) it keeps 12.52 in the open, but in a structure's shadow it is under 12 in every case by day
  and in neutral light (9.02 at the worst): pinned as measured in `terrain_readability`, and open for the palette. Measure with `terrain_readability` after
  every change of the palette.
- **Skeleton.** Seventeen bones, `root pelvis chest head`, `shoulder elbow hand` and `hip knee ankle` left and right, and
  `rifle`. A bone is a joint of the stance that turns; in the stance no bone is turned, so its inverse bind matrix is a plain shift
  and the rest pose is the painted figure of WP11.13a unchanged
  (`fast::infantry_rig::the_rest_pose_and_the_image_are_those_of_the_static_figure`). The chest turns about the waist, the
  head about the neck, the rifle about the grip; the rifle hangs on the root, so a dying man can let go of it. In the file
  the bones are called `j_<bone>`, because the mesh nodes have a `head` too, and hang under `<stem>_LOD0`; all three levels use
  the one skin.
- **Weights.** A part names its `bones`. With one it is rigid (helmets, pack, pouches, boots, rifle). A chain (the arms, the
  legs, the jacket and the straps over hips and chest) bends: each ring looks where its centre stands along the bones and goes with the
  bone of that stretch; within `blend_mm` (60) of a joint it is shared with the neighbour, half and half at the joint. All corners of a
  ring share its weights, so a corner has at most two bones and a ring never tears. Two rings of a part may not share a
  corner position: the writer finds the weights of a corner by its place, and the file is refused with the part and the level
  named (`fast::infantry_rig::a_corner_that_cannot_be_told_is_refused`). The weights in the written files are compared
  corner by corner with the rig (`fast::infantry_rig::every_vertex_of_the_files_hangs_on_what_the_rig_says`). A mesh node
  of a skinned file stands at the origin, since a reader ignores that node; the writer refuses another place.
- **Clips are poses, not angles.** A pose says how far hips, feet and rifle are from the stance and how far chest and head
  are turned; the generator bends the legs to the feet and the arms to the rifle (two bones, the law of cosines). So a
  planted boot stays planted and the hands stay on the rifle whatever the rest does. All poses are this project's own, written as
  numbers; no motion data or clip of anybody else is used. Only `+ - * /` and `sqrt`, no `sin` or `cos`, so the files are
  the same bytes on every platform. A key is written for each of the 30 frames a second the engine bakes.
- **The four clips.** `idle`, 4 s, loops: the weight goes from leg to leg and he looks and points left and right. `walk`,
  0.6 s, loops: a jog of two steps. `fire`, 0.4 s, once: still
  while the flash shows, then the kick (the barrel climbs 0.3 m, chest and hips rock back) and back to the stance. The rifle fires
  once a second, so the clip always ends before the next shot; a man who stands keeps the aim it ends on until 1.2 s after the shot
  (`fire_hold_seconds` of `assets/config/anim_look.ron`), so he does not look around between two shots, and one who walks off
  does so at once (`anim_trial_look::a_rifleman_keeps_his_aim_from_shot_to_shot`). The kick is clear at zoom 0.12 and 1 to 3 pixels at 0.30.
  `die`, 1.2 s, once and held: thrown back, the knees give, down onto his face, the rifle beside him. There is one fall, whatever the shot
  came from: the engine has one `die` per model and picks no other.
- **No skating.** A boot is on the ground 450 thousandths of the cycle and goes 756 mm back under him: 2.8 m/s, the speed of the
  rifleman on open ground (0.7 cells a second). It stands flat and then rolls off over its tip, which moves with the ground all
  the while. `stride_speeds` of `assets/config/anim_look.ron` has that speed for both files, so the clip plays at rate 1
  there. `fast::infantry_rig::the_walk_is_planted_at_the_units_speed` holds clip, look file and unit to one number and lets
  the tip of a planted boot slide less than 1 mm. Change the speed of the rifleman and that test tells you to change
  the other two.
- **The flash.** An anchor does not move with a bone yet, so the flash is drawn at the `muzzle` of the stance. For the 0.08 s
  it shows (frames 0 to 2.4) the barrel tip stays within 50 mm of it (39 at the most), a pixel at the start zoom; the recoil comes
  after.
- **Two boxes.** The culling uses what holds every pose of every clip (a box of 2.98 and 2.97 m, `ModelBounds::reach`), so a falling
  man never disappears at the edge of the screen. The click box, the selection ring, the health bar, the contact shadow and
  the level of detail go by the box of the stance (`ModelBounds::rest_min` and `rest_max`, 1.27 x 0.69 m on the ground, 2.27 and 2.26 m
  across), in every pose: the ring is 1.59 m wide, as before the clips, and the box of all poses would give one of 2.40 m. Men on
  the march in formation are 1.81 m apart and their rings stay clear of each other; men who have arrived close up (1.1 m measured
  in a squad of twelve), so there the rings overlap, with the static figure too (`anim_trial_look::the_drawn_box_of_a_rifleman_is_that_of_his_stance`). The dead man
  keeps the shadow of the standing one; he is never picked or marked. As for the level: with the box of all poses the lower part of the screen drew every soldier at
  level 0 because he would lie down one day. At the start zoom he is at level 1 from the middle to the bottom edge of a 1280 x 720
  window; on 1920 x 1080 he is at level 0 from the middle down, as he was without clips
  (`anim_trial_look::the_level_of_detail_goes_by_the_stance_to_the_bottom_edge`). The dead man still lies over his own origin with
  his legs drawn up, so the box stays near him
  (`fast::infantry_rig::the_box_of_all_poses_stays_near_the_man_and_the_level_goes_by_the_stance`).
- **A bad clip file is refused with the field named** (`fast::infantry_rig::a_bad_clip_file_is_refused_with_the_field_named`): a
  length that is no multiple of 100 ms or over 10 s, fewer than two keys, a clip that does not start at 0 or end at its
  length, keys out of order, a loop that ends on another pose than it starts with, a place over 2 m, a turn over 20 000, a
  share outside 0 to 1000, a number of the jog outside its range, and a field that is missing or unknown.
- **Not there yet.** A fall for a man who dies in a frame that covers more than one tick (a stall over 50 ms, a fast
  replay): `SimSnapshot::deaths` holds the last tick only, so he is gone at once. The other roles, a kneeling or prone man, a blend between two clips, a barrel that follows the target up and
  down, an anchor that moves with its bone.
