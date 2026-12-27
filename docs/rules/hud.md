# The HUD (WP11.17i, WP11.17i-2, WP11.17m-1 to WP11.17m-6, WP11.17n)

What the player sees over the field: the map, the power, the control groups, the selection, the build deck, the credits, the time and the units, an alert, the mission text
and the notices, and the marks round what is selected.
Presentation only: `sf_sim` is untouched and no checksum depends on it. Rules in our own words (clean-room, B5).
Code: `crates/sf_game/src/hud_layout.rs` (every rectangle), `sidebar_layout.rs` (the deck's inner parts and its hit test), `hud_material.rs` (what
everything is made of), `sidebar_view.rs`, `selection_panel_view.rs`, `hud_mounts.rs` (groups, credits, gauge, top plate, text plates), `mission_notes.rs`, `selection_view.rs` (drawing), `alerts.rs`, `hud_motion.rs` (what moves), `hud.rs` (the frame). Numbers:
`assets/config/hud.ron` (places, sizes, words; `sf_data::hud_look`), `assets/config/hud_material.ron` (paint, edges, light, inks; read again while a debug build runs, `hot_reload.md`),
`assets/config/hud_motion.ron` (times and curves) and `assets/config/selection_look.ron` (the marks).

## Material

Panels of dark blue-grey steel with a thin double edge: a dark line, and inside it a bevel that is lit from above; slightly rounded or cut corners and a very soft vertical shade. Calm on purpose: no rivets,
no wear, and a brushed grain so faint that it does not shimmer. No picture is used for it: each plate, tile, button and bar is **one box** that the UI shader paints
from a distance field (`sf_ui::BoxLook`, `assets/shaders/ui.wgsl`, mode 2): a gradient of four stops, an outer
line, a bevel, a line of light under it, a dark foot, an inner shadow, the grain of brushed steel, and a soft shadow on
the field. It is sharp at every scale, and the edge costs no quad of its own. A look is a record of `hud_material.ron`; a part it does not name is off; a wrong
number is refused with its name (`a_broken_file_is_refused`).

* **The player's side** is one thin line along the top of the three blocks, inside the bevel (`side_px`; `sides`: Meridian (218, 70, 56), Veyran (72, 138, 206), without a side grey). While the colour-blind set of player
  colours is on it is the other pair (`sides_safe`: (232, 118, 26) and (46, 146, 214)). Each has 3 : 1 at least on the panel (`the_line_of_a_side_stands_out_from_the_panel`, `the_blocks_wear_the_line_of_the_players_side`).
  The mounts and the plate at the top have the bevel of the blocks and no line, so that they are one piece with them (`the_bevel_and_the_lines_of_the_sides_are_pinned`).
* **Gold** is for what is active or chosen: the shown tab, a mode that is on, the control group in use, the edge of the selected cards, the chosen tile, the button that waits for a click. Nothing else has it, but for the credits: their figures are a pale gold of their own.
* **Inks.** Bone for text, dim for second text, gold with the gold above, a warm off-white for a price, a pale gold (252, 212, 130) for the credits, rust for what cannot be paid or waits, amber for what goes slowly.
  Every ink has 4.5 : 1 on every plate it is used on, at that plate's lightest: the lightest stop of its paint, under its full light and the brightest grain, over **white** where it lets the
  field through (`the_inks_read_on_the_lightest_paint`; so each row of a text plate reads, not only the first). On a tile the name, the price, the count and the percent have it over the lightest patch of
  any picture in their quarter of it (`the_figures_read_on_the_lightest_picture`).
* **Text** is the display face, sentence case with headings in capitals, never under 12 physical pixels, its figures of one width so a number that counts does not jump.
* The menus have plates of the same steel (`ui_theme.md`).

## One layout

`hud_layout::layout(window, scale, look, edge_band, frame_mode, minimap)` returns a `HudLayout`; drawing and hit tests use the same one (`Hud::layout()`).

* **Three blocks, one height, one baseline**: the map bottom left, the selection beside it, the deck bottom right
  (`the_blocks_share_one_height_and_one_baseline`, `the_blocks_are_plates_of_one_height`). Two mounts stand on their upper edges: the control groups on the map, the credits on the deck. One plate
  hangs from the middle of the window's upper edge. There is no strip along the top.
* **Scale.** The HUD's own scale is the window's height over 1080 (`height_base_px`), never under 1 and never under the window's DPI factor, times the
  player's setting. So 2560 x 1440 shows what 1920 x 1080 shows, only sharper (`the_hud_keeps_its_share_of_a_higher_window`). The strategic icons keep the DPI
  factor and the setting alone; the menus are drawn by the same UI and grow with the window's height too.
