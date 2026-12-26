# Infantry of art set v6

WP11.13a, WP11.13c, WP11.13b-1, WP11.13b-2. Every soldier of the game, painted, on a skeleton with clips (stand, jog, fire, fall):
`assets/set_v6/<faction>_<role>.glb`, fifteen files. Presentation only: size, footprint, speed and every checksum are those of before.

## Which roles move

Every infantry role stands, jogs, fires (if armed) and falls on a skeleton (owner, 23-12-2026;
`anim_trial_look::every_soldier_of_the_game_moves`).

| Moves | Does not move yet |
|---|---|
| `rifleman` (WP11.13c); `rocket_trooper`, `engineer`, `scout` (WP11.13b-1); `sniper`, `medic`, `combat_engineer`, `demolition_team`, `heavy_gun_team`, `civilian`, `technician` (WP11.13b-2) | none |

The mission-only `demolition_engineer` (WP12.9-1, `units.md`) is drawn with the Meridian engineer's file, so it moves
as he does.

## A role is data

There is one man; a role says what he wears and holds. `roles` of `infantry_v6.ron` gives per role: the groups of parts he
`wears` (a part without a `group` is on every man), the `joints` that stand elsewhere for him, where his hands are (`hand_l`,
`hand_r`; the arms bend to them), the joint his shot leaves from (`muzzle`, none for a man without a weapon; a figure may name its own) and the `hold` of
`infantry_clips_v6.ron` he moves with. A hold says how the thing is carried in the jog, where it lies after the fall, and may
have an `idle`, `walk` or `fire` of its own. A new role is a row in `roles`, its parts, a hold if it holds something new, and two `figures`.

| Role | Told by (outline, never a team hue) | Moves |
|---|---|---|
| `rocket_trooper` | the tube on the right shoulder (Meridian: a shield at its mouth; Veyran: a warhead), two rounds over the pack | jog with the tube level; `fire`: the tube climbs, the shoulder goes back 13 cm, he settles in 0.4 s |
| `engineer` | the cable drum on his back, the case in his right hand, the spade | jog with the case swinging, the left arm free; no weapon, so no `muzzle` and no `fire` |
| `scout` | no pack: a brimmed hat (Meridian) or a flat cap (Veyran), scarf, satchel, a pistol in one hand | runs at 5.2 m/s, his own `walk`; `fire` with one arm |
| `sniper` (Meridian) | a hood with a tail, a short mantle with a team collar, a wide patched cape to the knees, a rifle a third longer than the others' | `fire` 0.7 s: a heavy kick (the barrel climbs over half a metre), back on the target |
| `medic` (Veyran) | a wide pale pack and bag with the emblem, a rolled stretcher with two poles level across the pack; both hands free | no weapon |
| `combat_engineer` (Veyran) | a reel of wire wider than his back, a worn spade flat against the end of it, a carbine half as long as the rifle | as the rifleman |
| `demolition_team` (Veyran) | two men: a charge in both hands, a charge on a pole | the first holds the charge out, the second waits; see "Two men in a file" |
| `heavy_gun_team` (Veyran) | a gun on two wheels behind a shield, a gunner at its bar, a loader with a round | see "The gun team" |
| `civilian` (neutral) | a long dark coat, a flat cap, a suitcase | walks at 2.4 m/s; no weapon |
| `technician` (neutral) | a pale hard hat, a teal overall, a short dull tube of drawings on his back, a long pale toolbox | as the civilian |

The Veyran scout has a `palette` of his own over that of his kit: cap, scarf and roll are pale, so he stands apart from the blue men at the
start zoom. `fast::infantry::every_role_has_an_outline_of_his_own` holds the outlines of any two roles of a faction, at level 1 from the
game's angle, to at least 20 % of their common cells apart. `fast::infantry::nothing_a_role_is_told_by_is_under_two_pixels` holds the things in
the table to 100 mm, two pixels at the start zoom.

