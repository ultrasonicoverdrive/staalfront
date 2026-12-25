# Art style: set v5 (WP11.6a)

The rules every generated model and cutscene part follows from WP11.6a on, so that WP11.6b-d and
the Phase 12 restyle look like one game. Style **G, "semi-realistic, muted"** (decision Tijmen
14-11-2026; made realistic in colour by WP11.6p, decision Tijmen 15-11-2026: "the images must be much
more realistic in colour"; the bright palette of WP11.6a is gone). The reference was a small concept sheet generated with Canva at the project owner's
request; it is a style reference only and is not in the repo. A later, more realistic target
(style F) needs textures and shadows in the engine: that is a separate engine WP, see "Later" below.

Everything here is made by our own generator, `tools/sf_model_gen` (`cargo run -p sf_model_gen`):
no external meshes, no textures, no downloaded art. The numbers that tune the look live in
`assets/config/model_palette.ron` (colours) and in the recipes and kit constants of the tool.

## 1. Palette (`assets/config/model_palette.ron`)

sRGB. One slot per surface type, the same six material slots in every model and in this order, so a
later texture step can key on them: `paint` (main hull paint), `paint2` (second paint), `team`,
`metal` (gun steel, fittings), `rubber` (tracks, tyres, running gear), `accent`.

| Slot | Meridian | Veyran | Neutral | Network |
|---|---|---|---|---|
| `paint` | warm sand `#b2a088` (178, 160, 136) | cool grey-blue `#6c7a8a` (108, 122, 138) | grey-green `#888e80` (136, 142, 128) | graphite `#4a4c50` (74, 76, 80) |
| paint light (highlight, `paint3` of neutral) | `#c8baa4` (200, 186, 164) | `#8896a4` (136, 150, 164) | `#9ea494` (158, 164, 148) | `#5c5f64` (92, 95, 100) |
| `paint2` | olive `#5e5838` (94, 88, 56) | dark slate `#3c424c` (60, 66, 76) | `#565a4c` (86, 90, 76) | `#303237` (48, 50, 55) |
| paint2 shade | `#45422e` (69, 66, 46) | `#4e535a` (78, 83, 90) | `#42463c` (66, 70, 60) | `#3c3f46` (60, 63, 70) |
| `metal` | `#3c3932` (60, 57, 50) | `#3a3d43` (58, 61, 67) | `#42413c` (66, 65, 60) | `#323237` (50, 50, 55) |
| `rubber` | `#2e2c28` (46, 44, 40) | same | same | same |
| `accent` | glass `#3e4a52` (62, 74, 82) | dull crimson `#7a1e28` (122, 30, 40) | `#7a4a30` (122, 74, 48) | amber `#8a6420` (138, 100, 32) |
| `team` | the player colour (the file stores a neutral `#ebebeb`; the engine replaces it, at full strength) | same | none (third slot is `paint3`) | same as Veyran |

WP11.6p (15-11-2026): the realistic palette. The first sample of the Canva restyle of the M1 shot
(reference only, not in the repo) gave the on-screen colours; they were lifted to albedo values (a top
face renders at about 0.95 of its albedo, a side at 0.5-0.8), and Veyran was set slightly bluer so the
factions stay apart at distance: Meridian reads warm tan and olive, Veyran cool grey-blue, at the
in-game zoom of 0.12 too (`docs/screenshots/wp11.6p/`). Previous values (style G bright): Meridian
paint `#dcb450`, Veyran paint `#7894b2`. No channel bound is pinned on the paints (Meridian paint
light reaches 200); the test pins muting instead: every `paint` and paint light has a saturation of at
most 0.30, and every `rubber` a brightest channel of at least 40. The Veyran accent stays darker than
any player colour (no channel above 160, asserted in the same test file).

A test pins the shipped values (`tools/sf_model_gen/tests/models.rs`,
`the_shipped_palette_has_the_realistic_values`).

## 2. Shape language

- **Meridian: rounded.** Large chamfers on hull and turret corners, domes, round tanks, a lying
  drum; sand hull, olive fenders, covers and fittings.
- **Veyran: angular.** Wedges with a pointed nose, sloped plates, octagonal stacks, sharp gun heads;
  steel blue-grey plates over a gunmetal base.
- **Proportions realistic, the silhouette slightly exaggerated:** turret and barrel about 15-20 %
  oversized against a real vehicle of that size, so they read at the 80 degree far view.
- **Detail as real geometry**, within the budgets: panel lines (thin raised strips, toned darker),
  hatches (a rim and a darker lid), louvres and vents, track cleats and road wheels, bolts on large
  flat areas, antennas. Dark running gear (`metal`, `rubber`).
- **Footprint:** a model stays inside the model it replaces (set v4) and inside the footprint of its
  role in `unit_defs.ron`; the barrel included.

## 3. Team colour

The team colour is the engine's dynamic region (the material named `team`):

- **narrow stripes, not frames** (refinement round 2, 14-11-2026): every band is about
  0.25-0.35 m wide, so the team colour reads as markings; a test holds every upward-facing team
  triangle of LOD0 and LOD1 to at most 350 mm across (`every_team_band_is_narrow`; LOD2 is the far
  view, where the harvester drum keeps two wider bands for its 150-triangle budget). Where narrow
  stripes do not reach 20 %, add stripes rather than widening them: two concentric roof bands
  (`team_rings`, built with `insets` so the band is equally wide across the chamfers), a platform
  edge stripe, two cross bands on a deck, stripes on a crane arm, a ring on a tank top, four narrow
  drum bands;
- **bands and trim, never whole surfaces** (tuning round 14-11-2026): a band round the turret roof
  edge, a stripe across the rear deck, a stripe along the fenders or the hull top, panels on the
  skirts, a band round a building's roof edge, a flange on a stack, the shoulder of a tank, a pad
  marking, bands round a drum; never a full roof, never a single triangle and never a diagonal. A
  roof band is built with `kit::frame` and the roof inside it is filled flush (`team_frame` in the
  recipes), because a band standing proud of a large roof face darkens all of it in the baked AO;
- **aim at 20-25 % of the top-down view in every level** (set v5; the likeness set v6 aims at 10-18 %, measured on
  the painted mask, see G-C1 below); `sf_asset_check`'s `team-share` rule still
  asks 20-40 %, the generator test caps it at 30 %
  (`the_checker_finds_nothing_and_the_team_share_is_20_to_30_percent_in_every_level`); at least 12
  team triangles per level (`the_team_colour_is_bands_and_panels_never_one_triangle`);
- the team vertices carry no baked shade (the loader ignores `COLOR_0` on them), so every player
  colour shows at full strength.

### Decision G-C1: team panels in the likeness sets (WP11.12g, 16-12-2026)

For set v6 and later (the Command & Conquer flavoured Company of Heroes look rebuilt from concept art, see
`docs/pipeline/likeness.md`) the team colour may be **big panels, up to 1.2 m across**, where the concept art shows
a large painted plate (a turret flank, a hull side, a roof), instead of the 0.25-0.35 m stripes above; the
**top-down team share was 20-30 %**, now 10-18 % (change below). The stripe rule of this section (`every_team_band_is_narrow`) belongs to set
v5; a likeness package that uses a wider panel says so in its PR and keeps the share inside 10-18 % (see the change below). Not yet
enforced by a test: the 1.2 m cap and the share are held by the checker rules `team-mask-top` (5-40 %) and the
per-package tests; a dedicated cap test arrives with the first package that paints a panel wider than a stripe.

**Change G-C1 (orchestrator, 17-12-2026, WP11.12j2 round 3).** The 20-30 % target was wrong: the concept art shows a
muted team colour of about 8-15 % of the top-down view, and the owner chose a muted team colour in the world. New numbers for
the likeness sets (v6): top-down team share **10-18 %** at level 0 (5-40 % in the other levels, as the checker takes);
panels and stripes at most 1.2 m; `sf_asset_check`'s `team-mask` limit on the visible team texels drops from 25 % to **18 %**
(`TEAM_MASK_SHARE`). Readability comes from a stripe pattern placed on top surfaces (2-3 thin worn bands across the turret
roof, a band on the glacis, one diagonal band on each hull side), 200-300 mm wide with the wear layer on, not from area.
The 10-18 % is measured on the shipped file's painted team mask (the top-down view of LOD0, `facts.mask_top_share[0]`,
asserted per kit vehicle in `tools/sf_model_gen/tests/vehicles.rs`, fix round 17-12-2026), not on the unpainted `team`
geometry, which reads lower because the painter grows the mask into its border.

