# HUD in worn steel: change to buildplan-11.17m-hud-2026 (WP11.17m, packages G1 to G8)

Written 23-12-2026 after #311. It replaces packages 4 to 9 of that plan. Drawn as a mock-up in HTML and CSS over a real game picture; frames, cards and map were painted per pixel with the kind of formula a shader can run. Hours are estimates. Nothing was built or measured in the engine. The mock-up is kept outside the repository; the brief of a builder gives its place.

**Decided (orchestrator, 23-12-2026; the owner saw the pictures):** the coverage limit goes to 17.5 % as section 1 says; no new keys in these packages; the row of control groups has nine cells, as the game has nine groups (the drawing shows eight: make the cells narrower); the Veyran rim is steel blue `#2C4A63`, to be judged on a picture in G1. G1 and G2 are one PR.

## 1. What changes against the old plan

| Subject | Old plan / #311 | Now |
|---|---|---|
| Plate | olive paint, 1 px edge, one cut | graphite panel, sunk in an 8 px painted rim in the side's colour; steel gussets, straps, rivets, chips, rust |
| World behind the plate (package 9) | blurred copy | **dropped**: this frame is solid steel. Saves a pass and 5 h |
| Credits and power | words on the top fade | credits: lit display on top of the deck; power: upright gauge beside the map |
| Top | fade of 84 px over the whole width | **no fade**; centre plate (time, own units), text plates left |
| Map | green-brown painted ground | dark radar glass, lines, sweep |
| Tile | percent over the picture, price at the foot | price top right, name in a strip of its own, percent in a chip; sweep darkens only what is still to be built |
| Compact tiles | no names | names on every tile |
| Control groups | none | row of nine on top of the map block |
| Key B mode, letters on tiles, new keys Z V L N | package 5 | **not in this plan**: they are new input, decide apart. Drawn keys all exist today |

**Coverage** (width x height; shadows not counted). 1920 x 1080: blocks 15.3 %, the two mounts 0.8, centre plate 0.6, **16.6 % together**; a one-row objective adds 0.5 and an alert 0.2 to 0.3 while it shows. Over the 15.5 limit, and it pays: the fade that darkens the top 7.8 % of the field goes. `coverage_permille` (155, 140) becomes (175, 175), counting mounts, centre plate and one objective row. 1366 x 768: blocks 16.3, together 17.8, objective about 0.8 more; there is no limit for that size now. 1536 x 864 is not drawn: calculate it first in G2.

## 2. Sizes (logical px: full / compact)

| Part | Full | Compact |
|---|---|---|
| Rim / inner edge starts at | 8 / 9 | 6 / 7 |
| Map block; map; gauge | 264 x 220; 202; 37 x 202 | 194 x 164; 150; 26 x 150 |
| Selection | x 284, 520 wide (was 542) | x 210, 350 |
| Deck | 656 x 220 (same) | 498 x 164 (same) |
| Tile, gap | 110 x 78, 6 x 5 | 84 x 59, 4 x 4 |
| Name strip, name / price / percent text | 18, 13 / 15 / 18 | 16, 12 / 13 / 15 |
| Tab row / rail button | 29 / 44 x 62, gap 6 | 22 / 38 x 46, gap 5 |
| Portrait: one thing / group | 150 x 202 / 122 x 202 | 98 x 150 / not drawn |
| Queue front / next | 96 x 72 / 56 x 49 | 62 x 48 / 38 x 34 |
| Command: factory / group | 80 x 48 / 48 x 72 | 54 x 38, icon and key only |
| Group card | 64 x 150, gap 5 | not drawn |
| Groups mount: visible height, cell | 32, 28 wide as drawn for eight; narrower for nine | 24, 20 wide as drawn for eight; narrower for nine |
| Credits mount: visible, digits | 212 x 40, 21 high | 160 x 29, 14 high |
| Centre plate | 286 x 40, corners cut 20 | 216 x 32, cut 14 |
| Text plate row | 30, text 17 | 26, text 14 |

Group row: number and kind icon (compact: number and a mark); empty = dim number. Click recalls, double click centres, as the keys do.

## 3. Material and colour

