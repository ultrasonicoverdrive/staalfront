# The light of the world (WP11.11b)

Presentation only: nothing here is read by `sf_sim` and no checksum, scenario or frozen `*_defs` copy
depends on it. The numbers are in `assets/config/light_look.ron`, read by `sf_data::light_look` (every
number range-checked on load: a bad value is refused with the preset and the field named), applied by
`sf_render::scene::Lighting` and the shaders `scene.wgsl` and `terrain.wgsl`. The colour grade of
`docs/rules/grade_look.md` comes after the light and is chosen by it.

## A light preset

| Field | Meaning | Range |
|---|---|---|
| `sun_direction` | the way the light travels (from the sun into the scene); not normalised | each -1..1, y below -0.1 |
| `sun_color` | colour and strength of the sun, linear RGB | each 0..4 |
| `sky` | ambient light of a face looking straight up | each 0..1 |
| `ground` | ambient light of a face looking straight down | each 0..1 |
| `team_saturation` | saturation of the team colour in the world, 1 = the player colour | 0..1 |
| `team_value` | brightness factor of the team colour in the world | 0.3..1 |
| `grade` | the preset of `grade_look.ron` that goes with this light | must exist (`LightLook::check_grades`) |

A face with the unit normal `n` receives `ground + (sky - ground) * h + sun_color * max(n . to_sun, 0)` with
`h = n.y * 0.5 + 0.5`: the sky for a face looking up, the ground for one looking down, the mean for a wall.
Written as `ground + (sky - ground) * h` so that equal colours give exactly that colour: the default
(`neutral` preset, `Lighting::default()`) has the same colour for both and is the flat ambient every golden
was made with. The same sum is used for terrain (flat styles lit as level ground), static meshes, rigid
units and skinned units (the skinned path is pinned by `the_skinned_path_mutes_the_team_colour_and_gets_the_hemisphere`). Particles, icons, the cell overlay and the contact shadows do not use it.

Team colour in the world: the player colour of an instance is mixed with its own luminance by
`team_saturation` and multiplied by `team_value` (`Lighting::mute_team`, `mute_team` in `scene.wgsl`) before
it is lit, so a muted team part is still shaded by the sun and the hemisphere like the rest of the model. At 1 and 1
the colour is passed through untouched, bit for bit. The strategic icons, the HUD and the minimap are not
drawn by this shader and keep the full colour (`light_gpu.rs`, `the_mute_does_not_touch_the_icons_or_the_ui`).

`staged` is a second list with the same fields, for staged pictures (the start menu's backdrop, `menu_dusk`). It is
range- and grade-checked like `presets`, but no mission, `--light` or cycle resolves it, and the readability limits of
a game do not apply to it (`the_menu_light_is_staged_and_pinned`).

## Which preset a game uses

1. `--light NAME` on the command line, else
2. the `light` of the match / mission file (`MissionDef::light`, an optional name; left out in every shipped
   and frozen file, so they all load as before), else
3. the `active` preset of the file (shipped: `clear_day` since WP11.18a; `--light day` gives the picture of before).

The grade is the one the light names, unless `--grade NAME` was given. The F1 panel "View" section shows the
light and the grade with a button each ("next light" takes the next light and its grade, "next" takes
the next grade only). Debug builds watch `light_look.ron` like `grade_look.ron`: a good edit applies at once,
a refused one (a range, a grade the grade file lacks) leaves the old presets. A mission that names a light
which is not in the file is **refused when the file is read** (`MissionDef` validation; pinned in
`a_mission_names_its_light_and_without_one_the_active_preset_is_used`), so a misspelt light fails the match file
tests; a light name that `--light` gives and the file lacks is reported and the active light used.
A new match started in the running game (restart, load, the menus) takes the light of its own mission file the
same way, with its grade unless `--grade` was given (`follow_light`, `a_new_match_in_process_takes_the_light_of_its_mission`).

## Shipped presets

`neutral` is today's light before the hemisphere (the renderer's default; a test pins it to
`Lighting::default()` and `LightParams::DEFAULT`) with the `neutral` grade. `day` (grade `bleach`), `overcast`
(grade `overcast`) and `dusk` (grade `dusk`) have a stronger sun than the old default, a darker ground ambient
and a team colour muted to 0.9 saturation and 0.95 value. They were tuned for readability, see below.

### The looks of 2026 (WP11.18a)

`clear_day`, `low_dusk` and `grey_day`, each with the grade of its name, follow `day`, `dusk` and `overcast`, which stay as they were, bit for
bit. They differ in three things: a stronger sun against a darker, bluer sky (light over 1 is allowed now, the grade's tone curve rolls it off:
`grade_look.md`), a shadow on the ground that is deeper and softer than the one on units (`shadow_look.md`), and no war-grade greying. `low_dusk` is
another time of day and not a yellow day: the sun stands at 21 degrees, shadows are 2.59 m per metre of height against 1.26 by day
(`the_low_dusk_is_another_time_of_day_than_the_clear_day`), and the sunlit road and rock differ by dE 12.6 and 10.1 from those of `clear_day`
(`the_sunlit_road_and_rock_of_the_low_dusk_are_not_those_of_the_clear_day`, at least 9). New presets stand at the end of the file, so the order and
the F1 button's cycle of the older ones are unchanged.

