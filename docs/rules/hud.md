# The HUD (WP11.17i, WP11.17i-2, WP11.17m-1)

What the player sees over the field: the map, the selection, the build deck, the credits, the power, the mission text and the notices.
Presentation only: `sf_sim` is untouched and no checksum depends on it. Rules in our own words (clean-room, B5).
Code: `crates/sf_game/src/hud_layout.rs` (every rectangle), `sidebar_layout.rs` (the deck's inner parts and its hit test), `hud_material.rs` (what
everything is made of), `sidebar_view.rs`, `selection_panel_view.rs`, `money_view.rs`, `mission_notes.rs` (drawing), `hud.rs` (the frame). Numbers:
`assets/config/hud.ron` (places, sizes, words; `sf_data::hud_look`) and `assets/config/hud_material.ron` (paint, edges, light, inks).

## Material

Dark painted steel under a calm light from above. No picture is used for it: each plate, tile, button and bar is **one box** that the UI shader paints
from a distance field (`sf_ui::BoxLook`, `assets/shaders/ui.wgsl`, mode 2): a gradient of four stops, a glow from the upper left, an outer
line, a worn edge that is lighter at the top, a line of light under it, a dark foot, an inner shadow, the grain of rolled steel, and a soft shadow on
the field. One or two corners are cut. It is sharp at every scale. A look is a record of `hud_material.ron`; a part it does not name is off; a wrong
number is refused with its name (`a_broken_file_is_refused`).

* **Inks.** Bone for text, dim for second text, brass for the one accent (a price, a mode that is on, the shown tab), rust for what cannot be paid or
  waits. Every ink has 4.5 : 1 on the lightest place it stands on (`the_inks_read_on_the_lightest_paint`, on sunlit concrete behind the
  plate), and the name and the price on the lightest patch of any picture (`the_figures_read_on_the_lightest_picture`).
* **Text** is the display face, sentence case, never under 12 physical pixels, its figures of one width so a number that counts does not jump.
* The menus keep their own plates (`ui_theme.md`).

## One layout

`hud_layout::layout(window, scale, look, edge_band, frame_mode, minimap)` returns a `HudLayout`; drawing and hit tests use the same one (`Hud::layout()`).

* **Three blocks, one height, one baseline**: the map bottom left, the selection beside it, the deck bottom right
  (`the_blocks_share_one_height_and_one_baseline`, `the_blocks_are_plates_of_one_height`). At the top a fade over the field without plates.
* **Scale.** The HUD's own scale is the window's height over 1080 (`height_base_px`), never under 1 and never under the window's DPI factor, times the
  player's setting. So 2560 x 1440 shows what 1920 x 1080 shows, only sharper (`the_hud_keeps_its_share_of_a_higher_window`). The strategic icons and the
  menus keep the DPI factor and the setting alone.
* **Fit.** A window too small shrinks the HUD instead of overlapping it: `min(scale, w / 780, h / 440)`.
* **Two metric sets.** Compact when the frame is lower than 900 logical pixels, else full. Compact tiles have no names (the tooltip has them).
* **Frame.** The window, or on a window wider than 16:9 the centred 16:9 rectangle of its height (setting `hud_edges`: the whole window).
* **Margin** = max(`margin_px` * s, the edge-scroll band): no block touches the band on any side.
* **Parts are rounded one by one** (`DeckParts`), so the deck is the exact sum of its parts. The parts must add up to the height of a block, or the file is refused.
* **Open middle.** Between the selection and the deck at least 300 px stay field. Where that leaves less than 260 px the selection stands over the map block.
  There it is not drawn once the match is decided: the two buttons under the banner need the place (`the_result_buttons_stand_clear_of_every_block`).
* **Coverage.** The three blocks cover at most 15.5 % at 1920 x 1080 (15.0 % with the widest selection) and 14 % at 1536 x 864 (`coverage_stays_under_the_budget`). It was
  12.9 % and 16.1 % in WP11.17i: at 1080p the tiles grew, at 864 the compact set covers less.
* **Play rectangle.** The window less the blocks' height, or the whole window when no deck is drawn (crowd scene, replay, `--no-hud`); a minimap click, a group
  double tap and the mission's camera put their target in its middle (`focus_for`, `Hud::centre_camera`, which lays out for the window as it is now).
  `--focus` and a loaded game's camera stay exact. Exact on flat ground; on hills the target lands some metres off.

Pinned: 1920 x 1080: map block (12, 848, 220, 220), selection from x 240, deck (1252, 848, 656, 220). 1280 x 720 (compact): map block (8, 548, 164, 164), selection
(180, 548, 294, 164), deck (774, 548, 498, 164), first tile (829, 585, 84, 58), its centre (871, 614), which `scripts/menus_e2e.py` clicks
(`the_blocks_stand_where_the_table_says`, `the_parts_stand_where_the_e2e_script_clicks`).

