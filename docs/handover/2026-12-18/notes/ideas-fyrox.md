# Fyrox ideas for Staalfront (read-only research, 20-12-2026)

I read our code at `origin/main` 90667d14 and Fyrox 1.0.1 (crates.io, 28-03-2026; no later release). Fyrox source was read on GitHub `master`. I did not check that `master` matches the 1.0.1 tag line by line. No cargo was run and no files were written.

## Short answer

Fyrox is a useful source of ideas, but our own plans already go further than Fyrox in three of the four areas. The real wins are small:

1. **Curves over a particle's life.** These fix the faint dust without raising the 0.6 cap.
2. **One sorted smoke list.** This fixes the unsorted smoke.
3. **A cross-fade.** This is a stateless blend between two clips, plus a table of transitions and clip marks in RON.
4. **A terrain weight mask.** Bake it on the CPU from the map data and use it as an input to j1, instead of computing slope and noise in the shader.

Fyrox's LOD group is weaker than ours. Take only the idea of a "draw nothing" level.

## 1. Animation blending state machine (ABSM)

**What Fyrox does** (fyrox-animation 1.0.1):
- `Machine` has layers. Each `MachineLayer` has a `weight`, a `LayerMask` (a blacklist of nodes the layer may not move), states and transitions (`machine/layer.rs`, `machine/mask.rs`).
- A state is a tree of `PoseNode`s: `PlayAnimation`, `BlendAnimations`, `BlendAnimationsByIndex`, `BlendSpace` (`machine/node/mod.rs`).
- A `Transition` has a time in seconds and a condition built from named parameters. Its `blend_factor` is `elapsed / transition_time`, linear in time (`machine/transition.rs:316-321`).
- **A transition cannot be interrupted.** While it runs, no other transition is checked (`layer.rs:590-700`).
- Poses are blended per node in local space: positions are lerped, rotations use nlerp (`value.rs:221-227`). Layers are summed by weight (`machine/mod.rs:374-379`).
- Machine events are `StateEnter`, `StateLeave`, `ActiveStateChanged` and `ActiveTransitionChanged` (`machine/event.rs`).
- Clips carry **signals**: named times that fire an event when the play head crosses them, for example foot contacts (`lib.rs:208-211, 477-486`). Clips also support root motion.
- The whole machine is stateful and advanced by `dt`.

**What we have:**
- `crates/sf_render/src/skin.rs:1-35` bakes clips at 30 fps into an `Rgba32Float` texture. A joint is three texels of a 3x4 matrix. Limits are 64 joints, 32 clips and 2048 rows.
- `AnimInstance` (`skin.rs:57`) plays one clip per instance. The shader only blends two neighbouring frames (`assets/shaders/scene.wgsl:340-380`).
- `crates/sf_render/src/anim.rs:22-180` has four states (idle, walk, fire, die). `AnimPose::resolve` is a **pure function of the clock**, with die over fire over base.
- `crates/sf_game/src/anim_book.rs:1-30` feeds it from the snapshot, the deaths and the fire events. There are no layers and no blending.
- Vehicle parts use the phase-driven gear (`crates/sf_render/src/gear.rs:1-40`) plus yaw, pitch and recoil. That needs no state machine.
- `sf_sim` has no `Posture` yet.