Rim, from outside: dark line 0.8, chamfer 1.8 (light from upper left), flat paint, chamfer 1.8 down, sunk panel with 3.4 px of shade under the top edge. Gussets 23 px along both sides of each corner; straps 13 wide; rivets radius 2.7. A 1 px seam per block. Bare metal shows where noise plus closeness to an edge passes 1.42 to 1.66, dark primer from 1.16.

| Name | Colour | Use |
|---|---|---|
| rim Meridian | `#702820` | paint; Veyran `#2C4A63` is a **proposal, not drawn** |
| steel / bare / primer | `#605F56` / `#867F6F` / `#2A1C17` | gussets, straps, mounts / chips / round chips |
| panel | `#383A33` to `#1F211D` | top to foot |
| radar | ground `#0C2828`, line `#46968E` at 42 and 75 %, water `#165C7A`, rock `#96B0A0` hatched, ore `#F4A046` | |
| own marks | `#FF8A6B`, small `#FFC2AD` | square = structure, triangle = vehicle, dot = soldier |
| power | `#B9F2E6` to `#6FC7BA`, off `#16302D` | low: amber `#E8BD63` with the wedge sign |
| credits | `#FFD777`; short `#FFB08A` with a struck coin | unlit digit parts at 7.5 % |
| alert | plate `#5B231B` to `#3D1712`, edge `#C4513A`, text `#FFD9C9`, triangle | the one alert style |
| text | bone `#ECE7D8`, dim `#C8C2AE`, warn `#F8AB86`, off `#9A9583` | |

Contrast on the lightest place, from render or colours: bone 7.4, dim 5.2, warn 4.9, button text 4.9, key 5.2, price 8.9, rust price 6.1, name 12.3, tab 5.7, off 5.0, mission text over white 10.5, alert 9.4. All over 4.5.

## 4. How the engine draws it

| Element | Means |
|---|---|
| Rim, gussets, straps, rivets, chips, seam | `mode 2` in `ui.wgsl` with new terms; about 4 more vectors in `BoxParams`, numbers in `hud_material.ron`. One quad per plate. Skip the rim terms for boxes without one |
| Wear and scratches | two tiling 256 x 256 coverage tiles in the atlas beside the grain, made in code (128 KiB). Check atlas room first; fallback one tile |
| Second to fourth cut corner | `box_distance` knows one cut per box today: four cut sizes |
| Wells, glass, displays, tabs, buttons | `mode 2` as it is, plus one diagonal glass highlight term |
| Sweep on a tile and on the radar | one new mode: angle against a start and a width |
| Gauge and bars | segment term, also upright |
| Digits of the credits | ten digit shapes and one unlit shape as coverage in the atlas, own drawing |
| Icons | sheet of own outlines, about 24 signs, as in the old plan |
| Cards, portraits | layers of the picture array; portraits in a small texture of their own (300 x 404) |
| Radar map | baked on the CPU at 416 x 416, only changed fog and ore updated |

One draw call, atlas 1024 x 1024 at 1080p, no video, no blur, no new pass. Text glow round the digits is baked into the digit shapes.

## 5. Packages, in build order

