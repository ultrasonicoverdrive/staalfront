# Build plan WP11.18c: the ground of 2026 (24-12-2026, base 8c2305b4)

Legend: **[R]** read in code, config, docs or pictures; **[M]** a figure recorded in the rule docs (I ran nothing); **[G]** my guess or arithmetic. All hours, all new numbers and all new GPU costs are [G]: start values for a builder, not results.

Target: a muddy, dense, lived-in battlefield, earthy and warm: grass broken by bare earth, wet ruts where traffic goes, frayed dirt round structures, litter of war. Today [R, pictures of the new light]: one green sheet, round brown and yellow discs, a pale grey net, a flat ochre slab, a striped red sheet, a white rim at the water.

## 0. What exists and is reused [R]

- **Five splat layers** for the grass family (`grass_green`, `grass_dry`, `earth_cracked`, `mud`, `stone_pebbles`), 512 px, albedo + height, normal + roughness, made by `tools/sf_terrain_gen`; height blend in `terrain.wgsl:428-506`. `mud` already has low roughness (89-153 of 255), so a wet sheen needs no new tile.
- **Weight mask**, 1 texel a metre, integer only, `sf_data::terrain_weights` from `terrain_weights.ron`: bands by distance to road, water, ore; three noise patches. Shares on m1: green 788, dry 127, earth 45, mud 37 permille.
- **Wear map** (R8, 1 texel a metre): the shader turns wear into earth, then mud (`terrain.wgsl:390-403`), tufts shrink on it. **Nothing writes it**: `Renderer::write_terrain_wear_rect` (`renderer.rs:2900`) has no caller in `sf_game`. This is the cheapest big win.
- **Ore path**: a tile laid on the family's earth with an edge frayed by two noises, patch offsets against the grid, a far blur (`terrain.wgsl:520-594`, `759-786`). The pattern for road and rock.
- **Decals**: aprons (plain rectangles, margin 1.2 m, `decal_feed.rs:139-158`), scorch, crater, a track ring of 3,072 pieces that fade after 45 s. Four atlas kinds. No static list.
- **Tufts**: 8 atlas cells, thinned on bare ground and on wear, hidden in structure footprints.
- **Maps** [R]: `map.ron` holds size, height scale (0: m1 and m2 are flat), height, material and terrain files; `terrain.png` is one pixel a 4 m cell. m1: 96 x 96 cells, grass 8,537, water 253, rock 252, ore 174, **no road, no bridge**. m2: 112 x 112, road 96, water 848, rock 408, ore 174, bridge 48. No seed, no decal or wear layer, no structures (those are sim state).
- **Probes** in `terrain_readability.rs`: `splat_layer_margins_report`, `the_rifleman_has_room_on_cracked_earth`, `tufted_grass_keeps_the_body_limit_of_12`; `probe_the_shade` (`SF_SHADE_PROBE`, `SF_SHADE_ONLY`) exists only on the light branch, so 11.18c starts after 11.18a merges.

## 1. Cause and solution per defect, cheapest first

**1. Even green carpet.** Cause: patches only start at 620 to 780 permille of the noise (`terrain_weights.ron` `patches`), so 79 % is one tile; the one slow variation is 8 % at 24 m (`terrain_look.ron:144-149`, `terrain.wgsl:508-511`).
- a. Data: thresholds down to dry 480..640, earth 640..760, mud 800..880. Target shares about 55/25/12/8. My arithmetic puts the far mean near (85, 88, 36), about 11 RGB from the grass colour; the per-map bound is 20 (`splat_far_mean_of_grass_areas_stays_within_bounds`).
- b. Shader, no texture sample: two octaves instead of one, `v = 0.6 * noise(p / 61) + 0.4 * noise(p / 13)`, amount 0.16, plus a hue lean `mix((0.95, 1.0, 1.05), (1.07, 1.0, 0.86), v)` so slow fields run cooler and warmer.
- c. Later, only if still flat: tuft clumps (deferred j2c).