**Smallest version worth building** (fits a sim that hands over one snapshot per tick):
- **Keep it stateless.** `AnimPose` gets the previous state and its clip time, plus `changed_at`. The weight is `clamp((clock - changed_at) / blend_s)`. Interruption must be allowed, unlike Fyrox: on a new change, "from" becomes the state with the larger weight at that moment.
- **A transition table in `anim_look.ron`:** default `blend_s` of 0.2, with an override per (from, to). Add an optional "via" one-shot clip, for example `go_prone`, which then hands over to `prone_idle` or `crawl`. That is the whole machine: about six states, no parameters and no graph.
- **`AnimInstance` holds a second clip** (start, frames, pos) and a weight. That is 16 bytes more per instance.
- **Blend in dual quaternions, not matrices.** Bake rows as dual quaternions: 2 texels a joint instead of 3. Blending two rows then cannot shear or shrink a limb, which is the matrix-lerp risk the 11.13 plan names. Keep the matrix path only if a joint scale is really needed.
- **Make the upper-body layer offline.** Our clips are procedural and baked at build time. The 11.13e generator can therefore mix "walk legs + fire arms" **in local space**, the way Fyrox does at runtime, and bake `walk_fire` as its own clip. A 1 s clip is about 30 rows of 2048. That removes the runtime mask and the shear problem.
- **Clip marks** (Fyrox's signals): `marks: [(clip, time_s, name)]` in RON. `AnimBook` raises a presentation event when the clip time crosses a mark between the last frame and this one, for example a footstep sound, or dust when the body hits the ground in `die`. Crossing is tested on intervals, so the count does not depend on the frame rate.

**Hours (Opus medium):**

| Part | Hours |
|---|---|
| Cross-fade and dual-quaternion rows | 8-10 |
| Transition table | 2 |
| Marks | 3 |
| Offline layer mix | +2 inside 11.13e |

**Risks:**
- Determinism is safe: everything is render side, and `resolve` stays a pure function.
- Changing the bake format moves the skin GPU goldens and the CPU reference `skin_point`.
- The row budget must be measured in 11.13e.
- The prone rule still needs the sim posture (save format and checksum), which is its own [xhigh] package.

**Unblocks:** 11.13d's cross-fade and layer, prone as a visible rule, footstep and body-fall sounds, and fire-while-walking.

**Verdict: build now**, as the scope of 11.13d. It is narrower than the plan: no runtime mask.

## 2. Terrain layers with blend masks

**What Fyrox does:**
- A layer is a material plus an R8 mask per chunk (`create_layer_mask`, `scene/terrain/mod.rs:2617-2633`).
- The terrain is drawn **once per layer**: the loop over layers and chunks is at `mod.rs:2453-2490`. Each pass alpha-blends `SrcAlpha, OneMinusSrcAlpha` with the mask as alpha (`fyrox-material/src/shader/standard/wgpu/terrain.shader:38, 93-94`). The book says the cost grows linearly with the layer count; 4 to 8 layers is typical.
- There is an R8 hole mask, and chunks can carry their own materials as biomes.
- Masks are hand-painted in the editor. There is no height-based blend.
- LOD is CDLOD on a quad tree, without morphing.

**What we have:**
- `assets/shaders/terrain.wgsl:272-330`: one pass, one layer per 4 m sim cell, from a texture array. The four nearest cells are blended with a smoothstep ramp of 2 m and a noise wobble (`assets/config/terrain_look.ron:30-34`).
- So the borders are not really hard. They are soft, regular and not height-blended.
- The layer textures are procedural at 128 px (`crates/sf_render/src/terrain.rs:71`). Photo tiles are an opt-in mode.
- The 512 px splat sets (4 m repeat, height in the albedo alpha) and the tufts are committed in `assets/terrain/splat/` and `assets/terrain/tufts/`. No engine code reads them yet: j1 is not built.
- The j1 plan computes the weights in the shader from slope, noise and an R8 wear map (`docs/handover/2026-12-18/notes/engine-upgrades-plan.md:370-390`).

**Smallest version worth building:**
- Do not take Fyrox's per-layer passes.
- Take the mask, but **generate it on the CPU at map load**:
- Store one RGBA8 texture at 1 texel per metre. R, G, B and A are the weights of `grass_dry`, `earth_cracked`, `mud` and `stone_pebbles`. `grass_green` is the remainder.
- Inputs:
  - slope from the height map (stone);
  - the sim terrain type per cell (only the grass family gets sublayers);
  - distance to road cells (a dry or earth band);
  - distance to water (a mud band);
  - ore cells (earth);
  - integer seeded value noise (patches).
- All of this is integer and hash based. A CPU test pins the bytes by FNV, with no GPU golden.
- j1's shader then makes one mask sample, skips layers under weight 0.02, and does Mishkinis height blending with the albedo alpha.
- Use the same height blend at the borders between sim types instead of the linear ramp.
- The wear map stays a separate R8, because 11.11j3 stamps it at runtime.

**Cost:**

| Map | Texels | VRAM with mips |
|---|---|---|
| 256 x 256 cells (1024 m) | 1024² | 4 MiB, 5.3 MiB with mips |
| 64 x 64 cells | 256² | 0.25 MiB |

- On the GTX 1650 that is nothing against the 2 GB budget.
- The mask sample is one bilinear fetch per terrain pixel, about 2 M at 1080p. My estimate is under 0.05 ms, but this is **unverified, so bench it**.
- It replaces the in-shader noise and slope work, so j1's 0.6-0.9 ms may drop. Also unverified.
- CPU time is about 1 M texels of simple maths at load, roughly 10 ms (estimate).

**Hours:** 4-5 h for the mask generator and its tests (CPU only, `wp/11.11j0`). j1 itself stays at its planned size, a little smaller.

**Risks:**
- No sim change.
- Terrain goldens stay because `splat.enabled` is false in the test default.
- The `sf_terrain_gen` pins do not move: the mask is runtime data, not a committed file.
- Readability under busy ground must be checked again with the `terrain_readability` tests.

**Unblocks:** j1 (simpler shader, a testable weight rule), j2 (pick a tuft cell by the leading layer, as resweep-268 point 7 asks), and the minimap and far-mean rule per map.

**Verdict: build now**, as `j0` before j1.

## 3. Particle systems as data

**What Fyrox does:**
- Emitters are cuboid, sphere or cylinder. Each has a spawn rate, max particles, and ranges for life, size, size change, velocity, rotation and spin. There is one acceleration per system.
- **Colour over lifetime** is a `ColorGradient` of points, linear between them (`fyrox-core/src/color_gradient.rs:102-130`). The book's smoke example fades in by 0.05 and out after 0.85.
- There is a generic `Curve` with Constant, Linear and Cubic keys (`fyrox-math/src/curve.rs:30-40`).
- A soft-particle sharpness factor exists.
- The RNG is seeded per system and can be reset (`scene/particle_system/mod.rs:68-128`).
- Particles are sorted back to front **inside one system only**. Systems are ordered by their own position (`mod.rs:581-600`), so two crossing columns can still sort wrong.
- A distance fade per system: `visible_distance` plus `fadeout_margin`.
- One texture per system, red channel only. No flipbooks and no lighting (book).

**What we have:**
- `crates/sf_render/src/effects.rs`: a ring pool (max 4096) with a seeded RNG, already.
- `crates/sf_data/src/effects.rs:109-130` per effect: count, life, size, growth, colour, alpha, glow, rise, spread.
- **The alpha over life is hard-coded** as `min(t * smoke_fade_in, 1) * (1 - t)` (`effects.rs:417-419` for dust, `:476-480` for smoke). With `smoke_fade_in: 8` the peak is 0.875 of the file's alpha at t = 0.125, falling linearly. A puff averages about half its alpha.
- The dust cap is `in_range("dust.effect alpha", .., 0.05, 0.6)` (`crates/sf_data/src/effects.rs:627`).
- Soft lit smoke already exists (`crates/sf_render/src/smoke.rs`, depth-read soft edges, flipbook). That is more than Fyrox has.
- The smoke is unsorted, in age order (`docs/rules/smoke_look.md:82`).

**Smallest version worth building:**
- **Optional `alpha_curve` and `size_curve` per effect:** up to four `(t, value)` keys, linear. Absent means today's tent, so every shipped effect is bit-identical.
- Give `dust_trail` a plateau, for example `[(0, 0), (0.08, 1), (0.6, 1), (1, 0)]`. Its average density then nearly doubles with no cap change.
- Raise the cap to about 0.85 only if the picture still asks for it.
- **One stable back-to-front sort of the smoke instances by view depth** before upload, with ties kept by pool index so there is no flicker. That means 4096 keys at most; the q1 plan expects under 0.1 ms on the CPU (to be measured).
- This is better than Fyrox, which sorts per system.
- q1 then puts the fire class into the same sorted list.
- Emitter shapes: skip. The dust source disc and the spread already cover what we need.

**Hours:** curves 3 h, sort with a GPU test ("near puff over far puff, swap fails") 3 h. About 6 h on Opus medium.

**Risks:**
- Presentation only.
- Dust goldens and `the_shipped_dust_is_these_numbers` re-pin for `dust_trail`.
- The readability budget (X1) must hold with the denser dust.
- The 128 px glow tier still has no test.

**Unblocks:** the faint dust and unsorted smoke from HANDOVER §6, and a base for q1 (which also wants `colour_end`, so make the curve type shared).

**Verdict: build now**, before q1.

## 4. LOD groups

**What Fyrox does:**
- `LodGroup` holds levels. Each level has a `begin..end` in **distance normalised by `z_far`** and a list of nodes (`scene/base.rs:54-131`).
- The renderer hides nodes outside their range (`renderer/bundle.rs:902-917`).
- There is no hysteresis, no screen-size rule and no cross-fade.
- A level may end before 1.0 (the object is culled past it), and a level can be any set of nodes.

**What we have:**
- `crates/sf_render/src/lod.rs` is **terrain only**: an error metric in pixels, hysteresis, and draw-call merging.
- Model LOD is in `crates/sf_render/src/model.rs:1-50, 288-470` and `instancing.rs:1418-1433`. It chooses up to 4 levels by projected diameter in pixels, with hysteresis 0.15 (`assets/config/units.ron:47`), per instance.
- Every v6 model, structures and trees included, ships `_LOD0..2`. I checked the GLBs: the pine has 1089/318/132 triangles, and the barracks and light tank have three levels each.
- Switch sizes are per pack: `lod_px: [60, 30]` in `assets/config/models.ron`.

**What is missing:**
- A `cull_px` level ("draw nothing below N px") for small props: sapling, small rock, fence bits.
- A switch size per model or class. Structures and saplings share 60/30.
- A dithered cross-fade at a switch. Large structures pop.
- Group LOD: a forest cluster as one merged mesh or impostor at strategic zoom.
- Tufts get their own fade in j2.
- Whether the sun-shadow casters use a coarser level is **unverified**.

**Smallest version:**
- Per-model optional `lod_px` and `cull_px` in `models.ron` or `prop_looks.ron`.
- Units and structures never cull (icons take over).
- A shadow-caster level of at least 1.

**Hours:** 4-5 h. A dither cross-fade is +4 h. Group impostors are a project of their own.

**Risks:** Model goldens only if the defaults change, so keep the defaults. Popping at the cull size needs hysteresis, which already exists.

**Unblocks:** frame time at whole-map zoom with many props, but only if the G2 bench shows props matter. Unmeasured.

**Verdict: build later**, after the G2 bench. Skip group LOD and impostors for now.

## Extra candidates

| # | Idea (Fyrox source) | Our state | Smallest version | Hours | Verdict |
|---|---|---|---|---|---|
| 5 | Clip signals (`fyrox-animation/src/lib.rs:208`) | none | marks in `anim_look.ron`, interval crossing | 3 | in 11.13d or right after 11.13f |
| 6 | Shared `Curve` / `ColorGradient` type | hard-coded tents and fades | one `sf_data::curve` (linear keys, f32, presentation only), used by effects first | in item 3 | build with item 3 |
| 7 | Resource hot reload | debug watch for one shader (`crates/sf_render/src/shader_watch.rs`) and the grade (`crates/sf_game/src/grade_state.rs:13-53`) | the same watch for `effects.ron`, `smoke_look.ron`, `anim_look.ron`, debug builds only | 3 | build later, but cheap; it speeds up tuning of items 1 and 3 |

## What not to take from Fyrox, and why

| Fyrox part | Why not |
|---|---|
| Editor (FyroxEd), curve editor, mask painter | PLAN §1.0 and B1. Our content comes from Rust generators and map data, pinned by tests. A painted mask cannot be pinned or regenerated. |
| Scene graph (`Handle<Node>` pools, a global transform per node per frame) | Our instancer keeps one SoA list per mesh and level: one draw per (mesh, level), no tree walk. A graph adds per-node cost for thousands of identical units. |
| Terrain drawn once per layer with alpha blend | It multiplies geometry and overdraw. Use one pass with a weight mask. |
| Stateful, dt-driven ABSM with a parameter container | Hard to test and to re-create from a snapshot. Transitions cannot be interrupted. Poses sit in hash maps. Our pure `resolve(clock)` is better for a 20 Hz snapshot sim. |
| Runtime layer masks | They need local-space FK in the shader or on the CPU. Bake mixed clips offline instead. |
| Per-system particle sorting | Wrong between systems. Use one global sorted list. |
| LOD by normalised `z_far` distance | Our screen-size rule with hysteresis is better. |
| Physics (Rapier), scripts and plugins, dylib hot reload, deferred G-buffer, IBL and reflection probes, lightmaps, Fyrox UI | Not needed, or they conflict with our thin forward renderer and the determinism rules. |

Fyrox is MIT, so reading it was allowed. I copied no code. The clean-room rule was not touched: no EA, OpenRA or Relic material was read.

## Ranked list

| Rank | Idea | Value / cost | Verdict |
|---|---|---|---|
| 1 | Particle curves and a sorted smoke list (3 + 6) | fixes two known open points; 6 h | build now |
| 2 | Cross-fade, transition table, dual-quaternion rows, offline upper-body mix (1) | needed for 11.13; removes the shear risk | build now (as 11.13d) |
| 3 | Terrain weight mask generated from map data (2) | makes j1 testable on the CPU, cheaper shader; 4-5 h | build now (before j1) |
| 4 | Clip marks (5) | sounds and dust in step with the body; 3 h | after 11.13f |
| 5 | Look hot reload (7) | faster tuning; 3 h | later, cheap |
| 6 | `cull_px` and per-model `lod_px` (4) | only if the bench asks | after G2 |
| 7 | LOD cross-fade, group impostors | look polish | skip for now |

## Proposed work packages

| WP | Branch | Scope | Model and hours | Depends on |
|---|---|---|---|---|
| WP11.11q0 Particle curves and sort | `wp/11.11q0-particle-curves` | `sf_data::curve`; optional `alpha_curve` and `size_curve` per effect (absent = today); dust plateau; stable depth sort of smoke instances; tests "old effects unchanged", "near over far", "equal depth keeps order"; mutation: drop the sort | Opus medium, 6 h | none |
| WP11.11j0 Terrain weights | `wp/11.11j0-terrain-weights` | CPU generator of the RGBA8 weight mask from map, height, types, roads, water, ore and seed; FNV pin per test map; rules doc; no shader | Opus medium, 4-5 h | none (j1 reads it) |
| WP11.11j1 (amended) | `wp/11.11j1-terrain-splat` | reads the j0 mask; height blend, also at sim-type borders | as planned | j0, 11.12r |
| WP11.13d (amended) [xhigh] | `wp/11.13d-anim-blend` | second clip in `AnimInstance`; dual-quaternion rows; stateless interruptible cross-fade; transition table with a "via" clip in `anim_look.ron`; no runtime mask | Opus, 10-12 h | none |
| WP11.13e (note) | `wp/11.13e-clip-library` | adds offline local-space mixes (`walk_fire`, `crouch_fire`); measures rows against 2048 | +2 h | 11.13a |
| WP11.13h Clip marks | `wp/11.13h-clip-marks` | marks in RON, crossing events in `AnimBook`, footstep and body-fall cues | Opus medium, 3 h | 11.13f |
| WP0.16 Look hot reload | `wp/0.16-look-hot-reload` | debug-only reload of the effects, smoke and anim looks, as the grade does | Opus medium, 3 h | none |
| WP11.11u LOD cull | `wp/11.11u-lod-cull` | `cull_px` and per-model `lod_px`; shadow-caster level; units and structures never culled | Opus medium, 4-5 h | G2 bench |

`11.11j0`, `11.11q0`, `11.11u`, `11.13h` and `0.16` are free as WP names in `PLAN.md` and the docs (grep).

## Not verified

- The draw cost of the mask sample and the CPU sort time. These are estimates, so bench them on the GTX 1650.
- Whether the sun-shadow pass uses the same LOD level as the colour pass.
- Whether Fyrox `master` equals the 1.0.1 tag in the files I read.
- The Fyrox book's terrain page may be older than the source; I relied on the source.

Sources:
- [Fyrox blog (1.0.0 on 24-03-2026)](https://fyrox.rs/blog/)
- [Fyrox book: animation blending](https://fyrox-book.github.io/animation/blending.html)
- [docs.rs fyrox-animation machine (1.0.1)](https://docs.rs/fyrox-animation/latest/fyrox_animation/machine/index.html)
- [docs.rs Transition](https://docs.rs/fyrox-animation/latest/fyrox_animation/machine/transition/struct.Transition.html)
- [docs.rs machine Event](https://docs.rs/fyrox-animation/latest/fyrox_animation/machine/event/enum.Event.html)
- [docs.rs MachineLayer](https://docs.rs/fyrox-animation/latest/fyrox_animation/machine/layer/struct.MachineLayer.html)
- [layer.rs](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-animation/src/machine/layer.rs)
- [transition.rs](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-animation/src/machine/transition.rs)
- [machine/mod.rs](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-animation/src/machine/mod.rs)
- [value.rs](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-animation/src/value.rs)
- [mask.rs](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-animation/src/machine/mask.rs)
- [animation lib.rs (signals)](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-animation/src/lib.rs)
- [Fyrox book: terrain](https://fyrox-book.github.io/scene/terrain_node.html)
- [terrain/mod.rs](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-impl/src/scene/terrain/mod.rs)
- [terrain.shader (wgpu)](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-material/src/shader/standard/wgpu/terrain.shader)
- [Fyrox book: particle system](https://fyrox-book.github.io/scene/particle_system_node.html)
- [particle_system/mod.rs](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-impl/src/scene/particle_system/mod.rs)
- [color_gradient.rs](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-core/src/color_gradient.rs)
- [curve.rs](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-math/src/curve.rs)
- [scene/base.rs (LodGroup)](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-impl/src/scene/base.rs)
- [renderer/bundle.rs (LOD filter)](https://github.com/FyroxEngine/Fyrox/blob/master/fyrox-impl/src/renderer/bundle.rs)
- [crates.io fyrox](https://crates.io/crates/fyrox)