### Team colour in a texture (WP11.7c)

A textured part (WP11.7b) may take the player colour from **the alpha channel of its base-colour
PNG** instead of from `team` vertices:

- erase (make transparent, alpha 0) the texels that should become the player colour: a shoulder
  patch, a helmet band, a vehicle stripe; leave every other texel opaque. Save an RGBA PNG; the
  material stays `alphaMode` `OPAQUE`;
- **keep the colour under the erased region**: many PNG savers throw away the RGB of fully
  transparent texels (they become black, and the player colour would draw black). In GIMP tick
  "Save color values from transparent pixels" on export; in Blender save the image as RGBA PNG
  from an image whose colour is kept under the alpha. `sf_asset_check` warns when the team texels
  average below 16 of 255;
- **paint the erased region in grey**: its RGB brightness is kept (white = the full player
  colour, darker = a darker player colour), so folds, seams and dirt painted there show through
  the colour. Its hue is ignored. Soft edges (alpha between 0 and 255) blend texture and colour;
- **aim at 3-18 % of the visible texels** (the texels the part's UVs use; `sf_asset_check` warns
  outside the band, rule `team-mask`). Since G-C1 (17-12-2026) the upper edge is 18 % (`TEAM_MASK_SHARE`); it is a start value,
  not final; keep the same rule of thumb, narrow markings and no whole surfaces;
- **seen from above**: the mask must face the game camera. For a model without a `team` material
  `sf_asset_check` measures the mask in the top-down view of each LOD and warns outside 5-40 % (rule
  `team-mask-top`, WP11.8a; the set v6 vehicles are held to 10-18 % of LOD0 by `tools/sf_model_gen/tests/vehicles.rs`,
  which the checker does not enforce because other masked assets sit outside that band); stripes on roofs, decks and fenders pass, a mask on the sides does not;
- **no faint alpha**: an image with alpha below 255 somewhere but never below 128 marks no team
  region (it is not a mask), yet the shader blends its colour towards the player colour by the
  exact alpha. `sf_asset_check` warns (rule `team-mask`); keep the image opaque or paint a real
  mask. Gap: an image with a real mask plus faint texels elsewhere (alpha 128 to 254) gets no
  warning, though the shader blends there too;
