# Engine upgrades 11.11h to 11.11o: build plan (17-12-2026)

From `onderzoeker` (read-only; no repo file edited). Base read: `origin/wp/11.11g-foliage` at d0a55b0b (PR #238),
generator read on `origin/wp/11.12j2-tanks-rest` (PR #237). **Every GPU cost below is an estimate**: I ran nothing on
the GTX 1650. **[unverified]** marks claims I did not check in code.

## 0. What the stack looks like today (checked)

- Frame order (`crates/sf_render/src/renderer.rs` `draw`, ~line 2386): sun shadow pass -> scene pass (terrain, cell
  overlay, decals, contact blobs, static meshes, rigid units, skinned units, cutout foliage, effects) into an MSAA 1/4
  `Rgba16Float` target that resolves to the HDR texture -> smoke pass on the resolved HDR (reads scene depth with
  `textureLoad`, multisampled type swapped in by a token) -> `post.wgsl` (clamp to 0..1, 33^3 LUT, vignette, grain) ->
  icons. GPU timer stamps: shadow, scene, post (`gpu_timer.rs` `PassTimes`).
- Depth is `Depth32Float`, stored only when smoke is drawn.
- `Globals` (view_proj, light, ambient x2, team, shadow_view_proj, shadow, wind x3) is **copied by hand** into
  scene/terrain/decal/smoke/effect/shadow shaders, and `sun_visibility` into scene, terrain and more ("keep in step").
  There is **no camera position** in it.
- Materials: group 1 = one `Rgba8UnormSrgb` base colour (alpha = team mask, or coverage for cutout) + one sampler
  (Repeat, trilinear, aniso 16). `glb.rs:45` says normal/occlusion/metal-rough/emissive slots are ignored. Mips are a
  plain linear-light box filter on the CPU (`texture.rs`), alpha averaged.
- Parts: `MAX_PARTS = 4`, joints only for nodes named `turret` (yaw) and `barrel` (pitch + recoil slide), `model.rs:60-180`,
  `glb.rs:376,882`. **Barrel recoil already exists** (WP11.8b: `vehicle_look.ron` `recoil`, `Instancer::set_recoils`).
- **Team muting already exists in the shader** (WP11.11b: `mute_team` in `scene.wgsl`, `team_saturation` / `team_value`
  per preset in `light_look.ron`).
- Sun shadow: one 2048 map fitted to the camera's ground footprint, texel snapped, 3x3 PCF (`sun_shadow.rs`).
- Terrain: cell index texture (layer + flat/liquid bits), 4-cell border blend with wobble, generated tiles or photo tiles
  with a 3-step repeat fix, shore line, fog of war (`terrain.wgsl`). Water is a flat `Ripples` pattern.
- Generator: running gear (`v6/kit/running_gear.rs`: road wheel, sprocket, idler, return roller, `track_run`,
  `track_shoes`) is **merged into the hull mesh**; no wheel nodes, no gear data. Shoes are real geometry. The painter
  writes one base-colour PNG per model (`paint/out.rs`).
- Measured baseline, GTX 1650, 1080p, MSAA 4, shadows on, `--bench --fight --frames 1800` (docs/rules/smoke_look.md,
  decal_look.md): scene pass mean 0.77 ms / p99 1.5 ms, **GPU p99 about 2.0 ms, frame p99 about 6 ms (CPU-bound)**.
- Config convention: `sf_data/src/<name>_look.rs` with `deny_unknown_fields`, a `parse` that range-checks every field,
  an embedded default, and tests that pin the shipped values; rules table with test names in `docs/rules/<name>_look.md`.

## 1. Rules for all eight packages

1. **Off = the old picture, bit for bit.** Each feature has `enabled` in its RON and a CLI switch for the bench
   (`--ao off`, as `--smoke` and `--msaa` do). Existing goldens stay untouched; new goldens are added beside them. A
   golden may move only with a pixel-diff proof in the PR body.
2. **One module per pass, a narrow hook in `renderer.rs`** (as `PostPass` in `grade_gpu.rs`): `ao.rs`, `bloom.rs`,
   `haze.rs`, `gear.rs`. `renderer.rs` is 155 kB and every package touches it; keep each diff there small.
3. **Each new pass gets its own GPU timer stamp** in `gpu_timer.rs` and a line in the bench report.
4. **Shader formulas have a CPU mirror** that a GPU test compares with the picture (as `foliage::sway_offset`,
   `grade::vignette`).
5. **Bench proof per package**: two runs each of on and off, `--bench --fight --frames 1800`, 1080p fullscreen, MSAA 4,
   mains power, table in `docs/rules/<name>_look.md`. Cap per package = 1.5 x the estimate below; over the cap the
   package ships a cheaper default.
6. `sf_sim` is not touched by any package. All new state is presentation state in `sf_render` / `sf_game`.
7. `Globals` grows in 11.11h (eye), 11.11m (cascades) and 11.11n (time). Every copy changes each time; that alone makes
   the lane serial.

## 2. Order, size, cost

| # | WP | Size | Est. GPU ms (typical / worst) | Builder note |
|---|---|---|---|---|
| 1 | 11.11h normal + rough/metal, PBR-lite | M (engine) + M (painter, parallel) | 0.2 / 0.4 | two builders, disjoint files |
| 2 | 11.11o part animation | M + content S | 0.0 / 0.05 | owner's latest ask, no look risk |
| 3 | 11.11i SSAO | M | 0.9 / 1.2 | adds the composite pass |
| 4 | 11.11k haze | S | 0.1 / 0.25 | rides on the composite pass |
| 5 | 11.11l bloom | M | 0.25 / 0.4 | |
| 6 | 11.11m cascaded shadows | L (hardest) | 0.3 / 0.6 | measure first, see gate |
| 7 | 11.11j terrain, three PRs j1/j2/j3 | L (M + M + M) | 0.9 / 1.6 | needs content first |
| 8 | 11.11n small, two PRs n1/n2 | S + M | 0.05 / 0.2 | n1 can run any time |

Sum: about **2.7 ms typical, 4.7 ms worst** on top of 2.0 ms, so GPU p99 about 5 to 7 ms. Proposed hard cap for the
whole lane: **GPU p99 <= 8 ms and frame p99 <= 12 ms** in the fight bench. The real unknown is not these passes but the
vertex load of v6 models (4,000-triangle tanks) at 1,000 and 5,000 units through shadow cascades; gate G2 of the art
plan (that bench) is still owed.

Why this order: h first because it adds `eye` and the BRDF function that j (mud) and n2 (water) reuse. o second: it only
touches vertex stages, and it must fix the instance matrix rule before m touches the shadow casters. i before k so haze
shares the composite pass. m before j so the tuft and splat shaders are written once against the final shadow lookup.
n2 last because it edits the same `terrain.wgsl` as j.

**Parallel without shared files** (second builder slot): the painter half of h (`tools/sf_model_gen/src/paint/*`,
`model_paint.ron`); n1 coverage mips (`texture.rs`, `material_gpu.rs` key only) beside i, k or l; all generator
content (section 11). No two engine packages can run side by side: each edits `renderer.rs` and the shaders.

## 3. 11.11h Normal and roughness/metal maps, PBR-lite

**Scope.** A second texture per painted model, tangent-space normal + roughness + metal; sun specular and a cheap sky
specular on meshes. Terrain is not in this package (j does it).

**Technique.**
- **One packed image**: R,G = tangent-space normal x,y (z rebuilt), B = roughness, A = metal, `Rgba8Unorm` (linear), same
  side as the base colour. One extra sample, one extra bind. Referenced from the glTF as `normalTexture` with
  `extras: {"sf_packed": "nx,ny,rough,metal"}` on the material. This is not plain glTF (Blender would read B as normal
  z); the alternative, two standard images, costs a third texture per model on a 4 GB card. Recommend packed.
- **No tangents in the vertex buffer**: build the cotangent frame per pixel from screen derivatives of world position
  and UV (Mikkelsen 2010, "Bump Mapping Unparametrized Surfaces on the GPU"; Schueler, "Normal Mapping Without
  Precomputed Tangents", ShaderX5 2006 and 2013 follow-up). Why: no vertex attribute slot (only 16 exist and o needs two),
  no generator change for tangents, and it stays right for skinned soldiers, swaying leaves and the spinning wheels of o.
- **Shading**: Lambert x (1 - metal) + Cook-Torrance GGX for the sun (Walter et al. 2007; Schlick Fresnel; Smith
  height-correlated visibility approximation, Karis 2013 "Real Shading in Unreal Engine 4"; Burley 2012). F0 =
  mix(0.04, albedo, metal). Ambient specular without a cubemap: hemisphere colour at the reflected direction times an
  analytic environment BRDF (Karis 2014 mobile approximation). Sun specular is multiplied by `sun_visibility`.
- **Specular aliasing**: the CPU mip builder renormalises normals and raises roughness by the lost length (Toksvig
  2005, "Mipmapping Normal Maps"); in the shader a roughness floor from the normal's screen derivatives (Tokuyoshi and
  Kaplanyan 2019, "Improved Geometric Specular Antialiasing").
- **Painter**: each role already has paint layers; add a height value per texel (rivet up, weld bead up, panel seam and
  track link gap down, cast texture noise) and per-role roughness and metal. Normal = finite difference of height inside
  the chart, scaled by texels per metre. Bare steel and worn edges: metal 1, low roughness; paint: metal 0, 0.55 to 0.8;
  rubber 0.9; canvas 1.0. No sun direction baked (owner decision 15-12).

**Files.** Engine: `assets/shaders/scene.wgsl` (fs_main, cutout_colour, new `surface_brdf`), `sf_render/src/glb.rs`
(read `normal_texture`), `texture.rs` (`DetailTexture`, Toksvig mips), `material_gpu.rs` (group 1 gets binding 2 =
detail texture and binding 3 = a small material uniform `has_detail`), `scene.rs` (`Lighting` -> `Globals.eye`,
`Globals.surface`), `renderer.rs` (layouts), every shader with a `Globals` copy, new `sf_data/src/surface_look.rs`,
`assets/config/surface_look.ron`, `docs/rules/surface_look.md`, tests `tests/surface_gpu.rs`. Painter:
`tools/sf_model_gen/src/paint/{layers,out,config,mod}.rs`, `assets/config/model_paint.ron`,
`docs/pipeline/rust_painter.md`, `tests/paint.rs`.

**Cost.** One sample and about 40 ALU on mesh pixels only (10 to 25 % of the screen): 0.2 ms, 0.4 ms worst when
buildings fill the view. VRAM: doubles model textures (about +150 MB at the earlier 100-atlas estimate [unverified]);
print `texture_stats` before and after.

**RON `surface_look.ron`.** `enabled` bool; `normal_strength` 0..2 (1.0); `specular` 0..2 (1.0); `ambient_specular`
0..1 (0.5); `min_roughness` 0.05..1 (0.25); `specular_aa` 0..1 (0.5); `default_roughness` 0.3..1 (0.8). In
`model_paint.ron`: per role `roughness` 0..1, `metal` 0..1, `height_mm` -5..5, plus `edge_wear_metal` 0..1.

**Interactions.** A mesh without a detail texture (`has_detail = 0`) takes the old Lambert line through a `select`, so
all goldens hold. MSAA: shading is per pixel, fine. Team mask texels: keep `player * shade` as albedo, roughness and
metal from the map. Skinned: works (derivative frame). Cutout: flip the frame with the face. Shadow pass: untouched.
Smoke, decals: only the `Globals` copy.

**Done when.** Goldens `surface_msaa1_256.png`, `surface_msaa4_256.png` (a painted test plate with a raised rivet row
under a low sun); test "the rivet is brighter on the sun side" (pins the green-channel sign); "a mirror-flat metal
plate has its highlight at the mirror pixel" against the CPU mirror `surface::specular`; "a mesh without the map is the
old picture bit for bit"; Toksvig test (a noisy normal's mip is rougher). Mutations: flip G, drop `(1 - metal)`, drop
the shadow factor on specular, remove the roughness floor (the shimmer test, variance of a far plate over 8 sub-pixel
camera offsets, must fail). Bench table. Screenshots: heavy tank at zoom 0.12 and 0.30, day and dusk, on/off.

**Risks.** Sparkle at far zoom (mitigated by Toksvig + floor; if not enough, fade specular out by projected size).
Derivative frames show facets on very large flat triangles with stretched UVs. Chart seams in the painter's finite
difference (clamp to the chart). Dusk sun is 1.9: highlights clip in the LUT; cap `specular`.

**Depends on** #238. **Follow-up content**: repaint all v6 vehicles (#237, 11.12k), props (#234) and structures with
the detail image; until then they render as today.

## 4. 11.11o Vehicle part animation

**Scope.** Road wheels, sprockets, idlers and return rollers spin by distance driven, per side; track shoes move; the
track band texture scrolls; the harvester scoop roller spins while harvesting. Gun recoil: **already built** (WP11.8b);
this package only proves it on the v6 models.

**Technique: all in the vertex shader, no new parts.** The part mechanism (4 parts, one mesh and draw call each)
cannot carry 14 wheels. Instead:
- **Per-vertex gear data**, six floats on gear meshes only (vertex buffer 3, locations 13 and 14, the slot foliage uses
  on its own meshes): `a.xy` (axle centre, or slide direction), `rate` (1/radius, or UV per metre), `wrap_m` (0 = none),
  `kind` (0 none, 1 spin, 2 slide, 3 uv scroll), `channel` (0 left, 1 right, 2 aux).
- **Per-instance phases** in the spare bottom row of the instance matrix: `model0.w` = left metres, `model1.w` = right
  metres, `model2.w` = aux metres. **Every vertex entry point (`vs_main`, `vs_skinned`, `vs_cutout`, the shadow casters)
  must rebuild the matrix with a bottom row of (0,0,0,1)** through one helper; with zeros that is the same bits as
  today, so no golden moves. Without this the shadow pass would draw gear meshes with a broken matrix.
- Spin: rotate position and normal about the local Z axle by `phase * rate`. Shoes on the straight runs: slide along
  `a.xy` by `phase mod wrap_m` (shoes are identical and evenly spaced, so the snap back after one pitch is invisible);
  shoes on the arcs round sprocket and idler: spin with `wrap_m` = pitch. Band: `uv.x += phase * rate`.
- **Phases** are presentation state in `sf_game` (like the recoil list): per unit, from `Motion::moved_metres` signed
  along the facing, plus the facing change times half the track gauge with opposite signs (pivot turns counter-rotate).
  Stored for the previous and the current tick and interpolated with `alpha`; wrapped at 4,096 m; reset when the slot's
  generation changes; frozen in pause. Aux advances at `scoop_m_s` while the unit's order is harvesting.
- Gear only at LOD0 and LOD1 (`max_lod`); LOD2 meshes carry no gear data.

**Transport in the glb.** `TEXCOORD_1`, `TEXCOORD_2`, `TEXCOORD_3` (two floats each): read with the `gltf` crate's
`read_tex_coords(set)`, which needs no new feature (`sf_render/Cargo.toml:39` has only `names`, `utils`). A custom
`_GEAR` attribute would need the crate's `extras` feature [unverified how it names the semantic]. The loader must apply
the same `AxisConvention` to the centre and direction as to positions.

**Files.** `assets/shaders/scene.wgsl` (helper `instance_model`, new `vs_gear`), `sf_render/src/gear.rs` (+tests; CPU
mirror `gear::displace`), `glb.rs` (read the three sets into `MeshData.gear`), `mesh.rs`, `instancing.rs`
(`set_gear_phases`, writes the bottom row only for gear meshes), `sun_shadow.rs` (caster for gear meshes),
`renderer.rs` (gear pipeline, draw loop skip as for foliage), `sf_data/src/vehicle_look.rs` + `vehicle_look.ron`,
`sf_game` runner (phase book), `docs/rules/vehicle_look.md`, `tests/gear_gpu.rs`.

**Cost.** Vertex only: under 0.05 ms. CPU: two adds per moving unit.

**RON `vehicle_look.ron` `gear`.** `enabled`; `max_lod` 0..2 (1); `slip` 0.5..2 (1.0, visual wheel speed factor);
`default_gauge_share` 0.3..1 (0.8 of the model width); `scoop_m_s` 0..10 (3.0); `by_unit: {"heavy_tank": (gauge_m:
0.5..6)}`.

**Interactions.** Normal maps from h follow the wheels because the frame is derived per pixel. Sun shadow: gear casters
use the rigid stage (a spinning wheel casts the same shadow). Track decals (11.11e) are unchanged. Anchors and picking
do not read gear data. Phase 0 everywhere = old picture.

**Done when.** `gear_256.png` at fixed phases; "a marker texel on a wheel sits at the mirror's pixel after a quarter
turn"; "left and right counter-rotate in a pivot turn"; "reverse spins backwards"; "a shoe moved one pitch is the picture
of phase 0, bit for bit" (pins even spacing); "a non-gear mesh's instance has bottom row 0,0,0,1"; "a reused slot starts
at phase 0"; recoil test on the v6 heavy tank with its muzzle anchor. Mutations: swap channels, drop the sign, drop the
wrap, forget `instance_model` in the shadow caster (the shadow golden must fail). Bench: 1,000 tanks moving, on/off.
Clip or screenshot strip of a driving tank at zoom 0.12.

**Risks.** Shoes not evenly spaced in `track_shoes` (the bit-for-bit test catches it). The band's chart: a UV scroll
walks out of a packed chart, so **the band needs a full-width atlas row, tileable in U with a whole number of links**
(sampler is Repeat already); `paint/charts.rs` has only shelf packing today. Harvest state readable from the
presentation snapshot [unverified]. Sonnet may put the phases into the sim; the lint and the brief must forbid it.

**Depends on** #238 (h first to avoid a `glb.rs` / `scene.wgsl` rebase). **Follow-up content** (required, else nothing
moves): #237 tanks (`running_gear.rs`, `tracked.rs`: write gear sets for wheels, sprockets, idlers, rollers, shoes;
band strip chart; harvester scoop roller on channel aux), 11.12k wheeled and halftracks (wheels per side; no steering
angle), vessels none. #234 props: nothing.