## The top strip

Left the mission text, in the middle the notices (replay, verdict, build hint, saved), right the credits and the power, all on a fade as wide as the window.

* The credits are the largest figure, right-aligned in their own place, so a figure that grows moves nothing. In rust when they are few or a build waits.
* The power is a bar of ten segments with "used / made". Low power: the wedge before the figures and the rust ink, besides the bar's colour.
* The mission text wraps at its width and grows downwards, without a plate; it takes no pointer.
* Where the middle is narrower than a notice, the notices begin under the row (`the_notices_go_under_a_row_that_is_too_narrow`). A notice has a dark strip as wide as its text.

## The map

The map fills its block, with no title over it. The dots toggle stands over its upper left corner and takes the pointer there, so a click on it does not move the
camera (`the_dots_toggle_is_over_the_map_and_a_click_flips_it`).

## The deck

Left three rail buttons (Repair, Sell, Loop), right four tabs over a grid of **5 columns x 2 rows**; the wheel over the deck scrolls a row, and a tab with more
than ten items has a scroll mark in the right margin (`a_long_tab_draws_its_scroll_mark`).

A tile is its picture, edge to edge, with a dark foot that carries the name left and the price right (brass; rust when it is more than the credits). Every name of the
build list stands whole beside its price at the full metrics (`every_name_stands_whole_beside_its_price`; long names have a short one in `sidebar.ron`); a name that had no room would be left out,
never cut. The count is top right, with the word "loop" before it when the factory repeats. No state is told by colour alone:

* **advances**: the percent on the veiled picture, a whole green bar along the lower edge;
* **low power**: a wedge pointing down before the percent, an amber bar;
* **waits** (credits, exit, a structure): two upright strokes and the words where they fit, a bar broken into dashes.

The **tooltip** has the name, cost, time and the waiting reason, centred over its tile and kept between the deck's edges.

## The selection

`selection_panel::build` (pure, from the snapshot, the selection and the words of `hud.ron`) gives the model; `selection_panel_view::draw` draws it as a plate as high
as every block and only as wide as its content.

* **One thing.** Its picture in a well at the left, its name, its health as figures and as a bar with a segment per hundred points (at most twenty), then what it is
  doing. The bar is green from 60 %, amber from 25 %, red under that; the figures say the same. "enemy" in rust, "neutral" plain; no orders are shown for either.
* **Whose picture.** The model of the **owner's** faction in the owner's team colour (`an_inspected_enemy_has_its_own_factions_picture_in_its_own_colour`). A thing without a picture has a plate
  without an empty place for one (`a_thing_without_a_picture_has_a_clean_plate`).
* **What a structure says** (`words.structure`): "under construction 42%" (with "waiting for credits" while it does), "being repaired" or "repair waits for credits", "being sold", and "low power"
  while its owner uses more than it makes (not during a sale, which a shortage does not slow). A structure that stands with nothing of this has **no line**: it is never "idle". A factory that goes up or is being
  sold has that as its status; one that is being repaired or short of power has a line more, in the text readout too. Idle is said of a factory with an empty queue only: it can be put to work.
  **Not shown:** that a tower is firing. The snapshot has no target or shot of a structure (its order is always `Idle`), only the projectiles in flight, which would make the word flicker.
* **A factory.** Its status, the queue (the front item large with its percent and bar, the others small, "+N" in the last place when they do not all fit:
  `a_factorys_queue_is_tiles_and_loses_nothing_without_a_word`), then "Rally point set" and the unit on offer with its price.
* **A group.** "9 selected", then an upright card for each kind with its count, name and health, the most numerous first; what has no place is counted in the last card.
  Several selected with a factory among them show the first factory and say so ("first of 3 selected").
* **What gives way**, in this order: the picture gets narrower (down to `portrait_min_px`), the rows take their short form (which keeps the price of the next unit), the picture goes, then the
  whole panel and the text readout below stands. No text is shortened beside a picture (`no_text_of_the_panel_leaves_the_plate`). The price of the next unit stands with the picture beside it at
  1280 x 720, 1366 x 768 and 1920 x 1080, with the longest names too (`the_picture_does_not_grow_at_the_cost_of_the_price`).
* **Mission text over the slot.** While something is selected and the selection stands over the map, the mission text is cut so that the slot keeps two rows: the oldest messages go first, a last one that is still too tall
  ends in "...", one row always stays (`six_rows_of_mission_text_leave_the_readout_two_rows`).

## The text readout