- do not also texture a `team` material: that is refused. `team` vertices and a texture mask
  can coexist in one model (different parts).

## 4. The fixed accent

Veyran's crimson is a fixed faction mark, not a team colour: **small** (a trim at the hull rear, a
slit on the tower, a glow band on a stack, corner lamps) and **darker than any player colour** (no
channel above 160), so a red player's bands are never confused with it. Meridian has no fixed
accent; its `accent` slot is glass.

## 5. Shading: baked into the vertex colour

The renderer has one directional light, an ambient term and no shadows or textures, so depth is
baked per vertex into `COLOR_0` (`tools/sf_model_gen/src/shade.rs`), which the loader multiplies into
the material colour:

- **ambient occlusion:** 17 rays per corner over the face's hemisphere, 1.4 m reach; the blocked
  share times 2 (`AO_GAIN`, tuning round: twice as visible), up to 60 % darker (so half the rays
  blocked is already the full darkening: creases, under overhangs, between hull and tracks);
- **grime:** up to 20 % darker at the ground (`GRIME` 0.20), fading out at 1.3 m (`GRIME_HEIGHT_MM`
  1300; WP11.6p; 40 % in the bright style, which was about twice the first 22 %);
- **dust** (WP11.6p, `DUST`, `DUST_SRGB`, `GRIME_HEIGHT_MM`): at the ground the colour moves 0.28 of
  the way towards the fixed warm earth colour (118, 104, 82) (sRGB, taken to linear and lit like the
  face: times the occlusion and the downward term), fading linearly to none at 1.3 m, the same height
  as the grime (hulls, tracks and the lower walls of structures). It is applied after the edge wear.
  Because the dust lifts a dark slot (rubber, dark metal, glass) towards a brighter colour, the
  material factor has a floor (`FACTOR_FLOOR`, below). A triangle of the team material gets neither
  grime nor dust (`shade::bake_team`; the loader ignores its vertex colour, so this only makes the
  bytes say what the engine does). Fixed numbers, no randomness. Tests:
  `dust_darkens_and_pulls_the_foot_towards_the_dust_colour_and_a_team_triangle_has_none`,
  `dust_lifts_rubber_and_metal_towards_the_dust_hue_without_clamping`,
  `the_dust_never_clamps_a_vertex_of_the_dark_slots`;
- **downward faces** up to 30 % darker;
- **facet variation** of +-3.5 % per flat triangle from a fixed hash (no randomness), so large flat
  areas are not one sheet; a triangle of a turned surface gets none (WP11.6r: on a round body it
  only showed the facets again; `no_smooth_part_carries_facet_variation`);
- the **tone** of a detail (panel line 50 %, was 56 % before WP11.6p; recess 72 %, track shoe 82 %);
- **top-edge highlight:** a face that slopes upward (a bevel or chamfer on top, normal `y` between
  0.2 and 0.97) is 5 % brighter (a few per cent since WP11.6p, was 16 %);
- **edge wear:** a bevel strip (no axis-aligned normal, narrower than 320 mm) whose corner sees open
  sky (no AO ray blocked) is, on about two thirds of its triangles (fixed hash), moved 20 % (`WEAR`, was 35 %) towards a
  target that is half a grey of the luminance times 1.12 plus 0.01 (`WEAR_GREY_GAIN`,
  `WEAR_GREY_LIFT`) and half the colour itself times 1.12 (`WEAR_TINT` 0.5): lighter and less saturated, as paint rubbed thin, not
  bright metal. Big slanted
  facets (a dome segment) are not edges and get none, and neither does any triangle of a turned
  surface (`kit::lathe`, marked `Tri::lathed`; refinement round 2: the narrow segments of the
  Meridian dome showed as light streaks; `a_lathed_dome_gets_no_edge_wear`).

The vertex colour is RGB: the wanted linear colour divided by the material factor, which is a grey at
the palette colour's brightest channel over 0.85, at least `FACTOR_FLOOR` 0.15 (`shade::factor`; WP11.6p review: a dark slot needs head room for the dust, which lifts it towards a brighter earth colour: before the floor 17,471 vertices of the set's rubber and metal clamped to flat grey, after it none, `the_dust_never_clamps_a_vertex_of_the_dark_slots`). A plain open face therefore shows
the palette colour within the per-facet variation and 8-bit rounding (the test allows 6 %), and highlights and worn edges stay inside glTF's 0..1 range. The team
material keeps its own factor and ignores `COLOR_0`. Tests: `tools/sf_model_gen/tests/shade.rs`
(one per rule: plain colour, highlight, wear, no wear on lathes, crease and grime).

**Normals** (WP11.6r, `shade::corner_normals`, written as glTF `NORMAL`): a flat triangle keeps its
own normal at all three corners. A triangle of a turned surface (`Tri::lathed`: drums, domes,
barrels, wheels, tanks) gets at each corner the mean of the distinct facet normals of the lathed
triangles of the level that share that corner and meet it at no more than the **crease angle of
40°** (`CREASE_DEG`, `CREASE_COS` 0.766044 as a fixed decimal); an edge sharper than that (the cap of
a drum, a box marked as turned) stays hard. The top-edge highlight and the downward term read that
corner normal, so a dome brightens smoothly; the AO rays keep the face's own hemisphere, and AO and
wear are otherwise unchanged. Test: `smooth_normals_agree_on_a_lathe_and_stay_hard_past_the_crease_angle`.

