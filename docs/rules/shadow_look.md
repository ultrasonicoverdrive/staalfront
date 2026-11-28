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
the terrain (`LessEqual`) and not written, so a unit drawn after it covers it where it stands in front.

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

## Not done

No shadow maps, no light direction (a cast shadow is a later WP), no ambient occlusion on the models, no structure shadows, no
shadow under a unit inside a transport or a hangar (there is none yet). The class of a unit is by category, not by size, so a very
large vehicle gets the same factors as a small one (its size does the rest). The frustum test grows a tile by the model's footprint only, and a shadow reaches about 2.2 times further than the footprint (class `size` over 2), so a shadow at the very edge of the screen can pop in a moment after its model's tile. A centre height that is not a finite number gives no shadow.