The look of the cards is in `docs/pipeline/hud_pictures.md`: a soldier there stands clear of the sign of his role.

**The emblem** of the medic is two level bars in dark teal on pale cloth, never a cross (`fast::infantry::the_medic_emblem_is_two_bars_and_no_cross`).
**No side.** The civilian and the technician wear no team paint: `swap` of their role makes the team material of the shared parts cloth
(`fast::infantry::a_neutral_figure_has_no_team_paint`).

## Two men in a file

The game draws one model per unit, so a pair is one file with two skeletons in one skin. A figure with a `mate` gives his role, the place of
both (`at`) and how `late` the second is in each clip. The bones of the second come after those of the first (`j2_<bone>`), his nodes end in
`_2`. They walk out of step and one is down 0.3 s (pair) or 0.4 s (gun team) before the other; both clips must be equally long. The budget of
`sf_asset_check` for a file of two figures (it knows them by the `_2` nodes) is twice that of one: 2562 / 582 / 115 and 2946 / 638 / 116.
`thrown` in a hold says how far from the shared spot a man comes down, so the two do not fall in one pile and the gunner lies behind the wheel
(`fast::infantry_crew::the_men_of_a_pair_lie_apart`). `fast::infantry_crew` asks the second man what `fast::infantry_rig` asks the first.

## The gun team

The gun is part of the skin: it is what the gunner "holds". `stands` in his hold says that it is on the ground, so it does not sway with him and
stays when he falls; his hands stay on the bar behind the shield, and the fall starts with them there: the blow takes them off the bar, and they go back with him
without a stretched arm (0.1 mm in every frame, as for everybody: `fast::infantry_rig::no_leg_or_arm_is_stretched_in_any_frame`). A role may have more bones on the bone `rifle` (`gear`): the barrel `Slides`
(`slide` of a pose: 21 cm back once the flash is over, home in the second that follows), the wheels `Rolls` with the walk (`roll` of the hold,
whole eighths of a turn, for the wheel has eight-fold symmetry, and as much as the ground goes by). `fire` is 1.8 s: the shot, then
the loader brings the next round from his belly to the breech. No engine code knows any of this. Not there: the team has no wreck (its size is
under the limit of `sf_sim`), so the gun goes with the fallen crew; `deploys` of the unit has no look of its own; the gunner turns with the whole unit.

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
  not hang together. WP11.13b-1 added the roles (a group nobody
  wears or no part has, a role nobody is, a joint or muzzle that is none, a figure with a muzzle whose role has no weapon, a hand over 2 m away), a figure's own palette, and the numbers of the
  folds, marks, fingers and texels. WP11.13b-2 added `swap`, `gear` and the second man (a place off the ground or over 1 m away, a delay that is no multiple of 100 ms). `pleats` over 400, `ragged_mm` over 200 or either on an odd number of corners. The test has 84 cases and asserts that number.
- **No skin crosses itself.** `up` is the direction the first half size of a ring is measured along, made square to
  the path at each ring. Where the path bends in the plane of `up`, that direction passes through the path and the
  skin turns through itself (the pack straps of the first files, 160 degrees on the shoulder): give such a part an
  `up` square to the plane it bends in. A ring tilted against the next one does the same on a small scale (the
  Meridian brim of the first files: its first ring stood 5 mm forward of the second). The two triangles of a quad are
  wound together, because a quad stretched at a sharp bend is not flat.
  `fast::infantry::no_triangle_of_any_part_faces_inward` walks every part of every man at all three levels and
  fails when an edge is walked twice in the same direction.
