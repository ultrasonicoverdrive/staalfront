# MakeHuman pipeline: findings of the WP11.7d-0 spike (29-11-2026)

Question: can we make a photorealistic infantry body from MakeHuman headlessly and
reproducibly, with a licence we can ship, as a GLB with a skeleton that WP11.7e (skinning) can
use? Answer for this spike: **yes**, one soldier, with the gaps listed under "Risks". Nothing
in the engine changed and no game config references the file.

Scripts: `tools/makehuman/build_soldier.py` (build and export), `render_soldier.py` (the two
renders), `check_glb.py` (measures the GLB), `README.md` (install and the pinned hashes).

## Versions (all measured on the spike PC, Windows 11)

- Blender 4.2.23 LTS, `blender --version`: "Blender 4.2.23 LTS, build date 2026-07-21", portable
  zip, path on this PC `C:\Users\Tijmen!\tools\blender\blender-4.2.23-windows-x64\blender.exe`.
- MPFB2 2.0.18, commit `d9648f3257a0b9712281d466245f30d656250154` (GitHub source archive; the
  release `v2.0.18` has no add-on zip and its tag is another commit, see the README).
- glTF exporter: Blender's own "Khronos glTF Blender I/O v4.2.83" (written in the GLB header).
- `makehuman_system_assets_cc0.zip`, 280,737,770 bytes (hashes in the README).

## Steps

1. Install MPFB2 into a private Blender config folder (`BLENDER_USER_RESOURCES`), README steps.
2. `build_soldier.py` (about 3.2 s inside Blender; see "Time"):
   1. enable the extension, point MPFB2 at the unpacked assets pack (`mpfb_second_root`);
   2. `HumanService.create_human` with fixed macro values: male, age 25 (0.5), muscle, weight,
      proportions, height 0.5, race caucasian 1.0;
   3. `add_builtin_rig("game_engine")`: 53 bones;
   4. add the body proxy `male1591` as a Proxymeshes asset (rigged by interpolating the
      basemesh weights), skin `young_caucasian_male` in GAMEENGINE form (one Principled BSDF);
   5. copy the character, bake the modifiers and remove the helper geometry, delete the
      high-poly basemesh from the copy, Decimate only if the proxy is over the budget;
   6. clean the weights (limit 4, normalise), split a flat olive material on the faces whose
      vertices are dominated by the torso, limb and foot bones, scale the skin texture to 512x512;
   7. export GLB: Y up, metres, selection only (rig plus body), no animation, textures embedded.
3. `render_soldier.py`: own Blender scene, Cycles on the CPU, own sun and area light, grey ground.

## Measured counts (`check_glb.py` on `assets/source/makehuman/soldier_spike.glb`)

| Thing | Value |
|---|---|
| File size | 427,892 bytes (committed; under the 2 MB limit of the brief) |
| Basemesh (not shipped) | 19,158 vertices, 18,486 faces (with helper geometry) |
| Body proxy `male1591` | 1,591 vertices, 3,140 triangles |
| LOD0 in the GLB | **2,970 triangles** (Decimate to 99 % of the 3,000 target), 1,858 vertices as the GPU sees them, 2 primitives (skin 1,990 tris, uniform 980 tris) |
| Bones / joints | 53 in one skin (names below); at most 4 joints per vertex (one `JOINTS_0`/`WEIGHTS_0` set), weights sum to 1.0 (min 1.000000, max 1.000000) |
| Materials | 2: `Human.body` (base-colour texture) and `uniform_olive` (flat colour factor) |
| Texture | 1 image, 512x512 PNG, 294,060 bytes inside the GLB (source skin: 2048x2048, 3.7 MB) |
| Size in metres | height 1.746 m, feet on Y = 0.0008 m, arms out (A-pose) 1.14 m wide |
| Renders | `soldier_front.png` 342,759 bytes, `soldier_game_zoom.png` 13,678 bytes (both under 500 KB) |

A second proxy fits the engine's own infantry budget: `--proxy proxy741.proxy` gives **1,460
triangles**, 944 vertices, 371,292 bytes (built and measured, not committed; look: a little more
angular, the same skin and rig). The engine's checker allows 1500 triangles for an infantry LOD0
(see "The checker"), not 3000, so **proxy741 is the one that already fits**; male1591 needs 50 %
fewer triangles to fit (a third LOD level or a stronger decimation, open question).

Bone names (MPFB2 `game_engine`): `Root`, `pelvis`, `spine_01..03`, `neck_01`, `head`,
`clavicle_l/r`, `upperarm_l/r`, `lowerarm_l/r`, `hand_l/r`, `thigh_l/r`, `calf_l/r`,
`foot_l/r`, `ball_l/r`, and per hand `index/middle/ring/pinky_01..03_l/r` and
`thumb_01..03_l/r`. The engine's skin code on branch `wp/11.7e-1-skinning` (not merged when this
was written) has `MAX_JOINTS = 64`, so 53 fits; fingers are 30 of the 53 joints and could be
dropped later to save animation-texture width (not done).

## Reproducibility

Run twice with the same inputs on this PC, two times over (once before and once after a rename of
the exported objects in the script): each pair of GLBs is **byte-identical**. SHA-256 of the committed
`assets/source/makehuman/soldier_spike.glb`:
`8a71294e47dfd6e22ba6782e72cc67ba40d728f25943d565699cdae16a67c8fa`. No timestamps or UUIDs end
up in the file (`export_extras` is off). Not measured: a second PC, Linux, or another Blender
build; the exporter version and the PNG encoder are part of the output, so the pin is Blender
4.2.23 plus MPFB2 d9648f3 plus the assets pack above.