| | sunlit body dE (limit 12) | under the occlusion's floor 0.85 | stripes (limit 30), sun / floor |
|---|---|---|---|
| `clear_day` | 15.1 | 14.3 | 32.5 / 30.3 |
| `low_dusk` | 15.3 | 14.4 | 32.6 / 31.7 |
| `grey_day` | 14.0 | 12.8 | 34.6 / 32.7 |

The team colours on structures (`structures_v6.rs`, `TEAM_DE`) lie further apart than in the look each follows, but for the upright faces of
`low_dusk` (4.23 against 4.53). The grass keeps more colour than the older looks allow (saturation 0.556, 0.644, 0.553; the rule of at most 85 %
of the neutral grass is for the older looks, the new ones are pinned): the grass texture is a fresh green, and less
colour on the grass alone costs cases in the shade.

In `clear_day` the grass is as muted as in `day`: mean colour of plain grass in the game's picture (map m1, zoom 0.30)
`day` (79, 89, 44), HSV saturation 0.504; `clear_day` (80, 88, 44), 0.503. The green band of its grade is centred on 95 for that (the grass has hue 73;
the road and the ore lie outside the band). An overall saturation above 1 would
win back cases in the shade, but it makes a kink in the grade that the 33-step table on the graphics card misses by up to 21 of 255.

## Readability under the shipped looks

`terrain_readability.rs`, `every_shipped_light_with_its_grade_keeps_the_three_limits`: for each shipped light
with its grade and its muted team colour, against all 18 terrain pictures, 27 unit models in 3 levels of
detail at two camera pitches, and the 8 team colours: body mean dE >= 12, no more than half of a body within
dE 12 of the terrain, team stripe dE >= 30. The limits are those of the ungraded test, which is unchanged.
No exception list is needed. The margins are small on the stripes (smallest 30.9) and the mute is what is
paid for them: at saturation 0.85 and value 0.95 the day look already has stripes at 28.5 (measured while
tuning), so a stronger mute fails the test and the limit wins.

## Windows (WP11.11r)

In the dusk presets and the start menu's staged light the window panes of the v6 buildings light up. Presentation only.

- **Data.** A preset's `light.windows` (`glow` the light a lit pane adds, `share` the share of panes lit). Only
  `dusk`, `low_dusk` and the staged `menu_dusk` (with the values of `low_dusk`) have it; `clear_day`, `day`, `overcast`,
  `grey_day` and `neutral` keep dark glass. `menu_dusk` had none until WP11.17d2: the backdrop (WP11.17d) and the window
  light (WP11.11r) were merged side by side, so the buildings behind the menu had dark windows.
- **Which triangles are glass.** A painted model has one image and one material, so the glass cannot be read from
  the file. `assets/config/window_panes.ron` lists a box per pane, written from the model recipes (the pieces of
  `arch_glass`); the loader (`sf_render::windows`) gives the triangles inside a box the team weight `-(1 + code)`: the pane and the
  corner's place on it.
  The models, the vertex layout and the draw calls are unchanged. A changed recipe makes
  `window_panes_file_is_current` fail; `SF_WRITE_PANES=1` on that test writes the file again.
- **Who is lit.** Only the finished, damaged and heavily damaged models have panes: foundation, scaffolding and
  ruin stay dark, and so does a building that is gone. A model drawn dimmed (out of sight, remembered in the fog)
  or singed stays dark, as do a fog ghost and a building that comes down (`Motion::with_dark_windows`). Which panes
  are lit is a hash of the pane's number in its model file and the building's place: it holds while the building
  keeps its model, but can change when damage swaps the model, whose list of panes is another one.
- **Frames.** The Meridian glass has its frame in the texture. The Veyran openings are painted dark, so the shader
  gives them a dimmer room light (`opening`, a factor on `glow`), draws two uprights (`upright` from the sides)
  and a crossbar (`transom`, height above the foot) of half width `bar`, and lets the light fall off downwards
  (`falloff`), all from the place on the pane.
- **Gaps.** Buildings still drawn with set v5 models (Veyran construction center, vehicle factory and radar)
  have no panes. Power and damage do not switch windows off. A lit pane does not light the ground and is
  not a bloom source. Only the levels of detail that keep a pane's triangles light it: LOD2 (under 30 px) has no
  lit pane in any model, and LOD1 loses some (12 of 43 on the Veyran barracks, 7 of 16 on the heavily damaged
  Veyran refinery).
