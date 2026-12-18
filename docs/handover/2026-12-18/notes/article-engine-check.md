# Article engine check (onderzoeker, Fable low, 18-12-2026)

Source: https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/ (a 2015 frame study of a
2007 DirectX 9 strategy game), fetched twice through a summarising fetch. Clean-room B5: techniques only, in my own
words, no quote, nothing of that game's code, data or art. Code refs are on `origin/wp/11.11k-2-haze-mask` (da51a7be,
holds the join b07b36fa plus haze, bloom, mask). Hours are my estimates. Target: GTX 1650, 1080p, MSAA 4.

Short answer to the owner: before today the article was used only for the menu and HUD plans (`menu-plan.md` §1,
`hud-plan.md` §1). Nothing of it went into the engine plans. Most of what it describes we already do in a newer
form, or have planned. Four ideas are worth taking; they are small.

## 1. Technique by technique

| # | The article describes | Staalfront today / planned | Difference | Gain on the 1650 | Cost, risk | Verdict |
|---|---|---|---|---|---|---|
| 1 | Terrain layers: a base layer plus four more, each with its own colour and normal tile and scale; the four blend weights sit in the four channels of **one map-wide mask texture** | One tile per terrain type from a cell index texture (`Rg8Uint`, `terrain_gpu.rs:565`), 4-cell border blend (`terrain.wgsl:291-335`). Planned 11.11j1: grass/earth/mud/stone, weights computed **per pixel** from slope, noise and an `R8` wear map | Same idea; theirs reads the weights from one texture, ours computes them in the shader every pixel of every frame | Speed: one bilinear fetch replaces slope + two noises + the wear fetch on every screen pixel (j1 is the largest steady cost, 0.6/0.9 ms est.). Simplicity: wear is one channel; the editor can paint the mask later | +2 h inside j1, low risk; 4 MB at 1024^2 | **Planned, change j1**: bake the weights into one RGBA8 mask at map load (proposal 1) |
| 2 | Terrain normals: tile normals stored as two channels (third rebuilt), blended by the mask; plus a **baked map-wide normal texture** (512^2 for the whole map) read with a smooth filter; all written to a screen-size normal buffer first | Two-channel normals already (detail image R,G: `scene.wgsl:111`). Terrain lighting uses the **vertex normal of the chunk's LOD mesh** (`terrain.wgsl:351`); each LOD level has its own normals (`terrain.rs:25`), 6 levels with skirts | Our ground shading changes when a chunk changes level; theirs is independent of the mesh | Look: no light pop on LOD switches, smoother hills at far zoom; j1's tile normals get a stable base. Speed: one fetch, and coarser LOD becomes free of shading cost so `terrain.ron` may pick coarser levels | 4-5 h, low/medium (goldens of sloped terrain move) | **New candidate** (proposal 2). The separate normal-buffer pass: not for us (forward + MSAA) |
| 3 | Decals in two kinds, colour and normal, several hundred per map, also under buildings; lit with the ground | Aprons, a ring of 256 marks and 3,072 track pieces, frustum culled, lit and shadowed like the terrain (`decal.rs:490-514`, `decal.wgsl`, `decal_look.ron:42-47`). Normal channel planned in j3 | Theirs are mostly **authored map dressing**; ours are only runtime marks | Look: stains, worn patches and old craters placed by the map maker break the tiling cheaply | 5 h engine + content; low | **Planned and matches** for normals (j3); static map decals: proposal 5 |
| 4 | Sun shadow: one 1024^2 map with a perspective-warped fit; units filter it; the ground reads a **blurred copy** (5x5, two passes) so ground shadows are soft | One 2048^2 `Depth32Float` map fitted to the camera footprint, texel snapped, 3x3 compare taps in every receiver (`sun_shadow.rs:25,159-168`, `scene.wgsl:56-71`, `terrain.wgsl:102-117`, `light_look.ron:38-45`). 11.11m: measure, then 4096 or two cascades | We have 4x their texels and stable snapping. A warped fit fights the snap (shimmer) and helps little with a steep camera. A blurred copy needs a second non-depth map and a full blur each frame (about 0.3 ms at 2048^2) for what `softness` already does | None | - | **Already have (better)**; warp and blurred copy **not for us**. One cheap take-away for 11.11m's table: add a row "softness per receiver" (ground wider than units) before building cascades, 0 h extra |
| 5 | What casts and until where: all meshes; shadows, decals and props are dropped past a distance | Casters = what the scene pass draws, same LOD and culling (`docs/rules/shadow_look.md:98`); icon-only units cast nothing (:17); foliage and wind fade by zoom (`foliage.rs:33-39`). **Decals and track pieces have no zoom cut-off** (only frustum cull) | At far zoom up to 3,072 track quads are still built on the CPU and blended | Speed: the decal CPU cost was +1.3 ms frame p99 with a full ring (engine-upgrades plan j3); at far zoom a track piece is under 2 px | 2 h, low | **New candidate, small** (proposal 3) |
| 6 | Water: one flat quad; several scrolling normal maps; a **reflection pass** that draws the units mirrored; refraction from the frame so far; a sky image; depth map tints submerged ground; sprites for shore waves. The edge of the screen shows refraction errors, hidden by the UI frame | Flat liquid cells with a shore line (`terrain.wgsl:332-334`). Planned n2: two scrolling normals, Fresnel to the sky colour, GGX glint, shore distance field for depth colour, foam fronts, wet edge (look-v2 §7) | n2 has no reflection pass and no refraction | Reflection = every unit drawn a second time for a detail that at RTS distance reads on vessels only; refraction brings the edge fault they had to hide. n2's 0.1-0.3 ms plan is the right size | - | **Planned and matches** (normals, depth colour, shore). Mirror pass and refraction **not for us**. Their fault confirms n2's choice to stay inside the terrain shader |
| 7 | Mesh textures: colour, normal, and one four-channel image holding reflection amount, sun specular, glow and the team mask. Team colour tints the colour image where the mask says | Base colour `Rgba8UnormSrgb` with alpha = team mask, detail `Rgba8Unorm` = normal x/y, roughness, metal (`material_gpu.rs:19,22`, `scene.wgsl:4,111`); team muting (`scene.wgsl:80`). Emissive planned r2 as a factor, no texture (look-v2:216) | Same packing idea, two images instead of three. They have a per-texel glow mask; r2 lights a whole material | Look: lit windows and lamps need per-texel glow. A whole-material factor forces a separate material (and draw group) per lamp | In r2: 2 h extra; see change 3 below | **Already have**; r2: **planned, small change** (glow mask in a spare channel, not a third image) |
| 8 | Lighting: one sun, simple specular plus an environment term | Sun + hemisphere ambient, GGX specular, Toksvig roughness (`scene.wgsl:39-40,140`), AO, haze | Ours is newer | - | - | **Already have** |
| 9 | Units: one draw per unit; trees and rocks instanced (thousands of instances of a few dozen models) | Everything instanced: one draw per mesh kind (`renderer.rs:164-175`, `instancing.rs`), 4 model LODs (`model.rs:60`) | Ours batches units too | - | - | **Already have (better)** |
| 10 | Terrain mesh rebuilt on the CPU when the zoom changes; only the visible part is sent | Chunks of 32 cells, 6 prebuilt levels, error-driven choice, per-chunk culling, neighbours of one level share a draw (`terrain.rs:7-41,61`, `lod.rs:316`) | Ours never rebuilds | - | - | **Already have (better)** |
| 11 | Particles drawn after the meshes | Pool of 4,096 dots + 2,048 tracers in the scene pass (`effects.rs`), lit soft smoke in its own pass; q1/q2 planned | - | - | - | **Planned and matches** (q1) |
| 12 | Health bars drawn in the world step, before bloom and the UI | Health bars, rings, cargo bars on the `sf_ui` world layer, same buffer as the panels (`sf_ui/src/gpu.rs:366`, `ui.rs:176-183`), after post | Ours are never bloomed, graded or hazed, which is what readability wants | - | - | **Already have (better)** |
| 13 | Bloom: brightness is written to the frame's alpha by the mesh shader; a reduced copy is cut by it, blurred twice, added | Own quarter-size emissive target, hand depth test, 4-level chain, added before the grade (`bloom.rs:3-13,120`, 2.8 MB) | Theirs is free of a second draw of glow sources; ours needs one. But our scene alpha is the AO/haze composite's business and MSAA resolve would smear a mask | None: ours costs 0.25 ms and has no white-roof problem | - | **Already have**; alpha trick **not for us** |
| 14 | UI: the whole interface in one draw from one 1024^2 atlas, rebuilt when the selection changes | About 5 draws, 2 textures, atlas 512 wide growing to 2048 (`sf_ui/src/atlas.rs:16-20`, `gpu.rs:412-437`). `hud-plan.md` (11.17g): one draw, hard pin 2, atlas 1024^2, no rebuild | Matches; we skip the rebuild | - | - | **Planned and matches** |
| 15 | Fog of war: a small one-channel map-wide texture, grey for seen, black for unknown | Two soft maps in `Rg8Unorm`, one texel per cell, blurred on the CPU (`fog.rs:24-50`, `terrain_gpu.rs:595`), applied last in the terrain (`terrain.wgsl:359`), copy for the haze | Same | - | - | **Already have** |
| 16 | LOD: far units get a simpler mesh and smaller textures | Mesh LODs yes; **texture size per LOD no** (mips only). Icons replace models at far zoom | Mips already cut the sampling cost; VRAM is not saved | Would only matter for VRAM; X2 measures that first | - | **Already have**; texture LOD **not for us** until X2 says VRAM is short |
| 17 | Frame order: normals, shadow, shadow blur, lit ground, decals, reflection, meshes + water, particles, bars, bloom, UI | Shadow, scene (terrain, overlay, decals, blobs, meshes, units, foliage, effects) with the haze mask, composite (AO + haze), smoke, bloom, grade, icons, UI (`renderer.rs:2810-3240`) | Same shape, without their two extra full passes | - | - | **Already have** |
| 18 | Counts: only sizes and instance counts are given (shadow 1024^2, fog 128^2, atlas 1024^2, about 860 decals, about 6,000 props, about 1,160 UI triangles). No frame totals, no texture formats | `DrawStats` counts draws, instances, triangles per pass (`renderer.rs:164`); GPU pass timers | Nothing to take | - | - | **Already have**. Formats: see note below |

