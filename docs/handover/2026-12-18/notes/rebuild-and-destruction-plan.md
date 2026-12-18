# Rebuild after the concepts ("C&C sausje") and a destructible map: build plan (16-12-2026)

Proposal from `onderzoeker` (read-only; PLAN.md not edited). Base: main 3fb9ea46, open PRs #211-#217, the
art-realism plan of 15-12, the 22 concept crops in `staalfront-render\concept\`. **[unverified]** marks claims
I did not check in code or on hardware.

## 1. What exists today (checked)

| Topic | State | Where |
|---|---|---|
| Structure HP and death | Every structure has `hp`; death at one point (`World::reap`), frees all footprint cells, path epoch moves, leaves **rubble** as a record (not an entity, blocks nothing, not shootable, expires after `rubble_ticks`) | `docs/rules/destruction.md`, `sf_sim/src/destruction.rs` |
| Structure damage states | Presentation only: stage from `hp*1000/max` (660 / 330 permille), `_damaged` / `_heavily_damaged` glb per structure exist (set v5, `stages::derive`), rubble heaps `neutral_rubble_<w>x<h>`; units have no damaged models | `docs/rules/damage.md`, `art-style.md` §11 |
| Vehicle wrecks | Record, blocks nothing, cannot be shot; infantry leaves nothing | `destruction.md` |
| Trees, rocks, fences | **Not in the game at all**: no map field, no entity, not drawn. Models exist (v5 broadleaf + fallen, fence, rocks; v3 pines) | `docs/progress.md` item 25, `map/mod.rs` `MapHeader` (deny_unknown_fields) |
| Neutral owner | None in the sim: every other owner is an enemy (`targeting.md` "Alliances and neutrals"); a mission cannot have a Neutral player | `targeting.rs:533`, `sf_data/src/mission.rs:693` |
| Firing at the ground | Not built (projectiles can already fly to a ground point) | `targeting.md`, `projectiles.md:18` |
| Crushing, line-of-fire blocking | Not built | `collision.md:554`, `projectiles.md:58` |
| Death blast (fuel depot) | In data, not applied | `destruction.md` "Deferred" 1 |
| Checksum / save | Opt-in sections (written only when the world has the feature, so no pin moves); save format 7 with migration policy (13.3b-2) | `checksum.rs`, `docs/rules/save.md` |
| Weapon digest | Armor table percentages are hashed in `W`: a new armor type moves every non-frozen world with weapons | `armour.md` "The checksum" |
| AI placement | Mask from terrain + known structures, verdict asked of the sim | `sf_ai/src/placement.rs` |
| Pinned AI scenarios | Read `assets/maps/m1` directly | `assets/scenarios/ai_*.ron` |
| Renderer cutouts | None: texture alpha is the team mask; the only `discard` is the icon dither. Leaves and nets must be opaque geometry | `scene.wgsl:97-118` |
| Model pins | One `PINNED` array of 143 files + units + decor in one test file | `tools/sf_model_gen/tests/generator.rs:32,504,529` |

## 2. Owner gates before building (one short question round)

- **G-C1 team colour.** The rts_flavour concepts use **big blue panels**; `art-style.md` §3 and tests hold every
  team band to <= 350 mm, and 11.11b mutes team colour. Proposal: side panels (skirts, turret cheeks, wall boards)
  allowed up to 1.2 m, top-down share stays 20-30 %. Needs a rule and test change in 11.12g.
- **G-C2 palette.** Concepts are olive green; Meridian is warm sand/olive, Veyran grey-blue. Proposal: shapes from
  the concepts, colours from `model_palette.ron`. Veyran per-faction sheets are still missing (folder has none yet).
- **G-C3 role mapping** (proposal): light/heavy tank -> `light_tank`/`heavy_tank` (twin barrels = `twin_cannon`),
  SPG -> `siege_artillery`, halftrack -> `light_transport` (M) and `transport_truck` (V), HQ farmhouse ->
  `construction_center`, workshop barn -> `vehicle_factory`, barracks -> `barracks`, supply depot -> `refinery`
  (or `ore_silo`), infantry sheet -> rifleman / rocket_trooper / medic / heavy_gun_team. **No concept** for power
  plant, radar, defences, shipyard, harvester, trucks, vessels, mission objects, trees: more sheets needed, or
  those follow the kit only.
- **G-D1 destruction rules.** Which objects (proposal: trees, hedges, fences, walls, sandbags, civilian houses;
  rocks, cliffs, tank traps stay indestructible), do standing trees block movement (proposal: yes, per cell),
  do fallen trunks block (proposal: no, like wrecks), crushing yes/no, force-fire key (proposal: Ctrl).
- **Orchestrator:** skip 11.12c/d (painting v5 structures and decor) and fold painting into the v6 rebuilds below;
  the geometry is replaced anyway.

## 3. Goal 1: rebuild after the concepts (content lane, `tools/sf_model_gen`)

Approach: a **new pack `assets/set_v6/`** (set v5 and its pins stay untouched until each category is wired), sheet-driven
recipes (`assets/design/<stem>.ron`: proportions, counts, budgets per LOD, all numbers rule 6), code under
`tools/sf_model_gen/src/v6/{kit,vehicles,structures,decor}/` and **one pin file per category**
(`tests/pins_v6_<cat>.rs`), so two builders never touch the same file. Rivets, weld seams, track-link lines,
brick and tile texture go in the **painter** (cheap), only silhouette-setting detail is geometry.

| WP | Title | Size | Base | Touches | Done when (proof) | Deps |
|---|---|---|---|---|---|---|
| 11.12g | Likeness harness + set v6 skeleton | S | main after #213 | `sf_model_gen` (`v6/mod.rs`, `--set v6 --only <cat>`), `crates/sf_render/tests/concept_views.rs` (ignored), `assets/design/views.ron`, art-style §3 (G-C1) | A glb renders at the concept camera (3/4 front-left, ~30 deg, grey, 800x450) and at game zoom 0.12/0.30; a script **outside the repo** (`staalfront-render`) puts concept and render side by side (never committed); sheet ratios checked by a test (L:W:H, turret/wheel positions, counts, roof pitch, +-5 %) | G-C1 |
| 11.12h | Vehicle kit v6 | M/L | 11.12g | `v6/kit/running_gear.rs`, `plates.rs`, `stowage.rs`; painter layers rivets/weld/track links in **own RON file** `model_paint_vehicle.ron` | Road wheels (tyre, hub, dish), sprocket with teeth, idler, return rollers, track band with shoes (every 2nd link, sag), sloped and cut plates, cast turret + mantlet, muzzle brake, pintle MG, antennas, dish, smoke dischargers, exhausts/mufflers, skirts, jerrycans, crates, bedrolls, tarps, spare links, headlights, grille, tyre tread. Per-piece LOD0/1/2 triangle table pinned; a test sheet model uses all pieces in < 4000/1200/300 | 11.12g |
| 11.12i | Architecture and prop kit v6 | M/L | 11.12g (parallel to h) | `v6/kit/architecture.rs`, `props.rs`; painter layers brick, plaster, planks, roof tile, corrugated rust, canvas, hessian in `model_paint_arch.ron` | Pitched roofs (tile rows, corrugated sheets, holes), dormers, chimneys, walls with window and door frames and shutters, barn doors, timber frames, sandbag walls (bags LOD0, lumpy strip LOD1/2), opaque camo net with sag, tents and tarps, barbed-wire posts, crate/pallet/barrel piles, floodlight poles, lattice masts, telegraph poles; pieces within the decor/building budgets, pinned table | 11.12g |
| 11.12j | Tanks rebuilt: light, heavy, SPG, harvester, both factions | L | 11.12h | `v6/vehicles/tracked.rs`, `assets/design/*`, `set_v6`, `pins_v6_vehicles.rs`, painted in the same run; `unit_defs.ron` records 11/19/20/21 only | **Heavy tank first, owner look gate**, then the rest; sheet tests green; `sf_asset_check` PASS; Veyran angular variant; screenshots concept view + game zoom; triangles in budget | 11.12h, G-C2/3 |
| 11.12k | Wheeled and halftrack rebuilt (transports, trucks, amphibious) + vessels | M | 11.12j | `v6/vehicles/wheeled.rs`, `vessels.rs`; records 22-25, 28, 29, 36 | As 11.12j | 11.12j |
| 11.12l | The four concept structures rebuilt (CC farmhouse, factory barn, barracks huts, depot) with all states | L | 11.12i | `v6/structures/concept.rs`, `stages.rs` copy in `v6/`, records 0/2/3/4 | Foundation, scaffolding, damaged, heavy states derived; states share one atlas; footprints of `unit_defs.ron` kept; `no_state_has_more_triangles_than_its_finished_model` holds; `the_damaged_looks_are_the_art_sets_damaged_files` updated | 11.12i |
| 11.12m | Remaining structures rebuilt (power, radar, defences, shipyard, decoy, bunker, silo) | L | 11.12l | `v6/structures/rest.rs`, their records | As 11.12l | 11.12l, sheets |
| 11.12n | Mission objects and wrecks v6 | M | 11.12m | `v6/structures/objects.rs`, `v6/decor/wrecks.rs`, `wrecks.ron` | Neutral, `paint3`, all named states, wrecks burnt rule kept | 11.12m |
| 11.12o | Decor v6 with destruction states | M/L | 11.12i | `v6/decor/{trees,props,houses}.rs`, `assets/design/trees.ron` | Tree generator (pine, broadleaf, poplar, birch; trunk lathe, branches, 5-9 blob crown clusters); every tree as `stump` + `top` with the `top` origin at the break point (for the fall); damaged crown; hedgerow, stone wall, sandbag wall, fence (intact/broken), 2-3 civilian houses via `stages::derive` plus a new **ruin** stage (wall stubs); decor budget 1500/500/150 | 11.12i, G-D1 |
| 11.13g | Infantry gear and crew weapons after the concepts | M | 11.13c | `sf_human_gen` kit files, weapons as rigid parts: rifle, SMG, LMG with bipod, AT launcher, medic bag, binoculars, radio pack, MG nest | Concept checklist per role (helmet, webbing, team shoulder patch per G-C1); 1500/250/60; feeds 11.13f | 11.13c |

Infantry: 11.13a-f stay as planned; add to **11.13c** the concept checklist (G-C1 shoulder patches, faction
helmets) and to **11.13f** the integration of `wp/11.7f-1-rifleman-role` (decide redo vs rebase before 11.13a; 11.13a
moves `rifleman_clips` and conflicts with it). Prone poses wait for the prone sim package.

## 4. Goal 2: everything on the map destructible

Design (proposal): map objects are a **prop table in the sim, not entities** (no owner, no slot, no crowd,
vision or targeting scan cost). Per prop: def, anchor cell, footprint, rotation, hp, state (standing / destroyed
with fall direction and tick / crushed). Damage multipliers per damage type live in `prop_defs.ron`, **not** in the
armor table (keeps the weapon digest and every pin). Props come in only when the mission names a props file
(`MissionDef.props`), so the `ai_*` scenarios on `maps/m1` do not move until 11.14g does it on purpose.
Player structures keep their entity path; props reuse its cell-freeing and epoch code.

| WP | Title | Size | Base | Touches | Done when (proof) | Deps |
|---|---|---|---|---|---|---|
| 11.14a | Prop definitions and props file (data only) | S | main | `sf_data/src/props.rs` (new), `assets/config/prop_defs.ron`, `mission.rs` field `props` | hp, footprint, blocks (none/vehicles/all), crushable_by, damage multipliers, leaves (stump/broken/rubble), per-check tests with the field named; no sim change | G-D1; after #212 if it touches `mission.rs` |
| 11.14b | Props in the sim **[xhigh]** | L | main after #212 | `sf_sim/src/props.rs` (new), `world.rs`, `checksum.rs`, `lib.rs`, splash hook in projectiles/weapons, `destruction.rs` reap, `sf_bridge`, `pinned.rs`, `ci.yml` | Blocking props occupy cells (placement refused, routes avoid); splash damages props via a per-cell index; death at `reap`, fall direction from the killer's position (16 steps, ties as kill credit, else prop-index hash); cells freed + epoch moved; per-tick prop report (not hashed); opt-in checksum section; save refuses `Unsupported("props")`; **no existing `.expected` or golden pin moves** (`git diff` empty); new pinned scenarios `props_shelling`, `props_order` (permutation); `props_perf.rs`: 5,000 props + 200 fighting units, tick p99 cost reported | 11.14a |
| 11.14c | Attack a prop and force-fire on the ground (sim) | M | 11.14b | `orders.rs` (`AttackProp`, `AttackGround`, new hash tags), `command.rs`, `targeting.rs`, `projectiles.rs` | Props never auto-acquired, attack-move ignores them; reach = footprint as for structures; order ends when the prop is gone; pinned scenario `props_force_fire`; old pins unchanged | 11.14b |
| 11.14d | Save and load of props | M | 11.14c | `sf_sim/src/save*.rs`, `save/migrate.rs` | Section for props, format 8, step 7->8 (empty section) with proof, restore checks with own `Corrupt` cases, occupancy rebuilt from state, rules digest only with props; round trip over every props scenario; moved header/tag pins listed with cause | 11.14c |
| 11.14e | Crushing **[xhigh]** | M/L | 11.14d | `movement`, `path` (class cost overlay), `crowd`, `props.rs` | Crushable props passable for the listed classes, crushed on entry (cells freed for all); infantry routes round; `props_crush` pinned; `bridge_200` done-when still holds | 11.14d, G-D1 |
| 11.14f | Death blasts and chains (fuel depot, explosive barrels) | M | 11.14e | `destruction.rs`, `props.rs` | Rounds of deaths in one tick, bounded; scenario `blast_chain`; optional | owner |
| 11.14g | Props on the maps + deliberate re-pins | S/M | 11.14d | `tools/sf_map_props` (seeded scatter: forests, hedgerows, farms; avoids bases, ore, roads, water), `assets/maps/*/props.ron`, match files | Files pinned; each moved pin with measured cause in `docs/rules/props.md` | 11.14d, 11.12o (looks optional) |
| 11.14h | AI with props | M | 11.14g | `sf_ai/src/observe.rs` (Lens: prop-blocked cells, map knowledge), `placement.rs` | Placement mask skips prop cells; tournament before/after within noise, zero stuck units; AI never force-fires in v1 | 11.14g |
| 11.14i | Props drawn | M | engine lane quiet | `sf_game` (roster, looks, `prop_looks.ron`, sim_snapshot, fx_events, runner), instancer | Full table once, then changes via the lossless fx queue (no per-frame copy; measured); LOD; damage stage from hp share (`damage.ron`); last-seen state under fog; picking ids outside the entity range (like wrecks); screenshot test. Works with v5 looks before 11.12o | 11.14b |
| 11.14j | Fall, debris and collapse effects | M/L | 11.14i, 11.11e, 11.11f | `sf_game/src/fx*`, `effects.ron`, `prop_looks.ron` | Tree `top` rotates about its pivot (eased, time in RON, deterministic from event tick + direction), then lies; splinters/leaves/masonry dust/brick chunks; crater and scorch decals from the #216 atlas; smoke from 11.11f on burning houses; building collapse (sink + dust ring -> ruin/rubble); screenshots + particle-pool test with 200 falling trees | 11.14i, 11.11e/f, 11.12o |
| 11.14k | Force-fire controls | S/M | 11.14i + 11.14c | `input.ron`, cursor, selection/commands in `sf_game` | Ctrl+click on prop or ground sends 11.14c orders; cursor shapes; key list; replay of the order | 11.14c, 11.14i |
| 11.14l | Player structures: ruin stage and collapse | M | 11.12m, 11.14j | `v6/structures` (ruin via `stages::derive`), `wrecks.ron`, `sf_game` rubble look | Ruin replaces the flat heap for v6 structures; collapse effect on death | 11.12m, 11.14j |
| 11.14m | Bench gate | S | all above | `sf_demo --bench --fight --props N` | Laptop: 5,000 units + 5,000 props, shadows on, p99 <= 16.7 ms; VRAM read out (< 2 GB). Owner runs | 11.14j, 11.12j-o |

## 5. Dependency graph

```
#213 11.12a ─ 11.12b ─ 11.12g ─┬─ 11.12h ─ 11.12j ─ 11.12k
                               └─ 11.12i ─┬─ 11.12l ─ 11.12m ─ 11.12n ─ 11.14l
                                          └─ 11.12o ─────────────┐