## 5. 11.11i SSAO

**Scope.** Contact and crevice darkening from the depth buffer, fading out at far zoom.

**Technique.** Half-resolution (960x540) depth-only obscurance:
1. Downsample: sample 0 of the (multisampled) depth -> linear view depth, `R32Float`, half res.
2. AO: 8 taps in a spiral, world radius projected to pixels, normal rebuilt from depth neighbours, per-pixel rotation
   by interleaved gradient noise (McGuire et al. 2012, "Scalable Ambient Obscurance"; McGuire et al. 2011, "The Alchemy
   Screen-Space Ambient Obscurance Algorithm"; Jimenez 2014 for the noise). `R8Unorm`.
3. Depth-aware separable blur, two passes.
4. **Composite pass** (new, full res, on the resolved HDR, before smoke): bilateral upsample, blend `dst * src.a +
   src.rgb`. With AO alone `src = (0, ao)`. 11.11k adds haze to the same pass.
Why not a depth prepass with AO in the lighting: it draws all geometry twice; the vertex load is the lane's unknown.
The price: AO also dims sunlit pixels; `sun_relief` lifts AO where the pixel is bright. Zoom-aware by construction: AO
fades when the projected radius falls under `fade_px`, and the three passes are skipped past that zoom.

**Files.** New `sf_render/src/ao.rs` (+`ao/tests.rs`), `assets/shaders/ao.wgsl` (downsample, ao, blur), new
`assets/shaders/composite.wgsl`, `sf_render/src/composite.rs`, `renderer.rs` (depth `StoreOp::Store` when AO is on,
pass hook, resize, MSAA rebuild as smoke does), `gpu_timer.rs` (`ao_ms`), `sf_data/src/ao_look.rs`,
`assets/config/ao_look.ron`, `sf_game/src/args.rs` (`--ao`), `docs/rules/ao_look.md`, `tests/ao_gpu.rs`.

**Cost.** Downsample 0.1 + AO 0.35 + blur 0.2 + composite 0.25 = about 0.9 ms; 1.2 worst.

**RON `ao_look.ron`.** `enabled`; `radius_m` 0.1..3 (0.7); `strength` 0..2 (1.0); `bias_m` 0..0.2 (0.03); `samples`
one of 4, 8, 12, 16 (8); `max_radius_px` 8..128 (48); `fade_px: (from, to)` 0.5..16, from > to (4, 1.5);
`blur_sharpness` 0..64; `sun_relief` 0..1 (0.5); `half_res` bool.

**Interactions.** MSAA: reads sample 0, composite on the resolved target; edges get a half-res halo of at most one
pixel, which the bilateral upsample limits. Effects (glow) are drawn inside the scene pass and get dimmed where AO < 1:
known limit, eased by `sun_relief`. Smoke is drawn after, undimmed. Cutout leaves: a2c edges give noisy AO in crowns;
if ugly, a `foliage_strength`. Contact blobs: `blob_factor` (0.5) may drop further once AO is in; look decision. Fog of
war: AO multiplies the shroud, harmless. Icons and UI: after the grade, untouched.

**Done when.** "Flat ground alone has AO exactly 1 at pitch 45 and 80" (the main correctness test); "a box on the
ground darkens its foot and not the ground 3 m away"; "a pixel across a depth edge keeps AO 1" (halo); "past the fade
zoom the three passes are not recorded" (draw stats); off = old picture; goldens `ao_msaa1_256.png`, `ao_msaa4_256.png`
and an AO-only debug view. Mutations: remove the depth weight in the blur, remove the bias, wrong sample index, forget
the fade. Bench on/off. Screenshots: base at zoom 0.12, 0.30, 0.60, on/off.

**Risks.** Self-occlusion bands on slopes at 45 degrees (bias vs lost contact). Noise crawling under camera motion with 8
taps and no temporal filter (the grain hides some). Depth precision at far zoom. Rebuild on resize and MSAA change.

**Depends on** #238 only; placed after o.

## 6. 11.11k Zoom-aware distance haze

**Scope.** Atmospheric haze that gives depth at close zoom and does not wash out the far zoom.

**Technique.** Exponential distance fog with a height term, evaluated analytically (Wenzel 2006, "Real-Time Atmospheric
Effects in Games", SIGGRAPH course; Quilez 2010, "Better Fog"), **in the composite pass of 11.11i**: world position from
depth and the inverse view-projection, `src.rgb = haze * f`, `src.a = ao * (1 - f)`. Zoom-aware: distances are measured
in units of the camera's focus distance, so haze starts behind the focus point at every zoom, and `max` shrinks toward
far zoom. Colour per light preset, with a sun-side tint. Smoke and effects get the same function (they are drawn after
or do not write depth).
Why in the composite and not in each forward shader: six fragment paths and their goldens stay untouched, and in an RTS
everything sits within metres of the ground, so depth-based haze is near exact. Forward haze is the fallback if edge
fringes show under MSAA.

**Files.** `sf_render/src/haze.rs` (+tests, CPU mirror `haze::amount`), `composite.wgsl`, `composite.rs` (binds the fog
of war map), `smoke.wgsl`, `effect.wgsl`, `sf_data/src/haze_look.rs`, `assets/config/haze_look.ron`,
`assets/config/light_look.ron` + `sf_data` light preset (`haze: (colour, sun_tint)`), `docs/rules/haze_look.md`,
`tests/haze_gpu.rs`.

**Cost.** 0.1 ms on top of the composite; 0.25 ms if AO is off and the pass runs for haze alone.

**RON `haze_look.ron`.** `enabled`; `near` and `far` (zoom 0 and 1, interpolated): `start` 0.5..4 (focus distances),
`reach` 1..16, `max` 0..0.8; `height: (falloff_m 1..500, share 0..1)`; `sun_glow: (amount 0..1, power 1..32)`.
Per preset in `light_look.ron`: `haze.colour` 0..2 per channel, `haze.sun_tint` 0..2.

**Interactions.** **Fog of war: the shroud must keep its colour.** The composite samples the fog map at the rebuilt
world position and scales haze by "explored". Readability: the 11.11b readability harness (`terrain_readability.rs`)
gets a case "a unit at the top edge at default zoom keeps its team contrast". LUT: haze is added before the grade, so
presets grade it. Bloom (l) comes after, unaffected.

**Done when.** "The picture at the focus point is unchanged, bit for bit"; "haze grows monotonically up the screen at
pitch 45"; "the shroud is bit for bit the same with haze on"; "at zoom 1 the mean change is under `far.max`"; CPU mirror
equals the pixel within 1/255; golden `haze_256.png`. Mutations: drop the focus scaling, drop the explored factor, swap
near and far. Bench on/off. Screenshots at zoom 0.12, 0.30, 0.60, 1.0 for day, overcast, dusk.

**Risks.** Over-strong haze hurts readability (owner look gate). Sky/background pixels (depth 1.0) need a defined
amount. Smoke haze mismatch at the smoke/terrain border.

**Depends on** 11.11i (composite pass). If i slips, k can ship its own composite and i joins it.

## 7. 11.11l Bloom

**Scope.** Glow round muzzle flashes, fire, explosions and tracers; never round sunlit surfaces.

**Technique: emissive-buffer bloom, no threshold.** The dusk sun is 1.9, so a luminance threshold would make pale roofs
bloom. Instead the glow particles (blend alpha 0 in `effect.wgsl`) are drawn a second time into a quarter-res
`Rgba16Float` target with a manual depth test against the scene depth (`textureLoad`, as smoke does). Then a dual-filter
chain: 13-tap downsample with a Karis average on the first step, 4 levels, tent upsample (Jimenez 2014, "Next Generation
Post Processing in Call of Duty: Advanced Warfare"; Bjorge 2015, "Bandwidth-Efficient Rendering", dual Kawase).
`post.wgsl` adds `bloom * strength` to the scene colour before the clamp and the LUT, so the grade applies.
`Rg11b10Ufloat` is not renderable without a wgpu feature; use `Rgba16Float`.

**Files.** New `sf_render/src/bloom.rs` (+tests), `assets/shaders/bloom.wgsl`, `effect.wgsl` (second fragment entry
`fs_emissive`, depth binding with the `DEPTH_TEXTURE_TYPE` token), `post.wgsl` (two bindings), `grade_gpu.rs` (bind
group), `renderer.rs`, `gpu_timer.rs` (`bloom_ms`), `sf_data/src/bloom_look.rs`, `assets/config/bloom_look.ron`,
`args.rs` (`--bloom`), `docs/rules/bloom_look.md`, `tests/bloom_gpu.rs`.

**Cost.** Emissive draw + 4 down + 4 up at quarter res + one sample in post: 0.25 ms, 0.4 worst. Skipped when no glow
particle is alive.

**RON `bloom_look.ron`.** `enabled`; `strength` 0..2 (0.6); `gain` 0..8 (2.0, emissive multiplier); `levels` 2..6 (4);
`scatter` 0..1 (0.6, upsample mix); `min_px` 0.5..4 (smallest particle in the emissive target, against flicker);
`tracer_share` 0..1.

**Interactions.** MSAA: reads depth sample 0. Smoke in front of a fire does not dim its bloom (known limit v1). AO and
haze come before and do not see bloom. Vignette and grain apply after. Icons untouched. `grade_image` (the preview path)
must run with bloom zero.

**Done when.** "A sunlit white wall at dusk adds nothing to the bloom target" (the key regression); "a flash raises the
pixel 8 px away, and not the pixel 200 px away"; "a flash behind a building does not bloom"; "no glow particle = the
chain is not recorded"; energy test (sum of the bloom target is stable across levels within 5 %); off = old picture;
golden `bloom_256.png`. Mutations: drop the depth test, drop the Karis average (firefly test), wrong mip order. Bench
`--fight` on/off. Screenshots: a firefight at dusk and by day.

**Risks.** Flicker of sub-pixel tracers at far zoom (`min_px`). Double brightness perception: flashes already clip to
white. Owner taste: strength needs a look gate.

**Depends on** #238; order after k only because of `renderer.rs`.

## 8. 11.11m Cascaded sun shadows

**Scope.** Sharper sun shadows where one map is too coarse.

**Finding to check first.** The single map is fitted to the camera's ground footprint, so at pitch 80 (far zoom) one
texel is already about one screen pixel (footprint F: pixel = F/1080, texel about 2F/2048). Cascades cannot add much
there. The loss is at **close and mid zoom with the slanted camera** (the near ground has several pixels per texel) and
with a **low sun** (dusk stretches the extent). So the first commit is a **measurement table**: screen pixels per shadow
texel at the bottom, middle and top of the screen for zoom 0.0, 0.3, 0.6, 1.0, day and dusk, for (a) today, (b) one
4096 map (`size` already allows it), (c) two 2048 cascades. If (b) gets within 1.5 px/texel everywhere at under 0.3 ms,
ship (b) and close the package as S. Otherwise build (c).

**Technique (c).** Two cascades (config 1..3) as layers of one `texture_depth_2d_array`: the footprint is split by view
depth (practical split scheme, Zhang et al. 2006, "Parallel-Split Shadow Maps"), each slice fitted and texel-snapped as
today (Valient 2007, "Stable Rendering of Cascaded Shadow Maps", ShaderX6; Engel 2006, ShaderX5; Dimitrov 2007,
"Cascaded Shadow Maps", NVIDIA). Receivers pick the first cascade whose UV holds the point, and blend over `blend_m`
into the next. Casters are culled per slice. At zoom past `single_from` only one cascade is drawn.

**Files.** `sun_shadow.rs` (+tests: `fit` per slice, `LightFrame` list), `scene.wgsl`, `terrain.wgsl`, `decal.wgsl`,
`smoke.wgsl` (every `sun_visibility` copy and every `Globals` copy: `shadow_view_proj` becomes an array of 3 and a
split vector), `renderer.rs` (`draw_sun_shadow` loop, layer views), `sf_data` light look + `light_look.ron`
`shadow_map`, `docs/rules/shadow_look.md`, `tests/sun_shadow_gpu.rs`.

**Cost.** Shadow pass about 1.2x to 1.6x the casters, receivers 9 taps (18 in the blend band): 0.3 ms, 0.6 worst at
1,000 units. VRAM 32 MB instead of 16.

**RON `light_look.ron` `shadow_map`.** `cascades` 1..3 (2); `split_lambda` 0..1 (0.6); `blend_m` 0..20 (3);
`single_from` 0..1 zoom (0.7); existing fields unchanged; `size` stays 512..4096.

**Interactions.** `cascades: 1` must give today's picture bit for bit (the type changes to an array; if a bit moves,
re-pin with a diff proof). Cutout casters and, after o, gear casters run per cascade. Smoke and decals read the same
lookup. `SunShadow::in_full_shadow` (CPU copy) and `blobs_under_the_sun` keep their meaning. AO is independent.

**Done when.** The measurement table in the PR; "a sub-texel pan keeps a static shadow on the same texels" per cascade;
"a point in the blend band is between both cascades' values"; "no caster is missing at a cascade border" (a tall
building across the split); golden `sun_shadow_cascades_256.png`; `sun_shadow_256.png` unchanged with 1 cascade.
Mutations: no snap on cascade 1, wrong layer index, cull by the wrong slice, drop the blend. Bench on 1 vs 2 cascades,
plus a 5,000-unit flight. Screenshots at zoom 0.12 and 0.30, day and dusk, before/after.

**Risks.** The hardest package for a Sonnet builder (four shader copies in step, bias per cascade, shimmer). Seams at
the split. Caster cost with v6 triangle counts. If the table shows little gain, the right result is the small one.

**Depends on** o (instance matrix helper in the casters). Before j.

## 9. 11.11j Terrain (three PRs)

### j1 Splat mix, detail and normal maps, wear map (M/L)
- **Scope.** Inside the look-only families (the sim's terrain types do not change): grass breaks into grass, earth,
  mud and stone; each with a detail albedo and a normal+roughness tile; a static **wear map**.
- **Technique.** Weights from slope (stone on steep ground), slow value noise (earth patches) and the wear map (`R8`,
  1 texel per metre, at most 1024 x 1024 = 1 MB; seeded at map load from noise, roads, structure aprons). Height-based
  blending for crisp borders (Mishkinis 2013, "Advanced Terrain Texture Splatting"). Normals: UV = world XZ, so the
  frame is the world axes; mud gets specular from h's BRDF (copied function, "keep in step"). Layers under weight 0.02
  are skipped; the repeat fix runs on the dominant layer only; detail fades to the tile mean past `detail_until_m`.
- **Files.** `terrain.wgsl`, `terrain_gpu.rs`, `terrain_look.rs` (+tests), `terrain.rs`, new `sf_render/src/wear.rs`,
  `sf_data` terrain look, `assets/config/terrain_look.ron`, `docs/rules/terrain_look.md` [name unverified],
  `tests/terrain_screenshot.rs`.
- **Cost.** Terrain is every pixel: 2 to 4 more samples, about 0.6 ms, 0.9 worst at close zoom.
- **RON `terrain_look.ron` `splat`.** `enabled`; `layers` (name, albedo tile, detail tile, `tile_m` 0.5..64); `slope:
  (from, to)` 0..1; `patch_freq` 0..1 per metre; `patch_share` 0..1; `height_sharpness` 0.01..1; `normal_strength`
  0..2; `mud_roughness` 0.05..1; `detail_until_m` 10..2000; `wear: (texel_m 0.5..4, seed_share 0..1)`.

### j2 Grass tufts (M)
- **Technique.** Crossed cutout cards, instanced per 32 m terrain chunk, scattered by a hash on grass cells at map
  load; drawn by a new `vs_tuft` entry in `scene.wgsl` with the 11.11g fragment (`fs_cutout_a2c` / `fs_cutout`) and wind
  sway. The vertex stage samples the wear map and the fog of war at the tuft's root: worn ground and unexplored ground
  scale the tuft to nothing. Density falls with zoom as `foliage_look.zoom` does; hard instance cap. Tufts receive but do
  not cast sun shadows.
- **Files.** `scene.wgsl`, new `sf_render/src/tufts.rs` (+tests), `terrain.rs` (chunk hook), `renderer.rs`,
  `terrain_look.ron` `tufts`, `tests/tufts_gpu.rs`.
- **Cost.** 0.3 ms at close zoom, 0.6 worst (overdraw); zero past `far_at`.
- **RON `tufts`.** `enabled`; `per_m2` 0..4 (1.2); `height_m` 0.05..1; `width_m` 0.05..1; `variants` 1..8;
  `wear_cut` 0..1; `full_until`, `far_at` 0..1 zoom; `max_instances` 0..60000 (20000); `sway` 0..1.

### j3 Tracks that mark the ground (M)
- **Technique.** No mesh deformation (invisible at RTS scale, costly). Two parts: (1) the track decal pieces of 11.11e
  get a normal channel from `sf_fx_gen`, and `decal.wgsl` bends the terrain normal, so ruts catch the sun; (2) each
  track segment stamps the wear map (dirty-rect `write_texture`), so grass turns to earth then mud where many vehicles
  drive, and tufts vanish there. Wear is presentation state: not saved, not in the checksum; a loaded game starts from
  the seed.
- **Files.** `decal.wgsl`, `decal.rs`, `decal/atlas.rs`, `wear.rs`, `sf_game` runner (stamp calls),
  `decal_look.ron` `tracks`, `docs/rules/decal_look.md`.
- **Cost.** 0.1 ms; CPU: a few texel writes per moving vehicle per tick (measure: the decal CPU cost was the item to
  watch in 11.11e, +1.3 ms frame p99 with a full ring).
- **RON `decal_look.ron` `tracks`.** `normal_strength` 0..2; `wear_per_pass` 0..1 (0.08); `wear_width_m` 0.2..4;
  `wear_max` 0..1; `infantry_wear` 0..0.1.

**Interactions (all three).** Old terrain goldens stay because `splat`, `tufts` are off in the test default. Fog of
war applies after the splat as today; tufts obey it (test "no tuft is visible in the shroud"). Photo tiles (WP11.10-0)
stay a separate mode; splat on + photo on must be refused or defined in `parse`. MSAA 1 uses the hard cutout. Sun
shadow and cascades: receivers only. AO: tufts add depth noise; if ugly, tufts write no depth (decide in j2 with a
screenshot).

**Done when.** j1: goldens `terrain_splat_close_320.png`, `_far_320.png`; "steep ground is stone, flat is not"; "a
uniform wear of 1 is mud everywhere"; "past `detail_until_m` the picture is the tile mean". j2: `tufts_msaa1_256.png`,
`tufts_msaa4_256.png`; "no tuft on road, water, rock, aprons"; "no tuft in the shroud"; "the cap holds"; "same map, same
tufts". j3: "a tank driven ten times over a line leaves wear above X and removes the tufts"; "ruts are lit from the sun
side". Mutations: drop the fog test in `vs_tuft`, drop the cap, swap slope bounds, flip the decal normal. Bench per PR,
plus `--decals-full`. Screenshots at zoom 0.12, 0.30, 0.60.

**Risks.** Sample count on the full screen (the largest single cost of the lane). Tuft overdraw at 45 degrees. Readability:
busy ground under infantry (run the 11.11b readability tests with splat on). Content must exist first.

**Depends on** h (BRDF), m (shadow lookup), and content: four tileable sets (grass, earth, mud, stone: albedo +
normal/roughness), a tuft atlas, a normal for the track piece. Generate them in Rust (`tools/sf_fx_gen` of #216, or the
planned terrain tile tool 11.12e) so no licence question arises; if CC0 photos are used instead, each needs source URL,
author and licence in `assets/LICENSES.md`. Licence of the existing photo tiles not checked.

## 10. 11.11n Small items (two PRs)

### n1 Team colour and coverage-preserving mips (S)
- **Team colour: already done in WP11.11b** (`mute_team`, per preset `team_saturation` 0.9, `team_value` 0.95). Nothing
  to build unless the owner wants more. One useful addition: **muting by zoom**, saturation rising to 1.0 toward far zoom
  where colour is the only cue (`light_look.ron` `team_far: (from_zoom, saturation)`); two lines in `scene.rs`, no shader
  change. Ask the owner; otherwise close the item as done.
- **Coverage-preserving mips**: per mip level, scale alpha so the share of texels passing the cutoff equals level 0's
  (Castano 2010, "Computing Alpha Mipmaps"). CPU only, in `BaseTexture::mip_chain` for cutout materials; the cutoff
  joins the texture's content key. Zero GPU cost. Closes the gap noted in `docs/rules/foliage_look.md` ("mips thin the
  leaves").
- **Files.** `texture.rs`, `material_gpu.rs`, `glb.rs` (pass the cutoff), `docs/rules/foliage_look.md`,
  `tests/foliage_gpu.rs`. RON: `foliage_look.ron` `cutout.preserve_coverage` bool, `cutout.coverage_tolerance`
  0.001..0.1.
- **Done when.** "Coverage at every mip is within tolerance of level 0"; "a tree at far zoom covers the same share of
  pixels as at mid zoom, within 10 %"; non-cutout textures give the same bytes as before. Foliage goldens that move are
  re-pinned with the reason. Mutation: remove the scale.

### n2 Water (M)
- **Technique.** In `terrain.wgsl` where `liquid_weight > 0`: two scrolling normal layers (a small generated tileable
  normal texture), Fresnel blend to the sky ambient colour (no reflection probe), sun glint from h's GGX at low
  roughness, and a **shore distance field** (`R8`, baked on the CPU at map load from the cell types, up to 4 cells) for
  a shallow-to-deep colour ramp and a foam line. Needs `Globals.time`.
- **Files.** `terrain.wgsl`, `terrain_gpu.rs`, `terrain.rs` (bake), `terrain_look.rs`, `terrain_look.ron`, `scene.rs`
  (`time`), every `Globals` copy, `tests/terrain_types_screenshot.rs`.
- **Cost.** Water pixels only: 0.1 to 0.2 ms with a screen full of water.
- **RON `terrain_look.ron` `water`.** `enabled`; `wave_m` 0.5..50; `speed_m_s` 0..5; `normal_strength` 0..2;
  `roughness` 0.02..1; `f0` 0.01..0.1 (0.02); `shallow`, `deep` colours; `shore_m` 0.5..16; `foam` 0..1.
- **Done when.** Time is fixed in tests (as the wind is); "off = the old water bit for bit"; "the foam line follows the
  shore within one cell"; "glint sits on the sun side"; golden `water_256.png`; vessels still read against it
  (readability test). Mutations: drop the fog of war after the water, wrong scroll sign.
- **Risks.** Glint sparkle at far zoom; fade the normal strength with the pixel footprint. Bridges over water (flat
  style, not liquid) must keep their look.

**Depends on** n1: #238 only (parallel). n2: h and j1.

## 11. What the generators must deliver, and which content PRs follow up

| Needed by | Data | From | Follow-up |
|---|---|---|---|
| h | Packed detail image per model (normal xy, roughness, metal), `normalTexture` + `extras.sf_packed` | painter (`paint/layers.rs`, `out.rs`, `model_paint.ron`) | repaint in #237 (tanks), 11.12k (wheeled, vessels), #234 (props), 11.12l (structures) |
| o | Gear sets `TEXCOORD_1..3` on wheels, sprockets, idlers, return rollers, shoes; shoes evenly spaced; band chart as a full-width U-tileable row with a whole number of links; scoop roller on channel aux; nothing at LOD2 | `v6/kit/running_gear.rs`, `v6/tracked.rs`, `paint/charts.rs` | #237 first (heavy tank as the proof), then 11.12k (wheels per side on trucks and halftracks) |
| o | Track gauge per unit if the default is off | `vehicle_look.ron` | with #237 |
| n1 | Nothing new: `alphaMode MASK` and cutoff are already written | | #234 props profit automatically |
| j2 | Sway weights in `COLOR_0` alpha (already the 11.11g rule) on tuft cards | tuft generator | new small content PR |
| j1, j3 | Four tile sets + normals; track piece normal | `sf_fx_gen` (#216) or terrain tile tool | new content PR before j1 |
| n2 | Tileable water normal | `sf_fx_gen` | with n2 |
| l | Nothing (glow flag exists in the effect instances) | | |

`sf_asset_check` must learn the detail image and the three extra UV sets, or it may fail the new files [unverified
what it rejects].

## 12. Top risks

1. **All estimates are unmeasured**, and v6 models have never been benched at 1,000 / 5,000 units. Do that bench
   before m and j; it decides the cascade count and the tuft cap.
2. **`renderer.rs` and the hand-copied `Globals` / `sun_visibility`**: every package edits them; a missed copy is a
   silent wrong picture. Ask each PR for a test that compiles every shader against the same struct layout [check
   whether one exists].
3. **11.11m may not pay off** at far zoom (texel is about a pixel already); measure first, accept the small result.
4. **11.11o depends on content**: without evenly spaced shoes and a tileable band row nothing looks right; and the
   instance bottom-row rule must hold in every vertex stage, shadow casters included.
5. **11.11j is three packages in one** and the biggest cost; it also needs content that does not exist yet.
6. **Readability**: haze, AO, busy ground and specular all lower unit contrast; rerun the 11.11b readability tests in
   k, i, j1, h.
7. **VRAM** on the 4 GB card: detail images double the model textures; cascades +16 MB; AO/bloom targets about 25 MB.

## 13. Not verified

Any GPU cost on hardware; the per-zoom texel table of 11.11c (PR body not read); the wgpu version and whether
`Rg11b10Ufloat` is renderable there; that `gltf` 1.4 `read_tex_coords(3)` returns set 3 (the crate documents sets by
index; not run); how the presentation reads "is harvesting"; whether a shader-layout test exists; `sf_asset_check`
rules; licences of the current photo tiles; the shape of the painter's chart packer beyond "shelf packing"; whether
`track_shoes` spaces shoes evenly on the arcs; the exact list of shaders that copy `Globals` and `sun_visibility`
(scene, terrain and smoke read; decal, effect, shadow assumed). No EA or OpenRA source was consulted. Papers are cited
from memory; titles and years were not re-checked online.