- **No open end shows.** The game culls back faces, so an end that is not closed is a hole the camera looks through.
  Every end the camera can see into is closed at every level that draws the part: `far_caps` on the arms (shoulder
  and hand), the boots (heel and toe) and the bed roll, beside the ones that had them. A cap has the material of the
  first or last ring of the part in the file, also where a level drops that ring: the shoulder of an arm is cloth at
  level 1, though the first ring kept there is the team patch
  (`fast::infantry::a_far_cap_has_the_material_of_the_end_ring`).
  `fast::infantry::no_open_end_shows_to_the_game_camera` looks at every man at the three levels from pitches 45,
  52.6 and 60 degrees over eight headings: per 10 mm cell the nearest triangle, back faces included. Back-face cells
  are at most 2 per mille of the figure (measured: 0.93 at the worst, a Veyran man at level 1 from 45 degrees; 43 before
  the ends were closed), and no part has more than 5 of them. Named exceptions, each for one level with its own
  limit (`OPEN_BY_NAME`): the hip tops of the legs at level 1, the rims behind the jaw of the Meridian helmet and of the Veyran neck skirt
  (a sheet with one skin), the crown of the head inside a scout's hat, and the shoulder under a tube. The
  rifle, the case and the tube are closed at every level: the pack has three sides at level 2, its flat one to the back, which pays for the lids. Do not close the hip tops: the lids are hidden, but
  `terrain_readability` does not know what hides what and counts them as body (12.34 instead of 12.85 on cracked earth).
- **A moving man shows more ends.** The lying man turns the foot of his jacket and pack to the camera, so `mid_caps` closes
  the ends of a part at level 1 only (jacket, pack, flap, and the muzzle). `fast::infantry_rig::no_open_end_shows_in_any_clip`
  looks at every third frame of every clip (every fifteenth of `idle`): at most 1 / 2 / 3 per mille at levels 0 / 1 / 2, and in the fall 8 at level 1
  (measured 7.8, the gun team at frame 48; of one man 6.6, the Veyran skirt from inside and the open butt of the rifle; that is the mean of eight headings at the
  52.6 degrees of the game, a single view from 45 degrees has up to 18, a third of it the butt) and 70 at level 2 (measured 63: there is no triangle left for a lid).
- **A part is a loft**: a skin over rings along a path. A ring names its joint, an offset, two half sizes, the last level
  that keeps it and the material up to the next ring. A limb is one bent tube, so knees and elbows have no gap or ball.
- **Cloth that hangs.** At level 0 `pleats` pulls every other corner of a ring in (thousandths) and `ragged_mm` lifts every other corner of
  the first ring, the hem. The cape of the sniper is one cloth with patches painted on it (`marks`) and one patch of team colour sewn on.
- **Levels.** 1500 / 320 / 60 triangles at most (level 1 was 250 until WP11.13a; the figures have, Meridian and Veyran: rifleman 1307 / 274 / 58 and
  1277 / 272 / 58, rocket trooper 1483 / 309 / 59 and 1493 / 318 / 59, engineer 1439 / 292 / 59 and 1409 / 298 / 59, scout 1259 / 307 / 60 and 1249 / 294 / 60,
  sniper 1343 / 310 / 57, medic 1301 / 318 / 59, combat engineer 1429 / 316 / 58, civilian 1195 / 266 / 52, technician 1155 / 275 / 52, pinned in `fast::infantry::every_level_is_inside_the_infantry_budget`). The start zoom (0.30) shows level 1, about 35 px a man; level 0 comes in
  closer. Pouches, straps, belt, canteen, magazine, nose and chin strap are level 0 only. Level 2 keeps the body, the
  legs, the helmet or hat, the pack or satchel and what he holds; the arms, the cable drum and the warhead are gone, and the checker warns of
  that by size (`lod-size`, named in the test).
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
- **Muzzle.** Every level has an empty node `muzzle` where the weapon ends, whatever part of it ends there
  (`fast::infantry::the_muzzle_is_at_the_barrel_tip_at_every_level` looks at all that rides on the bone `rifle`). The data names the joint (`muzzle: "tip"`), the
  last ring of the rifle stands on the same joint. The Veyran rocket trooper names his own, `warhead_tip`: his warhead stands 268 mm
  out of the tube. At level 1 its last ring is gone (28 mm short of the anchor), at level 2 the whole warhead, so there the flash starts 268 mm before the tube. The flash starts at the anchor instead of at the fallback of
  `effects.ron`; `fast::infantry::the_engine_loads_them_and_the_checker_passes_them` loads the written files with the
  engine's loader and finds the anchor at the joint the role names at every level ((0.98, 1.165, 0.045) m for a rifleman; none for an engineer).
