# MakeHuman pipeline: findings of the WP11.7d-0 spike (29-11-2026, fix round 01-12-2026)

Question: can we make a photorealistic infantry body from MakeHuman headlessly and
reproducibly, with a licence we can ship, as a GLB with a skeleton that WP11.7e (skinning) can
use? Answer for this spike: **yes**, one soldier, with the gaps listed under "Risks". Nothing
in the engine changed and no game config references the file.

Scripts: `tools/makehuman/build_soldier.py` (build and export), `render_soldier.py` (the two
renders), `check_glb.py` (measures the GLB), `README.md` (install, licence links and the pinned
hashes).

## Versions (all measured on the spike PC, Windows 11)

- Blender 4.2.23 LTS, `blender --version`: "Blender 4.2.23 LTS, build date 2026-07-21", portable
  zip (install folder: see the README).
- MPFB2 2.0.18, commit `d9648f3257a0b9712281d466245f30d656250154` (GitHub source archive; the
  release `v2.0.18` has no add-on zip and its tag is another commit, see the README).
- glTF exporter: Blender's own "Khronos glTF Blender I/O v4.2.83" (written in the GLB header).
- `makehuman_system_assets_cc0.zip`, 280,737,770 bytes (hashes in the README).

## Steps

1. Install MPFB2 into a private Blender config folder (`BLENDER_USER_RESOURCES`), README steps.
2. `build_soldier.py` (about 4 s inside Blender; see "Time"):
   1. enable the extension, point MPFB2 at the unpacked assets pack (`mpfb_second_root`);
   2. `HumanService.create_human` with fixed macro values: male, age 25 (0.5), muscle, weight,
      proportions, height 0.5, race caucasian 1.0;
   3. `add_builtin_rig("game_engine")`: 53 bones;
   4. add the body proxy `proxy741` as a Proxymeshes asset (rigged by interpolating the
      basemesh weights), skin `young_caucasian_male` in GAMEENGINE form (one Principled BSDF);
   5. copy the character, bake the modifiers and remove the helper geometry, delete the
      high-poly basemesh from the copy;
   6. turn rig and body a quarter turn about Blender Z and apply it, so the figure faces +X
      (see "Front axis"); the script stops if the left toe is not in front of the left ankle;
   7. one material: scale the skin texture to 512x512 and paint the uniform into it: the
      texels of faces dominated by the limb, pelvis and lower-spine bones become olive, those of
      the shirt (`spine_02`, `spine_03`, clavicles) olive under alpha 0, the team mask;
   8. LOD0 is the proxy (1,460 triangles, under the 1,500 budget, so no decimation); LOD1 and
      LOD2 are copies decimated to their budgets (250, 60) on the same skeleton; weights per
      level: at most 4, normalised, zero weights dropped;
   9. export GLB: Y up, metres, selection only (rig plus three bodies), no animation;
   10. rewrite the GLB: roots `<id>_LOD0..2` (the armature node becomes `_LOD0`), empty marker
       nodes `torso`, `arm_l/r`, `leg_l/r` under their joints (`head` is a joint already), the
       one material `alphaMode` OPAQUE, and the image replaced by the script's own PNG.
3. `render_soldier.py`: own Blender scene, Cycles on the CPU, own sun and area light, grey ground;
   renders LOD0 only, turned to face the camera.

## Measured counts (`check_glb.py` and `sf_asset_check` on `assets/source/makehuman/meridian_rifleman.glb`)

| Thing | Value |
|---|---|
| File size | 305,044 bytes |
| Basemesh (not shipped) | 19,158 vertices, 18,486 faces (with helper geometry) |
| LOD0 / LOD1 / LOD2 | **1,460 / 244 / 57 triangles** (infantry budget 1,500 / 250 / 60); one primitive each; 1,152 vertices over the three as the GPU sees them |
| Faces of the proxy | 386 skin, 274 olive, 70 shirt (team mask) (quads and triangles before triangulation) |
| Bones / joints | 53 in one skin (names below); at most 4 joints per vertex (one `JOINTS_0`/`WEIGHTS_0` set), weights sum to 1.0 (min 1.000000, max 1.000000) |
| Materials | 1: `soldier`, base-colour texture, alphaMode OPAQUE (default) |
| Texture | 1 image `soldier_basecolor`, 512x512 RGBA PNG, 213,510 bytes inside the GLB (source skin: 2048x2048) |
| Size in metres (engine axes, `sf_asset_check`) | 0.46 (X, front to back) x 1.75 (Y, height) x 1.14 (Z, arms out in the A-pose) |
| Renders | `soldier_front.png` 346,995 bytes, `soldier_game_zoom.png` 13,698 bytes |