The slot is where the plate may stand; the plate is as high as its rows, on the slot's lower edge. The readout of a factory (`production_view::panel_lines`)
has three parts: the status ("barracks: building"), the queue and the foot (the row "Rally point set", next unit). Equal items in a row are one line, "2-4. 3x rifleman".
Lines of one part share a row while they fit; a line wider than the slot goes on in a second row, and what is longer still ends in "...". One
selected factory has no "1 selected" over its name.

When the readout needs more, this gives way, in this order, until it fits (`production_view::rows`):

1. the credits paid of the front item, which becomes "1. 42% rifleman";
2. the price and time of the next unit;
3. the last queue lines: "+2 more" stands for them and counts items, not lines;
4. the second row of the status.

What still does not fit (UI scale 2 under long mission lines, where the slot has 2 to 4 rows) is counted in a last row "+N more" (`Readout::left_out`), the rally row and the next unit
included. Under long mission text at UI scale 2 the mission lines give way, so that two rows of readout stay (below, "Mission lines over the slot"). Nothing goes without a word: `a_full_queue_loses_nothing_without_a_word` reads the drawn texts for 0 to 5 queued, equal and different, at
1280 x 720, 1536 x 864 and 1920 x 1080 at UI scale 1 and 2, and at 800 x 600.

## The pictures

The 240 x 176 masters of both factions are read once, at the start of the HUD, into a **texture array of their own** with mips (`sf_ui::PictureArray`, 47 layers); the team area is in alpha and takes
the player's colour in the shader. A picture is never stretched: it covers its frame and what is over is left out (`the_portrait_keeps_its_shape`). No size is made by the
processor any more, so a change of window or scale reads and uploads nothing (`a_sweep_of_ui_scales_and_windows_keeps_the_pictures`).

**The rule "a picture is drawn 1:1" of WP11.17i is given up, on purpose.** It asked for a CPU filter to the exact size of each well, a settling time after each resize and room in the
atlas for each size. The graphics card scales now, between two mips, half a level finer than the size asks for. Measured at 1920 x 1080 on the tiles
of the four structures of the first row that can be compared, against an exact area filter of the same master to the same size (local contrast between neighbouring pixels over the overall contrast): 0.83 to 0.89 of the exact filter; without the half level 0.70 to 0.78.
Against the old HUD the same tile has 112 x 79 pixels of picture where it had 60 x 44.

## One draw call

Text, boxes, pictures, cursors and the map go out in one `draw_indexed`; the mode is per vertex (`ui_theme.md`; `gpu::hud_draw_calls`).

## The opening, the setting, `--no-hud` (second part)

* **The match opens on the base in the middle of the play rectangle**, not of the window: `Runner::opening` holds the base (not for `--focus` and not for a loaded game's
  camera), and the first frame applies it once (`Runner::frame_stats`, `a_match_opens_with_its_base_in_the_middle_of_the_play_rectangle`). A mission's
  `CameraTo` in that same frame comes after it and wins (`a_mission_that_says_where_to_look_wins_over_the_opening`).
* **`hud_edges`** (`settings.ron`, default false, an old file loads with the default): the row "HUD position: Centred / Screen edges" is the last row of the Accessibility page,
  so no row above it moves. Applied at once (`Change::HudEdges` to `Hud::set_hud_edges`) and at the start. Only changes a window wider than 16:9
  (`the_hud_position_setting_moves_the_frame_on_a_wide_window`).
* **`--no-hud`**: the runner makes no `HudStats`, `Hud::frame` builds nothing but the menu (no blocks, no notices, no result banner, no pictures read); the play rectangle is the whole window, for camera moves too. The world's own
  rings and bars stay. `no_hud_draws_nothing_but_the_menu`; the picture `no_hud_1920x1080.jpg` is the match pixel for pixel (checked in the GPU test).

## Not done (later packages of the plan)

Icons for the tabs, the rail, credits and power; commands and tooltips on the selection; keys on the tiles; a smooth map; upright pictures for one thing and for group
cards (they show the middle of the wide master now, and one drawn higher than 176 px is enlarged); motion, among it the mission text that fades to its first row; frosted
glass behind the plates. The e2e scenario beyond its coordinates, the `hud_m1_1920.png` golden and the mission clock (no source) stay open.

## Tests

`hud_layout::tests`, `sidebar_layout::tests` (hit table), `hud::tests`, `hud_material::tests`, `sidebar_view::tests`, `sidebar_pictures::tests`, `selection_panel::tests`, `sf_data`
`hud_look::tests` (every number pinned), `sf_ui` `plate` and `picture`; on the GPU `sf_ui` `ui_screenshot` (the parts of a box, the team area of a picture), `hud_draw_calls` and `hud_pictures`, which makes `docs/screenshots/wp11.17m-1/`.
