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
* **One scale.** Everything of the game's HUD is drawn at `s`: the blocks, the notice lines, the dots toggle, the result banner and its two buttons
  (`Ui::set_frame_scale`). Only the menu over it and the strategic icons keep the UI scale of the settings. At 1280 x 720 and UI scale 2 the
  buttons stand clear of every block and a press reaches one target (`the_result_buttons_stand_clear_of_every_block`).
* **Open middle.** The selection slot is at most `deck.x - 300 * s - x` wide; between slot and deck at least 300 px stay free for the map. Where that leaves
  less than 160 * s (for example UI scale 1.25 at 1280 x 720 and 1536 x 864, UI scale 2 up to 1920 x 1080, 800 x 600) the slot stands over the minimap block, as wide as the block.
* **Coverage.** The standing blocks cover at most 14 % (1920 x 1080) and 16.5 % (1536 x 864); measured 12.90 % and 16.13 %.
* **Play rectangle.** The window less the deck's height, or the whole window when no deck is drawn (crowd scene, replay:
  `HudLayout::with_deck`); `focus_for` puts a target in its middle (minimap click, group double tap, mission camera).
  `Hud::centre_camera` computes the layout for the window as it is, so a move before the first frame or right after a resize is
  right too. `--focus` and a loaded game's camera stay exact. The offset is measured on the terrain under the view as it is: exact on flat ground, on
  hills the target lands some metres off the middle, and a drag over the minimap can jitter by as much.
* **Accent and title.** The deck and the minimap block have a thin accent edge along the top (`hud.ron`: `accent_edge_px`); the
  minimap block's strip says "Map" (`words.map`, `title_px`).

## Pinned numbers (1280 x 720, scale 1, compact)

deck (740, 552, 532, 160); first tile (823, 583, 52, 60), centre (849, 613); tab 0 (823, 557, 108, 22); rail plates x = 745, y = 557 / 609 / 661, 70 x 46;
slot (232, 548, 208, 164); resources (1008, 8, 264, 32). 1920 x 1080: deck (1312, 888, 600, 184), minimap block (8, 816, 248, 256), slot (264, 912, 520, 160),
resources (1624, 8, 288, 36). Tests: `hud_layout::tests::the_blocks_stand_where_the_table_says`, `sidebar_layout::tests::the_parts_stand_where_the_e2e_script_clicks`.
`scripts/menus_e2e.py` clicks the first tile at (849, 613).

## The deck

Left: three rail plates (Repair, Sell, Loop). Right: four tabs, over a grid of 8 columns x 2 rows of tiles (the wheel over the deck scrolls a row).
A tile is the well (the picture) and a dark strip under it (`strip_back`) with the price left (`price_px`, 13, in the main text colour; the warning colour
when it cannot be paid) and the percent or the waiting words right; the progress bar is the lowest rows of the tile, under the picture, so it never covers
the role glyph in the picture's corner. No state is told by colour alone:

* **advances**: the percent, a whole green bar;
* **low power**: a wedge pointing down where the percent was, a whole bar in light amber;
* **waits** (credits, exit, a structure): two upright strokes, a bar broken into dashes (`bar_dash_px`) in dark orange.

The words stand in place of the sign when the tile has room for them. The three bar colours differ in luminance by 1.4 : 1 or more.
A tab with more than 16 items has a scroll mark in the deck's right margin (`Layout::scroll_mark`): the track is all its rows, the thumb the two shown.
A tile has no room for the item's name: the name,
cost, time and the waiting reason are the **tooltip** on hover (`sidebar.ron` words `cost`, `time`, `seconds`), a plate over the deck, centred on its tile and kept
between the deck's edges (`the_tooltip_stands_over_its_tile`). Tabs
and rail plates have none yet. In a world without power rules the power bar is empty with a dash (`power_none`). Loop on a tab without a factory is a plate at rest
with a dim label. Low power shows on the power bar as on a tile: the wedge, left of the numbers, besides the colour.

## The selection slot

The slot is where the plate may stand; the plate is as high as its rows, on the slot's lower edge. The readout of a factory (`production_view::panel_lines`)
has three parts: the status ("barracks: building"), the queue and the foot (rally cell, next unit). Equal items in a row are one line, "2-4. 3x rifleman".
Lines of one part share a row while they fit; a line wider than the slot goes on in a second row, and what is longer still ends in "...". One
selected factory has no "1 selected" over its name.

