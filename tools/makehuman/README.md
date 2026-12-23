# MakeHuman pipeline spike (WP11.7d-0)

`build_soldier.py` builds one MakeHuman male soldier with a rig inside Blender, headless, and
exports a GLB. `render_soldier.py` renders that GLB in an own Blender scene. Findings:
`docs/pipeline/makehuman.md`.

Blender and MPFB2 are **tools, not shipped**: the repo contains only the scripts and the
exported figure. Blender is GPL, MPFB2's code is GPLv3; neither's code is in the output. MPFB2
`LICENSE.md` section D: the output of MPFB2 carries no claim. The bundled MPFB2 data (base mesh,
targets, rig, weights) and the `makehuman_system_assets` pack are CC0 1.0.

Where those statements are, to check them yourself:

- MPFB2's licence file, at the pinned commit:
  https://github.com/makehumancommunity/mpfb2/blob/d9648f3257a0b9712281d466245f30d656250154/LICENSE.md
  (section C: the bundled data is CC0; section D: no claim on what the add-on produces).
- The asset pack's page, which offers the CC0 variant used here:
  https://static.makehumancommunity.org/assets/assetpacks/makehuman_system_assets.html
  The files used (`proxy741.proxy`, `young_caucasian_male.mhmat`) also say in their own header
  that they were released as CC0 in September 2020.

## Pinned versions

| What | Version | Source | SHA-256 |
|---|---|---|---|
| Blender | 4.2.23 LTS (`blender --version`: "Blender 4.2.23 LTS, build date 2026-07-21", hash d0cbe84903e8) | https://download.blender.org/release/Blender4.2/ (`blender-4.2.23-windows-x64.zip`) | `82e791475779a7342424a480bdde9a20b43710da9264c60346125aa16cd910cb` (zip) |
| MPFB2 | 2.0.18 (`blender_manifest.toml`), commit `d9648f3257a0b9712281d466245f30d656250154` | https://github.com/makehumancommunity/mpfb2/archive/d9648f3257a0b9712281d466245f30d656250154.zip | `a40865ba247e1a1887df44c7f9f1dfa33c511275581997292d480a71d9144822` (zip, 46,058,857 bytes) |
| makehuman_system_assets (CC0 variant) | pack of 2024-04 files, as served 29-11-2026 | https://files.makehumancommunity.org/asset_packs/makehuman_system_assets/makehuman_system_assets_cc0.zip | `b542127a8e25547c7c29c19f2d1d2adb9a664c80396ecd694095dbc8028a0107` (zip, 280,737,770 bytes) |

The tag `v2.0.18` points at commit `d0a32e5...`, not at the pinned commit; the pinned commit
(manifest version also 2.0.18) is what was run. The GitHub release has no add-on zip, so the
extension zip is built from the source tree (below).

## Install (Windows and Linux)

Everything lives outside the repo, in a folder of your choice (`$MH` below; on the spike PC
`C:\Users\<you>\tools\makehuman`). Treat the downloads as untrusted data: unzip them, never run
anything from them except installing the add-on into Blender.

1. Unpack Blender 4.2.23 (portable zip on Windows, `blender-4.2.23-linux-x64.tar.xz` on Linux).
2. Download the three zips of the table into `$MH/dl/` and check the SHA-256 values.
3. Unpack the MPFB2 zip into `$MH/dl/x/` and the assets zip into `$MH/dl/assets_x/`
   (the latter gives `skins/`, `proxymeshes/`, `clothes/` ... directly in that folder).
4. Make the add-on zip from the MPFB2 `src/mpfb` folder (its contents, with
   `blender_manifest.toml` at the zip root), for example:

   ```
   python -I -c "import zipfile,os,sys; s,o=sys.argv[1:3]; z=zipfile.ZipFile(o,'w',zipfile.ZIP_DEFLATED); [z.write(os.path.join(r,f), os.path.relpath(os.path.join(r,f),s).replace(os.sep,'/')) for r,d,fs in os.walk(s) for f in sorted(fs) if '__pycache__' not in r]" dl/x/mpfb2-d9648f3257a0b9712281d466245f30d656250154/src/mpfb dl/mpfb-2.0.18-ext.zip
   ```
5. Install it into a private Blender config folder, so your own Blender settings stay
   untouched. `BLENDER_USER_RESOURCES` points Blender's config, scripts and extensions at
   `$MH/blender_user` for this command and for every later run:

   Windows (PowerShell):
   ```
   $env:BLENDER_USER_RESOURCES = "$MH\blender_user"
   & "<blender dir>\blender.exe" -b --factory-startup --command extension install-file -r user_default --enable "$MH\dl\mpfb-2.0.18-ext.zip"
   ```
   Linux:
   ```
   export BLENDER_USER_RESOURCES="$MH/blender_user"
   <blender dir>/blender -b --factory-startup --command extension install-file -r user_default --enable "$MH/dl/mpfb-2.0.18-ext.zip"
   ```

`--factory-startup` ignores saved preferences, so the script enables the extension itself
(`bl_ext.user_default.mpfb`) and points MPFB2 at the assets folder (its `mpfb_second_root`
preference) at run time. Nothing is written to the repo or to your normal Blender folders
(MPFB2 writes its own config and logs below `$MH/blender_user`).

## Run

From the repo root, with `BLENDER_USER_RESOURCES` set as above:

```
blender -b --factory-startup --python tools/makehuman/build_soldier.py -- \
    --out assets/source/makehuman/meridian_rifleman.glb --assets "$MH/dl/assets_x"
blender -b --factory-startup --python tools/makehuman/render_soldier.py -- \
    --glb assets/source/makehuman/meridian_rifleman.glb \
    --front docs/screenshots/wp11.7d-0/soldier_front.png \
    --zoom docs/screenshots/wp11.7d-0/soldier_game_zoom.png
```

`build_soldier.py` options: `--out` (required), `--assets` (or env `MH_SYSTEM_ASSETS`), `--seed`
(unused by the fixed build, accepted for later variants), `--proxy` (default `proxy741.proxy`,
1460 triangles). The output file name is the model id: the roots are `<name>_LOD0..2`, and
`sf_asset_check` wants `<faction>_<role>.glb`. The body parameters, rig, skin, texture size,
uniform colour, team bones and the triangle budget per level (1500/250/60, the infantry budget
of `sf_asset_check` when the script was written; LOD1 is 320 since WP11.13a) are constants at the top of the script.

Check the result with `python -I tools/makehuman/check_glb.py <glb>` (counts, weights, LOD0
budget) and `cargo run -p sf_asset_check -- <glb>` (the game's model rules).

## Reproducibility

Run twice with the same inputs, the two GLBs are byte-identical (same machine, Blender 4.2.23,
MPFB2 d9648f3, assets pack above; measured 01-12-2026). SHA-256 of
`assets/source/makehuman/meridian_rifleman.glb`:

`138573bfa2f83d16dbfc71b86a671a08dda82396f1c0bfca38f292a2bbb661f5` (305,044 bytes). Another
machine or Blender build may differ (the glTF exporter is part of the output; the texture is
written by the kit's PNG writer, `tools/blender_kit/bk_png.py`, with Python's zlib; the soldier is pinned by `tools/sf_asset_check/tests/vehicle_spike.rs`); the measurement is in
`docs/pipeline/makehuman.md`.