#212 10.3a ─ 11.14a ─ 11.14b ─ 11.14c ─ 11.14d ─┬─ 11.14e ─ 11.14f(opt)
                       │          │             └─ 11.14g ─ 11.14h
                       └─ 11.14i ─┴─ 11.14k      ▲
11.11c ─ d ─ e ─ f ──────── 11.14j (needs 11.14i, 11.12o) ─ 11.14m
11.13a ─ b ─ c ─ 11.13g ─ d ─ e ─ f (with wp/11.7f-1)
```

## 6. Order for at most 3 builders

Slot A = engine/game lane (renderer, shaders, `sf_game` runner/fx), Slot B = content lane (`sf_model_gen`),
Slot C = sim lane (serial by PLAN §12.3), then infantry. Reviews and sweeps run between builds.

| Wave | Slot A | Slot B | Slot C |
|---|---|---|---|
| 0 (now) | 11.11c (in flight) | 11.12b (in flight) | 11.14a (data only, no overlap) |
| 1 | 11.11d -> 11.11e | 11.12g -> 11.12h | 11.14b [xhigh] (after #212 merges) |
| 2 | 11.11f | 11.12j (heavy tank, **look gate**, then rest) | 11.14c |
| 3 | 11.14i | 11.12i | 11.14d |
| 4 | 11.14k -> 11.11g (tree sway) | 11.12o | 11.14e [xhigh] |
| 5 | 11.14j | 11.12l -> 11.12m | 11.14g -> 11.14h |
| 6 | 11.14l -> 11.14m (bench) | 11.12k -> 11.12n | 11.13a ... (infantry lane) |

If the owner wants soldiers sooner: swap Slot C to 11.13a-c after 11.14d; 11.14e-h wait. 11.12h and 11.12i can run
side by side in two slots (separate kit files and paint RON files) when Slot A is idle.

**File overlap rules.** (1) Only Slot C touches `sf_sim`, `sf_bridge`, `pinned.rs`, `ci.yml` lists, save format.
(2) Slot B writes only `tools/sf_model_gen/src/v6/<own category>/`, `assets/set_v6/<own files>`, its own
`pins_v6_<cat>.rs` and its own `unit_defs.ron` records; `v6/mod.rs` and `main.rs` change only in 11.12g. (3) Painter
config split per family (`model_paint_vehicle.ron`, `model_paint_arch.ron`) so 11.12h and 11.12i do not collide.
(4) 11.14i-k and 11.14j touch `sf_game` runner/fx like the engine lane: they live in Slot A, never beside an 11.11
package. (5) `mission.rs` is touched by 11.14a and maybe #212: 11.14a waits for #212 or stacks on it. (6) The prone
sim package (decided, unnumbered) competes for Slot C and also bumps the save format: run it before or after
11.14d, never beside it.

## 7. Risks

- Concepts show far more detail than 4000 triangles: track links, rivets and bricks must go to the painter; the
  per-piece table in 11.12h/i decides early.
- Bold team panels vs muted team colour (11.11b) and the narrow-band tests: G-C1 first or rework later.
- No alpha cutouts: camo nets and foliage are opaque geometry (a cutout material would be an engine WP).
- Path epoch storms when artillery levels a forest: 11.14b must measure many cells freed in one tick.
- 5,000 props + 5,000 units + shadows: GPU unknown until 11.14m; the art plan's G2 bench is still owed.
- Fog: a tree that falls unseen; 11.14i shows last-seen state, a rule to write down.
- Concept crops are Gemini output: look only, never committed, never traced into textures.

## 8. Not verified

Branch `wp/11.12b-textured-vehicles` (not on the remote yet) and its scope; GPU/VRAM cost of v6 densities and
of 5,000 props (estimate: ~100 atlases x 1.4 MB, ~150 MB); free tags in `Order`/`Command` hashes; one hook point for
splash in `projectiles.rs`/`weapons.rs` (not read); whether `sf_render::pick` can take a second id range without
change; whether 10.3a (#212) edits `mission.rs`; tri counts in the 11.12h/i tables (to be measured there);
whether the owner wants trees to block vision (not planned; CoH does, C&C does not).

## 9. Gate decisions (orchestrator, own judgement as the owner allowed, 16-12-2026)
- G-C1: yes, C&C-style big team panels: side panels up to 1.2 m, top-down share 20-30 %, readability limits still hold.
- G-C2: per-faction concept sheets now exist in `staalfront-render/concept/factions/` (Meridian warm tan/olive rounded, Veyran grey-blue angular with crimson trim); shapes from the sheets, colours from `model_palette.ron`.
- G-C3: role mapping follows the per-unit faction sheets (one concept per unit id); the generic sheets are secondary.
- G-D1: destructible = trees, hedges, fences, walls, sandbags, civilian houses, neutral structures; indestructible = rocks, cliffs, tank traps. Standing trees block per cell; fallen trunks do not block. Crushing yes (tanks crush fences, hedges, small trees, sandbags). Force fire = Ctrl.
- Skip 11.12c/d; painting folds into the v6 rebuilds.

## 10. Engine upgrades (owner 17-12-2026: all 7, first build Sonnet, improvement rounds Opus low)

Renderer lane, stacked after wp/11.11g-foliage (#238), one WP per branch, each with GPU cost on the GTX 1650:
- 11.11h Normal + roughness/metal maps (painter writes them; PBR-lite shading)
- 11.11i SSAO (contact/ambient occlusion)
- 11.11j Terrain: splat mix grass/earth/mud/stone with detail textures, grass tufts (cutout), deformed tracks
- 11.11k Distance haze (zoom-aware atmospheric fog)
- 11.11l Bloom for muzzle flashes, fire, explosions
- 11.11m Cascaded sun shadows (sharp when zoomed out)
- 11.11n Small: team colour muted in shader, coverage-preserving foliage mips, water
- 11.11o Vehicle part animation: road wheels/sprockets/idlers spin by distance driven, track band texture scrolls, harvester scoop roller spins while harvesting, gun recoil (owner asked 17-12-2026)

## 11. Queued 17-12-2026: WP11.12p body sizes for v6 vehicles (Tijmen saw tanks overlap)
Cause found: the sim body is a disc of radius size/2 (collision.md). heavy_tank size 1.5 cells = 6 m disc, v6 hull
mesh bounds 6.65 x 3.98 m: half-diagonal 3.9 m > 3 m radius, so hulls overlap at corners when discs touch (barrel extra).
Light tank 1.2 (4.8 m) vs 5.4 x 3.0 m. Plan: measure every v6 vehicle's hull footprint, set `size` in unit_defs.ron
(placeholder values) so the disc covers the hull (or justify a smaller cover + test), check pathing through 1-cell gaps,
re-pin checksums that move; test: settled crowd of each vehicle kind has no hull-box overlap. Consider oriented boxes
only if discs make tanks too far apart. Sonnet first build; next free slot.

## 12. CoH3 look reference from Tijmen (17-12-2026), outside the repo, look only
File: C:\Users\Tijmen!\staalfront-render\concept\reference\coh3_desert_base_tijmen.webp (never in the repo).
Lessons, mapped to work:
- One warm grade over everything, distance haze on the cliffs -> 11.11k haze + per-mission LUT (11.11a/b).
- Strong contact darkening under tents, sandbags, vehicles -> 11.11i SSAO (running).
- Ground carries the picture: cracked earth, pebbles, grass tufts, dust patches, tracks -> 11.11j (splat, tufts, tracks).
- NEW: dust plumes behind moving vehicles and from wheels -> queue WP11.11p "vehicle dust trails" (effects, presentation only).
- Cloth with folds and sag over frames (tents, tarps, Quonset hut), bags piled one by one, crates -> 11.12l must use 11.12i pieces with folds.
- Team colour is tiny there (small blue rings/lights); identity = uniform colour + white emblem. Ours 10-18 % is higher;
  next step: faction emblem decals (star-like but own design) on hulls/tents, then consider lowering G-C1.
- Vehicles carry lots of stowage clutter; infantry small, many, dynamic poses (11.13).
Second reference: concept\reference\coh3_beach_landing_tijmen.webp (look only).
- Shore: white surf line, darker wet-sand band, foam -> 11.11n2 water must have a shore foam band + wet edge.
- Burning wrecks: open flames plus tall thick black smoke columns that drift; scattered burning debris -> fx round
  (wreck fire + smoke column; current soft smoke 11.11f is the base). Tracers and muzzle flashes visible far away.
- Ground scars: craters, scorch marks, footprints/tracks in sand -> 11.11e decals: crater + scorch from shells (check
  if already), 11.11j3 tracks.
- Battlefield clutter: crates, cases, small boats, tank traps (hedgehogs) scattered -> props on maps (11.14g).
- Town on the hill: dense orange-tile roofs, plaster walls, depth by haze -> 11.12l/m houses, 11.11k haze.
- Grade: cooler and desaturated than the desert shot -> confirms per-mission light presets.
- Landing craft with ramp: an idea for a vessel later (not in scope now).
Third reference: concept\reference\coh3_airfield_tijmen.webp (look only).
- Big explosion: bright orange fireball with dark core smoke and debris streaks, it glows -> 11.11l bloom + an
  explosion fx round (fireball, debris spray, lingering smoke). Bundle with wreck fire as WP11.11q "battle fx v2".
- Ground: patchy dry grass (yellow/green mix), worn dirt paths where traffic goes, ruts -> 11.11j1 splat variety.
- Trench lines: zigzag dug trenches with sandbag lips -> new decor piece (11.12i kit add or 11.14g), infantry cover.
- Aircraft low over the field cast a big crisp shadow on the ground -> check our aircraft cast sun shadows.
- Every soldier has a crisp own shadow; tanks sharp shadows with long sun -> 11.11m cascades worth it at close zoom.
- Hangars (Quonset), cypress trees, walled compounds with gate towers -> 11.12m/n structure and tree variety.
Fourth reference: concept\reference\coh3_night_railyard_tijmen.webp (look only).
- Night: blue moonlit grade, but the picture lives on LOCAL lights: floodlights with visible light cones, lit windows,
  street lamps, muzzle flashes and hit sparks that light their surroundings. Our renderer has NO local lights (checked
  on 11.11o: no point/spot light code). NEW engine WP11.11r "local lights": up to ~64 point/spot lights per frame
  (forward, tiled or simple list in a storage buffer), short-lived flash lights from muzzle/explosions, emissive
  windows/lamps in the glb convention, fake light cones (additive cards) for floodlights; night light preset. Needs
  bloom (11.11l) first. Measure on the GTX 1650.
- Rail yard: tracks, box cars, tarps over stacked crates, barrier gate, concrete-post wire fence, flags -> props/kit.
- Hit sparks on armour (ricochet) -> 11.11q fx.

## 13. Queue for the third (non-laptop) slot (17-12-2026)
1. (running) Fable: 11.12l structures build plan.
2. NEXT: Gemini concepts (Tijmen OK 17-12: download or screenshot, outside repo, concept/README style: 800x450
   crops, same chat style as "RTS Armoured Vehicle Concepts", CoH realism + C&C sauce, muted team colour):
   Meridian sniper, civilian, technician, prone rifleman; neutral relay_transmitter, fuel_depot (+burnt out),
   archive_building, generator; bridge_segment, rail_spur, automated_gun, unmanned_artillery, evidence_crate, ore_field;
   trench line; rail-yard set (box car, tarp-covered crate stack, barrier gate). Save under concept\factions\neutral
   or meridian, update concept/README.md.
