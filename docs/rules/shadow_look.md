# The contact shadow under every unit (WP11.7a)

First step of the photoreal route (Tijmen, 28-11-2026): at the default zoom a figure is about 20 px tall, so what makes it look
real is not detail but **grounding**, and the units floated because there was no shadow at all. This adds a soft dark ellipse on the
ground under each unit. Presentation only: nothing in `crates/sf_sim/` changed, no checksum depends on it.

Code: `crates/sf_render/src/shadow.rs` (the rule that makes an instance, the pipeline), `instancing.rs` (one instance per unit drawn
as a model, in `build_frame`), `renderer.rs` (one buffer, one draw), `assets/shaders/shadow.wgsl`, and in `sf_game` the class per role
(`roster.rs` `shadow_class_of`, `looks.rs`, `runner::motion_of`). Data: `assets/config/shadow_look.ron` (read by
`sf_data::shadow_look`, pinned in its tests). Pictures: `docs/screenshots/wp11.7a/`.

## What is drawn

| Rule | Where it is decided |
|---|---|
| **One shadow per unit drawn as a model**: the instancer makes it in the same loop that makes the model instance, so a unit that is not drawn has none. | `Instancer::build_frame` |
| **Not under fog or out of view.** A unit the local player does not see is not given to the instancer at all (`runner::motions_of` leaves it out), a unit in a tile outside the frustum is culled with its tile, a unit drawn only as an icon has no model: none of them gets a shadow. | `a_unit_the_player_does_not_see_has_no_shadow` (sf_game), `a_unit_drawn_only_as_an_icon_or_outside_the_view_has_none` |
| **Structures get none** (they stand on foundations). A motion marked `with_structure(true)`, which covers ghosts and the rubble of a structure, is skipped. | `a_structure_gets_no_shadow` (pixels, `shadow_screenshot.rs`), `a_structure_has_no_shadow_and_a_unit_next_to_it_has` |
| **Classes**: infantry, vehicle, vessel, each with its own opacity, softness and size in `shadow_look.ron`. The class comes from the role's `Category` (`shadow_class_of`): `Infantry`, `Vessel`, and everything else is a vehicle, with two decisions (28-11-2026): **an object without hit points (`hp: 0`, a terrain resource: the ore field) has no shadow** (class `None`: it lies in the ground, it does not stand on it), and **an object with hit points (the evidence crate) is a vehicle**. **A wreck keeps the class of the unit it was** (`wreck_motion` takes it from `WreckView::unit`; today only vehicles leave wrecks, so it is a vehicle's); rubble is a structure and has none. The crowd's placeholders are vehicles. Pinned by `every_role_has_the_shadow_class_of_its_category` and `a_wreck_keeps_the_shadow_class_of_its_unit`. | `shadow_class_of` |
| **Vessels do get one**, on the water surface, at a lower opacity (0.45): the water is a dark grey-teal, so a dark ellipse reads as a hull's shade and not as a hole. | `shadow_look.ron` |
| **Size from the bounds**: the model's drawn box (finest-level bounds along the facing and across it, times the frame's model scale), times the class `size`, halved for the radii, at least `min_radius` (0.3 m). Drawn larger at far zoom together with the model. | `shadow::half_extents` |
| **Centre** on the middle of the model's box on the ground (the bounds can be off-centre), **orientation** the unit's interpolated facing. | `Instancer::build_frame`, `shadow::make` |
| **Falloff**: opacity in the middle times a smoothstep that reaches 0 at the edge; `softness` is the share of the radius the falloff takes (0.05 nearly a hard edge, 1 from the middle). | `shadow.wgsl` |
| **Cross-fade**: opacity is multiplied by the model's weight in the model/icon blend (1 in play), so a model that fades away takes its shadow with it. | `shadow::make` |

## On a slope and on bumpy ground

On a bridge over lower water a corner that hangs out over the edge takes the height of the deck there, so the decal lies flat to the edge (`Ground::height_beside`, `a_sheet_on_a_deck_lies_flat_to_the_edge`); the part past the edge hangs over the water at that height.

