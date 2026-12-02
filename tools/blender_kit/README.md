# Blender kit (WP11.8a)

The pieces the Blender-hosted tools share: `tools/vehicles` (WP11.8-0), `tools/makehuman`
(WP11.7d-0) and `tools/terrain` (WP11.10-0) each had their own copy of the GLB writer, PNG writer,
raster and paint helpers; they live here once. Buildings (WP11.9) and decor (WP11.10d) will use the
kit from the start. Short overview: `docs/pipeline/blender_kit.md`.

Blender is a **tool, not shipped** (GPL), as in the three tools. Blender is only the Python host
(numpy, `mathutils`, an image decoder); the kit's code writes every byte of the models and images
itself, so two runs give the same bytes. Never run on the home server.

## Modules

| File | What | Needs |
|---|---|---|
| `bk_png.py` | `png_bytes(px)`: 8-bit RGB or RGBA PNG, filter 0, zlib level 9, colour under alpha 0 kept | numpy |
| `bk_glb.py` | `Blob` (buffer builder), `dedupe`, `pack_glb` (the container), `read_glb`, `accessor_array`, `level_meshes` | numpy |
| `bk_raster.py` | UV-space triangle rasteriser (atlas), orthographic z-buffer pictures, box downscale | numpy |
| `bk_mesh.py` | numpy mesh builders: lofts, rounded boxes, prisms, cylinders; named pieces (`group`), zones | numpy |
| `bk_paint.py` | atlas packer, normals, noise (`vnoise`, `fbm`), CC0 photo sampling (`Photo`), surface samples, ambient occlusion by ray casting, `dilate` | numpy, `mathutils` (in Blender) |
| `bk_register.py` | the texture register: load, validate, check a downloaded file against its hash | standard library |
| `bk_sheet.py` | the design-sheet validator | standard library |
| `textures.json` | the texture register | |
| `tests/` | Python tests of the register, the validator, the PNG and GLB writers | see below |

What stays in a tool: the node tree of its model kind (`tools/vehicles/vk_glb.py` writes
`hull` -> `turret` -> `barrel`), its design (`vk_design.py`), and the colour logic
(`vk_compose.py`: camouflage, wear, rust, dirt, team bands). Those are the parts that differ per
model kind.

A tool puts the kit on its path with
`sys.path.insert(0, os.path.join(HERE, "..", "blender_kit"))` and imports `bk_*`.

## Design-sheet format

A design sheet is a JSON file under `tools/<kind>/sheets/`, one per model. It holds every number
that shapes or paints the model (metres, front +X, +Y up, +Z right, ground Y = 0); the script holds
none. The shape of a sheet is a schema in JSON, one per model kind
(`tools/vehicles/sheet_schema.json`). `bk_sheet.validate_sheet(sheet, schema, register)` refuses a
sheet with an unknown key, a missing field, a value of the wrong type or outside its range, or a
texture id that is not in the register, and lists every problem. `build_vehicle.py` runs it before
it builds.

Schema language, one spec per value (also in the docstring of `bk_sheet.py`):

| Spec | Meaning |
|---|---|
| `"num"`, `"int"`, `"str"`, `"bool"`, `"texture_id"` | shorthand for `{"type": ...}` |
| `{"type": "num" or "int", "min": a, "max": b}` | a number (a boolean is not one); `int` wants an integer |
| `{"type": "enum", "values": [...]}` | one of the listed values |
| `{"type": "texture_id"}` | a string; with a register, one of its ids |
| `{"type": "list", "of": spec, "len": n, "min": n}` | a list; `len` exact length, `min` minimum |
| `{"type": "obj", "fields": {name: spec}, "optional": [names], "variants": {...}}` | an object; every field not in `optional` is required; a key not in `fields` is refused |

A key that starts with `_` is a comment: allowed in any object, it must hold a string.
`variants` is `{"on": field, "cases": {value: {"required": [names]}}}`: for the value the sheet
has in `field`, the listed fields (otherwise optional) are required, and an optional field that
belongs to another case only is refused. The vehicle sheet uses it for `team_bands`
(`ellipse_ring` needs `cx cz rx rz width`, `box` needs `x z`).

The vehicle sheet, top level: `id`, `faction`, `role`, `from_unit_defs` (what `unit_defs.ron` says:
the sheet is written from function), `footprint_m`, `lod` (three levels: segments, details,
budget), `hull`, `turret`, `barrel`, `anchors`, `paint` (palette, camouflage, wear, rust, dirt,
occlusion, seed), `textures` (side, `sources`: `key` + register `id`), `team_bands`. The schema file
is the full list; the example is `tools/vehicles/sheets/meridian_heavy_tank.json`.

## Texture register

`textures.json` lists every third-party file the Blender tools download: `id`, `kind` (`texture` or
`asset_pack`), `site`, `url` (the download), `page`, `author` (or "not named"), `licence`,
`licence_page`, `checked` (the date the licence was read), `sha256`, `file` (path below the tool's
download folder), `used_by` (tool folders), `note`. The validator (`bk_register.validate_register`)
refuses unknown keys, missing fields, duplicate ids, a malformed hash and a non-https URL.

A tool names an input by id; `bk_register.resolve(register, id, folder, tool=...)` returns the file
path or stops with the URL to download from, and refuses a file whose SHA-256 differs. `vehicles`
reads its three photographs this way. `terrain` still keeps its four hashes in `build_tiles.py`
(WP11.10a, in progress at the same time, moves it over); `tests/test_register.py` fails if those
hashes and the register differ. `makehuman` reads an unpacked folder and does not check the two
zips; they are listed for the licence and the hash. `assets/LICENSES.md` stays the list of shipped
files.

To add an input: download it outside the repository, read its licence on the site, add the entry
(hash from `sha256sum`), add the line to `assets/LICENSES.md` when something derived from it ships.

## Tests

```
python -I -m unittest discover -s tools/blender_kit/tests
```

Python 3 with numpy (CI pins numpy 1.24.3, the version Blender 4.2.23 bundles; the register and sheet tests use the standard library only). CI runs it on
both systems. They pin: the register entry by entry (ids and hashes as literals), the refusals of
both validators, the PNG writer against the plain writer the three tools used before (byte for byte,
RGB and RGBA), colour kept under alpha 0, the GLB container layout.

## Outputs did not move

The extraction changed no committed output: `assets/source/vehicles/meridian_heavy_tank.glb`,
`assets/source/makehuman/meridian_rifleman.glb`, `assets/terrain/grass.png` and `road.png` were
rebuilt from the kit and have the same SHA-256 as before; see `docs/pipeline/blender_kit.md`.
