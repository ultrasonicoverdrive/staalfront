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
  `HudLayout::with_deck`; with `--no-hud`); `focus_for` puts a target in its middle (minimap click, group double tap, mission camera).
  `Hud::centre_camera` computes the layout for the window as it is, so a move before the first frame or right after a resize is
  right too. `--focus` and a loaded game's camera stay exact. The offset is measured on the terrain under the view as it is: exact on flat ground, on
  hills the target lands some metres off the middle, and a drag over the minimap can jitter by as much.
* **Accent and title.** The deck and the minimap block have a thin accent edge along the top (`hud.ron`: `accent_edge_px`); the
  minimap block's strip says "Map" (`words.map`, `title_px`).

## Pinned numbers (1280 x 720, scale 1, compact)

deck (740, 552, 532, 160); first tile (823, 583, 52, 58), centre (849, 612); tab 0 (823, 557, 108, 22); rail plates x = 745, y = 557 / 609 / 661, 70 x 46;
slot (232, 548, 208, 164); resources (1008, 8, 264, 32). 1920 x 1080: deck (1312, 888, 600, 184), minimap block (8, 816, 248, 256), slot (264, 912, 520, 160),
resources (1624, 8, 288, 36). Tests: `hud_layout::tests::the_blocks_stand_where_the_table_says`, `sidebar_layout::tests::the_parts_stand_where_the_e2e_script_clicks`.
`scripts/menus_e2e.py` clicks the first tile at (849, 612).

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
has three parts: the status ("barracks: building"), the queue and the foot (the row "Rally point set", next unit). Equal items in a row are one line, "2-4. 3x rifleman".
Lines of one part share a row while they fit; a line wider than the slot goes on in a second row, and what is longer still ends in "...". One
selected factory has no "1 selected" over its name.

A slot holds 7 rows (compact) or 6 (full). When the readout needs more, this gives way, in this order, until it fits (`production_view::rows`):

1. the credits paid of the front item, which becomes "1. 42% rifleman";
2. the price and time of the next unit;
3. the last queue lines: "+2 more" stands for them and counts items, not lines;
4. the second row of the status.

What still does not fit (UI scale 2 under long mission lines, where the slot has 2 to 4 rows) is counted in a last row "+N more" (`Readout::left_out`), the rally row and the next unit
included. Under long mission text at UI scale 2 the mission lines give way, so that two rows of readout stay (below, "Mission lines over the slot"). Nothing goes without a word: `a_full_queue_loses_nothing_without_a_word` reads the drawn texts for 0 to 5 queued, equal and different, at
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

## The selection panel (second part)

`selection_panel::build` (pure, from the snapshot, the selection and `hud.ron` words) gives `HudStats::panel`; `selection_panel_view::draw` draws it in the
slot. The numbers are `production_look.ron` (`selection`, `panel`) and the build deck's own picture well and tile (`hud.ron`); the pictures are the deck's
atlas blocks; only the large picture of one thing has a room of its own (below). Still one draw call.