* **Fit.** A window too small shrinks the HUD instead of overlapping it: `min(scale, w / 780, h / 440)`.
* **Two metric sets.** Compact when the frame is lower than 900 logical pixels, else full. Both show every name.
* **Frame.** The window, or on a window wider than 16:9 the centred 16:9 rectangle of its height (setting `hud_edges`: the whole window).
* **Margin** = max(`margin_px` * s, the edge-scroll band): no block touches the band on any side.
* **Parts are rounded one by one** (`DeckParts`), so the deck is the exact sum of its parts. The parts must add up to the height of a block, or the file is refused.
* **Open middle.** Between the selection and the deck at least 300 px stay field. Where that leaves less than 260 px the selection stands over the map block.
  There it is not drawn once the match is decided: the two buttons under the banner need the place (`the_result_buttons_stand_clear_of_every_block`).
* **Coverage.** The blocks, the mounts, the plate at the top and one row of mission text cover at most 17.5 % (`coverage_permille`). By the layout, with a mission text as wide as a row may be, 17.3 % at
  1920 x 1080 and 14.7 % at 1536 x 864 (`coverage_stays_under_the_budget`); counted on the plates of a drawn frame 17.1 % and 14.6 % (`a_drawn_frame_covers_no_more_than_the_budget`). The
  limit was 15.5 % and 14 % in WP11.17m-1, when the top had no plates.
* **Play rectangle.** The window less the blocks' height, or the whole window when no deck is drawn (crowd scene, replay, `--no-hud`); a minimap click, a group
  double tap and the mission's camera put their target in its middle (`focus_for`, `Hud::centre_camera`, which lays out for the window as it is now).
  `--focus` and a loaded game's camera stay exact. Exact on flat ground; on hills the target lands some metres off.

Pinned: 1920 x 1080: map block (12, 848, 264, 220) with the map (21, 857, 202, 202) and the gauge (230, 857, 37, 202), groups (20, 816, 244, 32), selection (284, 848, 520, 220), deck (1252, 848, 656, 220),
credits (1682, 808, 212, 40), top plate (817, 0, 286, 40). 1280 x 720 (compact): map block (8, 548, 194, 164), selection (210, 548, 264, 164), deck (774, 548, 498, 164), first tile (827, 581, 83, 60),
its centre (868.5, 611), which `scripts/menus_e2e.py` clicks (`the_blocks_stand_where_the_table_says`, `the_parts_stand_where_the_e2e_script_clicks`).

## The mounts and the plates at the top

* **Control groups.** Nine cells, one for each number key, with the number, the sign of what most of the group is (soldier, vehicle, vessel, structure; a mark in the compact set), dark when the group is empty, **gold while what is
  selected is that group** (`a_group_is_in_use_while_the_selection_is_that_group`).
  A left click does what the key does, assign with the modifier and centre with a double tap included: the runner gives it to the same loop (`a_click_on_a_group_cell_does_what_its_key_does`).
* **Credits.** Plain figures in a dark display, right-aligned, six places with the leading zeros dim; a longer number comes closer to the sign and then gets smaller. Few, or a build that waits: another
  colour **and** struck coins (`the_credits_stand_in_their_display_at_every_offered_scale`).
* **Power gauge**, beside the map: a column of segments (20, compact 14) as full as the power is used, "used" over "made" at its foot, thousands as "12k". Green while there is enough, amber from 90 % (`power_tight_permille`),
  red when more is used than made, and then the wedge of a slow tile in the place of the bolt, so the colour is not the only sign. The green is the lightest and the red the darkest. Without power rules dark, with a dash (`the_gauge_is_as_full_as_the_power_is_used`).
* **The plate in the middle** hangs from the window's edge: the time of the match (the tick of the snapshot, so it stands still in a pause) and the number of the player's own mobile units. It takes the pointer
  except in the edge-scroll band (`the_plates_at_the_top_take_only_their_own_clicks`).
* **Mission text**, top left: each message on a plate as wide as its text, at most three rows, the third ending in "..." (`a_plate_has_at_most_three_rows`); it takes no pointer. The plate lets 5 % of the field through.
* **Notices** (replay, verdict, build hint, saved) stand under the plate in the middle, one plate each, and take the pointer where they are drawn. On a narrow window they stand clear of the mission text
  (`the_texts_of_the_top_stay_clear_of_the_plate_in_the_middle`, `the_notice_strip_stays_between_the_top_clusters`).

## Alerts