A slot holds 7 rows (compact) or 6 (full). When the readout needs more, this gives way, in this order, until it fits (`production_view::rows`):

1. the credits paid of the front item, which becomes "1. 42% rifleman";
2. the price and time of the next unit;
3. the last queue lines: "+2 more" stands for them and counts items, not lines;
4. the second row of the status.

What still does not fit (UI scale 2 under long mission lines, where the slot has 2 to 4 rows) is counted in a last row "+N more", the rally cell and the next unit
included. With six rows of mission text at UI scale 2 in
1280 x 720 or 1536 x 864 there is no room for a row at all and the slot is not drawn while the messages stand (open point, second part of the HUD; no
shipped map has such a text). Else nothing goes without a word: `a_full_queue_loses_nothing_without_a_word` reads the drawn texts for 0 to 5 queued, equal and different, at
1280 x 720, 1536 x 864 and 1920 x 1080 at UI scale 1 and 2, and at 800 x 600.

## The pictures

The loader filters the 240 x 176 master to the exact size of the well in the window (`sf_data::pictures::filter::box_filter`, integer box filter, the
function the generator uses) and the tile draws it 1:1. The generator's source pin covers both files; the game's 60 x 44 set differs from the committed
`_60x44.png` files by at most 7.32 levels per channel on average (the generator filters its own larger drawing and draws outline and glyph per size), and
each is nearer to its own file than to any other role's.

* **When.** A changed well filters again once it has stood still for `picture_settle_frames` (10) frames; until then the old set is drawn at the new size.
  A frame with nothing to do reads no file and no table (`Hud::fit_pictures` returns first). A set that could not be read is tried again at the next size.
* **Room.** The atlas cannot free room, so the pictures have two blocks for the whole run (`PictureRoom`): 342 rows for wells up to about
  90 x 66 and 838 rows for larger ones, each taken when first needed; the large one makes the atlas grow once, from 1024 to 2048 rows (2560 x 1440 and 4K at UI scale 2). Every later size and the other faction go into the same block. A well too large even
  for the large block (4K at UI scale 4) gets the largest set of the same shape that fits, drawn larger.

## What left the player's HUD

fps, unit count and tick are no longer shown (`HudStats` has no field for them); the F1 panel has fps, ticks run, entities and "N units shown".
The old top bar is gone: the dots toggle lives in the minimap block's strip (same widget id), the notice lines (replay, verdict, build, saved) in the
top-centre strip, shortened to its width. The strip is 480 wide in both sets, which at UI scale 1 from 1280 x 720 up holds the replay line, the repair and sale hints and every refusal
of a structure whole (`the_notice_strip_shows_its_longest_lines_whole`). The replay's line has the tick only while the replay is held, where the viewer steps tick by tick.

## Not done (second part)

The `hud_edges` setting and its menu row, `--no-hud`, the e2e scenario beyond the new coordinates, the `hud_m1_1920.png` golden, the match opening's focus on
the base through the play rectangle (a start-part line of `runner.rs`, avoided because of open PRs on it), the mission clock (no source), tooltips on tabs
and rail plates, a tooltip delay, and fallback tiles (no picture) hide their label when it would meet the count badge. Dead data left in `production_look.ron`, `mission_look.ron`, `money_look.ron`
(`panel.width_px` etc.) and `menu_look.replay.strip_height`.

## Tests

`hud_layout::tests` (table, sum of parts, no overlap, edge band, coverage, open middle, compact switch, wide window, small window, focus),
`sidebar_layout::tests` (hit table at 6 sizes x 5 scales), `hud::tests` (a click is the UI's on a block and the game's beside it, dots toggle,
notice strip, pictures follow the well and are read once per size that stands still, a sweep of UI scales, a failed set, the camera before the first
frame, the slot's height, a full queue, the longest notices, the result buttons, no developer numbers), `sidebar_pictures::tests` (room, sweep, against the generator), `sidebar_view::tests`,
`sf_data hud_look::tests`; pictures: `tests/gpu/hud_pictures.rs` (`docs/screenshots/wp11.17i/`).