The earlier proxy `male1591` (2,970 triangles after a decimation to 99 % of 3,000) is over the
infantry budget of 1,500 and is no longer the default; `--proxy male1591.proxy` still builds it,
then decimated to 1,500.

Bone names (MPFB2 `game_engine`): `Root`, `pelvis`, `spine_01..03`, `neck_01`, `head`,
`clavicle_l/r`, `upperarm_l/r`, `lowerarm_l/r`, `hand_l/r`, `thigh_l/r`, `calf_l/r`,
`foot_l/r`, `ball_l/r`, and per hand `index/middle/ring/pinky_01..03_l/r` and
`thumb_01..03_l/r`. The engine's `MAX_JOINTS` is 64, so 53 fits; fingers are 30 of the 53
joints and could be dropped later to save animation-texture width (not done). No clips are in
the file; when they come they are named `idle`, `walk`, `fire`, `die` (the names of #179).

## Front axis

`docs/conventions.md`: metres, +Y up, the front of a model along +X. MakeHuman builds the figure
facing Blender -Y, which the glTF exporter would write as +Z (glTF's own front). The script
turns rig and body by +90 degrees about Blender Z before export and applies it to the rest pose
and the vertices, so -Y becomes +X and no node carries a rotation. Checked three ways: the
script's own check (left toe `ball_l` at x 0.146 m, ankle `foot_l` at x 0.019 m), the extent
`sf_asset_check` reports (0.46 m along X, the depth of a standing body; 1.14 m along Z, the
arms), and the render, where the figure had to be turned back by -90 degrees to face a camera
on Blender -Y.

## Reproducibility

Run twice with the same inputs on this PC (01-12-2026): the two GLBs are **byte-identical**,
SHA-256 `138573bfa2f83d16dbfc71b86a671a08dda82396f1c0bfca38f292a2bbb661f5`, the committed
file. No timestamps or UUIDs end up in the file (`export_extras` is off; the JSON is rewritten
by the script with fixed key order; the PNG is written by the script with zlib level 9). Not
measured: a second PC, Linux, or another Blender build; the exporter version is part of the
output, so the pin is Blender 4.2.23 plus MPFB2 d9648f3 plus the assets pack above.

## Time per export

The script ran 3.7 s and 3.9 s inside Blender on the two reproducibility runs (10.1 s on the
first, cold run of the day), the texture painting in pure Python included. First spike
measurement (29-11-2026, the older script): 2.8 s to 5.0 s inside Blender, the whole process
4.6 s wall on warm runs. The front render took about 7 s (measured at 768x1152, Cycles CPU, 48
samples; the committed 512x768 was not timed). Download of the assets pack (280.7 MB): 29 s.

## What the engine does with this file

- **Loader:** `crates/sf_render/tests/makehuman_load.rs` loads the committed file through
  `sf_render::glb::load_glb_file` with the engine axes: three levels, each one skinned,
  textured part, the texture has a team mask, the baked skeleton has 53 joints.
- **Team mask (WP11.7c):** the shirt texels carry alpha 0 over the olive colour (the colour is
  kept, so the "near black" warning does not fire). `sf_asset_check` reports no `team-mask`
  warning, so the mask covers 3 to 25 % of the visible texels.
- **Not done:** no game config references the file, so it is not seen in a match.

## Clips (WP11.7f-0)

`assets/dev_anim_v1/meridian_rifleman_anim.glb` (323,252 bytes) is the file above with our own clips and a
rifle, written by `sf_render::glb::rifleman_clips` (Rust, no Blender): `cargo test -p sf_render --test
rifleman_clips` compares it with the generator, `SF_WRITE_ANIM=1` rewrites it. The generator takes 0.9 s in a
debug build (test run, read, pose, texture patch, PNG). Details in `docs/conventions.md` section 12.

- Clips `idle` 2.0 s, `walk` 0.6 s (a jog: the unit moves at 2.8 m/s, a walk would be clamped), `fire` 0.4 s, `die` 1.1 s; 16 joints keyed (rotation) plus a translation of `Root`.
- Walk stride speed 2.8 m/s = the speed of the rifleman in `unit_defs.ron`; both feet slide 0.0005 mm over the flat
  phase and the whole stance (`the_walk_plants_both_feet_at_the_speed_of_the_unit`). IK misses: feet 0.0 mm,
  hands 14 mm at worst (walk), 0 for idle, fire and die.
- Rifle 39 / 6 / 0 triangles, weight 1.0 on `hand_r`; totals 1499 / 250 / 57. A dark-metal patch (48,50,53) is
  painted into the top-left 48 px of the texture for it.
- `sf_asset_check`: `WARN ... tris 1499/250/57 (budget 1500/250/60) materials 1 joints 53 clips 4 baked 159x128`; the one warning is `lod-size`: LOD2 has no rifle, so its bounds differ from LOD0 by 0.44 m.
- Not done: the figure is in no role of `unit_defs.ron` (11.7f); no cross-fade, no prone, no layered clips.

## The checker

`cargo run -p sf_asset_check -- assets/source/makehuman/meridian_rifleman.glb`, checker not
changed:

```
PASS  meridian_rifleman.glb  [infantry]  tris 1460/244/57 (budget 1500/250/60)  materials 1  team% -  size 0.46x1.75x1.14 m  joints 53 clips 0 baked 159x1 (2544 B)
1 files: 1 pass, 0 with warnings only, 0 fail
```

The file was renamed from `soldier_spike.glb` for this: the checker wants
`<faction>_<role>.glb` (rule `file-name`) and the roots `<file stem>_LOD0..2` (`lod-roots`), and
reads the budget class from the role (`rifleman` is infantry in `unit_defs.ron`). `meridian_` is
an arbitrary pick of the two factions; the figure is not tied to a faction.

No other Rust test reads it: every test that lists `.glb` files reads a fixed folder
(`assets/set_v3`, `set_v4`, `set_v5`, `testpack_v1`, `scenarios/*_defs`); none walks
`assets/**`.

## Quaternius Universal Animation Library (CC0): bone-name fit

**Not checked.** The library's page states CC0 and "universal humanoid rig, compatible with
Unreal Engine, Godot and Unity", but the page offers the download only through a button and a
Patreon/Discord/itch flow, not a direct file link, and I did not substitute another source.
What can be said without the files: the MPFB2 `game_engine` names are Unreal-mannequin style
(`pelvis`, `spine_01`, `clavicle_l`, `upperarm_l`, `thigh_l`, `ball_l` ...), so a name-for-name
map to a UE-style library is likely, but this is a guess until a UAL GLB's joint names are
listed. To check: download the CC0 GLB by hand, list the joint names of its skin (`check_glb.py`
prints the joint names), diff against the 53 above, and compare rest poses (the MPFB2 figure
stands in an A-pose, arms angled down, see the front render; a retarget may need a rest-pose
fix-up at load or in Blender).

## Risks and open questions

1. **LOD2 look:** 57 triangles for a human is a blob; at the distance LOD2 is drawn that may be
   fine, not looked at in the game.
2. **Face and hair:** no eyes, eyebrows, hair or teeth are added (they are separate CC0 assets
   in the pack, but each is an extra mesh and material). The face is a bare head; at about
   20 px it does not matter, up close it does.
3. **Uniform:** the olive "uniform" and the team shirt are painted by bone weights, not
   clothing: a jagged edge at the collar and sleeves (visible in the front render) and no fold
   detail. Real uniforms (own meshes fitted to the body) are a later step.
4. **Skin texture:** 2048 -> 512 loses detail, fine at 20 px. The skin is CC0, but it is one
   light-skinned male; faction variety needs more skins from the pack (also CC0) or tinting.
5. **A-pose rest pose:** the clips of a library are usually made for a T-pose or a different
   A-pose; retargeting is not tested.
6. **Marker nodes:** `torso`, `arm_l/r`, `leg_l/r` are empty nodes under joints, only to give the
   infantry node names the checker asks for; the rigid-infantry code that moves those nodes is
   not meant to drive this figure (its clips will).
7. **Not tested:** Linux, a second PC, a second Blender build, the figure in a match. No
   `muzzle` or other anchor nodes in this file.
8. **Licences:** MPFB2 says the output of the add-on carries no claim; its bundled data and the
   assets pack are CC0 per their own files and the download page (links in the README and in
   `assets/LICENSES.md`). This is read from those files, not legal advice.