One line over the mission text, on a dark red plate with a warning sign, for 5 seconds (`alert_ms`). The events are the announcer's (`announcements.md`), taken before it is asked what may be heard, so an alert comes
without sound too (`an_alert_comes_without_sound_too`), and what it holds back (the same attack again inside its gap) does not come twice. Shown, by weight: base, harvester or structure hit or lost; low
power; no credits, storage full. One stands at a time: a new one takes the place of one that weighs no more, a lighter one is let go
(`one_alert_stands_for_its_time_and_the_weightier_one_stays`). A fast replay, a jump and a scene without a match have none, as they have no announcements. The words are in `hud.ron`.

## The map

The map is a square as high as its block allows, with no title over it and the gauge beside it. Since WP11.17m-3 it is a **radar map**: dark teal glass with thin contour lines, drawn on purpose instead of a small
picture of the ground. Everything of its look is `radar_look.ron` (read by `sf_ui::RadarLook`, reloads while the game runs in a debug build); the painter is `sf_ui::radar`, the marks `sf_ui::radar_marks`.

* **The ground**, one look a kind (`kinds` names the terrain types): water a clear blue area with a light shore, rock hatched, roads and bridges pale, open ground the glass alone, **ore warm orange** with bright
  grains, fewer as the cell empties, and never grey or blue (`every_ground_is_told_apart_and_ore_is_orange`). A road runs on up to a bridge and water under it; one cell that sticks out of a shore is a swell, a channel
  of one cell stays (`a_single_cell_on_a_shore_is_a_swell_and_a_channel_stays`). Over it a faint grid and rings.
* **The contour lines are decoration.** Terrain has no height the player must know; the lines come from a smooth field that bends round rock and water. They are made from the whole map, so at the border of the known
  area a line can bend a little round water or rock that was not seen yet, within two or three cells of it (`reach_cells`; about what the soft edge of the 3D view shows). The maps are fixed and the player can know them; no unit, structure or ore shows in a line.
* **The marks** say what a thing is by shape and whose by shape **and** colour (`a_mark_says_what_a_thing_is_and_whose`, `the_shapes_differ_by_owner_and_by_kind`): own things stand square (a square for a structure, an upright
  triangle for a vehicle, a dot for a soldier), an enemy's are turned (a diamond, a triangle on its tip, a cross). A structure is larger, one of 9 cells and more larger still, a vessel long, a soldier small. A ghost is an enemy structure's mark in the ghost's colour. Each has a dark edge, so a cluster
  stays a number of marks. They are drawn in one order (kind, then side, then from north to south), so nothing flickers in a crowd (`a_crowd_has_one_order`), and stand at the thing's own place;
  two of one side and kind that would lie on each other are moved apart up to 3 pixels (`apart`, `marks_of_one_side_are_moved_apart`), which changes the drawing only: a click goes to the real place. Every pair that is really near
  counts, whatever its place in the order, so no mark jumps when two change their order, but two that walk straight through each other change sides (`no_mark_jumps_when_two_change_their_order`); from 500 of one side and kind on they are moved less. A mark at the edge stays on the map
  (`a_mark_at_the_edge_stays_on_the_map`).
  (`a_map_with_partial_cells_draws_every_cell_in_its_own_place`).
* **What the player does not know is not there.** A place never seen is the dark shroud alone: no ground, no ore, no lines but the grid (`the_shroud_shows_nothing_and_fog_dims`). What was seen once is dimmed, ore less than
  the rest, so that it stays orange. A thing out of sight has no mark (`the_minimap_states_follow_the_snapshot_bitsets_and_the_dots_follow_what_is_seen`).
* **The beam** turns once in 6 seconds. It is light on the glass and nothing else: drawn in the shader over the finished picture, it can only make a texel lighter, reads nothing of the match and shows nothing of the
  shroud (`the_beam_adds_light_and_shows_nothing_of_the_shroud`); a quarter as strong over ground never seen, so that this does not look like known land. **"Reduce motion"** on the Accessibility page takes it away (`reduce_motion_stops_the_beam_of_the_map`).
* **The camera** is a bright line with a dark one beside it and stronger corners.
* **The toggle** in the upper left corner is a sign (a pair of marks) and hides or shows the marks; its tooltip says which, over the block, so it covers nothing of the map (`the_toggle_says_what_it_does`). It takes the pointer there, so a click
  on it does not move the camera (`the_dots_toggle_is_over_the_map_and_a_click_flips_it`). Clicks and drags on the map work as before (`minimap_input`).
* **How it is drawn.** The picture is painted by the processor at the size it is shown at (at most 416 pixels a side), once for a size and look; fog and ore repaint the texels round the cells that changed, cells far apart each on their own (`a_picture_painted_in_parts_is_the_picture_painted_whole`); an update of 12,000 texels or more, in one part or all over the map, is painted on four threads (`fog_that_changes_all_over_is_painted_in_bands_without_a_seam`). Only the rectangle round the changed cells is uploaded
  (`many_fog_updates_allocate_nothing_and_upload_only_what_changed`). Picture and beam are one quad of the HUD's one draw call. Cost: `docs/progress.md`, WP11.17m-3.

