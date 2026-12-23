# Build plan: HUD 2026 (WP11.17m)

Written 23-12-2026. Look at [`hud-2026-before-after.jpg`](hud-2026-before-after.jpg) (present HUD above, new one below) and [`hud-2026-group.jpg`](hud-2026-group.jpg) first. They are drawings over a real game picture, made with HTML and CSS at 1920 x 1080; no other size was drawn, the rest is arithmetic. Costs and hours are estimates. "State A" is the factory with a queue, "state B" the group with one tile hovered and one finished. The source of the drawings is not in the repo.

**Decided (23-12-2026, the owner was told and can still change it):**
1. The coverage limit in `hud.ron` goes from 14 to 15.5 %.
2. Build keys: B gives the deck the keyboard, then one letter. It replaces today's BuildCycle on B.
3. The plates are nearly solid; the world behind them is a hint of tone.

**Also take along:** at 1366 x 768 the price of the next unit is still lost beside the picture for long names (review of #307). The Look check 2026 in the reviews of #307 is the list this plan answers.

**Work in PRs:** packages 1 to 3 in one (`wp/11.17m-1-hud-plate`), 4 and 5 (`-2-hud-tiles`), 6 and 7 (`-3-hud-map`), 8 (`-4-hud-motion`), 9 (`-5-hud-glass`). Package 10 only if the owner wants it. In every PR: pictures at 1280 x 720, 1920 x 1080 and 2560 x 1440 at scale 2, the draw-call test still green, HUD cost before and after. "At scale 2" is the UI scale setting; the picture at the default scale of that window comes with it.

**Gaps the drawings leave, with the answer:**
- *Mission text of several rows, hints, replay line:* the top strip grows downward by one 24 px row for each extra row, at most three, over the same fade; a longer text fades after 8 s to its first row and comes back while the pointer is on it. The replay line takes the middle place. The room rule of the second review of #294 (readout under six rows at UI scale 2) is tested again.
- *Default UI scale:* it holds for the HUD and the menu, which share one skin. Strategic icons in the world keep their present size.
- *Present keys U and I* keep what they do today.
- *`scripts/menus_e2e.py`* clicks a fixed tile place: move it in package 2.

## 1. Sizes (logical px, full set = 1080p at scale 1)

| Part | Full | Compact (frame under 900 logical px) |
|---|---|---|
| Margin / gutter between blocks | 12 / 8 | 8 / 8 |
| Block height, one baseline | 220 | 164 |
| Map block / picture | 220 / 208 | 164 / 154 |
| Selection: factory / group of 3 kinds / one unit | 542 / 520 / about 340 | at most 400 / 400 / 280 |
| Build deck | 656 | 498 |
| Rail button | 44 x 62, gap 7 | 38 x 46, gap 6 |
| Tab row | 30 high, 146 wide | 24 high |
| Build tile | 112 x 79, gap 6 x 5, 5 x 2 | 84 x 58, gap 4 |
| Portrait | 170 x 200 | none where the slot is under 340 wide |
| Front queue tile / next | 96 x 76 / 56 x 49, gap 4 | 72 x 57 / 44 x 38 |
| Group card | 96 x 152 | 72 x 108 |
| Command button (group / factory) | 56 x 73 / 62 x 42 | 42 x 51 / 46 x 32 |
| Health and power bar / unit pip | 10 high / 8 high | 8 / 6 |
| Top strip: text row / fade | 44 / 84 | 34 / 64 |
| Tooltip | 280 wide, 8 above the deck | 240 |

Positions at 1080p: map x 12, selection x 240, deck x 1252, all y 848 to 1068. Radius: tiles and buttons 3, wells 2, bars 1. Blocks have square corners with one 12 px cut: top right on map and selection, top left on the deck.

**Coverage.** Three blocks cover 15.0 % (state A) and 14.8 % (state B); today 12.9 %, and `hud.ron` allows 14 %. The limit goes to 15.5 %. The fade of the top strip is extra; it hides no unit fully.

**More than 10 items** in a tab: scroll by row as today, thumb 4 px at the right edge. All structures of either side fit without scrolling (10 each).

**Scaling.** Default UI scale becomes window height / 1080, never under 1, times the setting.

| Window | Scale | Result |
|---|---|---|
| 1280 x 720 | 1, compact | 300 px open middle leaves the slot 294 px: no portrait, name goes to the tooltip, tile shows key, price, state |
| 1536 x 864 | 1, compact | about 13 % with a 400 px slot |
| 2560 x 1440 | 1.33 | same picture as 1080p; tile 149 x 105 |
| 3840 x 2160 | 2 | tile 224 x 158: the 240 x 176 master is just enough; portrait is not (340 x 400) |
| 1080p, UI scale 2 | 2, compact | no room beside the map: the slot stands above it, as the present rule does |

Text never under 12 physical px. Where a name does not fit beside its price it is left out, never shrunk; a `short_name` field serves long ones ("Heavy defences").

## 2. Material and colour

Layers of a block, from below:
1. Shadow on the world: black 62 %, blur 13, down 4; plus a tight one, black 55 %, blur 2.
2. Outer line 1 px `#0A0B08`; inner edge 1 px, `#8D8973` at the top to `#55543F` at 14 px to `#25261D` below.
3. The world behind it: blurred 16 px, brightness 55 %, saturation 70 %.
4. Paint over that: radial from upper left, `#525343` 80 %, `#2E3026` 85 %, `#191B15` 91 %. The world shows as a hint of tone only; no clear glass.
5. Grain: own rolled-steel texture, overlay 75 %, texture deviates about 3 % from grey.
6. Light from above: 1 px `#FFF4D2` 16 %, then 18 px falling from 13 %; 26 px dark at the foot, 45 %.

| Name | Colour | Use |
|---|---|---|
| bone | `#E9E4D4` | main text, icons |
| dim | `#C8C2AE` | second text, idle tabs, keys |
| off | `#7F7B69` | a tab with nothing to build (disabled) |
| brass | `#D6A94F`, light `#F0CF86` | the one accent: selected, price, ready, sweep edge |
| rust | `#E27A50`, on a plate `#F5A47E` | cannot pay, waits |
| moss | `#C3D69A` `#93B46A` `#57723A` | health, power (gradient top to bottom) |
| amber bar | `#F4D998` `#D6A94F` `#8A6322` | 25 to 59 % health, low power |
| red bar | `#F1A585` `#D5653F` `#843620` | under 25 % health |

The bar thresholds are those of today. In the drawing red began at 30 %; no drawn value lies between 25 and 30.

Contrast on the lightest part of the plate, measured in the render: bone 8.0, dim 5.7, rust-on-plate 5.1, price 6.8. Off is 2.4, allowed only because it is disabled.

**Type**, Barlow Condensed SemiBold: 24 title and credits, 23 percent on a tile, 18 top strip, 16 status and hit points, 15 tab, price and tooltip text, 13 name on a tile, 12 key. Sentence case; no upper case except READY. Digits of one width.

**Pictures.** Existing 240 x 176 master and team mask, cropped tighter, saturation 84 %, key light from upper left, team colour muted to `#86342C`, on a soft ground (haze above, earth below, a pool of light) with a shadow thrown to the lower right. The white badge of infantry becomes a dark disc with a bone sign. This belongs in the generator (`sf_icon_gen`), not in the game.

## 3. States

| State | Look |
|---|---|
| Tile at rest | picture, name left, price in brass right, key top left |
| Hover | picture 114 % bright, 2 px bone line, inner glow 28 %, tooltip after 250 ms |
| Pressed | content 1 px down, shadow gone, picture 90 % |
| Cannot pay | saturation 75 %, brightness 88 %, price in rust. Still clickable |
| Not available | saturation 25 %, brightness 62 %, lock, "Needs radar", grey price |
| In progress | the part not done under black 60 %, clockwise from twelve; fine brass edge fading out to the middle; percent 23 px |
| Low power | same, edge and sign (bolt) in light brass, "Low power" in place of the percent |
| Waiting | same, sweep stands still, two strokes and "No credits" / "Exit blocked" in rust |
| Paused by the player | as waiting, in bone: strokes and "Paused" (the game has no such order today) |
| Finished structure | 2 px brass line, inner glow 60 %, READY, "Place" for the price |
| Chosen to place | as finished, line pulsing; the text stands in the top strip |
| Queue / loop | dark chip top right with count; loop sign before it |
| Command on | sunk plate, brass icon, 2 px brass foot (rally set, loop on) |
| Command not possible | icon 35 %, no light edge |
| Tab chosen / idle / empty | bone, light from below, 3 px brass foot / dim / off |

No state rests on colour alone: each has a sign, a word or a number.

**Health bar:** one segment per 100 hit points for structures, 2 px dark cut between them; at most 20 segments, then 200 each. **Group card:** one pip per unit, at most 8; more units = one bar for the sum. **Power bar:** ten segments, filled = used, full = made.

**Keys.** Q W E R T / A S D F G on the tiles would clash with the camera (WASD, QE) and with F and G. So B gives the deck the keyboard: letters light up (state A), one letter orders, Esc or B gives it back. At rest they are dim (state B). This replaces today's BuildCycle on B. Repair Z, sell V, loop L and guard N are new. F, C, H, X, Ctrl, G and O are the present keys.

## 4. Motion

Time from the frame clock, never from the simulation; "reduce motion" sets all of it to 0 ms.

| What | ms | Curve |
|---|---|---|
| Hover in / out | 90 / 140 | ease-out |
| Press / release | 40 / 120 | linear / ease-out |
| Tooltip in / out | 120 (4 px up) / 80 | cubic out |
| Selection panel in / out | 160 (12 px up, fade) / 100 | cubic out |
| Panel changes content | 100 crossfade, no slide | linear |
| Tab foot slides to the new tab | 160 | cubic in-out |
| Sweep | follows progress, smoothed over one tick | linear |
| Damage: bar / pale trail | 80 / holds 250, then 400 | ease-out |
| Credits count | 300 at most | ease-out |
| Finished tile: flash, then pulse | 220, then 1600 per cycle between 45 and 60 % glow | sine |
| Cannot pay on click | credits figure in rust, 3 px shake, 180 | sine |
| Attack on the map: ring | 700, three times | ease-out |

## 5. What the engine needs

Today: one draw call, one atlas, vertex = position, uv, colour, mode (four bytes, one used).

| Element | Means | Work, cost at 1080p |
|---|---|---|
| Block, button, tile, well, chip | new `mode 2`: rounded or cut box as distance field with edge, vertical gradient, inner light. Parameters in a small storage buffer, index in the free mode bytes | one shader term; under 0.05 ms |
| Soft shadow | the same distance field with a wide falloff, one quad under the block | no extra pass |
| World behind the plate | copy of the composed picture at a quarter of the size, two blur passes, sampled in `mode 2` | the bloom chain has the filter; 0.1 to 0.2 ms; off on low quality = flat paint |
| Grain | 256 x 256 tile in the atlas, own generator | 64 KiB as coverage |
| Sweep | new `mode 3`: angle against progress, over the picture | one quad per tile |
| Bars | `mode 2` plus a segment term | one quad for each of today's |
| Command, tab and status icons | one distance-field sheet from own SVG outlines, 17 used in the drawings | about 256 x 256 of atlas, sharp at every scale |
| Tile pictures | existing quads, new masters from `sf_icon_gen` | a texture of its own, see below |
| Minimap | baked on the CPU as today, but smooth: 416 x 416 with soft borders, hill shade, shore; fog blended at 1 texel per cell and filtered | some 10 ms once; update only the changed fog and ore |
| Live turning model in the portrait | render to texture, 340 x 400 with depth | later; about 0.3 ms |
| Text shadow | glyph drawn twice | twice the text quads |

**Where the pictures live.** They do not fit the present atlas. With 44 bitmaps (Meridian) or 50 (Veyran) at the new tile size the 1024 x 1024 atlas doubles at 1080p, which breaks the pin "1080p stays in 1024" (`hud.rs`, tests) and the 1024 decision, and at 4K they take 1760 to 2080 of 2048 rows. So: the pictures get their own texture array, one 240 x 176 layer per bitmap with mips, made once when the HUD is made, and a vertex mode of their own that carries the layer in the free mode bytes. Same draw call, one more binding. Glyphs, icons, grain and the minimap stay in the atlas, which stays 1024 x 1024 at 1080p. About 50 layers with mips are 11 MiB as RGBA8. The GPU scales, so 720p to 4K need no second set; at 4K the tile (224 x 158) is just under the master. This is part of package 3 (then 8 h). If the minimum card or the array limit speaks against it, the fallback is a second atlas of 2048 x 2048, never a larger first one.

**Portrait.** 170 x 200 is upright and the master is 240 x 176. Package 7 makes upright portrait masters of 340 x 400, for the selected thing only, in a small texture of its own, uploaded when the kind changes (it does not fit a layer of 240 x 176).

**For the builder of the array:** the shader divides the UV by the atlas size, so the new mode needs its own division; the UI sampler has no linear mip filter; many tests make a `UiRenderer` without pictures, so give it a stand-in layer; scaling on the GPU gives up the 1:1 picture rule of `hud.md`: compare the sharpness at 1080p and change that rule and its tests on purpose.

A render-to-texture minimap is not needed: the bake gives this look without a second scene pass.

## 6. Build order (by what a player sees first)

1. **Plate and shadow** (8 h). Mode 2, edge, gradient, grain, shadow; stitch and olive plates go. Flat paint behind it.
2. **Layout** (8 h). One height, 5 x 2 tiles of 112 x 79, map without a title bar, selection as wide as its content, top strip in place of three boxes; hit tests, pinned numbers, compact set, coverage limit, default scale from the height.
3. **Pictures** (8 h). Generator: ground, light, framing, badge; new masters.
4. **Tile states** (7 h). Sweep, name and price, lock, waiting, ready, cannot pay, tooltip with description (new text field for each item).
5. **Icons and commands** (8 h). Icon sheet, rail, tabs, command buttons that give the orders, key labels, B mode for the deck.
6. **Minimap** (6 h). Smooth bake, soft fog, shapes for units and structures, view frame, attack ring.
7. **Selection** (7 h). Portrait, segmented bar, group cards with a pip per unit, large front queue tile.
8. **Motion** (7 h). One small animation value per widget, table of section 4, "reduce motion".
9. **World behind the plate** (5 h). Quarter-size copy and blur, quality switch.
10. **Live portrait** (8 h, optional).

After 1 to 3 (about 24 h) the dated look is gone in a still picture; after 8 it is gone in play.

## 7. Stand-ins in the drawings

- The minimap ground is painted from the real `assets/maps/m1/terrain.png`: water, rock and ore are where they are; grass tones, hill shade, fog and the unit marks are invented.
- Tile pictures are the project's own masters with new light and ground added afterwards; the infantry figures are the old ones.
- The figures of state B (health, credits 1240, power plant ready) and all tooltip text are invented.
- All command, tab and status icons are new drawings of our own and have to be made again as outlines in the repo.
