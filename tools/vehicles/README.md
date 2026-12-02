# Vehicle pipeline spike (WP11.8-0)

`build_vehicle.py` builds one textured vehicle GLB from a design sheet, headless, inside
Blender. `render_vehicle.py` makes the review renders and the silhouette sheet. Findings:
`docs/pipeline/vehicles.md`.

The spike is one tank, `meridian_heavy_tank`: `sheets/meridian_heavy_tank.json` is its design
sheet (role, size, weapon and footprint of `assets/config/unit_defs.ron` kind 20, the rounded
Meridian shape language of `docs/art-style.md`, the palette, the camouflage and the team
bands). The result is `assets/source/vehicles/meridian_heavy_tank.glb`; no role of
`unit_defs.ron` points at it, only the dev look entry `sf_game --vehicle-trial` does.

The shared pieces (GLB packer and reader, PNG writer, rasteriser, mesh builders, atlas and noise,
the texture register and the sheet validator) are in `tools/blender_kit/` since WP11.8a.

Blender is a **tool, not shipped** (GPL): the repository holds the scripts, the sheet and the
exported model. Blender is only the Python host: it brings numpy, `mathutils` (the BVH tree for
the occlusion rays) and an image loader for the photographs. The mesh, the texture, the PNG and
the GLB are written by the scripts' own code, so two runs give the same bytes.

## Files

| File | What |
|---|---|
| `build_vehicle.py` | the entry point: sheet to GLB (`--from-glb` is option a2, below); checks the sheet against `sheet_schema.json` first |
| `vk_design.py` | the tank from the sheet, per level of detail |
| `vk_compose.py` | the vehicle paint: camouflage, wear, rust, dirt, tread, team bands |
| `vk_glb.py` | the vehicle node tree (`hull` -> `turret` -> `barrel`) of the GLB writer |
| `vk_v5.py` | option a2: the unchanged set v5 tank with the same texture step |
| `render_vehicle.py` | Cycles renders, game-zoom picture, silhouette sheet |
| `sheet_schema.json` | the schema of a design sheet (format: `tools/blender_kit/README.md`) |
| `sheets/meridian_heavy_tank.json` | the design sheet |

## Pinned versions

| What | Version |
|---|---|
| Blender | 4.2.23 LTS (`blender --version`: "Blender 4.2.23 LTS, build date 2026-07-21", hash d0cbe84903e8), portable zip from https://download.blender.org/release/Blender4.2/. No add-on is needed. |
| numpy | the one inside that Blender (1.24.3, Python 3.11.7) |
| Textures (CC0) | the three files of the sheet's `textures.sources` (register ids), pinned by SHA-256 in `tools/blender_kit/textures.json`; the script refuses a file with another hash |

## The textures

Download the three images into a folder **outside the repository**, for example
`C:\Users\<you>\tools\vehicles\dl\` (treat them as untrusted data; the script only reads them as
images). The folder layout is the `file` field of the register entry (`tools/blender_kit/textures.json`):

| Source | Folder and file | URL |
|---|---|---|
| Poly Haven, Rusty Metal 02, Rob Tuytel, CC0 | `ph_rusty_metal_02/rusty_metal_02_diff_1k.jpg` | https://dl.polyhaven.org/file/ph-assets/Textures/jpg/1k/rusty_metal_02/rusty_metal_02_diff_1k.jpg |
| ambientCG, Rust 004, CC0 | `acg_Rust004/x/Rust004_1K-JPG_Color.jpg` (from `Rust004_1K-JPG.zip`) | https://ambientcg.com/get?file=Rust004_1K-JPG.zip |
| ambientCG, Ground 103, CC0 | `acg_Ground103/x/Ground103_1K-JPG_Color.jpg` (from `Ground103_1K-JPG.zip`) | https://ambientcg.com/get?file=Ground103_1K-JPG.zip |

Licences, read on 01-12-2026: Poly Haven https://polyhaven.com/license ("all licensed as CC0");
ambientCG https://docs.ambientcg.com/license/ ("Creative Commons CC0 1.0 Universal"). Only the
finished atlas, which holds details taken from these images, is committed (inside the GLB).

## Run

```
blender -b --factory-startup -P tools/vehicles/build_vehicle.py -- \
    tools/vehicles/sheets/meridian_heavy_tank.json \
    --out assets/source/vehicles/meridian_heavy_tank.glb \
    --textures <folder of the downloads> [--side 512|1024] [--png-out atlas.png] [--info-out stats.json]
```

About 13 s on the spike PC (see the findings page for the split). Check it:

```
cargo run -p sf_asset_check -- assets/source/vehicles/meridian_heavy_tank.glb
```

Option a2, the set v5 geometry with the same texture step (written to a folder of your own; the
checker wants the file name `<faction>_<role>.glb`):

```
blender -b --factory-startup -P tools/vehicles/build_vehicle.py -- \
    tools/vehicles/sheets/meridian_heavy_tank.json --from-glb assets/set_v5/meridian_heavy_tank.glb \
    --out <folder>/meridian_heavy_tank.glb --textures <folder of the downloads>
```

Renders and the silhouette sheet (any number of `--model name=file`; the first of each pair
below is the label in the file names):

```
blender -b --factory-startup -P tools/vehicles/render_vehicle.py -- --out-dir <folder> \
    --model v5=assets/set_v5/meridian_heavy_tank.glb \
    --model a2=<folder>/meridian_heavy_tank.glb \
    --model new=assets/source/vehicles/meridian_heavy_tank.glb
```

Never run on the home server; Blender and the downloads live on the dev PC only.

## What the sheet decides

Everything that shapes or paints the model is in the sheet (checked by `sheet_schema.json`: no unknown key, no missing field): the hull and turret stations, the
track, wheel, skirt and fender numbers, the barrel, the anchors, the three levels (segments and
which details stay), the palette, the camouflage (a fixed seed), wear, rust, dirt and occlusion
numbers, the texture side and the team bands. The scripts hold no art number.