1. **G1 Steel frame** (9 h; new, replaces 9). `ui.wgsl`, `sf_ui/plate.rs`, `hud_material.rs/.ron`, side colour from the player's faction. Tests: every number pinned; inks on the lightest panel; a box without a rim is unchanged pixel for pixel; draw call 1; shader cost before and after. Takes the doc repairs of section 6.
2. **G2 Layout, mounts, top** (9 h; new). `hud_layout.rs`, `hud.ron`, `sidebar_layout.rs`, `money_view.rs`, `mission_notes.rs`, `hud.rs`; gauge, credits display, groups, centre plate, text plates; fade goes. Time from the snapshot tick through `match_view::clock`; own units counted from the snapshot, no cap shown. Alerts: the events exist in `announce.rs` (sound only), give the on-screen ones a text in RON, one at a time, 5 s. Tests: hit table, new coverage limits, no overlap at 1280 x 720 to 3440 x 1440 and scale 2, pinned places, `menus_e2e.py` click.
3. **G3 Cards** (6 h; second half of old 3). `sf_icon_gen`: sky, hills, ground, key light, rim light; the 47 masters again. Tests: `pictures.ron` hashes, asset check.
4. **G4 Tile states and names** (7 h; replaces 4). `sidebar_view.rs`, sweep mode, `sidebar.ron`. Tests: every name whole at 1366 x 768 and at UI scale 2; veil 48 % and picture recognisable; brightness order of the three bars; percent over the veil; struck coin when it cannot be paid.
5. **G5 Radar map** (8 h; replaces 6). `sf_ui/minimap.rs`, `hud.rs`, `fog_view.rs`: lines, hatch, shapes by kind, frame, fog. Sweep 6 s per turn, only a light, reveals nothing, off with "reduce motion". Tests: marks at the right cell, fog hides enemies, only the changed slot uploaded, bake under 20 ms.
6. **G6 Icons and commands** (9 h; replaces 5 without the new keys). Icon sheet; tabs, rail; buttons send the same commands as the keys. Attack, guard and fire need a "next click" mode, new in `selection.rs`/`cursor.rs`. Tests: button = key for each order, Esc and right click leave the mode, a click on a button never reaches the field.
7. **G7 Selection** (8 h; replaces 7). Upright portrait masters with a lower camera so that a soldier shows a face; group portrait of the largest kind, cards with a pip per unit. Tests: head whole for all 11 soldier roles, narrow slots, nothing lost without a word.
8. **G8 Motion** (6 h; replaces 8). Table of the old section 4, plus: digits count at most 300 ms, alert slides in 160 ms.

Together **62 h**; the old packages 4 to 9 were 40 h. After G1 to G4 (31 h) the change is plain in a still picture. The old optional package 10 stays optional. PRs: G1+G2, G3+G4, G5, G6, G7+G8. Pictures and cost figures per PR as the old plan says. G6 and G7 share files: not at the same time.

## 6. Loose ends of the review of #311

- **Mission text of several rows** (second row about 3.3 : 1 on concrete, 3.8 on ore; third 1.7 and 2.0). G2: each message on a plate that grows a row at a time, at most three rows, 95 % solid. Test each row over white, not only the first.
- **Names missing in compact and at UI scale 2.** G2 and G4: the price moves to the top right, so the name has the whole strip (74 px at 1366 x 768). Longest drawn, "Heavy defences", fits; the test must cover both factions and all tabs.
- **500 quad guard at 479** (`tests/sidebar_cost.rs:145`, the deck only). G4 adds about 35 to 50 (sweeps, price grounds, signs). Set the guard to 600 in G1 with the measured figure beside it and add a first guard for the whole HUD, measured in G2.
- **Docs that name removed tests:** `power.md:121,173`, `sidebar.md:131`, `ui_theme.md:6,80,196-199`. Not every name there is gone (for example `the_button_of_the_mode_that_is_on_is_lit_and_the_others_are_not` still exists): search each `fn` first. G1, 0.5 h.
- **`hud.md:18`**: "every ink has 4.5 : 1" is true of plates and of the first row on the fade only; rewrite, and drop the fade in G2. **`:30`**: the menus do grow with the window height, because `begin_frame` gets `hud_scale_factor`. **`:70`**: "cannot pay" is told by colour and dimming only until G4 gives it the struck coin.
- `hud.md:149` calls the mission clock without a source; the snapshot tick is one. Correct in G2.

## 7. What must not change

Three blocks, one baseline, open middle of at least 300 px; hit test and drawing from one layout; one draw call; text at least 12 physical px; no state by colour alone; numbers in RON; nothing in `sf_sim`; present keys; tooltip; order in which things give way; `--no-hud`; the scale rule.

## 8. Stand-ins in the pictures

- **Height lines are invented.** The height maps of M1 and M2 are flat (all zero). Water, rock and ore are the real M1. In the game lines come from the height map, so flat maps show only shore, rock and grid.
- The game has no "finished, place it now" state: a structure is placed first and then goes up. "Ready" in the drawing is **chosen to place**.
- Clock, unit count, groups, alerts, health and credits of state B are example values. Power plant both chosen and going up in state A copies the test scene of #311.
- The rifleman was cut from the new master by its background; the other pictures are the earlier masters.
- 1366 x 768 uses the 1080p field scaled down. Veyran, a compact group, nothing selected, UI scale 2 and wide windows are not drawn.