**Bevel rule** (WP11.6r, `kit::auto_bevel`): in LOD0 every box of the kit (`bevel_box`, `cuboid`,
`plate`, `closed_box`) whose smallest side is at least 240 mm gets a bevel of 8 % of that side,
20..=120 mm, unless the recipe asked for more; a closed box is bevelled on its bottom edges too (seen
at 45°). A smaller box is a detail (a seam, a rail, a post, a bolt row) and stays plain; the far
levels keep only the recipes' own bevels (so their share of LOD0 does not grow). The recipes'
explicit bevels (`Lod::bevel`) are half as wide again in LOD0, at most 60 mm more; a value under 10
is a switch (`v * lod.bevel(1)`) and stays. Lofted hulls with their own outlines (the six WP11.6a
models, the transports) only get the widened recipe bevels: rebuilding those outlines would be a
per-model edit, which this round did not do. Test: `every_lod0_block_is_bevelled_by_the_kit_rule`
also scans every LOD0 for sharp block corners (three axis faces of at least 240 mm meeting); the
extruded profiles that still have them are a pinned list (the fortified bunker's buttresses, a few on
the Veyran vehicle factory and the amphibious transport).

Keep colours muted and clean: the AO darkens creases, not whole surfaces; judge it in the engine
render (contact sheet), not only in numbers.

## 6. Levels of detail

One recipe builds all three levels from `kit::Lod`:

- round parts have at least 16 segments in LOD0 (WP11.6r, `ROUND_MIN_SEGS`: an eight-sided wheel
  or barrel showed its facets at 45°) and the recipe's number halved per level after that
  (`Lod::segs`: 8 gives 16, 4, 4; 16 gives 16, 8, 4);
- bevels are half as wide again in LOD0 (at most 60 mm more), halve at LOD1 and go at LOD2
  (`Lod::bevel`), plus the bevel rule of section 5 in LOD0;
- details drop out: wheels to three per side at LOD1 and none at LOD2, cleats, bolts, seams and
  hatches only at LOD0;
- the node tree, the anchors and the team panels stay in every level, and the bounds stay within
  10 % of LOD0 (parts that set the height, such as a crane or an antenna, stay in every level).

