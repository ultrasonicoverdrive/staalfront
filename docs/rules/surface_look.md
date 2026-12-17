# Surface look: the detail image, normals, roughness and metal (WP11.11h, presentation only)

A model may carry a second image next to its base colour: per texel a tangent-space normal (x, y), a roughness and a metal
value. The scene shader then shades such a model with a small PBR-lite model (Lambert times one minus metal, GGX for the sun,
a hemisphere specular for the sky) instead of the plain Lambert line. A model **without** the image is drawn by the old line,
bit for bit. Nothing here reads or writes `sf_sim`; no checksum depends on it.

## The glb convention (what the generators must write)

* The material has a `pbrMetallicRoughness.baseColorTexture` (the colour, as before) **and** `normalTexture` pointing at the
  detail image. (`normalTexture` is the slot: the gltf crate of the workspace has no `extras`, so a name carries the meaning.)
* The detail image's glTF **name must start with `sf_detail`** (`sf_detail_<stem>`). A `normalTexture` whose image has another
  name is refused (the load fails with the reason), so a standard normal map cannot be taken for ours by accident.
* The image is a PNG of colour type RGBA (8 bits), **the same size as the base-colour image**, `TEXCOORD_0` as the colour.
  Linear data (not sRGB). Channels: **R** = normal x (right, `u` rising), **G** = normal y **up in the picture** (towards the
  top row, `v` falling; the OpenGL convention), **B** = roughness (0 smooth to 1 rough), **A** = metal (0 paint to 1 bare metal).
  `z` is rebuilt (`sqrt(1 - x^2 - y^2)`). Flat is `(128, 128)`. Value `v` is `v / 255`; normal components are `2 * v / 255 - 1`.
* One detail image per part (every primitive of the model that has one names the same image); not on the `team` material and
  not on a `MASK` (cutout) material; a base-colour image and a detail image may not be the same image. Any of these breaks
  the load with a message (`glb::tests` and `surface_gpu::the_loader_refuses_what_cannot_be_drawn`).
* The loader (`glb::decode_details`) builds mips by averaging the normals and renormalising, and raises the roughness by the
  variance of the lost normals (Toksvig): `detail::DetailTexture::mip_chain`.
* The painter writes this: `docs/pipeline/rust_painter.md` ("The detail image (WP11.11h)"), `paint_named_with_detail`.

## Rules

| Rule | Where | Pinned by |
|---|---|---|
| Surface numbers (`enabled`, `normal_strength`, `specular`, `ambient_specular`, `min_roughness`, `specular_aa`) are RON, range-checked | `assets/config/surface_look.ron`, `sf_data::surface_look` | `the_shipped_look_is_pinned`, `a_broken_look_is_refused` |
| The surface path runs when `globals.eye.w > 0.5` and the model has a detail image (a 1x1 stand-in marks "none") | `scene.wgsl` `fs_main` | `a_model_without_the_image_is_the_old_picture_bit_for_bit` |
| No image, or look `enabled: false`, or `--surface off`: the old picture bit for bit, and no detail image in VRAM | `Materials::set_detail_enabled` | the same test (`detail_bytes` 0) |
| The normal is rebuilt from a derivative frame (no vertex attribute); x right, y up in the picture | `detail_normal` | `the_bump_is_brighter_on_the_side_the_sun_is_on_in_both_directions` |
| Diffuse is Lambert times `(1 - metal)`; F0 is `mix(0.04, albedo, metal)` | `surface_colour` | `paint_is_lambert_and_bare_metal_has_no_diffuse_light` |
| Sun specular is GGX with a Smith visibility, Schlick Fresnel; roughness is floored by `min_roughness`; the sun shadow and a horizon factor on the geometric normal multiply it | `sun_specular` | `a_mirror_flat_metal_plate_has_its_highlight_at_the_mirror_pixel_with_the_cpu_value`, `the_roughness_floor_widens_a_too_sharp_highlight`, `the_sun_shadow_takes_the_highlight_away`, `a_bump_cannot_light_a_face_that_turns_away_from_the_sun` |
| Specular anti-aliasing: the screen-space normal variance widens the lobe | `sun_specular` | `a_far_shiny_bumpy_plate_does_not_shimmer` (variation 0.598 guarded against 2.281 unguarded) |
| The hemisphere specular is the Karis mobile environment BRDF times `ambient_specular` | `env_specular` | goldens |
| The camera position is in `Globals.eye` (from the inverse view-projection) | `surface::eye_from_view_proj` | `surface::tests` (against `Camera`) |
| Every hand copy of `Globals` in a shader is the Rust struct or its 4-member prefix; `sun_visibility` is one text in every shader that has it | `scene::tests` | `every_shader_copy_of_globals_is_the_rust_struct_or_a_prefix_of_it` (lists all 8 and scans the shader folder for others), `the_sun_visibility_is_one_text_in_every_shader_that_has_it` |
| A team vertex of a part with the image (zero uv, no texel of its own) takes the plain path per fragment: its colour is the one with the look off, bit for bit (sweep fix) | `scene.wgsl` `fs_main` (the uniform branch computes the surface colour, a team fragment falls through) | `a_team_vertex_in_a_part_with_the_image_keeps_the_plain_path` |
| A uv that does not move across the pixel (under 1e-6) has no tangent frame: the geometric normal is kept, so interpolation noise never picks a random tangent; a zero or NaN result keeps it too (sweep fix) | `detail_normal` | `a_degenerate_uv_frame_keeps_the_geometric_normal` (the zero/NaN guard alone has no test: the still-uv guard catches its case first) |
| `sf_asset_check` reads the detail image (the `normalTexture` slot) as a slot the engine uses and counts it in the texture number and side budget (sweep fix) | `tools/sf_asset_check` `textures` | `a_detail_image_is_read_and_counts_in_the_texture_budget` |
| The rendering with and without the image | `tests/golden/surface_{plain_msaa1,detail_msaa1,detail_msaa4}_256.png` | `surface_gpu` goldens |