Note outside the article (it is silent on formats): all our images are uncompressed `Rgba8`. X2 puts structures
alone at 492 MB. Block compression (BC7 colour, BC5 normals) would cut that by 4x and speed sampling; proposal 6.

## 2. Proposals, ranked by value for effort

**P1. j1 reads one baked weight mask** (change to 11.11j1, no new package)
- Base: the j1 branch, when it starts (lane A step 4).
- Scope: at map load the CPU bakes grass/earth/mud/stone weights (slope, patch noise, likely paths, aprons) into one
  `Rgba8Unorm` texture, 1 texel per metre, at most 1024^2; the wear of j3 is stamped into its channels (dirty rect);
  `terrain.wgsl` does one bilinear fetch, then the height-sharpened blend. `wear.rs` becomes the mask module.
- Tests: "the mask's four channels sum to 255 within 1"; "steep is stone" and "wear 1 is mud" on the baked bytes
  (CPU, no GPU needed); "same map, same mask bytes"; bench line against a per-pixel variant is not needed.
- Hours: +2 on j1. Order: inside step 4. Later gain: the map editor can paint the mask.

**P2. `wp/11.11t-ground-normal-map`: map-wide ground normal texture**
- Base: the engine tip before j1 (or the first commit of j1).
- Scope: bake `vertex_normal` at full detail into an `Rg8Snorm` texture, one texel per cell vertex (a 512-cell map =
  0.5 MB), bilinear; `terrain.wgsl` and `decal.wgsl` read it instead of `in.normal`; the LOD meshes keep positions
  only for shading purposes (vertex normal stays for the shadow normal offset). Flat cells as today.