Budgets (WP11.6r, Tijmen 15-11-2026, `sf_asset_check::class::budget`): vehicles and vessels
4000 / 1200 / 300, buildings 8000 / 2400 / 500 triangles (were 1500 / 500 / 150 and 5000 / 1500 /
300); infantry (1500 / 250 / 60) and decor (1500 / 500 / 150) are unchanged. Wrecks have the vehicle budget since WP11.12n-2 (25-12-2026). Infantry LOD1 is 320 since WP11.13a (23-12-2026). LOD1 at most
40 % and LOD2 at most 15 % of LOD0 (`every_level_is_inside_its_budget_and_really_reduced`). The
budget is a ceiling, not a target: after the shape round a vehicle has 1,378-2,046 triangles in
LOD0 and a finished structure 2,650-3,646. The far levels keep the silhouette: along every axis
LOD1 and LOD2 span at least 90 % of LOD0 and reach at most 5 % past it (`far_levels_keep_the_silhouette`;
states are skipped, being derived from the finished far level; one named exception: the rubble
heaps' height, the tip of one random chunk). The ferry's funnel and the gunboat's mast stay in every
level for this. The far levels' triangle counts are pinned against main before the round
(`tests/far_levels.rs`); `kit::at_level` sets the level for `Model::new` and for the stages, so the
LOD0-only rules never reach a far level.

**Detail budget** (tuning round 14-11-2026, `buildings_use_their_detail_budget`): a building uses
**2,500-3,500 triangles in LOD0** on real geometry: vents with louvres, pipe runs with flanges,
railings (`kit::railing`), roof units with fans, window rows with frames, door frames, bolted panels,
ladders and walkways; that detail is LOD0 only, so LOD1 and LOD2 stay far below (WP11.6r: now
2,500-6,000, the bevels and rounder parts on top). A vehicle has 1,200-3,000 (WP11.6r; was under
1,500) and spends it where it reads at game distance: capped road wheels with hubs, track
shoes (one raised face each), hatches, smoke dischargers, tools on the fenders, lamps and exhausts.

## 7. Node tree

As `docs/conventions.md` section 12 and `sf_asset_check` ask: roots `<stem>_LOD0..2`; vehicles
`hull -> turret -> barrel -> muzzle` (empty `turret`/`barrel` nodes for an unarmed vehicle);
buildings `body` (and `body -> turret -> barrel -> muzzle` for a defence) with empty anchors
`fx_smoke_0` and `fx_fire_0`. Vehicles get **no** smoke anchors (decision of WP11.6b, for all vehicles at once): a hurt
vehicle smokes by the engine's rule like every other vehicle (anchors on the v5 tanks changed what
`damage_screenshot.rs` counts as anchor puffs). An armed vehicle (`light_tank`, `heavy_tank`,
`siege_artillery`, `gunboat`) has the muzzle under the barrel; an unarmed one keeps empty `turret`
and `barrel` nodes. The heavy gun team of set v5 (set v6 has its own, `docs/rules/infantry_v6.md`) has the six figure nodes `torso`, `head`, `arm_l`,
`arm_r`, `leg_l`, `leg_r` directly under the root, like the set v3 figures, and its gun as a
seventh part. At most four parts per level (the engine's limit).

## 8. Cutscene parts

The same palettes. Each part of a cutout rig becomes an 8-bit RGBA PNG of the size of the shape it
replaces, so names, pivots and offsets stay (`tools/sf_model_gen/src/cutout.rs`):

- **two tones** per part, light towards the top left (110 %) and the base, plus a **soft third
  shade** (86 %) before the shade (72 %) towards the bottom right;
- a **thin dark outline** of 2 px (30 % of the colour);
- colours close to a palette swatch (within 40 per channel distance) take the swatch; skin, mouths
  and teeth keep their own.

WP11.6a only made the parts of the M1 briefing's two rigs (`assets/scenes/restyle_v5/`); the shipped
scene does not use them yet (Phase 12).

## 9. Units (WP11.6b)

Every vehicle and vessel role has a generated model (`tools/sf_model_gen/src/units*.rs`); the
infantry was Tijmen's set v3 with a generated Veyran heavy gun team, and is all set v6 since WP11.13b-2 (`docs/rules/infantry_v6.md`).

- **Both factions, one recipe, two outlines.** A role of both factions is one builder with a
  `Style` (`Round` or `Angular`): the same parts, the hull and turret outlines of the faction
  (`units::ring`: chamfered rectangle or wedge). Sizes: a model stays inside the set v4 model it
  replaces, the barrel and the stripes included (`FOOTPRINTS` in `tools/sf_model_gen/tests/models.rs`).
- **Tracked** (`heavy_tank`, `siege_artillery`, the harvester): the shared `Track` (cleats, shoes,
  road wheels, a plain block at LOD2), skirts over the upper run, team stripes across the deck, along
  the fenders and a band round the roof of the turret or casemate, never a whole roof.
- **Wheeled** (repair truck, transport truck, supply truck, light and amphibious transport): wheels
  are tyres with a tread step, a rim face and a hub at LOD0, plain eight-sided wheels at LOD1 and one
  block a side at LOD2 (`units_wheeled::wheels`); mudguards over every wheel; the outer face of the
  hubs counts for the footprint. A boat-shaped body (amphibious transport) is an extruded side
  profile with a sloped bow.
- **Vessels** (gunboat, ferry): the waterline is `Y = 0` and **lies inside the hull**, so the hull
  has a keel about 0.35-0.45 m under it (`sf_asset_check`'s vessel rule; every other model has its
  lowest point at `Y = 0`). Test: `vessels_float_and_everything_else_stands_on_the_ground`. The
  team colour of a long deck is narrow cross stripes every 0.6-0.9 m (never a wide panel: the
  350 mm rule holds), plus a band round the bridge roof or the turret.
- **Neutral models** (supply truck, ferry) have **no player colour**: the third material slot is
  `paint3` (the palette's `neutral` entry, `paint_light`), the file has no `team` material, and the
  recipes mark lanes and stripes with `PAINT3`. Tests: `a_neutral_model_has_no_team_material`, the
  neutral branches of the team tests.
- **Far levels keep what sets the silhouette**: the height of an antenna or a roll bar, the length
  of the barrel, the keel and the waterline; they drop details, not extent (`lod-size` stays quiet;
  since WP11.6r also `far_levels_keep_the_silhouette`, see section 6).
- **Detail budget of a vehicle: 1,200-3,000 triangles in LOD0** (`buildings_use_their_detail_budget`;
  WP11.6r, was 1,200-1,500),
  a figure 400-1,500 (60 at most in LOD2, which needs at least 400 in LOD0 to stay under 15 %).

## 10. Later (style F)

Style F ("realistic, bright") is the later target once the engine gets textures and shadows (an
engine WP, not WP11.6). The kit keeps a material slot per surface type for that: a texture step can
add UVs and generated maps per slot without rewriting the recipes.

Since WP11.7b the engine draws **base-colour textures**: a slot's material may carry an embedded
PNG on `TEXCOORD_0`, multiplied with the slot's base colour and baked `COLOR_0`
(`docs/conventions.md` §12, *Base-colour textures*). Rules that touch the slots: one texture per
part, so a textured slot and a plain slot (other than `team`) in one part must become two parts;
the `team` slot stays untextured (masks: WP11.7c); budgets per class are in §12. No existing model
uses a texture yet; normal maps and PBR are a later WP.

## 11. Structures and their states (WP11.6c)

Every structure role of both factions, the ore silo, the mission objects and the rubble heaps are
generated (`tools/sf_model_gen/src/buildings.rs`, `objects.rs`, `stages.rs`; `set.rs` lists them).

- **One recipe per role, both factions.** The parts carry the shape language (`slab`, `hall`,
  `tank`, `stack`, `door`, `dish`, `turret`, `pad`, `bags`): Meridian rounded (big chamfers, round
  tanks, domes, a rounded lintel), Veyran angular (a dark skirt, upright walls to 55 % and sloped
  walls above, octagonal tanks and stacks, wedge gun heads, a sloped door hood, the crimson accent
  on stacks and slits). The three finished structures of WP11.6a keep their own recipes.
- **Team colour by fitting** (`stages::fit_team`): a recipe gives the fixed team parts (two roof
  bands, flanges, a pad marking) plus an ordered list of candidate stripes (platform-edge rings,
  lane stripes, crane-arm stripes); candidates are added one by one until the top-down share
  reaches `TEAM_AIM` (21.6 % on a 400-pixel raster, so `sf_asset_check`'s 512-pixel raster reads
  20-30 %) and the level has at least 12 team triangles; the rest are left out. Every candidate is
  a stripe of at most 350 mm in LOD0 and LOD1.
- **Detail budget** (`stages::pad_model`): a finished structure has 2,500-6,000 triangles in LOD0
  (WP11.6r, was 2,500-3,500);
  a recipe that falls short, or whose reduced levels would exceed 38 % / 14 % of LOD0, gets rows
  of slab-coloured anchor bolts along its platform edges until it does. WP11.6r kept this floor
  (2,650): dropped, the finished small structures fall to 1,244-2,054 triangles and 21 of their
  stage files break the far-level share rule (the barracks foundation: LOD2 100 of 614, 16.3 %),
  because a stage's far levels come from the finished far level; lighter stage far levels come
  first (a gap, not done here).
- **Team fit** (`stages::fit_team`): when every candidate is used, a share up to `FIT_TOLERANCE`
  (0.010) under the aim is kept; anything lower stops the generator with an assertion that names
  the model and the share (WP11.6r: before, it panicked on 0.003 short and needed `SF_FIT_SOFT=1`,
  which hid the stage tests' own failures).
- **States from the finished model** (`stages::derive`), for every structure the same way:
  - *foundation*: a poured slab of the finished footprint, formwork boards, footing beams in a grid
    (team candidates: survey markings), rebar stubs and pallets (LOD0), survey stakes; at most 1.5 m;
  - *scaffolding*: the finished model cut at 60 % of its roof level (`stages::roof_level`: the
    height under which half the top-down area of the body lies, so a crane or an antenna does not
    set it; triangles across the cut are clipped, `stages::clip`), a light deck over the open
    walls, poles, ledgers, planks with team toe boards and a crane on one corner; the cut walls are
    bare (no panel lines, bolts, glass or steel fittings yet);
  - *damaged*: a hole blown in the roof at the one of four fixed places that takes the least team
    colour with it and then the most geometry, soot round it (team at the hole's rim burnt to the
    second paint), the small detail gone within 8 hole radii, debris on the free platform; the
    hole grows (1, 1.5, 2, 3 times, `HOLE_GROWTH`) until the stage is inside its ceiling;
  - *heavily damaged*: broken off along a slanted plane at half the roof level (slope at most
    250 mm/m), soot and char along the break, a heap of chunks inside the shell with fallen band
    pieces (team candidates) on top, debris, no small detail; a turret sinks onto the break and the
    smoke and fire anchors move down to it (a heap broken off under 30 % has lost its turret);
  - **no state is richer than its finished structure** (WP11.6c review): a state takes nothing of
    the finished model's anchor-bolt filler and has no detail floor; its LOD0 is at most a share of
    the finished LOD0 (`STAGE_CEIL_PERMILLE`: 30 / 70 / 90 / 70 %), its LOD1 and LOD2 are built on
    the finished far level, and anchor bolts are added only where a reduced level would otherwise
    exceed its share, never past the ceiling (tests `buildings_use_their_detail_budget`,
    `no_state_has_more_triangles_than_its_finished_model`); it stays inside the finished
    footprint; its team stripes are their top face only, up to 600 mm wide at LOD2 and never
    wider than a fifteenth of their length (`FAR_STRIPE_MM`).
- **Mission objects** are neutral (no player colour; the third slot is `paint3`, as the neutral
  units of WP11.6b) and keep the state names of set v4: `_damaged`, `_heavily_damaged`, `_rubble`,
  `_burnt_out`, `_destroyed` (heavy stages broken off lower), `_off`, `_disabled`, `_no_uplink`
  (lamps dark, a dish gone). The automated gun and the unmanned artillery are `network_`: they
  carry the player colour, palette entry `network` (graphite, amber lamp).
- **Rubble heaps** (`neutral_rubble_<w>x<h>`, `wrecks.ron`): a dusty spread of chunks, bent plates
  and rebar inside the set v4 heap's size, decor budget. The game no longer draws these:
  it takes the broken buildings of set v6 for every footprint (WP11.14l-1, WP11.14l-2, `rules/ruin_models.md`).
- **Far levels keep the height**: antennas, crane masts, stakes and posts stay in every level;
  an outer octagon stays eight-sided at LOD2 where it sets the bounds (the automated gun).

## 11. Terrain (WP11.6e, 21-11-2026)

The terrain has the same muted, realistic look as the models (decision Tijmen 15-11-2026, 11.6p). It is
data only (`assets/config/terrain_look.ron`), no shader or model change; `docs/rules/terrain.md` has the
rules and the tests. The two reference greens of the approved shot, `#4F511B` (79, 81, 27) and `#484E17`
(72, 78, 23), are used as numbers only; the stored grass colour is chosen so that what reaches the screen
lies between them.

| Type | Stored (old) | Stored (new) | Rendered mean (old) | Rendered mean (new) |
|---|---|---|---|---|
| grass | (82, 138, 54) | (81, 84, 27), contrast 0.14 | (77, 131, 51) | (76, 79, 25) |
| road | (206, 184, 132) | (180, 146, 92) | (195, 175, 125) | (171, 139, 87) |
| water | (40, 108, 164) | (48, 92, 90) | (36, 99, 151) | (44, 85, 83) |
| rock | (132, 128, 124) | (146, 142, 136), contrast 0.30 | (122, 118, 114) | (135, 132, 126) |
| ore ground (full cell) | (98, 66, 34) | (98, 59, 38), flecks (226, 138, 66) | (130, 95, 37) | (126, 76, 43) |
| bridge | (202, 142, 76) | (70, 34, 26) | (167, 117, 62) | (57, 28, 21) |

"Rendered mean" is the mean texel of the texture lit as level ground by the engine's default light (what
`terrain_readability.rs` measures; the old column is the same measurement on the file of main). The shore
band is a pale grey-green foam (linear (0.34, 0.42, 0.40) at 0.30; it was (0.80, 0.93, 0.96) at 0.40).

* **Water since WP11.19a** is moving water, murky brown-green, drawn over the colour below; its colours, margins and exceptions are in
  `docs/rules/water_look.md`. What this chapter says of water is the flat look (`--water off`) and the bed.
* **Why these colours.** Grass is the reference olive. Water is a dark grey-teal rather than blue
  because the Veyran hulls are cool grey-blue. On a first, greyer blue-green water a Veyran
  transport truck sat at dE 8 from the water, and 90 % of the gunboat's body lay within 12 of it.
  On the shipped teal the smallest margin is 15.2. The rock is lighter than the first muted
  attempt so that the Meridian sand and olive (mean body colours 65-106) stand apart from it. The
  bridge is a dark timber because every mid-brown was either a Meridian colour or too close to the
  minimap colours of ore and grass (the 50-apart rule). The ore ground equals the decor nuggets of
  11.6d. The fill levels rise from a dusty rose-brown (102, 60, 68) empty cell through
  (110, 52, 52) and (112, 58, 46) to the full ore, each at least 50 from every other type on the
  minimap. The first muted empty level, in fix round 0, was a dark red-brown (56, 36, 28) with
  minimap colour (53, 34, 26). It was 17 from the bridge (70, 34, 26) on the minimap. Main had
  (84, 64, 44). A grey-brown bridge was tried and dropped: every candidate collided (see the PR
  body), so the bridge stays the dark timber (70, 34, 26).
* **Readability** (`crates/sf_render/tests/terrain_readability.rs`): every Meridian and Veyran unit model of
  `unit_defs.ron` (27), three levels of detail each, seen at the camera pitch of the views at zoom 0.30 and
  0.12 (`camera.ron`) over eight headings: the faces the camera sees, weighted by their projected area, lit
  with `Lighting::default`, against each terrain texture as rendered and each ore fill
  level, dE76. Thresholds: mean body colour at least 12 from the terrain mean (a chosen value, about five
  just-noticeable differences, not fitted to the minima), at most half of the body area
  within 12 of it, 5th-percentile texel at least 8, team stripes (eight player colours) at least 30,
  Meridian and Veyran paints at least 12 from every ground colour. Measured (fix round 0): smallest mean
  margin per terrain grass 15.0, road 32.3, water 15.2, rock 19.8, ore 24.5, bridge 16.7, ore levels
  19.4 / 24.6 / 24.3 / 24.5; largest close share 0.32 on rock, 0.10 on ore and bridge, 0.01 or less on the
  other terrains. Re-measured in fix round 1 on the same faces: smallest 5th-percentile texel margin 13.1 (Meridian light tank L2 on rock); smallest team stripe margin 36.6 (the colour-blind pink (204, 121, 167) on the empty ore cell); closest paint to a ground colour 12.6 (the Veyran light paint on rock). The ore fill levels render as (97, 57, 64), (107, 51, 49), (118, 63, 45) and (126, 76, 43). The olive of Meridian does not disappear on the olive grass: no model has body area within 12 of the grass mean (0 % close); the closest unit margin on grass is 15.0. Selection and health tones against every
  terrain: at least 42.7 (`the_selection_tones_and_the_health_bar_read_against_every_terrain`).
* **Known gaps.** The neutral supply truck's grey-green paint is about 6 from the new rock (it was 6 from
  the old rock too), so it is not part of the rule. Fogged ground and the fog ghost colour (`fog_look.ron`)
  were not re-measured.

## 12. Decor and wrecks (WP11.6d)

Fourteen neutral files (`tools/sf_model_gen/src/decor.rs`): the four wrecks (`neutral_wreck_light_vehicle`,
`_medium_vehicle`, `_heavy_vehicle`, `_vessel`), two rocks, a fence, a cliff edge, the four ore field
stages and the broadleaf tree with its fallen twin. No player colour (third slot `paint3`); the decor
budget (1500 / 500 / 150; since WP11.12n-2 every wreck file, these four too, is checked against the vehicle budget 4000 / 1200 / 300), the usual LOD, ground and checker rules.

- **Kept from set v3 (Tijmen):** the pine, the fallen and burnt pine, and the burnt broadleaf
  (`neutral_tree_pine*`, `neutral_tree_broadleaf_burnt`). The pines are dark green and already pass
  `sf_asset_check`; the burnt trees are black. They are not in set v5 and not wired yet (trees wait for
  the map WPs). **Replaced in set v5:** the standing and the fallen broadleaf (the set v3 crown is a
  bright light green), both rocks (olive moss on grey, and both sink 0.3-0.85 m below the ground, which
  the checker fails), the four wrecks (fail `lod-structure`: LOD2 lacks the `debris` and `scorch`
  nodes), the fence, the cliff edge and the ore stages (red-brown with white tips). The ore field role
  of `unit_defs.ron` now shows `neutral_ore_field_stage_04`.
- **Set v4 stays as it is:** `neutral_tree_1..4_standing/_burnt/_fallen`, `neutral_rock_1/_2`,
  `neutral_fence`, `neutral_cliff_edge` and the v4 ore fields are untouched files of the `set_v4` pack
  (the rocks, fence and cliff are 8 to 60 triangle boxes; nothing refers to the four v4 tree families).
  Set v5 has no tree families 1 to 4; one broadleaf pair is enough until the map WPs say otherwise.
- **Footprints:** the rocks stay inside the two set v3 rocks (5.04 x 4.17 m and 2.09 x 1.58 m), the
  fence and cliff edge inside the set v4 files (4.00 x 0.15 and 4.00 x 2.00 m), the ore stages inside the
  set v4 field (3.1 x 3.0 m), the wrecks inside the vehicle they stand for. Trees are not roles and have
  no earlier size: the bounds are self-chosen, 2 x 2 cells at most, and pinned at what the recipe draws
  (standing 5.0 x 4.0 m, fallen 7.1 x 2.4 m).
- **Palette:** rocks, fence, cliff, ore and wrecks use the `neutral` entry (grey-green stone, rust
  `accent`, `paint3` light). The broadleaf needs foliage, so there is one new entry, `flora`: foliage
  `#566246`, sunlit `#687456`, shaded `#3c4630`, bark `#3e342a`, soil `#2e2c28`, dry leaves `#76603a` (no
  channel of a foliage slot above 120, the green at most 16 over the red:
  `the_flora_palette_has_the_pinned_values`). The six slots keep their order.
- **Ore colour:** nuggets are the `accent` slot (122, 74, 48), top and sides, at tone `ORE_TONE` 800 (so
  about (98, 59, 38) before light), on soil of `rubber` at tone 760: a darker, warmer mineral than the
  grey tops of the first version, which read near white at 80 degrees. It stays apart from the olive
  terrain of WP11.6e (brown against green) and from the grey rocks.
- **Rule: blobs** (`decor::blob`). A rock-like solid is a loft of rings whose radius is jittered by a
  fixed hash of the *absolute angle*, except at the four compass points, which keep the full radius.
  The 16-, 8- and 4-sided levels therefore share their extent exactly
  (`a_blob_keeps_its_extent_in_every_level`), so rocks, nuggets, crowns and the cliff's talus keep
  their size in the far levels. The base is at `Y = 0`.
- **Rule: a wreck is burnt.** Every slot of a wreck has a tone ceiling: paints (and the light paint)
  `SOOT` 200 per mille, rust patches `RUST` 650, steel `BURNT_STEEL` 420 (debris and char strips `CHAR`
  380), rubber and the dark pits `PIT` 560 (a lower tone crushes the baked corner to black,
  `no_baked_vertex_crushes_to_black`). The baked colour is held too: no corner of any wreck is brighter
  than 0.10 in linear luminance (measured 0.061 to 0.072; unburnt paint alone is 0.26). A wreck stays
  inside the vehicle it stands for (light tank 5.11 x 2.90 m, amphibious transport 6.33 x 3.26 m, heavy
  tank 7.25 x 3.80 m, gunboat 18.0 x 5.0 m) and has real damage: one track short, a turret thrown to
  one side, the engine deck burnt through with a frame round the pit, rust-brown patches on the deck and
  the sides, charred strips along the deck edges, bent plates and chunks. Test:
  `every_triangle_of_a_wreck_is_burnt`.
- **Nodes of a wreck:** `hull` (with geometry) -> `turret` -> `barrel` and the empty anchors
  `fx_smoke_0` and `fx_fire_0` under the hull (not under the turret), in every level. The anchors are
  **required by `sf_asset_check`** for a wreck (the four set v4 wrecks were left out of set v5 for
  lacking them). The engine does not read them for wrecks yet: `crates/sf_game/src/fx.rs`
  (`DrawnAnchors::anchor`) returns nothing for a wreck slot and the wreck smoke starts at the wreck's
  position; the anchors are kept for a later fx WP. No muzzle. The boat wreck is a vessel for the
  checker: the waterline `Y = 0` lies inside the hull (keel at -0.4 m); its hull is a loft with a square
  stern and a bow that narrows to a point. Decor (rocks, fence, cliff, ore, trees) is one `body` node
  without anchors.
- **The ore field stages** grow in width and in nuggets (`ORE_NUGGETS` 4, 6, 9, 13) from stage 1 to 4
  (`the_ore_field_stages_grow` pins the counts as literals).
- **The fallen broadleaf** lies along its trunk: the root plate at one end, four lumps of foliage
  along the trunk toward the tip, the trunk running through them.
- **Contact sheet** `docs/screenshots/wp11.6d/contact_sheet_decor.png` (no labels: the tool draws no
  text): two models a row, each as blue 45 degrees, blue 80, red 45, red 80, in file-name order: cliff
  edge and fence; ore stage 1 and 2; ore stage 3 and 4; rock large and small; broadleaf and fallen
  broadleaf; wreck heavy and light vehicle; wreck medium vehicle and vessel.