The copies of `Globals`: full in `scene`, `terrain`, `decal`, `smoke`; the 4-member prefix in `cell_overlay`, `effect`, `icon`, `shadow`.

`--surface on|off` (default on) is read before the models load; `off` also keeps the detail images out of VRAM.

## Mutations (each caught, then reverted)

M1 flip normal G: the both-directions test. M1b flip R: the same and the mirror test. M2 drop `(1 - metal)`: both diffuse goldens, the
paint/metal test, the shimmer test. M3 no sun shadow on the highlight: the shadow test. M4 no roughness floor: the floor test.
M5 no horizon factor: the away-facing test. M6 drop the 1x1 stand-in check: the bit-for-bit test. M7 no specular AA: the shimmer
test. M8 Toksvig off: two `detail::tests`. M9 images uploaded with the look off: the bit-for-bit test (`detail_bytes`).
M10 loader reads any `normalTexture` name: the refusal test. M11 eye at the origin: the floor test, both goldens, the mirror test.
M12 surface fields swapped: `surface::tests`. M13 `terrain.wgsl` Globals without `eye`: the Globals copies test.
Painter: normal sign flipped: `the_normal_leans_away_from_a_rise`; detail image name changed: the GLB test and both pins; chip metal
dropped: both pins. (Dropping the "same chart" guard in the painter changes no byte: the gutter already separates charts; an
equivalent mutant.)

## Measured

* Cost (GTX 1650, release, 1600x900 window, MSAA 4, GPU timestamps, `sf_game --crowd --fight --focus 512,512 --bench`, the fight
  scene with the v6 Meridian heavy tank swapped for the detail test asset in a scratch tree, three runs each, alternating, the
  machine otherwise idle, mains power): scene pass mean 0.924 / 0.920 / 0.922 ms with `--surface on` against 0.927 / 0.916 / 0.917
  ms with `off` (1200 frames; the 600-frame run at the close zoom flag, which the flight overrides: 0.905 / 0.909 / 0.908 against
  0.898 / 0.901 / 0.902). So at most about 0.01 ms, 1 %, in a flight in which the detail-shaded tanks cover few pixels. Not
  measured: a view that is full of detail-shaded pixels (the worst case), and the cost with more detail-shaded models. Not an fps
  statement (PLAN section 13); the laptop benchmarks M0b/M0c decide that.
* VRAM: the detail image is the size of the base image and has the same mip chain: a 512 x 512 atlas is 1,398,100 bytes (1.33 MiB)
  for the base and the same again for the detail, once per model (the three LODs share it). Off: 0 (a test). Equal-size
  guarantee: `detail_bytes == gpu_bytes` in `a_model_without_the_image_is_the_old_picture_bit_for_bit` (the with-image half) of `surface_gpu`.

## Gaps

* Off still binds and samples the 1x1 stand-in (it is not a different pipeline); measured as noise above.
* No cutout (`MASK`) support for the detail image, no per-distance fade of the specular, no detail on the team material.
* The dusk sun (intensity 1.9) clips in the light LUT before the specular adds; not tuned.
* Only the v6 heavy tank has an image (a test asset); the 11.12 generators have to switch it on (the painter has the function).
* The pictures come from the GTX 1650 of this machine (not lavapipe); the highlights are modest on the paint (roughness 0.6 to 0.8) by design, so the on/off difference at game zoom is small.
