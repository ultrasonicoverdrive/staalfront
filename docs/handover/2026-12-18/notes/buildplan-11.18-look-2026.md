# Look audit 2026 and build order (23-12-2026, base 86e5fe8b)

**Where this audit differs from `buildplan-11.18ab-light-haze.md` or from the hand-over, those count:** haze (11.18b) goes before light (11.18a), the shade ratio by day is 0.40, and the orange ore (#305) is in `main`.

Legend: **[M]** = measured figure recorded in the repo's rule docs (I ran nothing myself), **[R]** = read in code/config/docs, **[G]** = my guess. All hours and all new GPU costs are [G]. "Reference card" = the bench card named in `docs/rules/*_look.md`.

## 0. Verdict in five lines

1. At start zoom the picture is **dated mainly because of light, not content**: flat, low-contrast, olive-grey. `wp11.17i-2/no_hud_1920x1080.jpg`, `wp11.11j2b/tufts_far_pitch.jpg`.
2. Causes I could read: day sun 1.0 against sky ambient 0.22-0.30 with shadow strength 0.6, so a shadow keeps roughly half its light [R `light_look.ron`]; the sun stands at about 51 degrees, so shadows are short; the grade clamps at 1.0 with no tone curve [R `post.wgsl`, `grade_look.md`]; bloom takes glow-class particles only [R `bloom_look.md`]. Day and dusk are nearly the same picture (`wp11.11k3a/day_zoom0.3_before_after.jpg` against `dusk_zoom0.3_before_after.jpg`), so "light per mission" does not read yet.
3. The second thing the eye catches is the **green haze discs** round every unit and structure (`no_hud_1920x1080.jpg`, `tufts_units.jpg`), still visible after k3a.
4. Third: the **ground is an empty sheet** with soft blobs: no roads, no trees or props on the match map, hard square aprons, the map ends in a flat blue void (`wp11.12l-6/sf_game_base_two_teams_start_zoom.jpg`).
5. There is a lot of GPU room: whole-frame GPU p99 was about 2.0 ms before the look lane [M], AO plus composite adds about 1.1 ms p99 [M], bloom 0.06 [M]. The frame is CPU-bound near 6 ms [M]. The engine can afford everything below.

## 1. Audit per part

| Part | Verdict | Judged from | What dates it most | Fix | Engine needed | GPU ms [G] | Hours [G] | Depends on | Already planned |
|---|---|---|---|---|---|---|---|---|---|
| Light, shadow, AO, reflections | **dated** | `wp11.17i-2/no_hud_1920x1080.jpg`, `wp11.11k3a/*` | 1 flat sun-to-shade ratio, pale short shadows; 2 day = dusk; 3 buildings not grounded | Raise sun/ambient ratio, lower sun to 35-40 degrees, shadow strength 0.8+, wider soft edge on ground than on units, presets that really differ; AO a little stronger under structures | Data plus a per-receiver softness field; no cascades needed at start zoom (one 2048 map over a 60-90 m footprint is about 3-5 cm a texel [G]) | 0.0 | in 11.18a | readability pins | 11.11m (cascades): defer |
| Tone mapping and grade | **dated** | `wp11.11l/game_dusk_bloom_on_zoom0.12_shotstick420.jpg` | 1 hard clamp at 1.0: fire and flashes are flat yellow discs; 2 bleach grade greys everything; 3 bloom ignores bright surfaces | Filmic curve with a shoulder (an openly published neutral or AgX-style curve) baked into the existing LUT behind a log shaper covering 0..8; bloom threshold on scene light above 1 | `post.wgsl`, `grade.rs`, `grade_gpu.rs`, `bloom.wgsl` | 0.02-0.05 | 8 (with light) | none | not planned |
| Haze | **dated** | `wp11.11j2b/tufts_units.jpg`, `no_hud` | 1 saturated disc round each unit; 2 haze greys the near field of a steep camera | Haze from height and far distance only, zero at and before the focus at zooms up to about 0.5; the island and mask then only work at far zoom | `composite.wgsl`, `haze.rs`, `haze_look.ron` | 0 (saves about 0.05) | 5 | 11.18a | k3b (16 h): replace |
| Terrain and roads | **mixed** | `wp11.11j1b/earth_units_start_zoom.jpg`, `tufts_far_pitch.jpg` | 1 no macro variation, blob patches; 2 no roads or tracks worn in; 3 hard apron squares, map edge void | Low-frequency colour/brightness breakup and hollow darkening baked into the weight mask; road/path layer; ragged dirt edge on aprons; static map decals; ground past the map edge | `terrain.wgsl`, `terrain_splat`, `decal.rs` (third fixed list) | 0.05-0.1 | 10 | 11.18a | j3 (tracks/wear), P5 static decals (article check) |
| Vegetation | **mixed** | `tufts_units.jpg`, `wp11.12o/props_shelling_t00600_round3.png` | 1 match maps have no trees or hedges; 2 tufts read as even noise at start zoom | Put the v6 props on the maps; tuft clumps later | none | 0.1-0.3 (4,000 trees 0.2-0.3 [M]) | 10 | props set | 11.14g; j2c (defer) |
| Ore | **dated in main** | `no_hud`, `earth_units_start_zoom.jpg` | Flat repeating two-tone tile, no relief | In flight | - | - | - | - | #305 j4a, j4b |
| Water | **dated** | `j3b/bridge_day.png`, `sf_game_base_two_teams_start_zoom.jpg` | 1 flat turquoise with drawn lines; 2 cartoon foam band; 3 no depth colour, no sky glint | Two scrolling normals, Fresnel to sky colour, sun glint, depth tint from shore distance, foam fronts, wet edge. No mirror pass, no refraction | `terrain.wgsl` | 0.1-0.3 | 10 | 11.12s water tiles | 11.11n2 |
| Tanks and vehicles | **mixed, near modern close up** | `tufts_units.jpg`, `j3b/bridge_day.png` | 1 at start zoom the specular and normal detail do not show [M: on/off small]; 2 no dirt tie to the ground; 3 no damage state seen | Comes mostly from light (11.18a); later soot/damage and stowage | none now | 0 | 0 | 11.18a | 11.12q, t, v (defer q and v) |
| Wrecks and rubble | **dated** | `wp11.12p/after_t600/zoom_0.12.png` | Flat dark grey unpainted set_v5 hulks, no scorch paint, no fire | v6 wrecks from the unit's own model: burnt paint layer, bent parts, fire anchors | generator only | 0 | 8 | q2 for fire | 11.12n, 11.14l |
| Buildings and construction | **mixed** | `wp11.12l-6/sf_game_power_plant_intact_close.jpg`, `construction_center_heavily_damaged_zoom_012_after.jpg` | 1 nothing moves, no smoke, no lit windows; 2 soft textures close up; 3 masts and wires break into dots | Wind on loose parts, chimney smoke and steam anchors, emissive windows; thin-line widening; tiling detail layer close up. Construction stages not seen in any picture: unverified | wind reuses the foliage sway weight (vertex colour alpha) [R look-v2 10.2]; emissive is r2 | 0-0.05 | 8 | none | 11.12l/m, r2; wind not numbered |
| Infantry | **dated in main** | `tufts_units.jpg`, `wp11.11l2/riflemen_dusk.jpg` | Block figures, stiff pose, flat shading | In flight | - | - | - | - | 11.13a/c/b |
| Smoke, fire, explosions, dust, tracers | **dated** | `wp11.11l/game_dusk_bloom_on...jpg`, `wp11.12p/after_t600/zoom_0.12.png`, `wp11.14j/house_smoke_t00031.png`, `wp11.11q0/dust_after_day.jpg` | 1 every effect is a soft round dot; 2 fire is one orange blob; 3 no light cast, no debris, no shock ring | Sprite atlas with flipbook frames, motion (drag, rise, turn), fire inside the smoke pass, then the effects data; fill budget | q1 (CPU pool stays; GPU particles not needed at 4,096) | 0.4 typical, 2.0 worst | 5 + 14 + 8 | 11.12s | 11.12s, q1, q2 |
| Damage on units and ground | **mixed** | `wp11.11q0/dust_after_day.jpg` (two scorch marks), damaged structure pictures | 1 scorch marks are plain dark ovals; 2 no damage look on vehicles seen (unverified) | Crater decal with normal, damage smoke by health, soot | decal normal channel | 0.05 | in q2/j3 | q1 | q2, j3 |
| Anti-aliasing | **mixed** | `no_hud` (radar mast), `power_plant_intact_close.jpg` | Thin geometry dotted; picture slightly soft | Keep MSAA 4 plus alpha to coverage; widen sub-pixel lines to one pixel with alpha fade; light contrast-adaptive sharpen after the grade. No temporal AA: ghosting on small movers, and it fights the forward MSAA path | `scene.wgsl` vertex stage, `post.wgsl` | 0.1 | 5 | 11.18a | not planned |
| Camera feel | **not judged** (stills only) | `camera.ron` [R] | Easing exists; no shake on heavy blasts read | Small shake and recoil kick, in q2 | `sf_game` only | 0 | 3 | q2 | none |
| HUD | **mixed in main, modern in the mock-up** | `wp11.17i-2/mixed_group_1920x1080.jpg`, `notes/hud-2026-before-after.jpg` | Flat plates, bare words, map without terrain | In flight | - | - | - | - | 11.17m |
| Menus | **dated** | `wp11.17a/r2_start_menu_after_t00001.jpg` | 1 a button list over a blurred test scene with placeholder cubes; 2 no title art; 3 no motion | A staged base scene with slow camera drift behind the menu, title lock-up, the HUD 2026 plate | none | 0 | 8 | 11.17m plate, 11.18a | menu-plan b-f |
| Briefings | **mixed** | `wp12.7-1/p1_table_lamp_before_after.png` (one crop only) | Low panel resolution; cannot judge motion | Leave until the game picture is done | none | 0 | - | - | Canva-parts PR |

## 2. Order (at most 12), by lift of the start-zoom picture per hour

In flight and not counted: #305 ore, 11.17m HUD, 11.13c/b soldiers, harvester load, j4b crystals. New numbers use the free series **11.18** [R: no 11.18 in PLAN.md or docs].

| # | Package | Scope | Files | Acceptance | Risk | H |
|---|---|---|---|---|---|---|
| 1 | **11.18a light, tone curve, grade** | Section 1 rows "light" and "tone"; `tonemap: none` keeps the old picture bit for bit | `light_look.ron`, `grade_look.ron`, `grade.rs`, `grade_gpu.rs`, `post.wgsl`, `bloom.wgsl`, `sun_shadow.rs` | Shadow-to-sun luminance on grass at most 0.35 by day; a colour of 4.0 maps below 1.0 and above a colour of 1.0; day and dusk mean hue differ by a pinned dE; body dE tiers hold. Picture: `no_hud` scene, day/dusk/overcast, before/after | Every readability pin and many goldens move | 8 |
| 2 | **11.18b haze by height and far distance** | Replaces k3b | `composite.wgsl`, `haze.rs`, `haze_mask.rs`, `haze_look.ron` | At zoom up to 0.5 the picture with haze on equals haze off within 1 dE everywhere; far zoom keeps its haze. Picture: `tufts_units` scene with no disc | Low | 5 |
| 3 | **11.18c ground dressing** | Macro breakup, road layer, ragged aprons, static map decals, ground past the map edge | `terrain.wgsl`, `terrain_splat/*`, `decal.rs`, `decal.wgsl`, `sf_fx_gen`, map files | No 64 m window of grass has a luminance spread under a pinned floor; apron edge is not a straight line over 2 m; no pixel past the map edge shows the clear colour. Picture: whole base at start zoom | Tiling pins, readability on roads | 10 |
| 4 | **11.14g props on the match maps** (existing) | Trees, hedges, fences, rocks, houses placed; presentation first if the sim half waits | map files, `prop_defs.ron` | At least N props in view at each start position; frame p99 unchanged within 0.5 ms. Picture: same base view | Pathing and AI (11.14h) | 10 |
| 5 | **11.18d buildings alive** | Wind on flags, tarps, wires, antennae; chimney smoke and steam anchors; owner's ask | `tools/sf_model_gen` (sway weights), `scene.wgsl` vertex stage for static meshes, `prop_fx.ron` | A tarp vertex moves 2-8 cm at wind 1 and 0 at wind 0; walls move 0. Picture: three-frame strip | Shadow of moving parts; goldens of structures | 8 |
| 6 | **11.12s fx atlas, then 11.11q1 particle v2** (existing) | Flipbook sprites, motion, fire in the smoke pass, fill budget | `sf_fx_gen`; `effects.rs`, `smoke.rs`, `smoke.wgsl`, `effect.wgsl` | Tests of the plan; fill budget holds GPU p99 under the cap with 1,500 puffs. Picture: tank fight at zoom 0.12 and 0.30 | Overdraw (the one measured cap breaker [M]) | 5 + 14 |
| 7 | **11.11q2 effects data** (existing) plus shake and damage smoke | Explosions with core, fireball, smoke, debris, ring; crater decals; camera kick | `effects.ron`, `sf_game` feeds, `decal_look.ron` | Each weapon class has its own effect; shake under a pinned pixel limit and off by setting. Picture: strip of one shell hit | Readability within glow | 8 |
| 8 | **11.12n wrecks v6** (existing) | Burnt versions of the units' own models, fire anchors, rubble v6 | `tools/sf_model_gen`, `wrecks.ron` | Wreck silhouette matches its unit within a pinned share; dE against live units at least 12. Picture: `after_t600` scene | Low | 8 |
| 9 | **11.11n2 water** (existing) | Section 1 row | `terrain.wgsl`, `terrain_look.ron` | Plan's tests. Picture: bridge scene, day and dusk | Shares `terrain.wgsl` with 3 | 10 |
| 10 | **11.11r1 local lights and flashes** (existing), r2 after | Muzzle, blast and fire light on ground and bodies; later lit windows and a night preset | `scene.wgsl`, `terrain.wgsl`, new light module | Plan's tests. Picture: dusk fight | Heavy; `Globals` copies | 14 |
| 11 | **11.18e sharp and clean** | Line widening, sharpen after grade, tiling detail layer on models close up | `scene.wgsl`, `post.wgsl`, `surface_look.ron` | A 1 cm wire at start zoom covers every pixel along its length; shimmer test stays under its limit. Picture: radar mast crop | Sharpen lifts grain and UI edges (apply before UI) | 7 |
| 12 | **Menu backdrop and skin** (menu-plan b-f, existing) | Staged scene behind the menu, title, HUD 2026 plate | `sf_game` menu, `menu_look.ron` | No placeholder primitive in the backdrop; 12 px text floor. Picture: start menu | Needs 11.17m plate | 8 |

Total about 115 h [G]. WP1.19 (GPU spans, 6 h) should land before step 6 so the budget below is measured per pass.

**Side by side (two builders, no shared files):**
- 1 beside 11.12s (generator only).
- 2 beside 8.
- 3 beside the content half of 5 (generator); the shader half of 5 after 3.
- 6 (q1) beside 4.
- 7 beside 12.
- 9 beside any generator work; 10 and 11 alone.
- Steps 1, 2, 3, 9 all move `terrain_readability.rs` and the terrain or haze pins, as do #305 and the queue rows 2-5 of the hand-over: strictly one after the other, and 1 only after #305 merges.
- No two of 1, 2, 3, 6, 9, 10, 11 together: each edits `renderer.rs` or the same shaders.

## 3. Frame-time budget, 1080p, MSAA 4, reference card

| Pass | Today | After the 12 | Source |
|---|---|---|---|
| Shadow + scene + grade, before the look lane | 2.0 p99 | 2.0 | [M] `smoke_look.md`, `decal_look.md` |
| AO + composite (haze inside) | 1.1 p99 | 1.0 | [M] `haze_look.md` (at 1600x900) |
| Bloom | 0.06 p99 | 0.1 (threshold path) | [M] / [G] |
| Normal/rough maps | 0.01 | 0.01 | [M] `surface_look.md` |
| Track decals, full ring | 0.35 p99 | 0.4 | [M] |
| Terrain splat + tufts | 0.5-0.9 | 0.6-1.0 | [G], cost table not read |
| Tone curve, sharpen | 0 | 0.15 | [G] |
| Props and trees | 0 | 0.3 | [M-based: 4,000 trees 0.2-0.3] |
| Particles v2 with fill budget | small | 0.4 typical, 1.5 worst | [G] from the plan; 1,500 uncapped puffs were +5 ms [M] |
| Water | 0 | 0.1-0.3 | [G] |
| Local lights | 0 | 0.3-0.8 | [G] |
| **Sum** | **about 4-4.5** | **about 5.5 typical, 8 worst** | cap in the plans: GPU p99 8 ms, frame p99 12 ms |

60 fps leaves 16.7 ms; the frame is CPU-bound near 6 ms today [M], so the fill budget of q1 is the only real threat.

## 4. Drop or defer from the present queue

- **k3b haze rim (16 h): drop**, replaced by 11.18b (5 h).
- **j2c tuft atlas (14 h): defer**; at start zoom tufts already read as texture.
- **11.11m cascades: defer** until a far-zoom picture shows blocky shadows; take only the per-receiver softness, inside 11.18a.
- **11.12q detail maps on all vehicles, 11.12v stowage: defer**; the on/off difference at game zoom is small [M].
- **P2 ground normal map, 11.11u cull sizes, P6 texture compression: stay conditional.**
- **Not taken at all:** temporal AA, mirror or refraction water, volumetric haze, GPU particles, probe lighting (hemisphere ambient plus AO is enough for a top-down camera).
- **Keep:** WP1.19, 0.114f part 2, the rules packages (no picture, but cheap in the third slot).

## 5. Not verified

- I ran no build and no bench; every [M] is a figure recorded in the rule docs, some at 1600x900 and with a loaded laptop.
- No motion seen: camera feel, grass shimmer, wind, effect timing are unjudged.
- Not seen: PR 305, the HUD 2026 build, the new soldiers, harvester bins, any construction stage, unit damage states, more than one briefing crop.
- Whether the pink and yellow placeholder solids appear in real match maps or only in the crowd and menu scenes.
- The terrain splat and tuft GPU cost; the shadow texel size at start zoom is my arithmetic, not a measurement.
- The sim half of 11.14g and the exact content of menu-plan b-f were not re-read.