**2. Round, pointed, smooth patches.** Cause: two-octave value noise through a smoothstep gives discs; the mask is filtered at 1 m and `height_sharpness` is 0.15, so edges melt.
- a. Generator: warp the lookup, `x' = x + warp * (n1 - 512) / 512`, same for z with another salt, `warp_m: 9`; add a third octave at a quarter of the period. New keys per patch `warp_m` (0..=32) and `octaves` (2..=3); 0 and 2 give today's mask bit for bit.
- b. Shader: fray each weight as the ore edge does, `w += 0.5 * w * (1 - w) * (noise(p * 1.7) - 0.5)`, then `height_sharpness` 0.15 to 0.07 so the tile's own height cuts the edge.

**3. "Paving".** It is the **rock** type [R: `terrain_look.ron:103-107`, grey with `Cracks`], not paving. Cause: a 128 px tile with one ridged noise at 8 periods (`terrain_look.rs:616-619`) repeating every 4 m; the edge is the 2 m ramp with a wobble of one frequency (`terrain.wgsl:653-668`); rock has no height, so the blend uses a constant 0.5 (`terrain.wgsl:718-723`).
- Solution: a generated `rock` tile (angular slabs 0.6 to 2.5 m, dark gaps, strong normal, mean kept near (146, 142, 136)) drawn through the ore path with fill 1: patch offsets, edge frayed by two noises, rubble of `stone_pebbles` in a 2 m band (a new band `near: ["rock"]`, `reach_dm: 25`, `max: 200`; the validator forbids `StonePebbles` in bands today, lift that). It must read as closed: lightest ground on the map, hard dark foot.

**4. Flat ochre road, wavy edge.** Cause: plain `Noise` at contrast 0.12 on (180, 146, 92) (`terrain_look.ron:87-91`, `terrain_look.rs:615`); the edge is the same single-frequency wobble.
- Solution: a generated `road` tile of packed earth: two rut bands 1.8 m apart, stones pressed in, darker damp middle. Start means to try: (150, 118, 78), (138, 106, 70), (160, 128, 84); take the darkest that passes section 3. Edge as the ore: frayed over 1.5 m, grass creeping in. Ruts follow the road: direction from the neighbour cells (east-west, north-south, or the tile turned at a corner). The existing road bands (earth 3 m, dry 8 m) stay.

**5. Bridge.** Cause: `Planks(8)`: bands of one colour each with a darker 14 % gap (`terrain_look.rs:627-645`), `flat`, no relief, 128 px.
- Solution: a generated deck tile: boards of unequal length with butt joints, gaps with height (so the normal map lights them), a worn pale lane in the middle, nail rows. Sampled directly, albedo + normal, no earth under it. Along the sides where the neighbour is water: a darker beam 0.5 m wide, and a shadow line on the water under it. Mean stays (88, 40, 30): the deck was moved there for readability in J3b.

**6. White rim, even waves.** Cause: `shore = 4 * l * (1 - l)` mixes a pale colour at 0.30 over the full 2 m ramp (`terrain.wgsl:790-791`, `terrain_look.ron:36-39`); `Ripples` is six sine periods a tile (`terrain_look.rs:620-626`).
- a. Shore: split the ramp. Land half: wet bank, albedo x 0.70, roughness 0.20 (the sky reflection already exists, `env_specular`). Water half: a thin foam line, `pow(shore, 6)`, broken by `noise(p * 2.3) > 0.45`, amount 0.14. No texture sample.
- b. Waves: leave to 11.11n2 (water), which replaces the tile. Changing the water texture here would move the gunboat pins twice.

