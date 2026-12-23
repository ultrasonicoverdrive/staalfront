# The HUD deck (WP11.17i)

First part of the HUD plan (`hud-plan.md`): the right-hand column becomes a low deck, the other blocks stand where the plan
says, and one layout serves both drawing and hit tests. Presentation only: `sf_sim` untouched, no `.expected` moved, no
new dependency. Rules in our own words (clean-room, B5). Code: `crates/sf_game/src/hud_layout.rs` (every rectangle),
`sidebar_layout.rs` (the deck's inner parts and its hit test), `sidebar_view.rs` (drawing), `hud.rs` (the frame, the notice strip,
the selection slot, the minimap block), `crates/sf_data/src/hud_look.rs` and `assets/config/hud.ron` (the numbers).

## One layout

`hud_layout::layout(window, scale, look, edge_band, frame_mode, minimap)` returns a `HudLayout`: the frame, the minimap block (strip, toggle,
map), the selection slot, the deck (and its `DeckParts`), the resources plate, the mission cluster, the notice strip and the
play rectangle. The deck's inner layout (`sidebar_layout::layout_in`) reads it; `hit` answers `None` outside the deck. Drawing and hit tests
use the same `HudLayout` of the frame (`Hud::layout()`); the tests below call the production functions.

* **Fit.** `s = min(ui scale, w / 780, h / 440)`: a window too small for the HUD shrinks it instead of overlapping. Compact
  metrics when the frame is lower than 900 logical pixels (`s`-scaled), else full (`hud.ron`: `compact_below_px`).
* **Frame.** The window, or on a window wider than 16:9 the centred 16:9 rectangle of its height (`FrameMode::Centred`, default;
  `Edges` = the whole window, the setting for it is the second part).
* **Margin** = max(8 * s, ceil(edge band)): no block touches the edge-scroll band on any side.
* **Parts are rounded one by one** (`DeckParts`), so the deck is the exact sum of its parts.
* **Open middle.** The selection slot is at most `deck.x - 300 * s - x` wide and absent under 160 * s; between slot and deck at least 300 px stay free for the map.
* **Coverage.** The standing blocks cover at most 14 % (1920 x 1080) and 16.5 % (1536 x 864); measured 12.90 % and 15.20 %.
* **Play rectangle.** The window less the deck's height; `focus_for` puts a target in its middle (minimap click, group double
  tap, mission camera). `--focus` and a loaded game's camera stay exact.

## Pinned numbers (1280 x 720, scale 1, compact)

deck (740, 552, 532, 160); first tile (823, 583, 52, 60), centre (849, 613); tab 0 (823, 557, 108, 22); rail plates x = 745, y = 557 / 609 / 661, 70 x 46;
slot (232, 576, 208, 136); resources (1008, 8, 264, 32). 1920 x 1080: deck (1312, 888, 600, 184), minimap block (8, 816, 248, 256), slot (264, 912, 520, 160),
resources (1624, 8, 288, 36). Tests: `hud_layout::tests::the_blocks_stand_where_the_table_says`, `sidebar_layout::tests::the_parts_stand_where_the_e2e_script_clicks`.
`scripts/menus_e2e.py` clicks the first tile at (849, 613).

## The deck

Left: three rail plates (Repair, Sell, Loop). Right: four tabs, over a grid of 8 columns x 2 rows of tiles (the wheel over the deck scrolls a row).
A tile is the well (the picture) and a strip under it with the price left and the percent or the waiting words right (hidden when they do not fit); the progress bar is
the lowest rows of the tile, under the picture, so it never covers the role glyph in the picture's corner. A tile has no room for the item's name: the name,
cost, time and the waiting reason are the **tooltip** on hover (`sidebar.ron` words `cost`, `time`, `seconds`), a plate above the deck's right edge. Tabs
and rail plates have none yet.

## The pictures

The loader filters the 240 x 176 master to the exact size of the well in the window (`sf_data::pictures::filter::box_filter`, integer box filter, the
function the generator uses) and the tile draws it 1:1; a changed well filters again (`Hud::fit_pictures`, into the same atlas room when it fits).
The generator's source pin covers both files.

## What left the player's HUD

fps, unit count and tick are no longer shown (`HudStats` has no field for them); the F1 panel has fps, ticks run, entities and "N units shown".
The old top bar is gone: the dots toggle lives in the minimap block's strip (same widget id), the notice lines (replay, verdict, build, saved) in the
top-centre strip, shortened to its width.

## Not done (second part)

The `hud_edges` setting and its menu row, `--no-hud`, the e2e scenario beyond the new coordinates, the `hud_m1_1920.png` golden, the match opening's focus on
the base through the play rectangle (a start-part line of `runner.rs`, avoided because of open PRs on it), the mission clock (no source), tooltips on tabs
and rail plates, a tooltip delay, and fallback tiles (no picture) hide their label when it would meet the count badge. Very large wells may not fit the
atlas: the tiles then stay coloured with a message on stderr. Dead data left in `production_look.ron`, `mission_look.ron`, `money_look.ron`
(`panel.width_px` etc.) and `menu_look.replay.strip_height`.

## Tests

`hud_layout::tests` (table, sum of parts, no overlap, edge band, coverage, open middle, compact switch, wide window, small window, focus),
`sidebar_layout::tests` (hit table at 6 sizes x 5 scales), `hud::tests` (a click is the UI's on a block and the game's beside it, dots toggle,
notice strip, pictures follow the well, the runner calls `set_sidebar_pictures`), `sidebar_view::tests`, `sf_data hud_look::tests`.