- **Factions.** Meridian: drab sand tunic, darker brown-grey trousers, light webbing, olive helmet with a round brim, a bed roll. Veyran: slate cloth, dark
  webbing, a darker flat-topped helmet with a neck skirt, a canister under the pack.
- **Team colour.** Worn paint on the helmet band, both shoulder patches, the pack flap and the top of the pack (the
  pack's last ring is team material, so its top cap is too; at level 2 that cap is the only team surface left), nowhere
  else. The Meridian band is 90 mm high, the Veyran one 54: the Meridian red is the quieter colour at the start zoom. The mask is
  carried 12 texels into the gaps between the charts, so the small mips of the start zoom keep it. At levels 0 and 1 it is
  7 to 12 % of what the camera sees, over eight headings (`fast::infantry::the_team_mask_shows_from_above`): 7.6 % (Meridian scout, level 1) to
  11.9 % (Meridian engineer, level 0). At level 2 it is the lid of the pack or satchel alone, 1 to 3 %. The engineer's drum has one
  flange in team paint, not two: with two he was at 14 %. From straight above at
  level 2 the checker allows 40 %; the Meridian figure is close under it, so the top of the pack is 76 mm deep, not 80.
- **Image.** One image of 512 x 512 per figure (256 until WP11.13b-1; the build cards show the man large). Every material has charts of its
  own (`paint.texel`), so a border between two colours is a straight edge at any size, and the skin has twice the texels of the cloth. The team
  paint has no worn edge: the pale undercoat it let through was what made white specks round the bands. The files are 548 to 650 KB, those of two
  men about 1.0 and 1.1 MB; a picture with its mips takes 1.33 MiB of video memory, for the fifteen files 20 MiB (computed). Two men share one picture.
  Faces that look at the ground get no paint: they share one near-black patch. `under` of a figure gives that patch another colour; the civilian has a brown one, because he turns
  the hem of his long coat to the camera when he has fallen.
- **Folds, marks and fingers** (`paint.folds`, `paint.marks`, `paint.fingers`, code `v6/infantry/marks.rs`) are gains on the paint, not
  triangles. Folds are few and soft: at an elbow, knee or ankle they run across the limb and fan out from the inside of the bend; under and
  over the belt they hang down. Marks are ellipsoids at a joint: hair, brow, eyes, mouth, the light and shadow of the nose, the straps and buckles of the pack, buttons,
  pockets, the welt of a boot. Fingers are dark lines across what a hand holds. The clamp of the painter's gain went from 1000 to 2000 for
  them (`v6/props/paint.rs`); `--set v6 --check` shows that no other file of the set changes by a byte.
- **Tone per man.** Cloth and pack of a man are 12 % darker, as painted or 8 % lighter, by his id and for life (`tones` of
  `assets/config/anim_look.ron`, `AnimLook::tone_of`), so a squad is not one man twelve times. Face, boots, weapon and team colour stay. It costs no
  texture and no field: the value takes the place of the padding of `AnimInstance`, and a corner that takes it is marked by its fourth
  joint, `skin::TONED` with weight 0, which moves nothing (`paint.toned` names the materials). Tests: `fast::infantry::the_tone_marks_cloth_and_pack_and_nothing_else`,
  `skinning::a_tone_lights_the_marked_vertices_and_no_other`, and `terrain_readability::every_tone_of_a_man_keeps_the_body_limit`.
- **Readability.** The palette was solved, not guessed: how far every ground is from the mean of every man, in every light, by the colours of cloth, trousers,
  pack and kit. The Meridian cloth lies between three grounds: greener or yellower comes too close to dusty grass, lighter to the tufts on pebbles, redder to
  the cracked earth. So the kit is a drab brown-grey and not the ochre of before: on cracked earth the rifleman keeps 14.97 (12.85 before, limit 12.7), and
  the darkest and the lightest tone keep the limit of 12 on every ground too. In a structure's shadow the five Meridian men are still under 12 on the empty ore
  field (`ore0_tile`), 10.2 at the worst as painted (8.9 before), and 9.97 at the worst of the three tones (the dark, the plain and the light man: 10, 20 and 26 of 78 cases in `day`, 14, 25 and 26 in `clear_day`; `every_tone_of_a_man_in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases`); on grass none is any more.
  WP11.13b-2, five men more in the tests. In the sun and under the occlusion's floor every man with every tone keeps 12; the closest is the medic on water
  in `overcast`, 12.13. In a structure's shadow the worst is 9.97 (the light Meridian engineer, `day`, `ore0_tile`; the floor is 8.90). The sniper is the fifth
  Meridian man on empty ore ground (`day` 18 -> 20 cases, `clear_day` 20 -> 25), the combat engineer has 2 of 11.95 on `ore0_photo`, and the medic is under 12
  on water, 10.05 at the worst, where no soldier goes. Trousers one step warmer, (134, 117, 94), were tried and put back: every Meridian man lost up to 0.4.
  **The neutral two** have a test of their own, `terrain_readability::the_neutral_men_keep_the_body_limit_but_for_the_pinned_cases` (three tones, all levels, both
  pitches, every ground, every light), with each case under 12 pinned. The dark coat of the civilian is under 12 in the sun on one ground he can walk on, the photo
  bridge of the dev switch (`bridge_photo`) in `overcast`: 11.97; under the occlusion's floor he has 11.28 there, and 11.57 in `day`. On every ground the game draws by
  default he keeps 12 in both. The teal overall of the technician is under 12 only on water, where he cannot go: in the sun in `low_dusk` (11.79), under the floor in five
  lights (11.42 at the worst). In a structure's shadow the floor is 8.90 for them too: the civilian has 11.16 on `bridge` and 9.13 on `bridge_photo` (`day`), the technician
  9.71 on `rock` and 9.16 on water (`clear_day`).
  **One exception (WP11.18c4): the technician on the planks of a bridge (`bridge_tile`) in a structure's shadow**, 8.16 at the worst (`clear_day`, 7 of his 18 cases;
  `day` 8.70), with a floor of its own of 8.0 (`TECHNICIAN_ON_DECK_IN_SHADE_DE`). He is a neutral man without a weapon, and it is so only where a building's shadow falls on
  a bridge; in the sun and under the occlusion's floor he keeps 12 there. No deck colour within 8 units a channel that keeps the other limits lifts him to 8.90 without
  turning visibly green. Every other man and every other ground keeps 8.90.
  No face reaches the threshold of the bloom at low dusk (2.2), so keep skin and webbing
  where they are. Measure with `terrain_readability` after every change of the palette.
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
- **The shared clips.** `idle`, 4 s, loops: the weight goes from leg to leg and he looks and points left and right. `walk`,
  0.6 s, loops: a jog of two steps. `fire`, 0.4 s, once: still
  while the flash shows, then the kick (the barrel climbs 0.3 m, chest and hips rock back) and back to the stance. The rifle fires
  once a second, so the clip always ends before the next shot; a man who stands keeps the aim it ends on until 1.2 s after the shot
  (`fire_hold_seconds` of `assets/config/anim_look.ron`), so he does not look around between two shots, and one who walks off
  does so at once (`anim_trial_look::a_rifleman_keeps_his_aim_from_shot_to_shot`). The kick is clear at zoom 0.12 and 1 to 3 pixels at 0.30.
  `die`, 1.2 s, once and held: thrown back, the knees give, down onto his face, the rifle beside him. There is one fall, whatever the shot
  came from: the engine has one `die` per model and picks no other.