- Tests: "the ground colour at a point is the same at LOD 0 and LOD 3" (GPU, sloped test map); "a flat map is the
  old picture bit for bit"; mutation: read the vertex normal again. Screenshot pair over hills at zoom 0.6.
- Hours: 4-5. Risk: sloped goldens re-pinned with a diff proof. Order: lane A, just before j1 (same files).
- First step is a 30-minute check: a screenshot pair across a LOD switch on hills. If no pop is visible, drop it.

**P3. Decal and track cut-off by zoom** (rides in 11.11p or j3)
- Base: `wp/11.11p-dust-trails` next round, or j3.
- Scope: `decal_look.ron` gets `tracks.far_at` and `marks.far_at` (zoom 0..1, with a fade band); `DecalBook::build`
  skips track pieces past it and scales opacity in the band. Aprons stay.
- Tests: "past `far_at` no track instance is built"; "inside the band opacity falls monotonically"; "far_at 1 = the
  old instance list"; bench `--decals-full` at far zoom before/after.
- Hours: 2. Risk: low. Gain: CPU at far zoom, where thousands of units are on screen.

**P4. r2 glow mask in a channel** (change to 11.11r2)
- Scope: per-texel glow for windows and lamps without a third image: the painter writes glow into the detail
  image's metal channel as a second range (for example metal in 0..127, glow in 128..255; our metal is close to
  binary), decoded in `scene.wgsl`; `emissiveFactor` stays as the strength. Decide on a night screenshot.