## Time per export

Measured with `Stopwatch` around the whole `blender -b` process and the script's own timer, on
the spike PC (not otherwise idle; a browser and the agent host were running): the script ran
2.8 s to 5.0 s inside Blender (3.2 s on the final four runs), the whole process 4.6 s wall on warm
runs (6.7 s on the first, cold run). The front render took about 7 s (measured at 768x1152,
Cycles CPU, 48 samples; the committed 512x768 was not timed). Download of the assets pack
(280.7 MB): 29 s (08:42:09 to 08:42:38).

## What the engine needs from this file

- **Textures (WP11.7b, merged):** base colour works through a normal Principled BSDF with an
  image; embedded PNG. Not run through the game: the loader was not changed and the file is
  referenced by no config, so "loads in the game" is **not** claimed.
- **Team mask (WP11.7c):** the file has no `team` primitive. A natural way: give the torso/arm
  faces of `uniform_olive` a second UV set or a mask texture; today the uniform is one primitive
  of 980 triangles that a later step can name `team`. Open.
- **Skinning (WP11.7e):** 53 joints, one skin, one weight set, normalised, Y up, metres: the
  shape of data the branch's loader reads (not run against it here). No animation clips in the
  file (`export_animations=False`), as the brief says.
- **LOD levels and names:** the checker wants `<faction>_<role>.glb` and `<id>_LOD0..2` roots;
  this file has one root `SoldierRig` and one level. A later WP builds LOD1/LOD2 and the names.

## The checker

`cargo run -p sf_asset_check -- assets/source/makehuman/soldier_spike.glb` (exit code 1, as
expected; the checker was not changed):

```
FAIL  soldier_spike.glb  [?]  tris - (budget -)  materials 2  team% -  size - m
      FAIL  file-name: "soldier_spike.glb" must start with meridian_, veyran_, neutral_ or network_
      FAIL  lod-roots: scene root "SoldierRig" has no _LOD<n> suffix
      FAIL  lod-roots: <id>_LOD0 is missing   (also LOD1, LOD2)
      FAIL  engine-load: the engine loader refuses it: unsupported glTF feature: skins (skinned animation)
```

The skin refusal is the expected one (main has no skinning yet). The other failures are the
naming and LOD rules of a game model; the spike file is a source asset.

No Rust test reads it: every test that lists `.glb` files reads a fixed folder (`assets/set_v3`,
`set_v4`, `set_v5`, `testpack_v1`, `scenarios/*_defs`); none walks `assets/**`, and the
`assets/source/` folder is new, so the new file is not picked up (checked by reading every
`read_dir` user in `crates/` and `tools/`).

## Quaternius Universal Animation Library (CC0): bone-name fit

**Not checked.** The library's page states CC0 and "universal humanoid rig, compatible with
Unreal Engine, Godot and Unity", but the page offers the download only through a button and a
Patreon/Discord/itch flow, not a direct file link, and I did not substitute another source.
What can be said without the files: the MPFB2 `game_engine` names are Unreal-mannequin style
(`pelvis`, `spine_01`, `clavicle_l`, `upperarm_l`, `thigh_l`, `ball_l` ...), so a name-for-name
map to a UE-style library is likely, but this is a guess until a UAL GLB's joint names are
listed. To check: download the CC0 GLB by hand, list the joint names of its skin (`check_glb.py` prints the
joint names), diff against the 53 above, and compare rest poses
(the MPFB2 figure stands in an A-pose, arms angled down, see the front render; a retarget may
need a rest-pose fix-up at load or in Blender).

## Risks and open questions

1. **Triangle budget:** male1591 is 2,970 (brief: at most 3000) but the checker allows 1500 for
   infantry LOD0. proxy741 (1,460) fits; decide which look is wanted.
2. **Face and hair:** no eyes, eyebrows, hair or teeth are added (they are separate CC0 assets
   in the pack, but each is an extra mesh and material). The face is a bare, slightly eerie
   head; at about 20 px it does not matter, up close it does.
3. **Uniform:** the olive "uniform" is a material split by bone weights, not clothing: a jagged
   edge at the collar (visible in the front render) and no fold detail. Real uniforms (own
   meshes fitted to the body) are a later step.
4. **Skin texture:** 2048 -> 512 loses detail, fine at 20 px. The skin is CC0, but it is one
   light-skinned male; faction variety needs more skins from the pack (also CC0) or tinting.
5. **A-pose rest pose:** the clips of a library are usually made for a T-pose or a different
   A-pose; retargeting is not tested.
6. **Not tested:** Linux, a second PC, a second Blender build, the game loader. No `muzzle` or
   other anchor nodes in this file.
7. **Licences:** MPFB2 says the output of the add-on carries no claim; its bundled data and the
   assets pack are CC0 per their own files and the download page. This is read from those
   files, not legal advice. Pin: the assets pack file `young_caucasian_male.mhmat` says
   "explicitly released as CC0 in september 2020", the same header is on the proxy files.
8. **Disk:** the tools take about 2.1 GB outside the repo (Blender 1.3 GB, downloads and MPFB2 state 0.8 GB).
9. **Scratch artefact:** a first render run wrote two test PNGs to `C:\docs\screenshots\wp11.7d-0\`
   by a relative-path mistake (fixed in the script, `os.path.abspath`); deleting that folder
   was refused by the safety check, so it is still on the spike PC outside the repo and
   needs a manual delete.