**7. No sign of use.** Cause: no wear writer; aprons are rectangles; no static decals. All of it is computed, nothing hand-placed:
- **Structure skirts**: per seen structure, wear `0.42 * (1 - d / (3.0 + 2.0 * noise))` over distance d from the footprint; a tongue 6 m long before the side that faces the nearest road cell or, without one, the owner's nearest structure. The apron decal drops to opacity 0.5 with a frayed alpha.
- **Paths between buildings**: minimum spanning tree over one owner's seen structures, edges up to 48 m, wear 0.30, 2.5 m wide, centre line bent by a noise of 1.5 m.
- **Traffic**: each seen vehicle adds wear per 1.2 m piece of track (the track ring's own step): tracked 0.05, wheeled 0.03, a squad of foot 0.005, soft disc of 1.2 m. Cap 0.42 for all of this, under `wear_mud_start` 0.45: traffic gives bare earth, never mud (section 3). No decay in the first version. Harvester lanes come from this by themselves.
- **Wet ground and puddles**, no rain: `wet = smoothstep(0.62, 0.74, noise(p / 7)) * smoothstep(0.25, 0.40, wear + road_near)`; albedo x 0.72, roughness 0.12, normal flattened. Patches up to about 1.5 m, at most 4 % of any 16 m window. Zero samples.
- **Litter**: a third, fixed decal list built once per map from a hash of the cell: broken planks, rubble, old ruts, oil stains; denser within 12 m of road, rock and bridge; cap 512, never on water or in a cell centre of ore. New atlas cells from `sf_fx_gen`.
- **Fog**: wear and skirts only from what the player sees, as aprons and tuft blockers do. Wear is not saved; after a load, skirts and paths come back, traffic wear does not [G: accept].

**8. Meridian foot soldiers in shade on empty ore ground** (`ore0_tile`; the light branch pins 23 body cases and 1 close share in `clear_day`, 9 in `grey_day`, 2 in `low_dusk`). Cause: an empty field is cracked earth with ore dust (`terrain_look.ron:73`), and the sand tunic is near it; in shade both darken. J1b showed that redder earth widens the gap.
- Solution, data only: `dust_tint` (1.19, 0.92, 0.84) toward (1.28, 0.90, 0.76) and `dust_amount` 0.45 toward 0.60, in steps. The rule "empty field within dE 4 of `earth_cracked`" widens to 7 [G; orange dust round a field is the owner's wish]. The earth tile itself stays: every other ground leans on it.

## 2. Packages

Each: one branch, one PR, 3 to 5 h. **Step 0 of every package is the look step**: after the first change that shows, one picture of the real game (`sf_game --shots`, map m2, `clear_day`, zoom 0.30, no HUD) to the orchestrator, before any measurement or pin work. A no stops the package.

**c1 Broken ground (5 h). Biggest change on m1 and m2: every screen is mostly grass.** Defects 1, 2, 8.
- Files: `terrain_weights.ron`, `sf_data/src/terrain_weights.rs` + tests, `terrain.wgsl` (variation, fray), `terrain_look.ron`, `terrain_gpu.rs` (uniform), `terrain_readability.rs` (pins only), `docs/rules/terrain.md`.
- Tests and mutations: no 64 m window of grass has a luminance spread under a pinned floor (mutation: amount 0). A patch outline is not round: perimeter squared over area at least 2.5 times a disc's (mutation: `warp_m` 0). `warp_m: 0, octaves: 2` gives the old five hashes (mutation: warp applied anyway). The far-mean bound holds on m1, m2 and the generated map. The generator still uses no float. Shimmer no worse than 1.1 times today at zoom 0.3 and 0.6. `ore0_tile` lines shrink or stay.
- Stop: far mean over 18 RGB from the grass colour, or tuft count on m1 under 60 % of today's 297,231: raise green again.
- Pictures: m1 and m2 start view, the units and fight scenes, zoom 0.30 and 0.12, `clear_day` and `low_dusk`, before and after.

**c2 Ground in use (5 h).** Defect 7 but litter. The wear map gets its writer.
- Files: new `sf_game/src/wear_feed.rs`, `decal_feed.rs` (apron opacity, tongue), `decal.wgsl` (frayed apron alpha), `terrain.wgsl` (wet term), `terrain_look.ron` (`wet`), `decal_look.ron`, runner wiring.
- Tests and mutations: wear under a tank after 10 passes is 0.42, never more (mutation: cap dropped, which lets mud in). An unseen structure and an unseen vehicle write nothing (mutation: all views). Apron edge is not straight over 2 m. Path tree: three structures give two paths, none over 48 m. Wet share of any 16 m window at most 4 %. Upload at most 16 KiB a frame, dirty rectangles only. A scene with no structures and no vehicles is bit-identical to c1.
- Stop: frame p99 up by more than 0.3 ms in the fight bench; then stamp per tick, not per frame.
- Pictures: base at tick 1 and after 600 ticks of harvesting; fight scene.

**c3 Road and rock (5 h, hard: [xhigh]).** Defects 3, 4. The ore path made general.
- Files: `tools/sf_terrain_gen` (kinds `Road`, `Rock`), `terrain_gen.ron`, splat manifest, `terrain_splat.rs`, `terrain.wgsl` (overlay table per layer: tile, edge numbers, turn), `terrain_gpu.rs`, `terrain_look.ron`, `terrain_readability.rs` (grounds `road_tile`, `rock_tile` in the list at line 353).
- Tests and mutations: `--splat off` is bit-identical (mutation: overlay on without the tiles). Grid strength of both tiles under 0.10 with the measure of the photo tests. Ruts run along a straight road (mutation: turn ignored). Road edge not straight over 2 m and not periodic. Minimap rules untouched.
- Stop: a body under 12 on `road_tile` in any shipped light: try the next lighter mean; none passes, keep the old colour and ship relief only.
- Pictures: the m2 road with a column on it; a rock field on m1.

**c4 Bridge and shore (4 h).** Defects 5, 6a.
- Files: `sf_terrain_gen` (kind `Deck`), `terrain.wgsl` (deck, side beam, shore split), `terrain_look.ron` (`edge`), `terrain_readability.rs` (`bridge_tile`).
- Tests and mutations: deck mean within 2 dE of (88, 40, 30). The beam appears only where the neighbour is water (mutation: every border). No shore pixel lighter than luma 150 (mutation: old mix). Foam covers 30 to 60 % of the shore's length. Water away from the shore bit-identical.
- Stop: a new case on the bridge in the shade list.
- Pictures: the bridge scene, day and dusk.

**c5 Litter of war (4 h).** Defect 7, rest; optional last part: ground past the map edge (clamp exists in `cell_at`, check the clear colour never shows).
- Files: `sf_fx_gen` (atlas cells), `decal.rs` (static list), `decal/atlas.rs` (kinds), `decal_look.ron`.
- Tests and mutations: same map, same list (mutation: seed out). None on water or under a seen structure. Cap 512. Each decal within 6 dE of the ground under it, so litter never reads as a unit; no decal over 3 m.
- Stop: decal GPU p99 over 0.45 ms with the track ring full.

## 3. Readability

The body limit of 12 in the sun and every pinned shade list stay or shrink; no package may add a line.

| New ground | Risk | Guard |
|---|---|---|
| More bare earth (c1) | Known weak case: Meridian rifleman 12.6 in the sun on `earth_cracked` [M] | Tile unchanged; only its share grows. Run the cracked-earth test first |
| Redder dust on empty ore (c1) | Vermilion stripe near orange (limit 30) | Stripe test on `ore0_tile` in every light |
| Worn earth (c2) | Same as bare earth | Same tile, no new colour |
| Mud | Heavy tank only dE 1.5 to 3.4 on pure mud [M]; no test measures mud today | Traffic capped under the mud start; mud stays the water band plus small patches. Add `mud` to the measured grounds as a **report**, and pin its area share instead of a body limit |
| Wet ground (c2) | Darker brown against Meridian olive and Veyran charcoal | Patches up to 1.5 m, 4 % of a window: no vehicle fits on one. Measure a rifleman on `earth x 0.72`; under 12, lift the factor to 0.80 and let the sheen carry it |
| Road tile (c3) | Sand tunic (150, 130, 95) between ochre and earth | Three candidate means; redder and darker is the safe side |
| Rock, deck (c3, c4) | Low: means kept | In the ground list, measured by every existing test |
| Litter (c5) | Mistaken for infantry | Size and dE caps |

**Early test, minutes not the full run:** after the first colour change run only `the_rifleman_has_room_on_cracked_earth`, `tufted_grass_keeps_the_body_limit_of_12`, the ignored `splat_layer_margins_report` (prints every light) and `probe_the_shade` with `SF_SHADE_ONLY=1` for `clear_day`, `grey_day`, `low_dusk`. The full file runs once, at the end.

## 4. GPU budget, 1080p, MSAA 4, reference card (GTX 1650 class)

Texture fetches per pixel today, counted in `terrain.wgsl` [R]:

| Pixel | Fetches |
|---|---|
| Grass, two layers active | 4 index + mask + wear + 2 albedo + 1 far repeat + 2 normal + 9 shadow + fog = **21** (15 with one layer, 29 with four) |
| Road, rock, water, bridge inside | 4 index + 1 + 9 shadow + fog = **15** |
| Full ore | 4 index + 2 to 4 ore + 9 shadow + fog = **16 to 18** |

Recorded [M]: a full screen of grass 1.07 ms (1.32 with 4 samples), of ore 1.02 (1.27), of painted ore 0.32 (0.54); tufts +0.16; track ring full 0.35 p99. The card behind those figures is called "laptop GPU" in the doc: not confirmed to be the reference card.

After [G]: c1 adds no fetch but more pixels with three layers (+2 fetches on about a third of the grass): +0.10 ms. c2: no fetch (wear is read already): +0.02, plus the upload on the CPU. c3: road and rock go from 15 to 17 to 19, worst case a full screen of rock +0.7 ms, typical +0.05 (rock is 3 % of m1). c4: +2 on the deck, shore free: +0.01. c5: one more instanced draw: +0.05 to 0.10. **Terrain and decals typical about 1.9 to 2.2 ms against 1.7 today**; the plan's cap is GPU p99 8 ms.

Drop first, in this order: (1) the second patch sample of road and rock at far zoom; (2) the far repeat sample on grass (a noise can stand in); (3) litter count 512 to 256; (4) normal fetch for layers that are not leading; (5) last, the 9 shadow taps on ground to 4: the largest single item, but it belongs to the light.

## 5. Simulation and passability

`sf_sim`, `sf_math`, `sf_ai` are untouched; no checksum moves; `sf_data::terrain_weights` stays integer only. Terrain types, costs and the minimap colours do not change.

New test, c1 onward [G numbers]: at zoom 0.30 the 16 m window means of road, open ground, rock, water and ore are pairwise at least 15 dE apart in every shipped light, and wear, wet and slow variation move a window mean of one type by at most 6 dE. Worn earth stays at least 10 dE from the road tile: a worn path is darker and has no ruts, so it does not promise road speed. I read "rough" as open ground with the slower ore; no type of that name exists [R].

## 6. Order against other work

1. **First: the speed-up of `terrain_readability`** (0.114f step 7, 2 h). All five packages run and edit that file; landing it later means a rebase per package.
2. **11.18a and 11.18b merged** before c1: the shade probe and the new pins live there.
3. c1, c2, c3, c4, c5 **strictly one after the other**: all edit `terrain.wgsl` or the readability pins. Same for 11.11n2 (water): after c4, and it takes over the waves.
4. **Side by side**: HUD beside any of them (c2 only if the HUD PR leaves the runner wiring alone). Props 11.14g (map files, prop defs) beside c1, c3, c4. Crystals j4b beside c1 and c2; **before c3** if it edits the ore part of `terrain.wgsl` or `terrain_look.ron` [G: not read]. c5 not beside the fx atlas package (both edit `sf_fx_gen`).
5. Sweep before review for c1 (five mask pins, many readability lines) and c3 (shader path made general). c2, c4, c5 go straight to review.

## 7. Not verified

- Nothing was built or run; every dE, share and millisecond marked [G] must be measured in the package.
- That the grey net in the pictures is the rock type follows from the look file and the picture, not from the scene file.
- The far-mean figure for the new shares is arithmetic in sRGB; the test blends in linear light.
- Whether the base, units and fight scenes of the pictures are m1 or m2 or a sandbox map: m1 has no road, so the road picture is not m1.
- `sf_terrain_gen` internals beyond its config and kinds; the decal atlas layout; what j4b and the HUD PRs touch.
- No textures are downloaded. Option only, needs the owner's yes: CC0 ground scans from ambientCG or Poly Haven (licence CC0 1.0, creators named on each asset page), graded onto our means as the photo tiles were. The plan does not need them.
- Clean-room: no EA, OpenRA or Relic code or data was consulted.