- Tests: "a texel with glow 0 is the old picture"; "metal texels do not glow"; mip test (glow must not bleed into
  metal across the range split: bake mips per range). Hours: +2-3 on r2. Risk: medium (mips across the split); the
  fallback is the plan as written.

**P5. Static map decals** (into 11.12u or j3's content follow-up)
- Scope: a map may list decals (atlas cell, position, size, turn, opacity) as dressing: stains, worn yards, old
  craters; drawn through the existing book as a third, fixed list; `sf_fx_gen` adds 6-8 cells. Presentation only.
- Tests: "a map decal is drawn where the map says and survives a full marks ring"; "none in the shroud"; cap pinned.
- Hours: 5 (3 engine, 2 content). Order: lane B step 8 with 11.12u; needs nothing new in the engine lane.

**P6. `wp/11.12x-texture-compression`** (not from the article; raised by its silence on formats)
- Scope: only after X2's ledger. Models' base colour to BC7 and detail to BC5 + a small roughness/metal image, at
  load or baked by the tools; feature check with an `Rgba8` fallback. Team mask stays exact (BC7 alpha).
- Tests: X2 ledger drops by 3x or more; body dE against the uncompressed picture under a pinned limit; fallback path.
- Hours: 8-10, Opus low. Order: after step 5, only if X2 shows more than 1 GB or load time hurts.

## 3. What should change in existing plans

1. `engine-upgrades-plan.md` §9 j1 / `look-v2-plan.md` §8: weights from one baked RGBA mask instead of per-pixel
   slope and noise; `wear.rs` owns it; cost line for j1 can drop toward 0.4/0.7 ms (estimate, measure).
2. `look-v2-plan.md` §9 (11.11m): the measurement table gets one more row, a wider `softness` for the ground than
   for units (data only), before cascades. No warp, no blurred copy.
3. `look-v2-plan.md` §5 r2 (line 216): add P4 as the option to try for per-texel glow.
4. `look-v2-plan.md` §7 n2: add one line "no mirror pass, no refraction, by decision" with the reason (cost per
   unit, edge faults), so nobody adds them later.
5. `improvement-plan.md` §3: P2 before j1 in lane A step 4; P3 into step 2 (11.11p) or step 10 (j3); P5 into lane B
   step 8; P6 conditional after X2.
6. `hud-plan.md`, `menu-plan.md`: nothing; their article sections agree with this reading.

## 4. Not verified

- The article was read through a summarising fetch, twice; I did not see its pictures. It gives no texture formats,
  no frame totals of draws or triangles, no LOD distances, no bloom sizes, no foam or Fresnel detail.
- Whether a LOD switch gives a visible light pop in our terrain today (P2's first step checks it).
- That our metal channel is close enough to binary for P4; the decal CPU cost at far zoom today (P3's bench).
- No cargo, no run: all code statements are from reading the haze-mask tip; the join tip was not read separately
  beyond the file list (the haze-mask branch contains it).
