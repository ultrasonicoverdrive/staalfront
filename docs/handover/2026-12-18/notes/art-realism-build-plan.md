# Realistic tanks, buildings and soldiers: proposed build plan (15-12-2026)

From the art-research session (worktree `compassionate-lumiere-31daa0`). Proposal only: PLAN.md is not edited.
Basis: three `onderzoeker` passes (renderer survey, bench survey, Opus-medium options, Opus-high own-engine route),
spot-checked in code. All GPU costs are estimates; set v5 was never benched on the laptop (benches use the test pack).

Owner decisions so far (Tijmen, 15-12-2026): engine extensions allowed; everything from our own engine and Rust tools
if it gives the same result, soldiers included; Blender may help where it is faster; build with Sonnet agents.

## Key facts
- Renderer: one forward pass to an 8-bit sRGB surface, one sun + flat ambient as Rust constants
  (`crates/sf_render/src/scene.rs:66-73`), Lambert, no shadow map, no post, no MSAA, depth discarded, contact blob
  under units only. Base-colour textures and the team alpha mask work but no shipped model uses them.
- The Blender scripts use Blender only as image loader and BVH ray caster (vehicles, terrain); only the soldier uses
  MPFB2 and a decimate modifier. So a Rust port gives the same pictures; the body builder is the hard part.
- Bench: frame p99 4.3 ms, GPU p99 0.6 ms on the GTX 1650, CPU-bound, with ~33-triangle test-pack models.

## Engine lane (strictly serial: all touch renderer.rs / scene.wgsl / terrain.wgsl)
| WP | Goal | Size |
|---|---|---|
| 11.11a-0 | Pure Rust grade function, `grade_look.ron` presets, preview tool, contact sheet. No engine change | S |
| Gate G1 | Owner picks a grade | |
| 11.11a | HDR target, tonemap, 3D LUT from our own function, vignette, grain; UI and icons ungraded; per-pass GPU timers | M |
| 11.11b | Light in `light_look.ron`, hemisphere ambient, shaded and muted team colour | S/M |
| 11.11c [xhigh] | Sun shadow map, 2048, texel-snapped, structures and skinned casters, fades at far zoom | L |
| Gate G2 | Look check + laptop bench with set v5 at 1,000 and 5,000 units | |
| 11.11d | MSAA 4x as a setting | S |
| 11.11e | Ground decals: aprons, scorch, craters, capped track ring buffer | M |
| 11.11f | Lit, textured, soft smoke and dust | M/L |
| 11.11g | Zoom-aware haze, wind, tree sway | S |
| 11.11h | Per-instance damage and dirt (spare matrix row), mud by terrain | S/M |
| 11.7f-4 | Cross-fade and upper/lower body layers in the animation instance | M |

## Content lane (tools only, can run beside the engine lane)
| WP | Goal | Size |
|---|---|---|
| 11.12a | Rust texture painter in `sf_model_gen` (charts, packing, BVH AO, paint layers, team alpha); proof on the heavy tank | L |
| Gate G3 | Rust paint equal to the Blender tank? | |
| 11.12f | `tools/sf_fx_gen`: decal atlas, smoke flipbooks | S/M |
| 11.12b / c / d | All vehicles, structures (states share an atlas), decor and wrecks textured | M / L / M |
| 11.12e | Terrain tile tool ported to Rust | S |
| 11.7f-1 | Clip tool with RON clip sheets and IK | M |
| 11.7f-2 [xhigh] | `tools/sf_human_gen`: bodies from the CC0 MakeHuman data, oracle = the committed Blender soldier | L |
| 11.7f-3 / 5 / 6 | Soldier kit per faction, clip library, infantry in the roles | L / M / M |

## Decided by Tijmen (15-12-2026, late evening)
- Company of Heroes leads as the reference.
- Team colour in the world may be muted (icons and UI keep full colour).
- Light per mission (presets), not one fixed light. Consequence: no sun direction baked into textures; only
  non-directional AO and cavity in the bakes.
- Soldiers going prone is a real game rule, not only a look. That is an `sf_sim` package of its own (serial with the
  other sim work, needs its own rule doc and checksum scenario); not started.
- Grain and vignette during play: yes.
- Build with Sonnet agents on our own judgment; one Opus-high check when everything is done (on top of the per-PR gate).
- Status: WP11.11a-0 is being built on `wp/11.11a-0-grade-preview`.

## Dependency noted (motion-comic session, 15-12-2026)
A proposed, not started WP12.8 (in-engine briefing stage, `staalfront-render\research_ingame_cutscene.md`) overlaps
11.11a (post chain), 11.11b (light) and 11.11c (shadow map). If it starts, it builds on the 11.11 work instead of adding
its own. That session has nothing in flight in `sf_render`, `sf_sim` or PLAN.md; the PLAN wording travels in our PR bodies.

## Number clash and a parked branch (15-12-2026)
The number 11.7f-1 is already taken: branch `wp/11.7f-1-rifleman-role` (WIP commit f10322b7, no PR, stopped: "do not
resume") puts the rifle inside LOD2, generalises the stride mapping and wires the Meridian rifleman into its role
(`sf_game` anim_book/roster/runner, `sf_render/src/glb/rifleman_clips.rs`, `unit_defs.ron`). The infantry packages of
this plan are therefore renumbered **11.13a-f** (a clip tool, `sf_human_gen`, soldier kit, cross-fade and layers, clip
library, infantry in the roles). 11.13f must start from that branch or redo it; 11.13a moves `rifleman_clips` and so
conflicts with it. Decide which before 11.13a starts.

## Still open for the owner (earlier list)
Which reference leads (Company of Heroes for readability, Band of Brothers / WWII shooters for grade); grade strength and
whether far zoom is graded; muted team colour in the world; one light or per mission; mocap sources (Quaternius CC0;
CMU is not CC0); prone as sim rule or look only; grain and vignette in play; commit generated textures or build them.

## Not verified
Lavapipe BC support; licences of `bvh`, `meshopt`, `texpresso`, `zune-jpeg`; MakeHuman macro mixing and `.mhclo`
format; sampling a read-only depth attachment in wgpu 30; every GPU cost.

## Addendum 16-12-2026: Gemini concept references and "nabouwen"
- Tijmen asked for Gemini (Nano Banana) inspiration for vehicles, buildings and soldiers, then the same with a "Command & Conquer sausje", and to rebuild them ("nabouwen").
- 22 crops (800x450) in `C:\Users\Tijmen!\staalfront-render\concept\{realistic,rts_flavour}\` with a README. Look references only; never ship or commit them.
- New package to queue after 11.12b: **11.12g new vehicle and building shapes after the concepts** (sf_model_gen kit: road wheels, sprockets, track links, sloped plates, rivets, stowage, exhausts, side skirts; buildings: farmhouse HQ with tiled roof and sandbags, brick workshop barn with corrugated roof, timber barracks huts, depot with camo net; within budgets), then repaint with the Rust painter. Soldiers follow in 11.13 using the infantry sheets.
- 16-12-2026 Tijmen: direction = "C&C sausje" for all rebuilds. And: buildings, trees and other map objects must be destructible (shoot them to pieces), in sim and engine. Needs: an sf_sim package (decor/trees as damageable entities with HP, deterministic, checksums re-pinned on purpose) and engine packages (damage states per structure 100/50/25/rubble, debris and fall animation for trees, crater/scorch decals from 11.12f). First check what exists today (structures already have HP; decor probably not).