- **Nothing carried goes through a thigh** (`fast::infantry_crew::nothing_he_carries_goes_through_a_thigh`; the exceptions are named there with
  their depth). The satchel of a scout hangs on the bone of his thigh, and the case of an engineer falls to his right.
- **No skating.** A boot is on the ground 450 thousandths of the cycle and goes 756 mm back under him: 2.8 m/s, the speed of the
  rifleman on open ground (0.7 cells a second). It stands flat and then rolls off over its tip, which moves with the ground all
  the while. `stride_speeds` of `assets/config/anim_look.ron` has that speed for the riflemen, rocket troopers and engineers and 5.2 for the scouts, so the clip plays at rate 1
  for a rifleman (`anim_trial_look::every_painted_role_walks_at_its_own_speed` holds all roles to 15 %). `fast::infantry_rig::the_walk_is_planted_at_the_units_speed` holds clip, look file and unit to one number and lets
  the tip of a planted boot, left and right, followed in quarters of a frame, slide less than 1 mm. Change the speed of the rifleman and that test tells you to change
  the other two.
- **The flash.** An anchor does not move with a bone yet, so the flash is drawn at the `muzzle` of the stance. For the 0.08 s
  it shows (frames 0 to 2.4) the barrel tip stays within 50 mm of it (39 at the most), a pixel at the start zoom; the recoil comes
  after.
