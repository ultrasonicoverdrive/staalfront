# 11.12l structures build plan (Fable low, 17-12-2026, read-only) — DECISION: hybrid mapping (mine, 17-12)

Findings: realistic sheets (farmhouse/barn/huts/depot) vs faction sheets (industrial) disagree; stages::derive not
reusable as-is (v5 slot materials, strip_detail on tone, hole() eats roof rows, clip uncapped, split drops light_*);
arch/props painter has no team path.
Mapping (hybrid: body/materials from realistic sheet, role core from faction sheet):
 rec0 construction_center 4x4: farmhouse HQ + crane yard, mast, dish. ~5700/2000/420 tris.
 rec4 vehicle_factory 3x4: brick barn (ridge along x, gable door +x) + hoist, stacks. ~4500/1600/380.
 rec3 barracks 2x3: two plank huts + tarp, antenna (Veyran cupola). ~4600/1700/400.
 rec2 refinery 3x4: depot yard under camo net + dock ramp/hopper +x, crusher, conveyor, 2 silos. ~4700/1700/400.
 Depot sheet as drawn -> neutral fuel_depot (11.12n). 11.12m follows faction sheets with same materials.
Team: aim 12-22 % top-down per structure in RON, test 10-30 % all LODs/states, 1.2 m panel cap test; emblem_at reserved.
States: foundation (Slab|Earthwork), scaffolding (clip 60 % roof_level, bare rafters), damaged (recipe wear level,
RoofSpec.holes), heavy (wear 2 + capped slanted cut, light_* dropped), ruin API only (11.14l). Soot as vertex colour;
shared atlas across 5 files (Atlas::build levels).
Cloth: sagging_sheet spans, draped stack, canvas hut, flap; painter fold_height term (canvas.fold_* in RON).
Faction: Meridian warm/rounded (plaster, clay tile, brick, planks, timber crane); Veyran cool/angular (grey-blue plate,
steel roofs, concrete, octagonal stacks, steel gantry, thin crimson base trim). New layers concrete + plate.
Packages: l0 harness (HEAVY Opus low) -> l1 kit additions+cloth+layers (Sonnet) -> l2 construction center (Sonnet,
first look check) -> l3 factory+barracks -> l4 refinery. emit_emissive false until 11.11r2; light_* empty nodes from l2.
Risks: VRAM if loader does not share identical embedded images (5 x 2048 per structure); verify before l2.
Full report in the transcript of this session (agent a028238aa5e03eaa6).