The decal is one quad, but **each of its four corners is lifted to the terrain height under it**: the instancer samples the terrain at
the four corners of the ellipse's bounding rectangle (in the unit's frame, so it turns with the facing) and the centre, and the shader
puts each corner at that height. A hillside is followed exactly; the quad's two triangles bend with the ground at the corners. When the
corners' mean lies below the ground at the centre (a hill under the unit) the whole decal goes up by the difference, so the middle is
not buried. A corner is at most 45 degrees above or below the centre per metre of its distance (a cliff edge would otherwise stand the
decal up like a wall): the clamp is applied to each corner and again after the raise, so the bound holds for the final
heights (`a_corner_is_never_more_than_the_reach_from_the_centre_either_way`; before this fix a raise after the clamp could put a
corner 1.5 times the reach above the centre). The corner order of the shader and of the instancer is `shadow::CORNERS`, pinned
against the text of `shadow.wgsl` by `the_shader_reads_the_corners_in_the_order_the_instancer_samples_them`. Between the corners the quad is flat, so on ground that bumps inside one ellipse the decal can sink a little
into a rise (that part is hidden by the depth test) or float over a dip by a few centimetres; `lift` (0.04 m) keeps it out of the
terrain's own depth values. Measured on the test map: an earlier version that tilted the decal on one plane through the centre
(sampled to the right and back only) lost half of its ellipse under a rise (`shadow_screenshot.rs` caught it as darkened pixels
outside the ellipse's box on one side and missing on the other); the corner heights fixed it. It is a decal, not a shadow: it does
not follow the terrain triangles inside the ellipse and it does not care where the light is.

## Infantry

The engine moves a unit as one rigid model (`Instancer` has no per-bone or sway data; a search of `sf_render` for sway, bob or gait
finds nothing), and the shadow is placed from the same interpolated position as the model, so between two ticks it moves in even
steps along the path and never jumps (`a_moving_units_shadow_follows_its_interpolated_ground_point_without_a_jump`); it has no
motion of its own that could flicker. A hip-following offset was left out on purpose: with nothing to follow it would only be a number
to tune. When skinned walk cycles arrive (WP11.7e) the centre can follow the root bone.

**Overlapping blobs stack.** Each shadow is blended on its own, so two units close together darken the ground twice (0.60 over 0.60
is 0.84 where the middles meet): a crowd gets a darker patch, not a single blob. That is intended for a contact shadow, and the
opacity is capped by each class's `opacity`, not by the sum.

## Drawing

One instanced draw for all shadows (`DrawGroup::Shadows`, counted in `DrawStats::shadow_draw_calls`, 1 when there are any). The pass
order is: terrain, shadows, static scene, units, icons, effects. Shadows are drawn with straight alpha blending, depth tested against
the terrain (`LessEqual`, with the depth bias of the ground decals, -2 / -1: low water writes its depth with the same one, and without it a boat far off has no shadow, `a_boat_on_low_water_has_its_shadow_from_afar`) and not written, so a unit drawn after it covers it where it stands in front.

## Data: `assets/config/shadow_look.ron`

| Field | Meaning | Shipped |
|---|---|---|
| `enabled` | off: nothing is built, drawn or counted (the picture is the one of before WP11.7a) | `true` |
| `colour` | sRGB bytes, a dark olive-brown (black on olive grass reads as a hole) | `(12, 12, 6)` |
| `lift` | metres above the terrain under it, 0 to 0.5 | `0.04` |
| `min_radius` | least ellipse radius in metres, 0 to 2 | `0.3` |
| `infantry` / `vehicle` / `vessel` | `opacity` 0 to 1, `softness` 0.05 to 1, `size` factor 0.25 to 4 | `(0.60, 0.70, 2.2)` / `(0.70, 0.50, 1.9)` / `(0.45, 0.60, 1.7)` |

Every value is pinned by `the_shipped_look_is_pinned`; a value out of range is refused when the file is parsed
(`a_broken_look_is_refused`). `Instancer::set_shadow_look` swaps the look at run time (tests and the before/after pictures use it).

## Not done (WP11.7a)

No shadow maps, no light direction (a cast shadow is a later WP; WP11.11c below adds it), no ambient occlusion on the models, no structure shadows, no
shadow under a unit inside a transport or a hangar (there is none yet). The class of a unit is by category, not by size, so a very
large vehicle gets the same factors as a small one (its size does the rest). The frustum test grows a tile by the model's footprint only, and a shadow reaches about 2.2 times further than the footprint (class `size` over 2), so a shadow at the very edge of the screen can pop in a moment after its model's tile. A centre height that is not a finite number gives no shadow.

# The sun shadow map (WP11.11c)

The cast shadow of the sun: every static mesh (structures, decor) and every unit (rigid and skinned) throws a shadow on the terrain
and on every other mesh, on the side away from the sun of the light preset in force. Presentation only: nothing in `crates/sf_sim/`
changed, no checksum depends on it.

Code: `crates/sf_render/src/sun_shadow.rs` (fit of the map, caster pipelines, `SunShadow`), `renderer.rs`
(`set_sun_shadow`, `draw_sun_shadow`, `prepare_frame`), `assets/shaders/scene.wgsl` and `terrain.wgsl` (`sun_visibility`), and in
`sf_game` the switch (`--shadows on|off`, the F1 panel's "Sun shadows: switch", `Runner::sun_shadow`). Data:
`assets/config/light_look.ron` (`shadow_map` for all presets, `shadow` per preset; read by `sf_data::light_look`). Pictures:
`docs/screenshots/wp11.11c/`.

| Rule | Where it is decided / pinned |
|---|---|
| **Off is the renderer's default.** `Renderer::headless` and `for_window` start without it; `sun_visibility` then returns exactly 1, so every picture is the one of before (the 13 older goldens pass untouched). Switched on and off again gives the picture of before bit for bit. **A strength of 0 is off too** (`SunShadow::casts`): no map, no shadow pass, the contact blobs at full opacity, the picture of without bit for bit. | `the_shadow_falls_away_from_the_sun_and_off_is_the_old_picture`, `a_shadow_of_strength_zero_is_off`, `a_shadow_of_strength_zero_leaves_the_blobs_as_they_are` |
| **The game turns it on** (`--shadows off` starts without; the F1 panel switches it). It follows the light preset: a new light brings its own strength and softness. | `shadows_are_on_unless_switched_off` (args), `Runner::sun_shadow` |
| **One map, fitted to the camera footprint.** The camera frustum's four side edges are cut at the lowest and highest ground of the map; the bounding box of those eight points as the sun sees them is the map. Its side is rounded up to whole `extent_step`s (16 m) so it changes in steps, not with every small zoom. | `sun_shadow::fit`, `the_map_covers_the_footprint_in_whole_steps` |
| **Texel snapped.** The map's centre moves in whole texels of the light's view (a rotation only, so a texel of the map is a fixed strip of the world). A pan by less than a texel keeps a static shadow on the same texels; without the snap it swims. | `a_sub_texel_pan_keeps_a_static_shadow_on_the_same_texels` |
| **Casters**: the static meshes and the units the scene pass draws (the same per-mesh instance buffers, so the same level of detail and the same frustum culling of the instancer), drawn depth only by the vertex stages of `scene.wgsl` (`vs_main`, `vs_skinned`: a soldier's shadow moves with his walk). The terrain is a receiver only (see gaps). Both faces, the bias of `shadow_map`. | `Renderer::draw_sun_shadow`, `DrawStats::sun_shadow_draw_calls`, `a_skinned_caster_throws_the_shadow_of_its_pose` |
| **The box reaches towards the sun** `caster_height` (40 m) above the highest ground, divided by the sun's vertical share, so a tall caster outside the footprint's height still writes depth. | `sun_shadow::fit` |
| **Receivers**: terrain and every mesh (static, rigid, skinned). A 3 x 3 grid of hardware comparison samples (`LessEqual`, linear filter, so each tap is itself a 2 x 2 filter), `softness` texels apart. The point is first moved `normal_offset` texels along its normal (against acne on faces turned from the sun). | `sun_visibility` in both shaders; `the_terrain_receives_the_sun_shadow` (terrain) |
| **Only the sun is shadowed**: `lit = ambient + sun * max(n . l, 0) * (1 - strength * (1 - visibility))`. The hemisphere ambient of WP11.11b stays, so a shadow is never black. The CPU copy of full shadow is `SunShadow::in_full_shadow`. | `full_shadow_keeps_the_ambient_and_takes_strength_of_the_sun` |
| **The far side of a caster is dark, the sun side and open ground are not** (no acne on the test scene's ground plane, which is caster and receiver at once). | `the_shadow_falls_away_from_the_sun_and_off_is_the_old_picture`, `a_casters_shadow_falls_away_from_the_sun` |
| **Contact blobs stay, weaker.** While the sun shadow is on, the opacity of the WP11.7a blobs is multiplied by `blob_factor` (0.5): the map gives the cast shadow, the blob the darkening right under a unit that a 2048 map cannot resolve at far zoom (an ambient-occlusion-like contact). With the shadow off they are as before. | `Renderer::set_shadows` |
| **Readability in shadow is NOT kept everywhere.** A unit in a structure's shadow on ground in the same shadow, measured with the three limits of `terrain_readability.rs` (unchanged) for every preset with its grade: 4 (neutral), 87 (day), 10 (overcast), 24 (dusk), 82 (`clear_day`), 26 (`low_dusk`) and 0 (`grey_day`) of 4080 cases each fall under a limit (WP11.13b-2; 209 in all before it, 233 now; the water lines went from 21 to 44: 25 cases of the medic, two of others gone): mostly a body's mean colour on the photo bridge deck (`bridge_photo`: 39 day, 4 overcast, 21 dusk, 33 `clear_day`, 20 `low_dusk`, plus 2 day close-share cases), on the empty ore field (`ore0_tile`: 20 day, 25 `clear_day`, all of them Meridian soldiers; 2 day on `ore0_photo`), a few on water (4 neutral, 13 day, 5 overcast, 3 dusk, 14 `clear_day`, 5 `low_dusk`: the medic, the gunboat, the Veyran scout and engineer), none on grass, and 11 (day), 1 (overcast), 10 (`clear_day`) and 1 (`low_dusk`) team-stripe cases. The soldiers with a tone have a list of their own (`every_tone_of_a_man_in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases`). Even a strength of 0.3 leaves 4 day cases, so no visible shadow is free of them; the strengths were lowered from the first 0.7/0.75/0.7 to 0.6 to keep the list short. The cases are an exception list pinned exactly. | `every_shipped_light_in_a_structures_shadow_misses_the_limits_only_in_the_pinned_cases` |

### The ground has a shadow of its own (WP11.18a)

In an RTS the ground carries the mood and the units must stay readable. `shadow.ground: Some((strength, softness))` gives terrain, tufts and decals
their own numbers (`Globals.shadow2`, `ground_visibility`); units, structures, props and smoke keep `strength` and `softness` and the 3 x 3 filter.
The ground's filter is a disc of 12 comparison taps, `softness` texels in radius, turned per pixel by interleaved gradient noise. Without `ground`
(every older look) the ground takes the old function, bit for bit.

| | ground: strength, radius | units: strength, spacing | shade to sun, level ground / a unit's top |
|---|---|---|---|
| `day` (older) | as units | 0.6, 1.0 | 0.549 / 0.549 |
| `clear_day` | 0.72, 6 | 0.66, 1.0 | 0.443 / 0.489 |
| `low_dusk` | 0.56, 9 | 0.52, 1.5 | 0.549 / 0.581 |
| `grey_day` | 0.50, 14 | 0.40, 2.5 | 0.714 / 0.771 |

Cases under a limit in a structure's shadow when the looks were made (WP11.18a; the counts of today are in the table above; body + close share + stripe): `clear_day` 85 + 3 + 10 (`day` 73 + 4 + 11), `low_dusk` 23 + 2 + 1 (`dusk`
27 + 2 + 0), `grey_day` 11 + 0 + 0 (`overcast` 13 + 0 + 1). How the numbers were chosen (`probe_the_shade`, `SF_SHADE_PROBE`):

* **Day.** The plan's 0.78 gave 97 + 0 + 0 with the plan's grade and 0.85 gave 158 + 96 + 0. With the muted grass that ships, 0.78 gives about 146 + 68 + 9
  and 0.72 gives 85 + 3 + 10, so it is 0.72. In a picture at zoom 0.30 steps of this size are hard to tell apart.
* **Dusk**: the plan's 0.60 and 0.70 gave 94 + 9 + 2. A lower strength on the units makes it worse (0.45 and 0.70: 149 + 8 + 1); it is the
  ground's strength that counts, because dark men on a dark ground are what misses. The price: the dusk's shade is no deeper than that of `day`,
  its mood comes from the length and the colour of the shadows.

A texel of the map grows with the zoom (0.016 m at 0.00, 0.070 m at 0.30, 0.188 m at 0.50), and so does the soft edge in metres.

### Data: `light_look.ron`

| Field | Meaning | Shipped |
|---|---|---|
| `shadow_map.size` | side of the depth map in texels (512, 1024, 2048, 4096) | `2048` |
| `shadow_map.depth_bias` | constant caster depth bias, depth steps (0 to 10000) | `2` |
| `shadow_map.slope_bias` | caster bias per unit of depth slope (0 to 8) | `2.0` |
| `shadow_map.normal_offset` | receiver moved along its normal, in texels (0 to 4) | `1.5` |
| `shadow_map.caster_height` | metres above the highest ground a caster may stand (1 to 200) | `40.0` |
| `shadow_map.extent_step` | the map's side is a multiple of this, metres (1 to 64) | `16.0` |
| `shadow_map.blob_factor` | contact blob opacity factor while the sun shadow is on (0 to 1) | `0.5` |
| `shadow.strength` per preset | share of the sun lost in full shadow (0 to 1) | neutral 0.6, day 0.6, overcast 0.35, dusk 0.6, clear_day 0.66, low_dusk 0.52, grey_day 0.40 |
| `shadow.softness` per preset | filter tap spacing in texels (0.5 to 4) | neutral 1.0, day 1.0, overcast 3.0, dusk 1.5, clear_day 1.0, low_dusk 1.5, grey_day 2.5 |
| `shadow.ground` per preset, optional | strength (0 to 1) and disc radius in texels (0.5 to 16) of the ground's own shadow | the three looks of WP11.18a, above |

Overcast has the weak, soft shadow; day the crisp one. Every value is pinned by `the_shipped_sun_shadows_are_pinned`; a value out of
range is refused when the file is parsed (`sun_shadow_numbers_out_of_range_are_refused`).

### Gaps

* **No terrain self-shadowing**: hills cast no shadow (the terrain is drawn into the map by nobody). On the shipped maps the relief is
  low; a cliff map would need the terrain's chunks in the caster pass.
* **Casters are what the camera draws**: there is no separate culling against the light's box. A unit or building just outside the
  screen on the sun's side throws no shadow into the screen (its instance is culled by the instancer's camera frustum, by tile). The
  instancer's tiles are larger than a model, so this hits casters at the screen's sun-side edge only; not measured.
* **One map, no cascades**: the texel size follows the zoom (the numbers per zoom are in the PR body of WP11.11c). A zoom step
  that crosses an `extent_step` changes the texel size and the shadow edges move a little; panning does not.
* **Hot-reload of `scene.wgsl`** rebuilds the scene pipelines, not the casters (they are built from the embedded shader).
* Transparent or alpha-tested parts are not drawn as cut-outs: a caster is solid.