## The deck

Left three rail buttons (Repair, Sell, Loop), each a sign over its word, right four tabs (a sign and a word) over a grid of **5 columns x 2 rows**; the wheel over the deck scrolls a row, and a tab with more
than ten items has a scroll mark in the right margin (`a_long_tab_draws_its_scroll_mark`).

A tile is its picture, edge to edge. A dark strip along its foot has the name, which has the whole width: every name of both factions stands there whole, in full or in the short form of `sidebar.ron`, at
1920 x 1080, 1366 x 768 and UI scale 2 (`every_name_stands_whole_in_its_strip`). Upper right the price on a dark ground; when it is more than the credits in rust **with struck coins before it**
(`what_cannot_be_paid_always_has_the_struck_coins`: beside a wide count on a small tile they stand closer to the figures; the tile is dimmed besides). Upper left the count, with the word "loop" before it when the factory repeats. No state is told by colour alone:

* **is built**: a veil lies over what is still to be done and opens clockwise from the top as the hand of a clock does, with a soft glow behind its edge and no line (`hud_material.ron`, `tile_sweep`). It takes 48 % of
  the light, so the picture stays a picture (`a_picture_under_the_veil_is_recognisable`), and lies under every text (`the_veil_covers_what_is_still_to_be_built_and_no_text`). One that waits its turn in the queue is veiled whole;
* **advances**: the percent lower right over the veil, a whole green bar on top of the strip;
* **low power**: a wedge pointing down before the percent, an amber bar;
* **waits**: a sign and the words where they fit, a bar broken into dashes, a rusty glow. The sign says why (`every_state_has_its_own_sign`): struck coins for want of credits, a padlock when a structure it needs is gone, two upright strokes for
  a blocked exit or a stopped factory;
* **chosen**: a gold line round the tile and the word "Place" over its strip, for the next click on the field places it (`the_chosen_structure_says_place`). While one of that kind is going up the tile says how far it is instead, and only the line
  shows that it is chosen.

The price, the count, the state and "Place" each stand on a dark ground of their own and have no shadow; the inks have 4.5 : 1 on them over the lightest picture (`the_figures_read_on_the_lightest_picture`).

The three bars differ in lightness too, the green the lightest and the red the darkest (`the_bars_differ_in_lightness`).

The **tooltip** has the name, cost, time and the waiting reason, centred over its tile and kept between the deck's edges.

## The selection

`selection_panel::build` (pure, from the snapshot, the selection and the words of `hud.ron`) gives the model; `selection_panel_view::draw` draws it as a plate as high
as every block and only as wide as its content.

* **One thing.** Its portrait in a well at the left: an upright picture made with a lower camera, so a soldier shows a face and a vehicle its front (`docs/pipeline/hud_pictures.md`). The well keeps the shape of the
  portrait here: a narrower one is lower too, so no head and no gun is cut off (`a_portrait_is_whole_in_every_slot_and_is_written_once`). A role whose portrait cannot be read shows its card there (`a_role_without_a_portrait_shows_its_card`). Then its name, its health as figures and as a bar with a segment per hundred points (at most twenty), then what it is
  doing. The bar is green from 60 %, amber from 25 %, red under that; the figures say the same. "enemy" in rust, "neutral" plain; no orders are shown for either.
* **Whose picture.** The model of the **owner's** faction in the owner's team colour (`an_inspected_enemy_has_its_own_factions_picture_in_its_own_colour`). A thing without a picture has a plate
  without an empty place for one (`a_thing_without_a_picture_has_a_clean_plate`).
* **What a structure says** (`words.structure`): "under construction 42%" (with "waiting for credits" while it does), "being repaired" or "repair waits for credits", "being sold", and "low power"
  while its owner uses more than it makes (not during a sale, which a shortage does not slow). A structure that stands with nothing of this has **no line**: it is never "idle". A factory that goes up or is being
  sold has that as its status; one that is being repaired or short of power has a line more, in the text readout too. Idle is said of a factory with an empty queue only: it can be put to work.
  **Not shown:** that a tower is firing. The snapshot has no target or shot of a structure (its order is always `Idle`), only the projectiles in flight, which would make the word flicker.
* **A factory.** Its status, the queue (the front item large with its bar and its percent on a chip, so that it reads where no veil is left too: `the_percent_of_the_queue_reads_on_the_lightest_picture`; the others small, "+N" in the last place when they do not all fit:
  `a_factorys_queue_is_tiles_and_loses_nothing_without_a_word`), then "Rally point set" and the unit on offer with its price.
