# Structure build sheets, Meridian set v6 (onderzoeker, 17-12-2026, read-only)

Sources read: origin/wp/11.12l-2-structures docs/rules/structures_v6.md, assets/design/structures_v6.ron, kit function
list (v6/kit/architecture.rs: pitched_roof with Covering + RoofSpec.holes, chimney, window, door, wall with openings,
barn_doors, timber_frame, dormer; props in model_paint_arch.ron: sandbag_run, camo_net, tent, tarp, wire_posts,
crate_pile, pallet_stack, barrel_pile, floodlight_pole, lattice_mast, telegraph_pole); l2 pieces (gantry, mast, dish,
tank, machine) and cloth (spans, draped_stack, canvas_hut, flap); notes structures-11.12l-plan.md and
sweep-250-248-structures.md; unit_defs.ron footprints. Concepts looked at (look only): realistic/workshop_barn,
realistic/barracks, factions/meridian vehicle_factory, barracks, refinery, destroyed/meridian_1, meridian_2.
Not verified: exact signatures of kit functions beyond names; whether a barrel-vault roof exists anywhere in the kit
(I found none: it is listed as a new piece below). Cell = 4000 mm; footprint (w, h) = (x, z) as in the l2 recipe.

## 0. Rules for every sheet (lessons from the construction center)

