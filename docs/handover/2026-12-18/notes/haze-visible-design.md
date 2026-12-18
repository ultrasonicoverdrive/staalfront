# Visible distance haze at the game camera without lowering a limit (design + brief WP11.11k-2)

Read-only research, 18-12-2026. Source read: `origin/wp/11.11k-haze` (PR #253) with git show/grep; no checkout,
no cargo, nothing measured by me. Every number marked "estimate" is my own arithmetic and must be measured by
the builder. No EA, OpenRA or Relic source was consulted; the techniques below are general rendering practice.

## 1. Why the current haze cannot show (facts from the branch)

* The composite haze mixes every pixel toward one colour: `pixel * (1 - amount) + colour * amount`
  (`docs/rules/haze_look.md`, "What it does"; `assets/shaders/composite.wgsl` `fs_both` / `fs_haze_only`).
* The readability test applies the same mix to the unit faces, the team stripe and the ground
  (`crates/sf_render/tests/terrain_readability.rs:770-862`, closure `hz` on all three), so unit and ground
  converge and dE shrinks by about `1 - amount`, more when the haze is brighter than the scene.
* The base margin is tiny: day 12.6 plain / 12.5 under occlusion 0.966, limit 12; stripe 30.9 to 31.0, limit 30;
  close share 0.18, limit 0.5 (haze_look.md, "Measured readability"). So the body limit is the binding one,
  the stripe second, the close share has room.
* Screen geometry I recomputed from `assets/config/camera.ron` (fov 45, pitch 45 to 80, smoothstep) at 1920 x 1080,
  in focus distances u: zoom 0.00: bottom 0.77, centre 1.00, top-third line 1.17, middle of top third 1.43,
  top edge 1.85, top corner 2.235 (matches the doc). Zoom 0.12: 0.78 / 1.00 / 1.16 / 1.41 / 1.79 / 2.16.
  Zoom 0.30: top edge 1.59, corner 1.92. Zoom 0.50: top edge 1.38, corner 1.67. Every ground pixel on the
  screen is playable ground, so a unit can stand in any haze the screen shows.

General bound that decides every option below: if the ground under a unit moves by `s` dE and the unit does
not move, the unit-ground dE changes by at most `s` either way (triangle inequality). With 0.1 dE of margin,
any haze that touches the ground a unit is judged against must either move that ground less than 0.1 dE or
move it in a direction that is measured to be away from every tight unit colour. A visible haze moves ground
by 4 to 11 dE (estimate, section 4). So the ground a unit is judged against cannot carry visible haze unless
the direction is proven favourable for every one of the 3060 cases.

## 2. What the render graph allows (file:line on `origin/wp/11.11k-haze`)

* One scene pass (`crates/sf_render/src/renderer.rs:2664`), colour `Rgba16Float` MSAA with resolve into the HDR
  target (`:2667-2669`), depth `Depth32Float` (`:52`), **no stencil** (`stencil_ops: None`, `:2691`).
* Draw order inside it: terrain (`:2698`), cell overlay (`:2709`), decals, contact shadows (`:2737`),
  static meshes then units with the **same** pipeline `self.pipeline` (`:2743`), skinned (`:2816`), running gear
  (`:2855`), cutout foliage (`:2892`, after the units), effects/tracers (`:2919`).
* After the pass: occlusion + composite, or the haze-only pass, on the **resolved, single-sample** HDR target
  (`:2938`, `:2945`), then smoke (`:2956-2972`), then icons.
* Colour targets are declared at 7 scene-pass sites: `terrain_gpu.rs:377`, `cell_overlay.rs:324`, `decal.rs:759`,
  `shadow.rs:210`, `renderer.rs:3789` (cutout), `:3916` (rigid, skinned, gear), `:4117` (effects).
* Contact shadows already give one ground-hugging instanced quad per drawn unit, sized from the model's bounds,
  not for icons or unseen units (`crates/sf_render/src/shadow.rs:1-12`, `renderer.rs:1928`, `:1936`).
* No pipeline uses a blend constant yet (grep `BlendFactor::Constant` / `set_blend_constant`: no hit).

Mask mechanisms, judged against that:

| Mechanism | Verdict | Reason |
|---|---|---|
| Stencil bit | reject | No stencil in `Depth32Float`; a format change touches every pipeline and every depth binding, changes depth-dependent goldens, and the composite draws on the 1-sample resolve so it cannot attach the 4-sample stencil for a test. Reading stencil as a texture at sample 0 gives a hard one-pixel fringe. |
| Units drawn after the haze | reject | The haze runs after the MSAA resolve; units cannot be added multisampled onto a resolved, hazed picture. Works only with MSAA off, which is not the shipped state. |
| Depth-prepass ordering | reject | Same problem; depth alone cannot tell a hull from a rock. |
| Haze inside the forward shaders (terrain, decals, statics, foliage; not units) | possible, not chosen | Exact under MSAA, but throws away the composite machinery of PR #253 (three states, haze-only pass, text-compared smoke functions), copies the haze into four more shaders, and cannot be reduced afterwards around a unit (needed, section 3). |
| **Second colour attachment `R8Unorm` ("haze mask"), multisampled, resolved** | **chosen** | The resolve gives fractional coverage at silhouettes, so no fringe; the composite reads one more texel; ground pipelines need no shader change (write mask empty or constant 0); units write through the same shader. |
| Mask in the HDR alpha | reject | The composite cannot sample the target it blends into, and fixed-function blending cannot form `dst * (1 - amount * mask)`. |

## 3. The options

Strength = haze amount a unit-free ground pixel can show at zoom 0.12. Cost class on a GTX 1650 at 1600 x 900, MSAA 4.

### (a) Haze on terrain, props, structures; not on units and their stripes (mask)
* Strength: unlimited by the pass itself.
* Limits: the test formula becomes "ground hazed by `a`, faces and stripe hazed by `a * unit_share`". By the
  bound in section 1 this does **not** keep the limits on its own: the ground moves 4 to 11 dE and whether dE
  grows or shrinks depends on the pair. Also dE is no longer monotone in `a` (the ground can pass closest to the
  unit colour at an intermediate amount), so a test must sweep amounts from 0 to the screen's worst, not only the worst.
* Cost: low. One more R8 attachment (5.8 MB MSAA + 1.4 MB resolve), one more texel load in the composite. Estimate 0.05 to 0.15 ms; to measure.
* Work: medium (section 5). Risk: units look pasted on when the ground around them is pale and they are not; the unit's contact shadow and occlusion get hazed while the unit is not.

### (b) Haze colour chosen per light so the ground moves away from the unit paints
* Needs (a) first (with both hazed, direction does not matter, they converge).
* Feasibility is uncertain and I could not measure it: the faction paints are low-chroma (olive, sand, grey) and
  a haze is low-chroma too, so "desaturate the ground" moves water toward the grey gunboat (0.5 dE of margin, join J3c
  in `docs/rules/terrain.md`) and "lighten the ground" moves dark grass toward every sand or grey hull. Units sit on
  both sides of the grounds in lightness, so no single colour is favourable for all pairs; only the tight pairs matter,
  and which they are is not in the docs (the test keeps them in `GradedMargins::unit_body`, it just does not print the minimum pair).
* Expected: a colour that keeps all 3060 cases will be near the scene's own tone and will allow a few percent, not 15 to 25 %. Useful as a tie-breaker, not as the mechanism.
* Cost: none. Work: small (a probe with a ground-only mode).

### (c) Height-only ground mist below hull height
* Physically a 0.5 m layer seen from 45 to 80 degrees is 0.5 to 0.7 m of path: invisible at any honest density. As an
  art layer it equals (a) with the lower hull, tracks and feet hazed too. Those faces are in the body mean, so it costs
  body dE that (a) does not. It also needs the terrain height under each pixel (the haze only has absolute `world.y`), or hills poke out.
* Good later as animated drifting patches for a dawn or overcast mission, built on the same mask. Not the base.

### (d) Depth without depth of field
* Stronger aerial perspective only beyond the playable rows: there are none on the screen (section 1). It would show only past the map edge and on empty pixels (`sky_amount`, shipped 0). Strength at game zoom: 0.
* Vignette-style far falloff (by screen row): a unit at the top stands in it exactly as in the haze, so the same limit
  problem; it is also not world-anchored. The existing haze is already constant per zoom in focus units, so this adds nothing once (a) exists.
* Light shafts: screen-space shafts need the sun on screen, which a top-down camera never has; shafts marched through the sun
  shadow map cost 1 to 2 ms at half resolution on a 1650 (estimate) and add bright light over units, the worst direction for body dE. Reject.

### (e) Combination that works: mask + clear island (recommended)
Ground-only haze by the mask (a), plus a soft **clear island** on the ground around every drawn unit: one more
instanced ground quad per unit (the contact-shadow quads' geometry, larger) writes "keep clear" into the same
mask, flat 1.0 out to the hull's silhouette reach and fading to 0 beyond. The unit, its stripe, its contact
shadow, its occlusion and the ground it is judged against are then one unhazed patch with a soft edge; haze
fills everything else.
* Limits: inside the flat part the ground is bit for bit the haze-off picture, so the three limits hold there
  exactly as without haze, for **any** haze colour and amount. This is proven by a GPU bit-equality test, not by a margin.
  The haze colour is then free to be a real air colour, which is what makes it visible.
* Strength: 0.15 to 0.25 at the top of the screen (section 4).
* Stated plainly, because a reviewer will ask: this reads the limit as "unit against the ground it stands on and
  directly against" (what `terrain_readability.rs` measures: one unit, one ground). Against hazed ground farther
  away the dE is not guaranteed; the brief has the builder **report** that number per light and use (b) to pick the
  colour that maximises it. If the owner wants the limits to hold against far ground too, the same sweep gives the
  allowed amount, and I expect it to be a few percent (not verified).
* Look risk: a slightly darker, more saturated pool around each unit at the top of the screen, and a parted haze
  under a large army. At 0.15 to 0.25 with a wide fade it should read as grounding rather than a halo, but only screenshots decide.
* Cost: low. The island quads are about nine times the area of a contact shadow, writing one R8 value, no depth write.

## 4. Numbers proposed (starting values; final by measurement and screenshots)

Shape (`assets/config/haze_look.ron`), only `near` changes; `far` stays for low cameras:

    near: (start: 1.0, reach: 1.0, max: 0.35)      // was (1.5, 3.0, 0.04); reach 1.0 is the low end of its range 1..16

Ground haze on flat ground, away from units (my arithmetic with the doc's formula, far layer included):

| Place | u | amount |
|---|---|---|
| screen centre and below, every zoom | <= 1.00 | 0 (bit for bit) |
| zoom 0.12, top-third line | 1.16 | 0.05 |
| zoom 0.12, middle of the top third | 1.41 | 0.117 |
| zoom 0.12, top edge centre | 1.79 | 0.191 |
| zoom 0.12, top corner | 2.16 | 0.24 |
| zoom 0.00, top corner (worst) | 2.235 | 0.256 |
| zoom 0.50, top edge | 1.38 | 0.11 |
| zoom 1.00 (pitch 80), top edge | about 1.1 | about 0.03 (right: looking straight down there is no distance) |

Colours (`light_look.ron`, linear), an air colour again instead of the scene's own brightness: neutral
(0.28, 0.31, 0.36), day (0.30, 0.34, 0.40), overcast (0.30, 0.31, 0.33), dusk (0.20, 0.15, 0.14) with the warm
`sun_tint` kept. Estimate for dark day grass: 0.117 moves it about 7 dE, 0.191 about 11 dE (just-noticeable is
about 2.3). Targets in the brief are set about a third under these.

Mask numbers (new, `haze_look.ron`): `units: (share: 0.0, clear_flat: (radii: 1.25, plus_m: 1.0),
clear_outer: (radii: 2.5, plus_m: 2.0), clear_strength: 1.0)`; radii of the contact shadow's half extents.
`clear_strength` under 1 or `share` above 0 is allowed only with the measurement of step 1 green.

## 5. Build brief: WP11.11k-2 "haze that leaves units clear"

Branch `wp/11.11k-2-haze-units`, on top of `wp/11.11l-bloom` when it exists; today (18-12-2026) there is no
`origin/wp/11.11l-bloom`, so on `wp/11.11k-haze` (or main once #253 is merged) and rebase later. Bloom is added after
the composite and is not affected. Presentation only; `sf_sim` untouched. Suggested model: the hard-WP route (touches seven pipelines and the readability test).

**Step 0, gate before any GPU work (CPU test only).** In `terrain_readability.rs`: give `graded_margins_hazed`
a ground amount and a unit amount (`Haze { ground, unit, colour }`), print the unit, ground and light of the
smallest body and stripe dE, and extend `probe_a_haze` with them. Run it for the proposed colours at ground
0.05 / 0.117 / 0.191 / 0.256, unit 0, plain and under occlusion 0.966. Report the table. This is the far-ground
number of option (e) and the feasibility answer for (b). If, against expectation, some colour keeps all cases over
the whole sweep at the target amounts, drop the island (steps 3 and the island tests) and ship (a)+(b) alone.

**Step 1, the mask attachment.** `renderer.rs`: an `R8Unorm` texture at the scene's sample count with a
single-sample resolve (beside `msaa_color_texture`, `:3432`; recreated in `resize` `:1172` and the sample-count
change `:1271`), cleared to 0, attached as colour 1 of the scene pass (`:2664`). Meaning: 1 = keep clear of haze.
All seven target sites get a second `ColorTargetState`. Terrain, cell overlay, decals, contact shadows, effects:
`write_mask: empty` (they inherit what is under them; check that wgpu 30 accepts a fragment stage without an
output for a target whose write mask is empty, otherwise output 0 with the mask empty). Rigid, skinned, gear and
cutout: the fragment returns a second output 1.0 and target 1 blends `src * Constant`; `draw` sets the blend
constant to 0 before the static meshes, to `1 - units.share` before the units, skinned and gear draws, and to 0
before the cutout foliage (a tree in front of a unit is hazed, a structure in front of an island is hazed). No
pipeline variants, no new uniform. Check that no other pass uses these pipelines with one attachment.

**Step 2, the composite.** `composite.rs`, `haze.rs`, `composite.wgsl`: bind the resolved mask (binding 7; the
haze-only pass `HazeGpu` too), `amount = haze_amount * fog_explored * (1 - mask)` in `haze_of`. `fs_main` is untouched.
`smoke.wgsl` is untouched (a puff is air, hazed at its own distance; the text-compare test stays green).

**Step 3, the clear islands.** `shadow.rs` / `shadow.wgsl` or a small new `haze_clear.rs` + shader: one instanced
ground quad per `ShadowInstance` of a unit (same list, `renderer.rs:1928`; classes Infantry, Vehicle, Vessel; none for
`ShadowClass::None`), drawn right after the contact shadows, depth tested, no depth write, colour 0 write mask
empty, colour 1 blend `Max`, value `clear_strength * (1 - smoothstep(flat, outer, r))`. Not drawn while the haze is off.

**Step 4, data.** `sf_data::haze_look`: the `units` block, range-checked (share 0..1, radii 1..6, plus_m 0..8,
strength 0..1, outer > flat), refused by name like the others; new `near`; new colours in `light_look.ron`. Update the literal pins.

**Step 5, docs.** `docs/rules/haze_look.md`: the mask, the island, the reading of the limit from section 3(e) in plain
words, the new tables, the far-ground report, the mutations, the cost. Remove "nearly invisible by design" from the gaps.

### Tests and measurements that must be in the PR

Limits (`terrain_readability.rs`; the three constants 12 / 0.5 / 30 are not edited, a test pins their literals):
1. `every_shipped_light_keeps_the_three_limits_inside_the_clear_island`: with ground amount `worst * (1 - clear_strength)`
   and unit amount `worst * share` (both 0 as shipped) the result equals the unhazed margins; written so it starts to bite the moment either knob moves, sweeping 8 amounts from 0 to the worst.
2. `the_far_ground_margins_are_reported`: ground at 8 amounts up to `worst_screen_haze()`, unit 0, per light, colour and sun tint, plain and at 0.966; prints smallest body dE, stripe dE, close share with the pair's name; asserts only that the numbers equal the pinned table in the doc within 0.1 (so a colour change cannot move them silently).
3. `worst_screen_haze()` now asserts the corner amount is at least 0.22 (the haze really is on the units' part of the screen).

GPU (`haze_gpu.rs`, with MSAA 4 and 1):
4. Island is exact: a vehicle and an infantryman at the top corner of zoom 0.0 over grass; every pixel of the unit and of the ground inside the flat radius is bit for bit the haze-off frame; ground at twice the outer radius differs.
5. Stripe pixels of that unit are bit for bit the haze-off frame.
6. Visible: at zoom 0.12, 1920 x 1080, day, flat grass without units: Lab dE between haze on and off, after the grade, is at least **7 at the top-edge row** and at least **4 at the row in the middle of the top third**, and the rows from the screen centre down are bit for bit equal. Also pins the CPU amounts 0.117 and 0.191 as literals.
7. Silhouette: along a unit's outline under MSAA 4 no pixel is brighter than the brighter of (hazed ground, unhazed unit) nor darker than the darker, within 2/255 (no fringe).
8. Order: a static structure in front of an island and a cutout tree in front of a unit are hazed like bare ground at that depth; a unit in front of a structure is clear.
9. Shroud: the existing shroud test, plus a unit whose island overlaps the shroud edge: shroud pixels bit for bit.
10. Off: the existing off test, plus the `ao_gpu` and `msaa_gpu` goldens unchanged (the second attachment does not move colour 0); new `haze_256.png` golden; smoke test unchanged.
11. `DrawStats`: one more draw call for the islands while the haze is on, none while off; the three composite states unchanged.

Mutations to report (each must fail a named test): blend constant left at 1 for statics (8); cutout not writing 0 (8); mask ignored in `fs_haze_only` only (4 at a zoom past the occlusion's fade); island flat radius halved (4); `explored` dropped (9); `near.max` back to 0.04 (6).

Measurements for the PR text: the step 0 table; bench as in haze_look.md (`--crowd --fight --focus 512,512 --bench --frames 700`, three alternating runs, haze off / on): scene pass and composite mean and p99. Budget: haze on costs at most 0.3 ms mean over haze off, and haze off costs at most 0.1 ms over the parent branch (the attachment is always there). Time the haze-only pass too (open gap of #253).

Screenshots (owner look gate, no approval question; six files): day at zoom 0.0, 0.12, 0.30 with a mixed army in the top third, haze off and on side by side; dusk looking toward the sun; one with 30 units bunched at the top (the parted-haze case); one crop at 400 % of a tank's island edge.

### Pins
* Limits 12 / 0.5 / 30 unchanged and pinned as literals; no test loosened; `the_haze_and_the_occlusion_floor_together_are_reported` keeps its threshold.
* Shroud bit for bit; haze off bit for bit; picture from the screen centre down bit for bit at every zoom.
* Smoke functions still the same text in both shaders.
* Mask semantics: 0 = hazed, 1 = clear; cleared to 0; only unit pipelines and island quads raise it.

Size: about 600 to 900 lines with tests, 12 to 14 files, one builder session plus a fix round. Largest uncertainty in effort: the seven pipeline sites and their tests' own render passes.

## 6. Open risks and what I could not verify
* Nothing was run. Amounts, dE estimates and cost are arithmetic or judgement; step 0 and the bench decide.
* The reading of the limit ("against the ground it stands on") is a rule decision that belongs to the owner; the doc must say it, and the far-ground numbers must be shown beside it.
* The island may read as a halo under large groups; knobs are the two radii and the amount. If it does, the fallback is a lower `near.max` (about 0.2), not a weaker island.
* Structures are hazed, team colour included (they are outside the readability test). If that reads badly, a second blend-constant value gives them a share; not in this package.
* wgpu 30: fragment stage without an output for a write-masked target, `R8Unorm` multisample resolve, and blend constant on target 1 only: each is standard WebGPU as far as I know, not checked against the wgpu 30 source.
* Selection rings, health bars and tracers were not traced; the builder checks that anything drawn in the scene pass has a second target and that markers after the grade are unaffected.
* Units scaled up at far zoom (`model_scale_max` 2.5 in camera.ron): the island must use the drawn size; there the haze is near 0 anyway.