* **A group.** "9 selected", then an upright card for each kind with its count, name and health, the most numerous first; what has no place is counted in the last card.
  Left of the cards stands the **portrait of the most numerous kind**, in the room they leave: with one or two kinds the cards keep their size, with three they are narrower, with more there is none. Its well is as high as the plate has room at every width: the picture covers it and loses its sides, not its head (`the_portrait_of_a_group_covers_its_well`, `focus_pct` of `pictures.ron`). In the small set of sizes a portrait, one card and the buttons need 303 px (the buttons are not made narrower for it), and 52 more for each further card. The plate of 1280 x 720 (also 2560 x 1440 at scale 1.5) is 264 px wide: a group has none there. At 1366 x 768 a group of one kind has it, one of two or more kinds has none. It goes before a card or a button does
  (`a_group_has_the_portrait_of_its_largest_kind`). Of kinds that are as many it stays with the one it showed (`the_portrait_of_a_group_stays_while_the_counts_are_equal`). The health is **a pip for each unit**, the best first: all of its bed for a good one, two thirds from the amber threshold down, one third for a red one, so the colour is not the only sign. More than eight units
  have one bar for all of them (`a_card_has_a_pip_for_each_unit`).
  Several selected with a factory among them show the first factory and say so ("first of 3 selected").
* **What gives way**, in this order: the name shrinks (the heading is in capitals, which are wide) from `name_px` down to `name_min_px` (19 and 15 px, checked on load: at least 12 and at most `name_px`), the picture gets narrower (down to `portrait_min_px`), the rows take their short form (which keeps the price of the next unit), the picture goes, then the
  whole panel and the text readout below stands. No text is shortened beside a picture (`no_text_of_the_panel_leaves_the_plate`). The price of the next unit stands with the picture beside it at
  1366 x 768 and 1920 x 1080, with the longest names too; at 1280 x 720 the slot is 264 px and the picture may go first (`the_picture_does_not_grow_at_the_cost_of_the_price`).
* **Mission text over the slot.** While something is selected and the selection stands over the map, the mission text is cut so that the slot keeps two rows: the oldest messages go first, a last one that is still too tall
  ends in "...", one row always stays (`six_rows_of_mission_text_leave_the_readout_two_rows`).
  When the panel stands there, the message is cut to one row, so the panel keeps its height during an attack too (`a_message_gives_way_to_the_panel_during_an_attack`).
  The time of a message that is cut or left out for the panel stands still, so it can be read whole once the panel goes (`a_line_that_is_cut_waits_until_it_was_seen`, `a_message_under_the_panel_keeps_its_time`). There is no log of old messages.

## The commands

