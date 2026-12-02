# Blender kit (WP11.8a, 02-12-2026)

One place for what the Blender-hosted tools share. Details and the format of the sheets and the
register: `tools/blender_kit/README.md`.

## What moved

| Before | Now |
|---|---|
| `tools/vehicles/vk_glb.py` (writer, reader) | `tools/blender_kit/bk_glb.py` (buffer builder, packer, reader); the vehicle node tree stays in `tools/vehicles/vk_glb.py` |
| `tools/vehicles/vk_raster.py` (rasteriser + PNG) | `bk_raster.py` + `bk_png.py` |
| `tools/vehicles/vk_kit.py` | `bk_mesh.py` |
| `tools/vehicles/vk_paint.py` | `bk_paint.py` (atlas, noise, photos, surface, occlusion); the vehicle colour logic is `tools/vehicles/vk_compose.py` |
| three PNG writers (`vk_raster.py`, `build_soldier.py`, `build_tiles.py`) | `bk_png.png_bytes` |
| texture hashes in the sheet and in `build_tiles.py` | `tools/blender_kit/textures.json` (vehicles read it; terrain keeps a copy until WP11.10a, a test compares them) |

New: the design-sheet validator (`bk_sheet.py`, schema `tools/vehicles/sheet_schema.json`), the
texture register, Python tests (`tools/blender_kit/tests`, run in CI), and in `sf_asset_check` the
rule `team-mask-top`.

## Committed outputs did not move

Each script was run before the change (on `origin/main` 60e67473) and after, on the same PC, with
Blender 4.2.23 and the pinned inputs, and the SHA-256 compared:

| Output | Before | After |
|---|---|---|
| `assets/source/vehicles/meridian_heavy_tank.glb` | `d26f21337655bba294713026236a1c05077eb82444ffe397af7c784cd389e516` | same |
| `assets/source/makehuman/meridian_rifleman.glb` | `138573bfa2f83d16dbfc71b86a671a08dda82396f1c0bfca38f292a2bbb661f5` | same |
| `assets/terrain/grass.png` | `6b58c9a90326894f2108b337692fab91134b6c0ee76c9d86b995fd0a2a0172f1` | same |
| `assets/terrain/road.png` | `3d245e8021a5a33739c0ab22f0e95ed2e4a49447dfd39c27f9b11f43c3067b87` | same |

The existing hash pins (`tools/sf_asset_check/tests/vehicle_spike.rs` for the tank,
`crates/sf_render/tests/terrain_photo.rs` for the tiles) were not changed. The soldier had no pin;
`vehicle_spike.rs` has one now (`the_makehuman_soldier_is_pinned_by_hash`). Also checked, not committed: the option a2 build
(`--from-glb`) still runs and gives the numbers of the findings page (18.66 texels/m, 8.7 % mask),
and `render_vehicle.py` gives byte-identical `new_silhouette.png` and `new_game_zoom.png` as
committed under `docs/screenshots/wp11.8-0/renders/`.

## The mask seen from above (`sf_asset_check`, rule `team-mask-top`)

A model whose player colour is only a mask has no `team` triangles, so the top-down share of the
`team` material cannot see it; the texel share (`team-mask`) says how much of the image is mask, not
whether it faces the game camera. The checker now rasterises LOD0, LOD1 and LOD2 from above (the same
rasteriser as the `team` material: 512 px along the longer side, highest triangle per pixel) and, for
each pixel, reads the texel of the topmost triangle at its interpolated UV (nearest texel, UV wrapped);
a pixel is team when that texel has alpha below 128, the engine's own test.

* New fact `mask_top_share`, per LOD, for every model that carries a mask.
* New warning `team-mask-top` when the share is outside **5 to 40 %** or nothing is seen from above.
  Only for a model **without team triangles in LOD0** (a model with a `team` material some part uses
  is judged by `team-share`; its mask share is reported only; an unused `team` material does not
  hide a mask). The band is a start value: the 5 % floor was set from the two spikes (10.6 % and
  13.5 %), while the `team` material band is 20-40 %; 40 % is that band's top. Not final; revisit it
  when the vehicle set comes (WP11.8d).
* Measured (LOD0 / LOD1 / LOD2): the MakeHuman soldier 10.6 / 12.3 / 12.1 %, the spike tank
  13.5 / 14.0 / 17.2 %. Both inside the band, no finding: **no result of any model changed**.
  Only these two files in `assets/` carry a mask (set v3, v4, v5 use the `team` material); the
  committed test `source_assets.rs` runs the checker over every `.glb` of set v3, v4, v5 and
  `assets/source/` and asserts no `team-mask-top` finding and that only these two carry a mask.
  The soldier and tank shares are pinned in ranges (`source_assets.rs`, `vehicle_spike.rs`).
* A part without UVs or texture is not team in the mask view (the loader refuses a part that mixes
  textured and untextured materials, so zero UVs occur only in untextured parts).
* Tests: `raster.rs` (the texel under each pixel, `v` down the image, a mask under a plain roof is
  not seen, UVs in another tile), `rules.rs` (`a_team_mask_that_is_not_seen_from_above_warns`: the
  same tank texture seen and then hidden by a plain slab; the in-band and out-of-band mask tests;
  the team-material model not warned; the band pinned).

## Not done

* `tools/terrain` still has its four input hashes in `build_tiles.py` (WP11.10a edits that file at
  the same time); the register lists them and a test compares the two.
* `tools/makehuman` does not verify the two downloaded zips (it reads an unpacked folder); they are
  in the register for the licence and the hash only.
* The Python tests run in CI on both systems but not on a second PC or Python version here.
* No normal map, buildings module or new model.