* **One thing** (a unit, a structure, something of another owner being inspected). The picture on the left (filtered to its exact size, below), on its right
  the name and the health as a number ("35 / 50") with a bar under them, then the readout rows: what it is doing ("moving", "cargo 4 / 20" for a harvester), and for
  something that is not ours the tag "enemy" in the warning tone, or "neutral" in the plain one for a civilian or a neutral object (`cursor::relation`, the rule of the cursor;
  no orders are shown for either). The bar is green from 60 %, amber from 25 %, red under that
  (`mid_permille`, `low_permille`); the number says the same, so colour is not the only sign. (A group's cell has only the bar: its length says it, not a number.)
* **Whose picture.** The picture is the model of the **owner's** faction in the owner's team colour (`selection_panel::Livery`, `sandbox::faction_of_owner`: the rule the models on the
  field follow), so an inspected Veyran tank is the Veyran model in its own colour. A role that only the other faction has a picture of (something captured) shows that one. Without a
  picture (a role that has none, the neutral owner, an owner without a seat) the plate has no picture and no empty place for one
  (`an_inspected_enemy_has_its_own_factions_picture_in_its_own_colour`, `a_thing_without_a_picture_has_a_clean_plate`). A file that cannot be read is tried and reported once per kind;
  the deck's small picture stands in when it is of the same faction.
* **What a structure says** (`words.structure`): "under construction 42%" (with "waiting for credits" while it does), "being repaired" or "repair waits for credits", "being sold", and "low power"
  while its owner uses more than it makes (not during a sale, which a shortage does not slow). A structure that stands with nothing of this has **no line**: it is never "idle". A factory that goes up or is being
  sold has that as its status; one that is being repaired or short of power has a line more, in the text readout too. Idle is said of a factory with an empty queue only: it can be put to work.
  **Not shown:** that a tower is firing. The snapshot has no target or shot of a structure (its order is always `Idle`), only the projectiles in flight, which would make the word flicker.
* **A factory.** The same, with its status ("waiting for credits", short "waiting: credits"), the row "Rally point set" (no row without one) and the unit on offer as rows, and the queue as small tiles
  under them: the picture, and in the strip under it the item's number left and, for the front item, its percent right with the progress bar in the strip's lowest rows (the waiting
  colour while the factory waits). The tiles that do not fit are one last tile "+N". The credits paid and the equal-items merge of the text readout are not on the
  tiles; the text readout stands where the panel does not fit (below).
* **A group.** "N selected", then a picture for each kind with its count ("3x") at the lower right, the most numerous kind first (equal counts by kind number) and the
  hit points of the kind as a thin bar under the picture. Two rows of kinds when the slot has the height, else one. What has no place is one last cell "+N"
  (units, not kinds). A picture is not a button: there is no click behaviour on the panel yet (the game has none for groups either).
* **Several selected with a factory among them** show the first factory (the lowest id), as before, and say so: "first of 3 selected" (`words.first_of`), in the
  panel and over the text readout (F3 of the second review).
* **Look (second look round).** One face: everything in the panel and the text readout is the display face (Barlow Condensed) at the 12 px floor or above;
  the construction tile's "loop" sign too. Names and states start with a capital where the panel makes its text (`production_view::sentence`); data and ids are
  unchanged. The picture of one thing stands on the dark plate of the deck's tiles (`sidebar.ron` `tile_back`), as high as the panel's inside (at least
  `portrait_min_px` = 72, at most `portrait_max_px` = 96), and is drawn 1:1: `sidebar_pictures::Portrait` has one room in the atlas, as large as a master and its mask
  (482 x 176, beside the minimap's slot, so it takes no rows of its own), and fills it from the kind's 240 x 176 master with the deck's box filter when the kind or the size
  changes; the file is read only when the kind changes (`the_portrait_is_drawn_one_to_one`, `the_portrait_is_made_only_when_the_kind_or_the_size_changes`). A picture that would be
  higher than 176 px (4K at a HUD scale of 2 or more) is the master, stretched. Queue and group tiles have the same plate. The strip under a queue tile is `strip_px` = 20 high. Nothing lies nearer to the panel's edge than `margin_px` = 8 (the stitched line is 6 px inside); the deck's grid has
  `bottom_extra_px` = 4 under it (tiles 66 and 58 px high, so the deck is as high as before and the plate's bars clear the stitch). A rally point is "Rally point set", or no line
  without one (a cell number says nothing to a player). The notice strip (its lines and a replay's verdict) is in the display face too, centred in its height. The objective box (`mission_notes::draw_in`) is the same panel plate with its stitched border and the display face
  (`mission_look.ron` has no colour for a back any more).
* **Where the panel does not fit** (UI scale 2 under mission lines, 800 x 600) the panel gives way in this order: the picture goes (the text keeps the whole width; it goes too when the name or a row would be cut beside it, so at 1280 x 720 only things with a short name have
  one: `every_name_is_whole_and_the_picture_gives_way_first`), then
  the whole panel, and the **text readout of the first part stands in its place** with all its rules ("+N more", the rows that give way). The text is fitted to the width that is left beside the picture in the size it is drawn
  (`selection_panel_view::fit_one`): a higher picture leaves less width, so the size grows only while everything still fits and no detail goes for it (`no_text_of_the_panel_leaves_the_plate`, `the_picture_does_not_grow_at_the_cost_of_the_price`). A panel whose readout rows would
  be only "+N more" does not stand either. So nothing goes without a word: `a_factorys_queue_is_tiles_and_loses_nothing_without_a_word` counts the queued items on the drawn
  texts (number tiles plus the last tile, or the text readout) at 6 sizes and scales, for 0 to 5 queued.
* **Words** are `hud.ron` (`words`, `words.factory`). A unit's state is one word per order (`selection_panel::order_word`, without a catch-all): idle, holding, guarding; moving for a move, an
  attack-move and a scatter; attacking for an attack, a target the unit chose itself, and force fire on the ground or on a prop.
* **Status words.** A short status keeps its reason and loses the name first: "waiting: credits - vehicle factory" (F2); the panel has the name in its own row.
* **Mission lines over the slot (F1).** While something is selected the mission lines are cut so that the slot keeps two rows of readout: the oldest messages go as whole
  messages, a last message that is still too tall loses its last rows (the row that stays ends in "..."), one row always stays, even when the height left is nothing (`the_rows_keep_to_the_allowed_height_and_one_row_always_stays`). Without a selection they are not cut.
  `six_rows_of_mission_text_leave_the_readout_two_rows` (three messages of several rows at UI scale 2, 1280 x 720 and 1536 x 864).

## The opening, the setting, `--no-hud` (second part)

* **The match opens on the base in the middle of the play rectangle**, not of the window: `Runner::opening` holds the base (not for `--focus` and not for a loaded game's
  camera), and the first frame applies it once (`Runner::frame_stats`, `a_match_opens_with_its_base_in_the_middle_of_the_play_rectangle`). A mission's
  `CameraTo` in that same frame comes after it and wins (`a_mission_that_says_where_to_look_wins_over_the_opening`).
* **`hud_edges`** (`settings.ron`, default false, an old file loads with the default): the row "HUD position: Centred / Screen edges" is the last row of the Accessibility page,
  so no row above it moves. Applied at once (`Change::HudEdges` to `Hud::set_hud_edges`) and at the start. Only changes a window wider than 16:9
  (`the_hud_position_setting_moves_the_frame_on_a_wide_window`).
* **`--no-hud`**: the runner makes no `HudStats`, `Hud::frame` builds nothing but the menu (no blocks, no notices, no result banner, no pictures read); the play rectangle is the whole window, for camera moves too. The world's own
  rings and bars stay. `no_hud_draws_nothing_but_the_menu`; the picture `no_hud_1920x1080.jpg` is the match pixel for pixel (checked in the GPU test).

## Not done (after the second part)

The e2e scenario beyond the new coordinates, the `hud_m1_1920.png` golden, the mission clock (no source), tooltips on tabs
and rail plates, a tooltip delay, clicks on the panel (selecting or removing a kind), a cancel by right click on a queue tile, the panel for a structure's power and
for the enemy's orders, and fallback tiles (no picture) hide their label when it would meet the count badge. Dead data left in `production_look.ron`, `mission_look.ron`, `money_look.ron`
(`panel.width_px` etc.) and `menu_look.replay.strip_height`.

## Tests

`hud_layout::tests` (table, sum of parts, no overlap, edge band, coverage, open middle, compact switch, wide window, small window, focus),
`sidebar_layout::tests` (hit table at 6 sizes x 5 scales), `hud::tests` (a click is the UI's on a block and the game's beside it, dots toggle,
notice strip, pictures follow the well and are read once per size that stands still, a sweep of UI scales, a failed set, the camera before the first
frame, the slot's height, a full queue, the longest notices, the result buttons, no developer numbers), `sidebar_pictures::tests` (room, sweep, against the generator), `sidebar_view::tests`,
`sf_data hud_look::tests`; pictures: `tests/gpu/hud_pictures.rs` (`docs/screenshots/wp11.17i/`).