`command_bar::build` (pure, from the snapshot, the selection and the player's keys) says which buttons stand in the selection plate and which can be used; `command_view` draws them. A button is a sign, its name where
there is room, and its present key in the corner, in the ink of the name for the corner is the lightest part of the button, and smaller where the name is over 12 px; sizes and words are in `hud.ron` (`panel.commands`, `words.commands`).

| Selection | Buttons | Off when |
|---|---|---|
| units (one or a group), a factory among them or not | Attack, Stop, Hold / Guard, Scatter, Fire at | Attack: nothing selected has a weapon. Fire at: nothing selected has a weapon that may fire at a point (demolition teams alone, `demolition_teams_alone_have_no_fire_at`) |
| a factory without units | Rally, Add, Next kind, Cancel | no selected factory stands (each is going up or being sold; one that stands is enough, `rally_is_live_while_any_selected_factory_can_take_a_point`); nothing to add; one kind only; an empty queue |
| another structure, something not ours, a replay | none | |

* **No order is made here that the keys do not make.** A button that acts at once goes to the handler of its key (`a_button_that_acts_at_once_sends_what_its_key_sends`, `the_buttons_of_a_factory_send_what_their_keys_send`), the queue key
  (Shift) included. Nothing of it is in the simulation, a save or a replay but the order itself: a match played by the buttons has the log and
  the checksums of the same match by the keys (`a_match_by_the_buttons_is_the_match_by_the_keys`).
* **The aim.** Attack, Guard, Fire at and Rally need a target: the button is lit, the notice strip says what the next click must be (whole at every size, `no_hint_of_a_waiting_button_is_cut`; a notice grows over its
  usual width with its text, as far as the window has room beside the mission text), and the next left click on the field gives the order that a right click with the key
  held gives (`an_aimed_button_and_a_click_send_what_the_key_and_a_right_click_send`), through the same function: with a factory among the units its rally point goes to that cell too
  (`units_with_a_factory_get_from_a_button_what_the_key_gives_them`). The cursor shows that order, or the forbidden sign where the click would be another one; such a click does nothing and the aim stays
  (`an_aimed_click_is_the_order_of_its_key_or_nothing`): Attack refuses one of ours, for the hint asks for an enemy or the ground. One order ends it. **With Shift held** it stays for the next click, each order queued behind the last, and ends when
  Shift is let go (`the_queue_key_keeps_the_aim_until_it_is_let_go`).
* **Ways out** (`an_aim_is_left_in_every_way_without_an_order`): a right click, which orders nothing, Esc, the same button, another selection, a mode of the rail, a structure to build. A loss among the selected does not end it, the last one does
  (`an_aim_ends_with_another_selection_and_not_with_a_loss`), and so does the last one that could take the order: without a weapon left Attack is off and waits no more (`an_aim_ends_when_its_button_goes_off`).
  Not a way out is a click on the map or a panel: a left click on the map moves the camera and is not the target, a right click there does not leave the aim.
* **A click on the plate is the plate's**, on a button that is off too (`every_command_button_has_its_place_and_its_press`), and with an aim on it orders nothing (`a_press_on_the_plate_never_reaches_the_field`).
* **Off** is a flat plate with a dark sign in the same place, without the dark line under it, and the tooltip says why. **The bright line** under a button, with the lit sign, says that the next click is for it and nothing else (`the_bright_line_is_the_waiting_button_alone`).
  That a rally point is set is said in words beside the status, and in the button's tooltip; the words give way before the picture does.
* **The tooltip** has the name, how the same is done without the button (with the player's own key), or when it is off the reason, and that a rally point is set. It stands over the plate and covers no button.
* **Where they stand.** Beside a group's cards and under one unit's words three by two, under a factory's queue four in a row; the unit on offer stands beside the factory's status then. Beside a group the cards get narrower, so
  that more kinds have one. What gives way: the picture gets narrower, the rows get short, the picture goes, then the row with the unit on offer, then the buttons; the keys work as ever.
* **Units with a factory**: the panel is the factory's with its queue, the buttons are the units' and stand right of the queue (`units_selected_with_a_factory_have_their_buttons`); the factory's keys work.
* **Only the text readout** (where the panel does not fit): no buttons. The keys work.
* **Repair, Sell and Loop stay on the rail** alone. Every order has a button or a reason for none (`every_order_has_a_button_or_a_reason_for_none`).

## The signs

Signs are shapes in `sf_ui::signs`, on a grid of 24 units, drawn at the exact size into the atlas; there is no picture file. They are **line signs of one stroke width**, optically of one size, over a dark line one pixel lower; the
coins, the star, the bolt, the warning and the helmet are full, because their lines run together at 12 to 14 pixels
(`hud_material::stamp`). `every_sign_is_a_shape_of_its_own` compares each pair by its cover, without colour, at 11, 14 and 24 pixels: a fifth of the ink of the two is not shared, or more (an eighth for the struck coins beside the coins). The tabs have the signs that the control groups use for the same things.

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
A tile is 110 x 81 pixels; it was 60 x 44 before WP11.17m-1.

**The portraits** (WP11.17m-6) are 225 x 303, read at the start too and kept in memory. One is on the screen at a time, so the graphics card has a texture for one, outside the atlas; it is written when another kind is
selected and not in between (`Ui::set_portrait`). The frame is 150 x 202 at 1920 x 1080: they are sharp up to 2560 x 1440 and a little soft above it.

## One draw call

Text, boxes, pictures, cursors and the map go out in one `draw_indexed`; the mode is per vertex (`ui_theme.md`; `gpu::hud_draw_calls`).

## Motion

What changes goes to its new state in a moment instead of jumping (`hud_motion.ron`, `hud_motion.rs`; `sf_ui::motion` keeps what is on its way). It is drawing only: it runs on the clock of the frame (`HudStats::motion_ms`), never in
`sf_sim`; the figures and words say what is at once, and what takes the pointer stands at its place from the first frame.

| What | How |
|---|---|
| the pointer on a button, tab, tile or group cell | its light comes in 90 ms and goes in 140 |
| a button, tile or cell that is held | 1 px down in 40 ms, back in 120 |
| a tooltip | rises 4 px in 120 ms, fades in 80; from one tile to the next it stands (`the_tooltip_and_the_light_follow_the_pointer`) |
| the plate of the selection | rises 12 px in 160 ms, fades in 100 (`the_plate_of_the_selection_comes_and_goes`) |
| another thing on it | the plate stands, the content comes up in 100 ms (`another_things_content_comes_up_on_the_standing_plate`); a group whose kinds change places is the same thing (`a_group_whose_kinds_change_places_does_not_blink`) |
| the bright foot of the tabs | goes to the new tab in 160 ms (`the_foot_goes_to_the_tab_that_is_shown`) |
| what is being built | the hand and the bar follow over one tick (50 ms) and never run back |
| an item that is done | a light on its tile, 220 ms; not for one that is cancelled before 95 % (`a_tile_follows_its_progress_and_lights_up_when_it_is_done`) |
| the chosen structure that waits for its place | its light goes between 70 % and all of it in 1.6 s (`the_chosen_structure_breathes_slowly`) |
| the health of one thing | the bar in 80 ms; what the hit took stands pale for 250 ms and is gone after 400 more (`a_hit_leaves_a_trail_on_the_health_bar`) |
| the credits | count to the new number in 300 ms, by however much (`the_credits_count_in_300_ms_at_most`) |
| a click on an item that costs more than there is | the credits in their short colour, shaking 3 px, 180 ms (`the_credits_shake_when_they_do_not_suffice`) |
| an alert | comes in from the left in 160 ms (`an_alert_slides_in_within_160_ms`) |

* **"Reduce motion"** (Accessibility page) takes all of it away with the beam of the map: everything stands at its end in the same frame (`at_rest_the_hud_is_the_one_without_motion`).
* **The first frame stands still**: nothing flies in when a match begins, and after a restart or a load nothing of the old one moves on
  (`nothing_of_the_old_match_moves_on_into_the_next`, `the_first_frame_after_a_restart_or_a_load_stands_still`). The same clocks give the same frames (`the_same_film_is_the_same_twice`), so a picture made at a fixed time is always the same.
* Times that would keep the player waiting, or a light that flickers faster than once a second, are refused when the file is read (`a_motion_that_is_too_slow_or_flickers_is_refused`).
* It is at most a few quads more: the second box of a light that comes or goes. A part that fades is drawn in place of itself (`motion_stays_under_the_quads_of_the_dearest_hud`).

## Selection marks

Calm marks that say who is selected and who is hurt (`selection_look.ron`, `selection_view.rs`; `selection.md` says who is marked).

* **A man**: a thin ring round his feet, a tenth narrower than he is with his rifle. A small bar only while he is hurt or the pointer is on him (`a_man_has_a_bar_when_he_is_hurt_or_pointed_at`).
* **A vehicle or a vessel**: the same line, a fifth wider than it, and always its bar.
* **A structure**: four corners on the ground, and its bar.
* The ring is one quarter from the atlas, four quads, instead of 28 lines. Its light line (1.4 px) has a soft dark on both sides (2.2 px, 42 %) and a breath of light inside, so it reads on light and dark ground; measured on
  ore, dry earth and grass the light line itself, measured along the circle and not in a square round it, is over half of its round 3.8 to 6.3 times as light as the ground under it, and over three quarters of it at least 2.8 times (`the_marks_stand_off_from_ore_earth_and_grass`), and its tone is 30 dE from every terrain, the road included. The
  line grows with the UI scale (`the_line_of_a_ring_grows_with_the_ui_scale`): the quarter is kept in five sizes and a larger scale enlarges a smaller one.
* Bars: green above 60 %, amber above 30 %, red below.

## The opening, the setting, `--no-hud` (second part)

* **The match opens on the base in the middle of the play rectangle**, not of the window: `Runner::opening` holds the base (not for `--focus` and not for a loaded game's
  camera), and the first frame applies it once (`Runner::frame_stats`, `a_match_opens_with_its_base_in_the_middle_of_the_play_rectangle`). A mission's
  `CameraTo` in that same frame comes after it and wins (`a_mission_that_says_where_to_look_wins_over_the_opening`).
* **`hud_edges`** (`settings.ron`, default false, an old file loads with the default): the row "HUD position: Centred / Screen edges" stands on the Accessibility page. Applied at once (`Change::HudEdges` to `Hud::set_hud_edges`) and at the start. Only changes a window wider than 16:9
  (`the_hud_position_setting_moves_the_frame_on_a_wide_window`).
* **`--no-hud`**: the runner makes no `HudStats`, `Hud::frame` builds nothing but the menu (no blocks, no notices, no result banner, no pictures read); the play rectangle is the whole window, for camera moves too. The world's own
  rings and bars stay. `no_hud_draws_nothing_but_the_menu`; the picture `no_hud_1920x1080.jpg` is the match pixel for pixel (checked in the GPU test).

## Objectives (WP12.8-8)

A mission with `objectives` (`mission.md`) shows them on a plate in the **upper right corner** (`objectives.rs`, drawn from
`Hud::frame_from` after the notices and the mission text, which it must keep clear of).

* **What it shows.** One row per objective whose variable is not 0: a mark, then the text, over at most 3 lines. The mark has a shape of its own for
  each state, so that the colour is not needed: open, done (power ink), failed (the cancel sign, rust ink). An objective that is new, done or failed
  is lit for a while (a bar before it and a stronger row, `emphasis_*` in `mission_look.ron`). With no row shown there is no plate and it takes no click.
* **The state is read from the snapshot every frame** (`SimSnapshot::trigger_variables`, `MissionView::objectives`) and
  nothing but whether the list is folded is kept, so a load, a restart or a jump in a replay shows the right rows by itself.
  In a match the local player has lost, an open objective shows as failed (display only).
* **Folding.** The key **M** (`ToggleObjectives`, `input.ron`, listed under "Window and tools" of the key menu) or a click on the head folds the
  list to its head and opens it again. The list is **open at the start, and after a load or a restart** even if it was folded
  (`reset_sidebar`). The key does nothing while no panel is on the screen. The list folds in `fold_ms`; its head then
  narrows, and it widens again before the list comes back.
* **Room.** The plate keeps in the frame, away from the plate in the middle at the top, the mission text and the notices at every window size and UI scale
  (`the_panel_stands_clear_of_everything_at_every_size`); the notices move left of it as long as their text allows; a list that is short of room keeps what is open
  (`a_list_that_is_short_of_room_keeps_what_is_open`). No text is under 12 px.
* **Numbers** (widths, heights, text sizes, times, the title) are `mission_look.ron` (`objectives`, `sf_data::mission_look`, pinned there); the
  inks and the plate are `hud_material.ron`. The marks are four signs of `sf_ui::signs` (open, done, unfold, fold; failed is the cancel cross).
* **Tests.** `objectives::tests` (states, no panel without a row, room at every size, the lit news, the fold in time, the click, little room),
  `runner::trigger_tests` (`the_objectives_and_the_roster_come_back_with_a_save_and_a_replay`), and on the GPU
  `hud_pictures::the_objectives_of_the_first_mission` (`docs/screenshots/wp12.8-8/`).

## Not done (later packages of the plan)

Keys on the tiles; an alert's place on the map (a short pulse of three rings: an alert has no place yet); upright pictures for the group
cards (they show the middle of the wide master); motion of the pips and of the power gauge; frosted
glass behind the plates. The e2e scenario beyond its coordinates, the `hud_m1_1920.png` golden stay open.

## Tests

`hud_layout::tests`, `sidebar_layout::tests` (hit table), `hud::tests`, `hud_mounts::tests`, `alerts::tests`, `mission_notes::tests`, `selection_view::tests`, `hud_material::tests`, `sidebar_view::tests`, `sidebar_pictures::tests`, `selection_panel::tests`, `hud_motion::tests`, `hud::tests::motion`, `sf_ui` `motion::tests`, `sf_data`
`hud_look::tests` (every number pinned), `command_bar::tests`, `runner::command_tests`, `sf_ui` `plate`, `picture`, `minimap::tests`, `radar::tests` and `radar_marks::tests`; on the GPU `sf_ui` `ui_screenshot` (the parts of a box, the team area of a picture), `hud_draw_calls` and `hud_pictures`, which makes the pictures of `docs/screenshots/wp11.17m-5/`. Guards on the quads: the deck at rest under 600 (483 measured, `sidebar_cost`), the dearest deck (every structure waits for credits, the pointer on a tile) under 680 (660), a full HUD with the deck at rest under 1000 (882 with a factory, at most 987 with the command buttons and a tooltip: a factory selected with units, `the_whole_hud_stays_under_its_quads`), that selection beside the dearest deck under 1160 (1136, `the_dearest_hud_stays_under_its_quads`). They watch the cost only: the buffers grow and nothing is left out above them.

## Measured in WP11.17n (software adapter, 1920 x 1080 at scale 1.0, unless said)

* **Quads:** the full HUD at rest 872 (guard 1000), the dearest frame 1134 (guard 1160); at 1366 x 768 844 at rest. `the_whole_hud_stays_under_its_quads`, `the_dearest_hud_stays_under_its_quads`.
* **Coverage:** the plates cover 170.6 permille of 1920 x 1080 (budget 175) and 145.7 permille of 1536 x 864 (`a_drawn_frame_covers_no_more_than_the_budget`).
* **Signs:** the least ink of a sign is 0.130 (Add at 24 px; the floor is 0.12, `every_sign_is_a_shape_of_its_own`).
* **Text contrast on the menu plates:** 7.57 : 1 at the least (a hovered label), idle 7.97, title 11.64, body 10.29 (`rendered_text_meets_its_contrast_on_a_button_and_a_panel`).
* **Credits** stand whole in their display at every size and scale, also with 20 figures (`the_credits_stand_in_their_display_at_every_offered_scale`).