- **Two boxes.** The culling uses what holds every pose of every clip (a box of 2.98 to 3.20 m, `ModelBounds::reach`), so a falling
  man never disappears at the edge of the screen. The click box, the selection ring, the health bar, the contact shadow and
  the level of detail go by the box of the stance (`ModelBounds::rest_min` and `rest_max`, 1.27 x 0.69 m on the ground, 2.27 and 2.26 m
  across), in every pose: the ring is 1.59 m wide, as before the clips, and the box of all poses would give one of 2.40 m. Men on
  the march in formation are 1.81 m apart and their rings stay clear of each other; men who have arrived close up (1.1 m measured
  in a squad of twelve), so there the rings overlap, with the static figure too (`anim_trial_look::the_drawn_box_of_a_rifleman_is_that_of_his_stance`). The dead man
  keeps the shadow of the standing one; he is never picked or marked. As for the level: with the box of all poses the lower part of the screen drew every soldier at
  level 0 because he would lie down one day. At the start zoom he is at level 1 from the middle to the bottom edge of a 1280 x 720
  window; on 1920 x 1080 he is at level 0 from the middle down, as he was without clips. A file of two men is larger across (2.99 m the pair, 2.87 m the gun team), so
  near the bottom edge of the small window it is at level 0 as well (2562 and 2946 triangles); accepted, there are few of them
  (`anim_trial_look::the_level_of_detail_goes_by_the_stance_to_the_bottom_edge`). The dead man still lies over his own origin with
  his legs drawn up, so the box stays near him
  (`fast::infantry_rig::the_box_of_all_poses_stays_near_the_man_and_the_level_goes_by_the_stance`).
- **A bad clip file is refused with the field named** (`fast::infantry_rig::a_bad_clip_file_is_refused_with_the_field_named`): a
  length that is no multiple of 100 ms or over 10 s, fewer than two keys, a clip that does not start at 0 or end at its
  length, keys out of order, a loop that ends on another pose than it starts with, a place over 2 m, a turn over 20 000, a
  share outside 0 to 1000, a number of the jog outside its range, and a field that is missing or unknown.
- **Not there yet.** A fall for a man who dies in a frame that covers more than one tick (a stall over 50 ms, a fast
  replay): `SimSnapshot::deaths` holds the last tick only, so he is gone at once. A kneeling or prone man, a blend between two clips, a barrel that follows the target up and
  down, an anchor that moves with its bone.