R1 Team colour: target 6-12 % top-down (below today's RON band 100-300 permille: needs an owner decision, see end).
   Only small worn carriers: flag on pole, one tarp or cloth, thin worn lines (<= 250 mm wide) on doors/eaves, a painted
   number board, a jerrycan stack's cloth. No stripe fields on aprons, no roof bands wider than 1200 mm.
R2 States are fitted ONCE: every state file carries the same 4 invisible corner markers (or the roster fits from the
   record's cells, not from the file bounds), so nothing grows 2.5 % when it breaks (sweep D4).
R3 Heavy cut and soot apply only inside `Built.volumes`. Yard pieces get their own wear form (fallen, tilted, holed),
   never the house's plane (sweep D3).
R4 Heavily damaged = jagged, not a black box: break line per wall from 3-5 hashed points (sawtooth, 400-1400 mm step),
   one gable or corner left standing to 70-90 % height, roof framing (rafters/purlins at 600 mm) left as a few
   tilted sticks, soot only above openings and on the break band (band 500 mm, not 900), rest of the wall keeps its
   material. Rubble heaps against the walls outside AND inside, in the wall's material (brick-red, planks), not only
   dark chunks. Target mean luminance of the heavy state >= 55 % of finished (measure in a test).
R5 Apron never clean: tyre ruts (two dark worn bands), an oil stain, cracked panel joints, mud spill at the edges,
   2-4 clutter groups standing on it (barrels, crates, pallets). Concrete rain streaks off on horizontal faces.
R6 Machines get markings and parts: generator = skids + radiator grille + exhaust + a cable to the wall; tank = cradle
   + ladder or walkway + filler cap + a stencil band in a darker olive (not team).
R7 Numbers in RON: every position, size, count and the order of team carriers live in a per-structure RON block like
   `construction_center`; Rust holds only shape logic. A test reads the RON and pins it; no `const` mm in the recipe.

## 1. Meridian vehicle factory (record kind 4, 3x4 cells = 12.0 x 16.0 m, slab foundation)

Concept core (faction sheet): two parallel vaulted halls with roller doors and hoist beams, twin brick-red stacks,
two upright tanks with pipes, a lying tank, a side platform with stairs and a machine, floodlights. Body/material
(realistic barn): brick walls, rusty corrugated roof, timber lean-to, gantry hoist, tracks lying on the ground.
Hybrid decision proposed: two brick halls side by side, ridge along z (the long axis), gable doors facing +z (the
front, toward the camera's lower edge), corrugated **barrel-vault** roofs (faction silhouette) - or, if the vault
piece is not built, corrugated pitched roofs at 30 deg (barn). The vault is the one read-at-a-glance shape; recommend it.

Body (model space, centred; front = +z):
- Hall A x -5400..-200, Hall B x 200..5400 (each 5200 wide), z -6800..+4400 (11200 long). Brick walls 360 thick,
  eave 4200, vault rise 1700 (crown 5900). Valley gutter between halls at x 0, 400 wide, 3900 high.
- Gable front walls: one roller door per hall 3600 w x 3400 h, the door of hall B half open (dark interior with a
  vehicle hull block inside). Brick pilasters 500 wide at the gable corners, a curved brick/plaster arch band
  (arch_plaster_dark) 300 high under the vault edge.
- Side walls: 4 windows each (1200 x 900, steel frames, arch_glass dirty), sill 1800.
- No lean-to: the side strips (600 mm each) are too thin; the platform, machine and clutter stand in the front
  yard z 4400..8000 (3600 deep).
- Apron z 4400..7900, x -5900..5900, 100 high, ruts out of both doors.
- Roof furniture: ridge vent box on each vault 600 w x 400 h x 6000 long (louvre), 2 short pipes elbowing from
  the side walls into the vault (pipe run piece).

Recognisable parts at zoom 12 (6-8):
1. Twin corrugated vaults with a valley - NEW piece `vault_roof` (corrugated, RoofSpec-style holes).
2. Two roller doors, one half open with a lit interior - NEW `roller_door` (slats as tone bands, guide rails, open share).
3. Hoist beam sticking out over each door (I-beam 300 x 200, 2400 out from the gable, chain + hook) - reuse gantry's
   girder/drum/hook code split into NEW `hoist_beam`.
4. Two brick stacks behind hall A (r 450, h 9000, dark cap band, soot at the top) - NEW `stack` (round, 8 sides lvl0).
5. Two upright tanks with domed tops at the back-left corner (r 900, h 3200 on a steel frame 900 high) plus pipe run
   into the wall - NEW `upright_tank` + `pipe_run`; the lying tank = existing `tank` (len 3300) at the right front.
6. Machine on skids by the right wall = existing `machine` + its cable.
7. Front clutter: barrel_pile, crate_pile, a loose track run lying on the ground (reuse running_gear track segment
   at lvl0 only), floodlight_pole x2 at the front corners.
8. Antenna on the vault crown (thin whip, telegraph-style) - existing lattice_mast at 40 % or a whip from `mast`.

Materials: walls arch_brick; vault arch_corrugated (rust from the painter); arch band arch_plaster_dark; doors
arch_steel; stacks arch_brick with arch_dark top 900; tanks st_olive; platform arch_steel; apron st_concrete with
ruts; hoist arch_steel. No new material needed except optional `st_olive_dark` for stencil bands (R6).

Team carriers (target 8-10 %): (a) a worn painted band 250 high along each vault's front edge (curved strip, under the
cap, panel cap ok), (b) the top half of the half-open roller door slats (1 panel 3600 x 1000? exceeds cap -> 3 slat
bands 250 high with gaps), (c) a flag on pole at the front-left corner (1000 x 650 cloth), (d) a tarp over the crate
pile. Order: flag, vault edge bands, door slat bands, tarp. Top-down the vault bands dominate; keep them <= 300 wide.

States:
- Foundation: slab (record Slab) over the whole hall plan + apron outline in formwork; 2 rebar mats; the stack bases
  as two round concrete stubs; ONE setting-out flag (team) not many stripes.
- Scaffolding: brick walls to 60 % of roof level (roof_level about 4800, cut 2900, below the door heads at 3400,
  so the doors show as open frames). Vault ribs (steel arches, 4 per hall, NEW in
  vault_roof lvl "ribs only") standing full height on the cut walls = the key under-construction read. Stacks at 40 %.
- Damaged: 3-4 holes in the vaults (ribs visible), one roller door hanging skewed, one stack top missing 1500,
  soot above the holes, rubble of corrugated sheets on the apron.
- Heavily damaged: hall A vault collapsed inward (ribs bent, 2 sheet slabs slanting into the hall), hall B vault
  half standing at the back, gable of hall B kept to 80 % with the door frame; side walls sawtooth 1500-3200; one
  stack broken at 4000, its top lying across the apron (stack segment, brick-red); upright tanks: one tilted 15 deg,
  one holed; lying tank whole. Fire anchors in hall A, smoke at the broken stack.

Triangles (aim under 8000/2400/500; record has 4500/1600/380 - re-pin to about 6400/2200/460):
vaults 2 x 900 / 2 x 300 / 2 x 40; walls+windows 1600/550/100; doors 2 x 250 / 2 x 80 / 2 x 12; hoists 2 x 120 /
2 x 40 / 0; stacks 2 x 120 / 2 x 40 / 2 x 12; tanks 3 x 200 / 3 x 70 / 3 x 16; machine 300/100/24; clutter+floods
900/250/40; apron 100/40/8. Total about 6400 / 2200 / 460.

RON (`vehicle_factory` block): hall x ranges, z range, wall_mm, eave_mm, vault_rise_mm, gutter_mm; door w/h and
open_permille per hall; window count/size/sill; hoist out_mm; stacks [(x, z)], stack r/h; upright tanks [(x,z)], r/h;
lying tank at; machine at; clutter [(kind, x, z)]; floods; flag at; team order list; apron ranges; wear: holes per
vault [(z, r)], collapsed hall index, stack break_mm, tank tilt_deg.

Most likely wrong: (1) the vault built as a pitched roof by laziness -> reads as the barn, not a factory; (2) door
team slats over cap or too loud (keep them below 10 %); (3) the heavy cut slicing the stacks and tanks (R3) - give the
stack its own break.

## 2. Meridian barracks (package l3, record kind 3, 2x3 cells = 8.0 x 12.0 m, earthwork foundation)

Concept core (faction): a Quonset-style concrete/steel hut with buttresses, an entrance block with double doors, an
antenna and dish on the roof, sandbag MG nest, jersey barriers, chain-link fence, crates and barrels, floodlights.
Body/material (realistic): two plank huts with corrugated roofs, chimney pipes, sandbags at the doors, plank steps and
duckboards, firewood, telegraph pole with wires, a tarp slung between the huts.
Hybrid proposed: ONE plank hut body would waste the role core; recommend two plank huts (realistic) side by side along
z, joined by a canvas `spans` between them (realistic tarp), with the role core reading on top: a roof antenna (whip +
small dish) on the rear hut, a sandbag MG nest at the front corner, jersey/sandbag barrier run at the front. If the owner
wants the Quonset silhouette instead, the vault_roof piece from sheet 1 covers it (plank end walls, corrugated vault).

Body: footprint x -4000..4000, z -6000..6000.
- Hut 1 (left): x -3700..-700 (3000 wide), z -5600..3000 (8600 long), plank walls 120 thick, eave 2600, corrugated
  pitched roof 30 deg ridge along z (ridge about 3470), eave overhang 300, raised 450 on a stone/brick sill.
- Hut 2 (right): x 700..3700, z -3600..5000 (offset 2000 forward: breaks the symmetry, as in the concept).
- Each hut: gable door at +z under a small corrugated porch (1400 wide), plank steps (3 treads), 4 windows a side
  (800 x 900), one stove pipe through the roof (r 100, 900 above), 2 patched/missing roof sheets at level 0 (holes).
- Between the huts (x -700..700): canvas `spans` 1 x 3 bays or a sagging tarp from eave to eave, duckboards under it.

Recognisable parts (zoom 12):
1. Two parallel corrugated ridge roofs with patched sheets (existing pitched_roof Covering::Corrugated + holes).
2. The sagging tarp between them (existing cloth spans/sagging_sheet).
3. Sandbag piles at both doors + an MG nest ring at the front-left (existing sandbag_run, NEW `sandbag_ring` = run along
   an arc, 3 courses, gap for the gun).
4. Roof antenna: whip 3000 + small dish r 450 on hut 2 (existing dish scaled, mast whip).
5. Telegraph pole with sagging wires to the hut (existing telegraph_pole + NEW wire catenary if not in kit).
6. Duckboard walks and plank steps (NEW `duckboard` = slats on 2 runners; cheap).
7. Firewood stack and barrels along hut 1's left wall (crate_pile/barrel_pile; NEW `log_stack` optional).
8. Flag on pole by the front (team) - NEW `flag_pole`.

Materials: walls arch_planks_old (hut 1) and arch_planks (hut 2); roofs arch_corrugated; sill arch_stone; porch
arch_timber; steps/duckboards arch_planks_old; tarp arch_canvas; sandbags arch_sandbag mix; stove pipe arch_dark.
Ground st_earth with mud; no concrete. No new material.

Team carriers (target 7-9 %): flag (1000 x 650), a small painted board over each door (900 x 300), the tarp between
the huts? NO - keep the tarp canvas; use one smaller blanket/cloth over the MG sandbags (1000 x 800) and a worn number
board on hut 2's gable. That set lands near 3-4 % top-down; to reach 7-9 % add a team-coloured canvas half of the
centre tarp (one bay of spans, 2400 x 2600 split into two 1200 panels with a seam). Decision needed (see end).

States:
- Foundation (Earthwork): two graded pads with pegs and string lines along the hut outlines, a pile of planks and a
  pile of corrugated sheets beside, one flag.
- Scaffolding: stud frames (timber_frame) standing full eave height, planks only to 60 %, roof = rafters only, one
  corrugated sheet stack on the ground; no tarp.
- Damaged: 3-4 roof sheets gone (rafters show), one window shutter hanging, tarp torn (flap hanging), soot above one
  window, sandbags slumped.
- Heavily damaged: hut 1 burnt out - planks gone in sawtooth to 400-1600, studs standing as charred posts (thin), roof
  fallen inside as 4-6 slanted sheets; hut 2 front half standing with its gable and porch, rear half collapsed; tarp
  shreds on poles; sandbag nest kept (yard piece, R3); pole tilted 10 deg with wires dropped. Plank rubble inside
  and spilling 1 m outside in planks tone, not black.

Triangles (record 4600/1700/400; enough): huts 2 x 1500 / 2 x 500 / 2 x 110; tarp 300/100/20; sandbags 700/250/60;
antenna+dish 250/80/12; pole+wires 150/50/10; duckboards+steps 400/120/20; clutter 600/200/40. Total about 5400 / 1800 /
380 - re-pin the record to 5400/1800/400 or drop hut detail.

RON (`barracks` block): huts [(x0, x1, z0, z1, eave_mm, sill_mm, planks: 0|1)], pitch, overhang, porch w, steps, windows
per side, stove pipe at, holes per hut; tarp bays/corners; sandbags runs [(x, z, len, dir)], ring (x, z, r, gap_deg);
antenna at, dish r; pole at, wire targets; duckboards [(x, z, len, dir)]; flag at; team order.

Most likely wrong: (1) two identical huts mirrored - break it with the 2000 offset, different plank tone and roof
holes; (2) team too small to pass the current band (need the owner decision) or forced up with a big panel; (3) cloth
tarp clipping the roofs at lvl 2 (span corners must sit on the eaves, not inside the roof).

## 3. Meridian refinery (package l4, record kind 2, 3x4 cells = 12.0 x 16.0 m, earthwork foundation)

Concept core (faction): two tall silos with pipes and a ladder, an inclined conveyor into a crusher drum, a dumping
hopper with a ramp for the harvester, a two-storey plant house with a flat roof and stacks, a lean-to with a corrugated
roof, lying tanks at the corners, an ore heap. Body/material (realistic supply depot): sheds, camo net, stacked crates.
Hybrid: plant house in plaster/brick (realistic), everything else from the faction core.

Body: footprint x -6000..6000, z -8000..8000. Dock ramp on +x (harvester side) as plan says.
- Silos: 2 at the back-left, centres (-3600, -5000) and (-1200, -5600), r 1500, cylinder 7000 on 4 legs 1200 high +
  ring beam, cone roof 700, ladder on silo 1, a walkway between their tops. Leave room: third silo optional, lvl0 only.
- Plant house: x 1000..5600, z -6800..-1800, two storeys (eave 6200), flat roof with parapet 300, 2 short steel stacks
  (r 250, 1800 above roof), roof box (fan). Lean-to on its front: x 2400..5600, z -1800..1200, mono-pitch corrugated
  from 3600 to 2600.
- Crusher: drum (r 1100, length 1800) in a steel frame at (-500, -800), fed by the conveyor from the silos and feeding
  the hopper. Conveyor: inclined box truss 900 wide from (-2400, -3600, h 6500) down to (-500, -800, h 2600).
- Hopper/dock: concrete box x 2000..5800, z 2000..5400, 2800 high with an opening on +x and a steel ramp 4000 long
  dropping to the ground at x 6000 (ore spill on it). A hopper roof over it, 30 % of it covered.
- Ore heap: low mound by the hopper (st_earth + ore tone), 2 lying tanks (existing `tank`) at (-4800, 6000) and
  (4800, 7000).

Recognisable parts (zoom 12):
1. Two silos with cone roofs (NEW `silo` = upright_tank variant with legs and cone; share code with sheet 1).
2. The inclined conveyor truss (NEW `conveyor` = box truss with belt top and rollers lvl0).
3. Crusher drum in its frame (NEW `crusher` = machine variant: drum + flywheel disc).
4. Dock hopper with ramp and ore spill (NEW `hopper_ramp`; ore spill as rubble chunks in an ore tone).
5. The flat-roofed plant house with two stacks (existing wall/window/door + NEW `stack` small variant).
6. Pipe runs from silo to house (NEW `pipe_run`, bends at right angles, 160 dia).
7. Lying tanks (existing `tank`) and crates (existing).

Materials: silos/drum/tanks st_olive (silo walls maybe a new `st_olive_pale` sand-olive for the concept's light
tanks, optional); plant house arch_plaster + arch_brick base 900; flat roof arch_dark/roofing; lean-to arch_corrugated;
conveyor/frames arch_steel; hopper st_concrete; ramp arch_steel; ore: NEW material `st_ore` (blue-grey, matching the
neutral ore field crystals) - one small material, also used by the harvester tiles if it exists. Ground st_earth.

Team carriers (target 8-11 %): one worn painted band around each silo 350 high (ring split in 8 segments so no
panel > 1200), a band on the hopper roof edge (250), flag on the plant house roof, a tarp over the crate pile.

States:
- Foundation (Earthwork): graded pad, the silo legs' footings as 4+4 concrete pads, the hopper pit dug (dark recess),
  pegs and string.
- Scaffolding: silos as ring beams + vertical staves to 60 %, no cones; plant house walls to 60 %; conveyor missing;
  crusher frame only.
- Damaged: holes in silo 2 (dark, ore spilling at the foot), conveyor belt hanging, one stack gone, lean-to roof holed.
- Heavily damaged: conveyor collapsed (one end on the ground, truss bent), silo 2 torn open top 40 % missing with
  jagged rim, silo 1 standing scorched; plant house top storey gone in sawtooth, ground storey kept; hopper and ramp
  intact (concrete survives), ore and rubble heaps. Fire at the crusher, smoke at silo 2.

Triangles (record 4700/1700/400 -> re-pin about 6000/2100/450): silos 2 x 600 / 2 x 200 / 2 x 30; house+lean-to
1500/500/100; conveyor 500/150/20; crusher 400/130/24; hopper+ramp 400/150/30; pipes 400/120/0; tanks 2 x 200 / 2 x 70
/ 2 x 16; clutter+ore 900/280/60. About 6000 / 2050 / 430.

RON (`refinery` block): silos [(x, z)], r, h, leg_h, cone_h, ladder on; walkway; house ranges, storeys, eave, parapet,
stacks [(x, z)]; lean_to ranges + heights; conveyor from/to (x, y, z), width; crusher at, drum r/len; hopper ranges,
height, ramp length; ore heap; tanks; pipes [list of points]; team order; wear: silo holes, conveyor fall.

Most likely wrong: (1) too busy: at zoom 12 the conveyor and pipes become noise - keep pipes to 2 runs; (2) silo
team rings read as stripes if wider than 350; (3) the dock ramp on the wrong side of the harvester's approach (check
the dock cell in sf_sim's refinery logic before placing it; not verified here).

## 4. Remaining Meridian structures (short sheets)

Power plant (kind 1, 2x3 = 8 x 12 m). Core (destroyed sheet + faction): brick hall with a vault roof and two round
cooling/boiler tanks, transformers in a fenced yard, a lattice pylon. Body: brick hall 6 x 7 m, vault_roof, eave 4000;
2 upright_tank (r 1100, h 4000) behind; 2 transformer boxes (machine variant with fins and insulators: arch_insulator
exists) in wire_posts fence; lattice pylon 9 m (lattice_mast). Team: flag, worn band on the vault edge. ~4800/1700/380.
Heavy: vault caved, tanks holed with fire, pylon bent at 50 %.

Radar (kind 5, 2x2 = 8 x 8 m). Concrete bunker block (6 x 5 m, 2500 high, chamfered buttresses) carrying a big dish
(r 2200, existing dish scaled, turns via anchor) + a lattice mast 10 m at a corner + a small plaster hut. Team: flag,
a thin band on the dish rim back (not the bowl). ~3600/1300/300. Heavy: dish fallen on its rim, mast folded.

Defence tower (kind 6, 1x1 = 4 x 4 m). Round concrete pillbox (r 1700, 2400 high) with slits, turret on top (gun
geometry is a separate model if the turret rotates - check sf_render's turret split, not verified), sandbag ring
around (sandbag_ring). Team: one thin band under the turret ring + flag pennant. ~1800/700/180. Heavy: wall breached,
turret tilted.

Advanced defences (kind 7, 2x2 = 8 x 8 m). Concrete gun emplacement with a sandbagged parapet, a heavier
turret/barrel pair, ammo crates, camo_net half over it. Team: camo net is NOT team; small flag + a stencil board.
~3400/1200/280.

Ore silo (kind 43, 2x2 = 8 x 8 m). Two silos from sheet 3 (r 1500) on a concrete pad, walkway between, short
conveyor stub. Team: one ring segment set per silo. ~2600/900/220. Reuses refinery pieces; build after l4.

Shipyard (kind 8, 4x5 = 16 x 20 m). Slipway (concrete ramp into water at -z/+z depending on the map's water edge; not
verified how the game orients it), a steel gantry crane (existing gantry at 1.4x, steel instead of timber), a brick
shed with vault_roof, bollards, a hull on the slip (vessel model at lvl1 reused if the budget allows). ~7500/2400/500:
at the budget edge; cut the hull to a keel + ribs.

## 5. Veyran differences (one paragraph)

Veyran keeps the same records and the same pieces with other parameters: board-formed concrete (st_concrete) and
riveted grey-blue plate (st_plate, st_plate_dark) instead of brick, plaster and planks; flat or shallow mono-pitch
steel roofs instead of corrugated vaults and tile; angular silhouettes - octagonal stacks (stack sides 8 at all levels,
plate), chamfered bunker corners, a steel gantry instead of timber, a cupola instead of the barracks antenna; low
concrete blast walls instead of sandbags (sandbag_ring -> concrete_ring variant). Team carriers: the thin muted
crimson base trim (st_trim) is faction identity, NOT team; team sits on a narrow painted plate band (<= 250) under the
roof edge, a pennant on a short steel mast, and number plates on doors - target the same 6-12 %. Damage reads as torn
plate (bent sheets with rivet edges) and broken concrete with rebar ends, less fire, more grey dust.

## 6. Shared new pieces (build once, own module `v6/structures/yard.rs`, numbers in `pieces` of the RON)

- `vault_roof` (corrugated barrel vault, ribs-only form for scaffolding, holes like RoofSpec, collapsed-inward form)
  - factory, power plant, shipyard, barracks option. Biggest win.
- `roller_door` (slat bands, guide rails, open share 0..1000, skewed form for damage).
- `stack` (round brick or octagonal plate, cap band, soot top, broken form with a fallen top segment).
- `upright_tank` / `silo` (one piece: legs or saddle, dome or cone, ladder, walkway option, holed/torn form).
- `pipe_run` (list of points, right-angle bends, flanges at lvl0, nothing at lvl2).
- `hoist_beam` (cantilever I-beam + trolley + chain + hook; cut out of gantry).
- `flag_pole` (pole 4500, cloth 1000 x 650 sagging with 2 folds, team; torn/burnt form). The default team carrier.
- `sandbag_ring` (sandbag_run along an arc with a gap) and its Veyran `concrete_ring`.
- `duckboard` and `wire_catenary` (cheap; wires as 2-tri ribbons lvl0 only).
- `conveyor`, `crusher`, `hopper_ramp` (refinery, reused by ore silo/neutral).
- `wall_break` helper (not a piece): sawtooth top for a cut wall from hashed points, used by R4 instead of one plane.
- `rubble_heap` helper: chunks in the parent wall's material + a low mound, against walls inside and outside.

## 7. Texel density with the atlas at 89.5 %

- One 2048 image per structure is the unit; the construction center fills 89.5 % at median 25 texels/m. A factory of
  similar size will land the same; nothing more fits by packing alone.
- Paint repeating surfaces once: corrugated vault sheets, plank walls, brick runs and silo cylinders tile in model
  space - give them a shared tiling chart (e.g. 2 x 2 m of brick = one chart instance reused by all wall quads via
  repeated UV) instead of unique charts. Needs a painter mode "tiled chart" with AO baked to vertex colour instead of
  texels (AO is already low-frequency). Biggest saving: walls and roofs are 60-70 % of the area.
- Do not chart what the camera never sees: bottom faces, faces under the slab, inner faces of closed boxes, roof
  undersides at lvl1/2 (cull before charting).
- Lower density on vertical faces facing away (-z back walls, top-down share small): weight per chart by the
  top-down visibility (camera is top-down-ish: roofs and the yard need texels, walls half).
- Lvl1 and lvl2 triangles reuse lvl0 charts (already true when the corners coincide); make the lvl1 roofs keep lvl0's
  corner points so they join.
- Damaged/heavy soot twins: limit soot charts to triangles within the scar reach (already), and drop the 900 band to
  500 (also fixes the black box) - halves the twin area of the heavy state.
- If still short, 2048 -> 2048 x 4096 for the shipyard only, after measuring VRAM sharing (open in the plan notes).

## Open questions for the owner

Q1 Team share: the RON band is 100-300 permille and aims 150-180; the new decision (muted, small carriers) fits 60-120.
   Change `team.band_permille` to (50, 150) and the aims to 80-100? Without it, sheets 2-4 must add big panels.
Q2 Vehicle factory roof: barrel vaults (faction silhouette, new piece) or pitched corrugated barn roofs (realistic)?
Q3 Barracks body: two plank huts (realistic) with role props, or one Quonset vault (faction)?
Q4 Fit rule: fix the per-file fit in roster.rs (fit from record cells) before l3, as one small shared PR?
Q5 Tiled-chart painter mode (section 7): worth an engine/tool WP before l3, or accept ~25 texels/m?

## Decisions by the orchestrator (17-12-2026)
- Q1: team share band for structures becomes (50, 150) permille, aims 80-100. Done in the l2 fix round.
- Q2: factory gets barrel-vault roofs (new piece `vault_roof`).
- Q3: barracks is two offset plank huts, not a Quonset.
- Q4: the fit fix (all states one extent) is part of the l2 fix round, not a separate PR.
- Q5: accept about 25 texels/m for now; the reusable-texture painter mode is a later tool package if the look needs it.
