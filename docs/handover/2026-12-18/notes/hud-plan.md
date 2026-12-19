# HUD plan: the in-game interface in the menu plan's language (onderzoeker, Fable low, 18-12-2026)

Read-only. Base read: `origin/join/look-v2` at b07b36fa. Nothing was built or run; sizes are arithmetic, hours and
milliseconds are estimates. Extends `menu-plan.md` (same materials, type, accents, states, motion); does not redo it.
Clean-room B5/B11: ideas and techniques only; no layout, art, icon, text or data of any game. "Company of Heroes
leading, Command & Conquer on top" is used as two ideas: a low deck that leaves the field open (first), a picture
palette you build from with one click (second).

## 0. Changes to make in `menu-plan.md` (that file was not edited)

1. §1, first paragraph and §7 first bullet: the article does say more about the HUD than "one draw call". Replace by
   the facts of §1 below (atlas rebuilt when the selection changes; unit health bars are drawn with the particles,
   before bloom; a thin UI border hides edge artefacts; about 1,150 triangles).
2. §3.6: add a fourth material row, **instrument recess** (dark inset (22, 24, 20), 1 px lighter lower lip
   (96, 98, 84)), for bars, picture wells and the minimap bed. Note that the theme is shared by menus and HUD.
3. §3.5: add two HUD roles to the type table: **figure** (display semibold 22/24, credits and clock) and **tile text**
   (Inter 12/14, prices and counts). The 12-physical-pixel floor covers them.
4. §5 package 1: rename `wp/11.17a-menu-skin` to `wp/11.17a-ui-skin`, 10 h becomes 13 h, scope as in §4.1 below
   (theme in a shared `assets/config/ui_theme.ron`, atlas 1024 wide, the recess material, the state-colour table,
   the HUD panels restyled without moving anything).
5. §5 package 5 (`11.17e-pause-loading`): add "pause over the new deck: the deck is dimmed with the field; proof at
   the three HUD resolutions"; it now comes after 11.17i.
6. §5 "Order": replace by §4.3 below. §5 "Beside the two running lanes": add `hud.rs`, `sidebar_*.rs` and
   `scripts/menus_e2e.py` (the sidebar click at 1125,163) as shared with the HUD packages.
7. §6 decision 6 ("HUD now or menus first"): superseded by the owner ("het ging ook om het ingame menu"); replace
   by decisions H1 to H9 below.
8. §4: the eight prompts are replaced by their attached-screenshot form (§3.3 below).
9. §3.10 last line: the 44 x 40 minimum hit target holds for the HUD too (smallest HUD target here: 36 x 20 for a
   control-group tab, an exception to list; the digit key is its main input).

## 1. What the article shows of the in-game UI (fetched again 18-12-2026)

https://www.adriancourreges.com/blog/2015/06/23/supreme-commander-graphics-study/ (read through a summarising fetch;
the phrases it returned may not be letter-exact, so I quote one only).

- The UI is the **last step** of the frame, after the scene and bloom. The article calls it "a single draw call to
  render the entire interface": about 1,150 triangles sent at once.
- The pixel shader reads **one 1024 x 1024 texture used as an atlas**. Its content is **not fixed**: when another unit
  is selected the atlas is rebuilt to hold the sprites that selection needs.
- **Unit health bars are not part of that draw**: they are added with the particles, before bloom.
- The UI lays **a thin border over the viewport edges**, which hides sampling artefacts of the water near the edges.
- It says **nothing** about individual panels, the command card, the layout or how the minimap is drawn. The only
  minimap remark is that the map overview picture is the top-down view the minimap shows. So the article gives a
  technique (one atlas, one batch, UI last, frame hides edges), not a design.

## 2. Inventory: Staalfront's in-game interface today

All in physical pixels = logical x (settings scale 0.75 to 2.0) x window DPI. One face (Inter Medium subset, 14 px
default). Immediate mode (`sf_ui::Ui`): a `panel` both draws and blocks the pointer.

| Element | Where (file) | Styled by | Carries (must not be lost) |
|---|---|---|---|
| Top bar, 520 x 32 centred, narrowed beside the sidebar | `sf_game/src/hud.rs:34,61,336` | `ui.ron` panel/text; sizes are constants in `hud.rs:31-35` | fps, unit count, "N selected" or "inspecting", tick; the "Dots: on/off" button (`hud.rs:438`) |
| Strips under the top bar | `hud.rs:356-401` | `menu_look.ron` `replay.*` | replay line and verdict (13.2b), build line (what is being placed, allowed or not, 6.2), save/load notice (13.3a) |
| Sidebar column, right edge, 200 wide | `sidebar.rs` (model, actions), `sidebar_layout.rs:17` (`Layout`, `Hit`, `layout`), `sidebar_view.rs:149` | `assets/config/sidebar.ron`; rules `docs/rules/sidebar.md` | credits (warning colour when low or a build waits); power bar made/used and low state; Repair, Sell, Loop (lit states); four tabs (dim when empty, follow the selected factory); item grid 2 wide with wheel scroll: picture, price (warning when unaffordable), progress bar and percent, count badge, loop sign, waiting words (no credits, exit blocked, stopped, low power, needs X), ring on the chosen structure, empty-tab hint. Left click = build mode or queue, right = put away or cancel last |
| Build pictures | `sidebar_view.rs:400` | `build_picture: (color, label, order)` in `unit_defs.ron` (30 roles) | **a coloured tile with a short name; no image.** Order of items |
| Credits readout without sidebar | `money_view.rs:49` | `money_look.ron` | credits in the crowd scene |
| Production readout, left edge lines | `production_view.rs:232,282` | `production_look.ron` | selected factory, its queue, front item status. This is the only "selection panel" there is |
| Minimap, bottom right, 200 x 200 | `hud.rs:28-32,446`; `sf_ui/src/minimap.rs` (bake 256, fog, paint, `MinimapGeometry`, `fov_polygon`) | `ui.ron` `minimap_frame`, `fov_frame`; dot colours `hud.rs:72` and the CVD palette (`palette.rs`) | terrain, fog and shroud, own/seen dots and ghosts, the view polygon; click or drag moves the camera |
| Selection rings, health bars, drag box | `selection_view.rs:39-58,161,269` (world layer under the panels) | **constants in code** (own 90,255,120; enemy; neutral; bar 4 px) | who is selected or inspected, health (green above 60 %, then yellow, red), the drag rectangle |
| World bars and flags | `production_view.rs:53,117,183`, `construction_view.rs`, `repair_view.rs`, `storage_view.rs`, `cargo_view.rs`, `ore_view.rs`, `money_view.rs:82` | their `*_look.ron` | factory progress, rally flag and line, construction progress with pause strokes, repair, storage and cargo fill |
| Placement ghost and cell overlay | `placement_view.rs`, `build_mode.rs`, `cell_overlay.rs` | `placement` looks | allowed or refused cells, footprint |
| Cursor set, 24 pictures | `cursor.rs` (decision table), `sf_ui/src/cursor.rs`, `assets/ui/cursors/` | `cursors.ron`; `docs/rules/cursor.md` | what a click will do; one source of truth with the right-click |
| Strategic icons | `sf_render` icon pass (not `sf_ui`); `docs/rules/icons.md` | `assets/icons/*.png` 64 px signs | unit kind at far zoom, owner colour |
| Mission messages | `mission_notes.rs:149` (top centre panel) | `mission_look.ron` | trigger texts, oldest first, timed |
| Result banner and its buttons | `match_view.rs:88,132`, `menu_view::result_buttons` | `match_look.ron` | won/lost, game clock |
| Announcements | `announce.rs` | `announcements.md`, sound bank | **voice only**: unit ready, base under attack, low power. No text log |
| Pause menu | `menu.rs`, `menu_view.rs` | `menu_look.ron` | seven buttons; HUD built blind under it |
| Debug overlays | `debug_ui.rs` (egui, F1), `--debug-grid/fog/lod/ui`, `sound_browser.rs` | code | developer only; a separate egui pass |

**Absent today**: a selection panel (name, health number, weapon, squad list), unit portraits, tooltips, control
group markers on screen (groups exist on keys 1 to 9, `selection.rs:38`), an alert or event log, minimap pings,
an objectives list (only timed messages), a mission timer, chat, tab or tile hotkeys, any HUD sound, any HUD motion.

**Drawing.** `sf_ui/src/gpu.rs:318`: one pass after the scene, one vertex and one index buffer, **one draw per
texture batch** (`draw.rs:21`: `Atlas` = glyphs and skin as coverage; `Sprites` = the same atlas read as colour, for
cursors; `Minimap` = its own texture). A match frame is: world layer (1), panels (1), minimap picture (1), view
polygon, dots and anything after (1), cursor (1) = **about 5 UI draw calls**. *Counted from the code, not
measured.* Atlas 512 wide, 128 to 2048 high (`atlas.rs:16-20`). Only parts are pinned: cursors = 1 call
(`tests/gpu/cursor_screenshot.rs:179`), rings and bars = 1 call (`selection_screenshot.rs:369,477`); **no test
pins the whole HUD's count**.

**Hit testing.** `Ui::panel`/`block_rect` mark rectangles; the game asks `pointer_over_ui`, `press_consumed`,
`button_captured`, `wheel_consumed`, `filter_for_game` (`sf_ui/src/ui.rs:243-272`). The sidebar has a pure
`sidebar_layout::hit`. It keeps out of the 4 px edge-scroll band at every scale (`sidebar.md`, "The edge band").
With a menu open the HUD gets an input that sees nothing (`hud.rs:327`).

**Sizes.** No 21:9 rule: column and minimap hug the right edge, the top bar is centred. Covered at 1920 x 1080,
scale 1: column 200 x 864 + minimap 200 x 200 + bar 520 x 32 = 229,440 px = **11.1 %**. On the laptop (1536 x 864
logical): 186,240 px = **14.0 %**. The column takes the full height of the right edge.

**Pinned by.** `sidebar/tests.rs`, `sidebar_layout/tests.rs`, `sidebar_view/tests.rs`, `hud.rs` tests (3),
`selection_view/tests.rs`, `cursor/tests.rs`, `placement_view/tests.rs`, `rally/tests.rs`; `sf_ui/tests/minimap_*.rs`
(4), `ui_screenshot.rs`; GPU pixel checks without goldens: `tests/gpu/{sidebar,selection,cursor,placement,
production,money,power,match,build,repair,storage,silo}_screenshot.rs`; `tests/sidebar_cost.rs` (quad bound),
`harvest_minimap_cost.rs`, `logic/palette_cvd.rs`; `scripts/menus_e2e.py:256,274` clicks the first sidebar tile at
a fixed (1125, 163). **There is no golden image of any HUD frame.**

Side findings: the selection and health colours and the minimap/top-bar sizes are constants in Rust, not data
(PLAN §5.6 wants looks in RON); the top bar shows developer numbers to the player.

## 3. Design

### 3.1 Layout: a low deck in three blocks, nothing on the side edges

Proposal: **minimap block bottom left, selection panel beside it, build deck bottom right, two small clusters at
the top corners, the middle of the bottom edge and both side edges left open.** Why: (a) a column hides a whole
flank at every height; a deck hides only the nearest ground, where the camera can be nudged; (b) the leading
reference idea is "the field first, the controls low"; (c) the palette keeps the one-click picture grid, now 8
wide so 16 items show without scrolling (10 today); (d) the selection panel, absent today, needs a home next to
the minimap.

Grid: 12 columns inside the HUD frame, margin 8, gutter 8 (at 1920: column 151.3). Logical pixels, scale 1.0.

| Block | Columns | 1920 x 1080 (x, y, w x h) | 1536 x 864 compact |
|---|---|---|---|
| Minimap block: map 232 in a recess, 24 px strip on top (dots toggle, later ping) | 1-2 | 8, 816, 248 x 256 | 8, 632, 216 x 224 (map 200) |
| Control-group tabs, only groups that exist, 9 x (36 x 20) | 3-5 | 264, 884, up to 360 x 20 | 232, 706, up to 324 x 18 |
| Selection panel | 3-5 | 264, 912, 520 x 160 | 232, 728, 440 x 136 |
| open field | 6-8 | 528 px wide | 324 px wide |
| Build deck: left rail 76 (Repair, Sell, Loop), tab row 28, grid 8 x 2 tiles of 60 x 68 | 9-12 | 1312, 888, 600 x 184 | 996, 696, 532 x 160 (tiles 52 x 60) |
| Resources, top right: credits figure, power bar with made/used | 11-12 | 1624, 8, 288 x 36 | 1264, 8, 264 x 32 |
| Mission cluster, top left: clock, objectives lines, then timed messages below | 1-2 | 8, 8, 260 x 28 + 20 per line | 8, 8, 240 x 26 + 18 per line |
| Notice strip, top centre (build line, save notice, replay line, alerts) | 5-8 | centred, 480 x 26 per line, max 3 | centred, 420 x 24 |

- **Compact metrics** switch on below 900 logical pixels of height; pure function of (window, scale).
- **Coverage**: 1920 x 1080: 63,488 + 7,200 + 83,200 + 110,400 + 10,368 + 7,280 = 281,936 px = **13.6 %**
  (today 11.1 %). Laptop compact: 48,384 + 5,832 + 59,840 + 85,120 + 8,448 + 6,240 = 213,864 px = **16.1 %**
  (today 14.0 %). The 2 points buy the selection panel and group tabs that do not exist today.
  **Budget to pin: at most 14 % at 1920 x 1080 and 16.5 % at 1536 x 864, scale 1.0; no block on a side edge above
  the deck; the open middle at least 300 px.** With nothing selected the selection panel is not drawn (9.2 % and
  11.2 %, under today's).
- **21:9 and wider**: the HUD frame is the centred 16:9 area, so at 3440 x 1440 the blocks sit 440 px in from each
  edge and the eye travel stays that of a 16:9 screen; the field fills the window. A setting "HUD at screen edges"
  (decision H4). Edge scrolling stays at the window edge.
- **Edge band**: every block keeps the 8 px margin, never less than the 4 px band (existing rule, kept and re-pinned
  for the bottom and left edges too).
- **1536 x 864**: if that is the laptop's *physical* size at 100 %, the compact metrics apply as given. If it is
  1920 x 1080 at 125 % the same logical layout is drawn 1.25 times larger. Both are covered by the layout pins.
- Developer numbers (fps, units, tick) leave the player's HUD and go behind `--debug-ui`; "N selected" moves into
  the selection panel header; "inspecting" becomes the panel's enemy state.

### 3.2 Elements

Materials, type, accents, states and motion are those of `menu-plan.md` §3.5 to §3.8; only additions are listed.

- **Deck and panels**: canvas at alpha 240 (menus 235) with the stitched line; controls are steel plates; bars,
  picture wells and the minimap bed are the instrument recess. No full-width bar: the field shows between blocks.
  Each block has a 2 px dark seam and a 12 px soft outer shadow at 35 % black (the only scrim), so a block reads on
  snow, sand and fire without a band across the screen.
- **Build tile** (60 x 68): picture well 60 x 44, strip 24 with price left (Inter 12) and percent or waiting word
  right; count badge top right; loop sign top left; progress bar 5 px in the recess along the well's lower edge;
  hotkey letter bottom right of the well (Inter 12, 70 %). States as buttons, plus: *chosen* = accent ring 2 px and
  corner brackets; *unaffordable* = price in amber with a small hollow coin mark; *waiting* = amber bar with the
  existing pause strokes; *low power* = amber bar plus a bolt mark; *locked* stays hidden, as today's rule says.
- **Tabs**: four steel tabs with a pictogram and a word; selected = accent underline 3 px; empty = dim text, still
  opens. **Rail**: Repair, Sell, Loop as plates 60 x 40; a lit mode = pressed plate plus brackets.
- **Selection panel**, three forms. *One unit*: portrait well 96 x 72, name (display 16), health bar with number,
  two lines (weapon/range, state: moving, guarding, harvesting 60 %), cargo or storage bar where the unit has one.
  *Many*: a grid of small portraits 44 x 33 with a health pip each, grouped by kind with a count, max 2 rows of 9,
  then "+N"; click selects that kind, shift-click removes it. *Structure*: portrait, name, health, power made or
  used, and for a factory the **queue**: five wells 40 x 30, front one with progress and status word, right click
  cancels, plus the rally hint. *Inspected enemy*: the same with an "enemy" tag and no orders.
  This replaces the left-edge production readout (all its words move here).
- **Minimap block**: map in a recess, 2 px seam, view polygon off-white at 92 %; the strip holds the dots toggle
  (was in the top bar). Alerts ping here: an expanding square outline, 3 pulses of 400 ms, at the event's cell.
- **Resources**: credits as the figure role with a coin pictogram; counts up or down over 250 ms (display only).
  Power: a recess bar, fill = used against the larger of made and used, plus "made / used" in Inter 12; low power =
  amber fill, bolt mark and a hatch on the shortfall.
- **Mission cluster**: clock (figure role, 18), objective lines with a square that is empty, filled or struck;
  timed trigger messages appear under it for their time, so the centre of the screen stays free.
- **Alerts**: each announcement that is spoken also gets one line in the notice strip (text from the same event,
  `announcements.md`), 4 s, max 3 lines, with a kind mark; Space or double-click on the minimap goes to the last
  one (PLAN §2 already wants "go to last event").
- **Tooltips**: over a tile, tab, rail plate or queue well, after 350 ms: name, price, build time, power, what it
  needs, the hotkey; canvas panel above the deck, max 280 wide, never over the minimap.
- **Health bars and rings** stay in the world layer under the panels. They move to data (`selection_look.ron`) and
  to muted tones (own (120, 190, 110), enemy (200, 84, 70), neutral (214, 184, 96)); health is told by length, by
  three colour steps **and by shape**: a full bar has four segment gaps, under 60 % a mid notch mark, under 25 %
  the bar is hollow with a filled core. Colour is never the only sign.
- **Placement ghost, cursors, world bars**: unchanged in rule; only their colours join the theme table.
- **Pause**: the menu plan's column over the field **and** the deck, both dimmed 140.

**Pictures come from the game (owner's check).** Three feeds, all from Staalfront itself:
1. *Menu backdrop*: the live engine (`menu-plan.md` §3.2).
2. *Build pictures and portraits*: a tool step `sf_icon_gen --pictures` loads each role's own GLB (the file the
   game draws), renders it through `sf_render` offscreen (`Renderer::render_to_image`, as the GPU tests do) with a
   fixed three-quarter camera fitted to the model box, the neutral noon light, the team mask in a fixed muted
   neutral, on transparent; then a Rust post step in the spirit of the Rust painter (`docs/pipeline/
   rust_painter.md`: procedural only, no photo): 88 % saturation, a 1 px dark rim from the alpha edge, a soft
   ground shadow, down-filter to 120 x 88 and 192 x 144. Output `assets/ui/pictures/<role>.png` plus `pictures.ron`
   (role, file, hash of the GLB and the recipe), keyed by role id so `unit_defs.ron` is not touched.
   `sf_asset_check` fails when a hash is stale; the fix is one command. At run time the portrait's team-mask area
   is tinted with the muted player colour (alpha as mask, the 11.7c rule). Infantry uses the same route once 11.13
   models exist; until then a role without a model keeps today's coloured tile.
3. *Concept prompts*: every Gemini prompt takes a real screenshot of the game as its base (§3.3).

**Accents against team colour.** Faction accent (ochre or crimson) lives only on chrome: tab underline, chosen
ring, hover bar, the emblem in the deck's corner; at most 3 % of HUD pixels (pin it). The **team colour lives only
on things owned**: minimap dots, portrait masks, group tabs' pip. Chrome never takes the team colour, the field
never takes the accent; so a yellow seat on an ochre faction cannot be mistaken for a control. State colours
(amber waiting, green/amber/red health) are a third family and always carry a shape as well.

**Colour-blind safety.** Every state has a non-colour sign (notches, hollow bar, pause strokes, bolt, hatch,
brackets, coin). The CVD palette already swaps the dots (`palette.rs`, `logic/palette_cvd.rs`); extend that test
to the state colours: each pair at least 40 apart in lightness under the three simulated deficiencies; the crimson
accent swaps to blue-grey (menu decision 7).

**Readability over the field.** Text only on canvas or steel, never on the field; label contrast 7:1, body and
tile text 4.5:1 against the plate (same measure as the menus), checked on frames over grass, snow, sand and a fire.
**Units near the HUD**: (1) a camera centring (group double tap, minimap click, mission camera, "go to event")
centres on the *play rectangle* = window minus the deck's height, so the target never lands under the deck; (2)
the minimap's view polygon stays the true window; (3) world bars and rings are drawn under the panels (already
so), never over them; (4) a press that starts on a block never starts a drag box; a drag that started on the field
may end over a block; (5) no block within 8 px of an edge, so edge scroll works on all four sides.

**Motion** (menu clock, off with Reduce motion): tile hover 90 ms; press 60 ms; tab change slides the grid 12 px
in 120 ms; a finished item flashes its well once (off-white 40 %, 250 ms); the selection panel swaps content in
90 ms without moving its frame; alert lines slide in 16 px, fade out 300 ms; minimap ping as above. Nothing loops.
**Sound hooks**: `hud_tile_press`, `hud_tile_refuse` (dull knock), `hud_tab`, `hud_mode_on/off`, `hud_queue_cancel`,
`hud_alert`, plus the menu's hover tick at its 60 ms limit; announcements stay the voice. Generated with
`tools/sf_sound_gen` (the tool exists; what it can make was not checked) or CC0 with a row in `assets/LICENSES.md`.

**Keyboard hints.** Each tile shows its key in the well corner; group tabs show their digit; tooltips name the key.
Which keys (for example Q W E R for the four tabs and a letter per role from data) is the owner's key map
(decision H7); the hint slot exists either way.

**One atlas, few draws.** Today about 5 UI draws per match frame (counted, not measured), 2 textures. Target:
**1 draw for the whole HUD, cursor and world layer included; hard pin at most 2**. Steps: (a) atlas 1024 x 1024
from the start (glyphs of two faces, four materials, 30 to 40 pictures at 120 x 88 = 0.42 Mpx, portraits, cursors,
the minimap image 256 x 256); (b) a per-vertex mode (coverage or colour) instead of a second bind group, so `Atlas`
and `Sprites` stop breaking the batch; (c) the minimap image and its fog repaint written into an atlas rectangle
(sub-rectangle upload on change); (d) the world layer and the panels issued as one range. Unlike the article we do
not rebuild the atlas on selection: everything fits at once. Debug egui stays its own pass and is not counted.

### 3.3 Gemini prompts (references only, outside the repo; each WITH an attached screenshot of the real game)

Shots come from the game itself (`sf_game --match <map> --shots DIR --shots-tick N` with `--zoom`, `--light`,
`--resolution`). **No flag hides today's HUD** (checked in `args.rs`: none), so until 11.17i adds `--no-hud` every
prompt carries the removal sentence. Common head H and tail T:

H: "Use the attached in-game screenshot as the battlefield. Keep its units, terrain, lighting and camera exactly
unchanged. Remove the placeholder interface visible in it (right column, top strip, corner map) and draw only the
new interface over it."
T: "Original design; no logos, text, icons, layout or insignia from any existing game, film or real army; no
national symbols; labels in plain English; muted, gritty, nothing glossy, no glow, no holograms, no neon; 16:9,
1920x1080, sharp UI edges."

1. **Full HUD.** H + "Interface of a real-time strategy game, low and restrained so the field stays open: bottom
   left a square survey-style minimap set in a dark recess of a painted steel frame; next to it an olive canvas
   selection panel with a unit portrait, name, health bar with notches and two lines of small text; bottom right a
   build deck of worn field-drab steel: four tabs on top (STRUCTURES, INFANTRY, VEHICLES, VESSELS), a small rail of
   three plates at its left (REPAIR, SELL, LOOP) and a grid of two rows of eight picture tiles, each a small
   rendered picture of a vehicle or building from this same game with a price under it; one tile shows a progress
   bar, one is ringed in dull ochre. Top right a small plate with a credits number and a power bar; top left a
   clock and two objective lines. The middle of the bottom edge and both side edges are empty. Thin dark seams,
   chipped paint, off-white condensed uppercase labels." + T.
   *Screenshot: mid zoom, noon or overcast, a base with 4-6 structures and a dozen vehicles, action in the centre,
   nothing important in the bottom fifth.*
2. **Build deck close-up with palette and queue.** H + "Crop to the lower right quarter. Show the build deck large:
   the tab row with VEHICLES selected (ochre underline), the rail of three plates with LOOP lit (pressed plate with
   off-white corner brackets), a grid of picture tiles in six states with small captions: idle, hovered (ochre bar
   at the left), chosen (ochre ring and brackets), building (bar at 60 %), waiting for credits (amber bar with two
   pause strokes, price in amber), low power (amber bar with a bolt mark). Above the deck a tooltip on olive
   canvas: name, price, build time, power, hotkey. Each tile has a small key letter in its corner. The tile
   pictures are small renders of the vehicles seen in the screenshot." + T.
   *Screenshot: close zoom on the player's own vehicle factory with two vehicles leaving, any light.*
3. **Selection panel, tank squad.** H + "Crop to the lower left half. Beside the minimap, an olive canvas panel for
   a mixed group of eleven vehicles: two rows of small rendered portraits of the vehicles in the screenshot,
   grouped by type with a count on each group and a thin notched health pip under each portrait, one portrait at
   low health shown hollow; a header line '11 SELECTED'; above the panel three small numbered group tabs, tab 2
   lit. In the field the same vehicles carry thin muted green ground rings and small health bars." + T.
   *Screenshot: mid-close zoom, 8-12 tanks of two types in open ground, daylight.*
4. **Selection panel, structure.** H + "Crop to the lower left half. The panel shows one selected factory: a larger
   rendered portrait of the building in the screenshot, its name in condensed uppercase, a notched health bar with
   a number, a line 'POWER -40', and a production queue of five small picture wells, the first with a progress bar
   and the words 'exit blocked' in amber, the fourth with a small loop mark; a hint line 'Right-click the ground to
   set the rally point'. In the field the factory has a box outline and a flag on a pole with a thin line to it."
   + T. *Screenshot: close zoom on a factory with free ground in front, daylight.*
5. **Minimap frame and top clusters.** H + "Show two details at full size. Bottom left: the minimap as a printed
   survey map of this terrain in muted olive, tan and grey-teal, unexplored land dark, a thin off-white outline of
   the current view, small square dots in two muted team colours, one expanding square ping, set in a dark recess
   with a steel frame and a narrow strip of two small buttons on top. Top right: a small steel plate with a coin
   mark and '4 250', and under it a recessed power bar three-quarters full with '120 / 90'. Top left: a clock
   '12:40' and three objective lines with square check marks, one struck through." + T.
   *Screenshot: far zoom, much of the map visible, clear light, both sides' units in view.*
6. **Pause over gameplay.** H + "The game is paused: darken the field and the whole interface by half. In the
   centre a narrow column: the word PAUSED in condensed uppercase off-white, then seven painted-steel plate buttons
   with chipped edges and one clipped corner: RESUME, QUICK SAVE, LOAD GAME, RESTART, OPTIONS, MAIN MENU, QUIT;
   RESUME has keyboard focus (off-white corner brackets and an ochre bar at its left). The low deck and minimap are
   visible but dimmed with the rest." + T.
   *Screenshot: mid zoom in the middle of a fight, smoke and tracers, so the dim is tried on a busy frame.*
7. **Faction accent A, ochre.** Prompt 1 + "Accent colour dull ochre only on the selected tab underline, the chosen
   ring and a small sun-disc-in-a-broken-ring emblem at the deck's corner; everything else field drab and canvas."
   *Screenshot: a Meridian base, warm late light.*
8. **Faction accent B, crimson.** Prompt 1 + "Accent colour muted crimson only on the selected tab underline, the
   chosen ring and a small three-chevrons-in-a-hexagon emblem at the deck's corner; steel slightly colder and
   greyer." *Screenshot: a Veyran base (after 11.12m; before that their vehicles on a road), cold overcast or blue
   hour.*

**Front-end menu prompts rewritten** (replace `menu-plan.md` §4). Head M: "Use the attached in-game screenshot as
the backdrop scene. Keep its models, terrain, light and camera unchanged; remove any interface visible in it; you
may darken it and add film grain and a soft vignette." Tail T as above.

- M1 **Main menu.** M + "Darken only the left third with a gradient. There: the title STAALFRONT in bold condensed
  uppercase off-white with a small ochre emblem, six wide painted-steel plate buttons with one clipped corner
  (CAMPAIGN, SKIRMISH, LOAD GAME, OPTIONS, CREDITS, QUIT), the second hovered (ochre bar at its left, lighter
  plate), a thin status line bottom left. The right two thirds stay untouched." + T. *Shot: closest zoom, `--light
  dusk`, parked vehicles and a structure right of centre, dark ground on the left.*
- M2 **Material sheet.** No backdrop; attach **two crops of the game** (a painted tank side, a roof or canvas
  surface): "Derive the UI materials from the surfaces in the attached crops." + the sheet text of the old prompt
  2, plus the instrument recess and one build tile in six states. + T.
- M3 **Skirmish setup.** M + "Darken the whole scene by 60 %." + the old prompt 3 from "Left rail" on, with "the
  map preview is the second attached image". + T. *Shots: a mid-zoom dusk shot as backdrop; a far-zoom top view of
  the same map as the preview.*
- M4 **Options.** M + "Darken strongly and keep it still." + the old prompt 4 from "four steel-plate tabs" on. + T.
  *Shot: any calm close shot with low contrast.*
- M5 **Campaign map table.** "Use the attached in-game screenshot as a survey photograph lying on the table, not as
  the backdrop." + the old prompt 5. + T. *Shot: far-zoom top view of a mission map.*
- M6 **Pause.** HUD prompt 6.
- M7 **Faction A main menu.** M1 + "ochre accent, sun-disc-in-a-broken-ring emblem, warm lamp tone". *Shot:
  Meridian vehicles and workshop props, warm dusk, closest zoom.*
- M8 **Faction B main menu.** M1 + "muted crimson accent, three-chevrons-in-a-hexagon emblem, colder steel".
  *Shot: Veyran vehicles in a column on a road, blue hour, closest zoom.*

## 4. Build plan (builders Opus medium for first build and fix round; plans and sweeps Fable low; base `join/look-v2`)

Letters continue `menu-plan.md` (11.17a to f are the menus; g to k are the HUD).

### 4.1 Changed package

**`wp/11.17a-ui-skin`** (was menu-skin; 13 h). Delivers the theme for menus and HUD: the four materials generated
into the atlas (nine-slice border 12), the atlas at 1024 wide, button and tile state recipes, the display face with
letter spacing, the gradient scrim and soft block shadow, the state-colour table with its non-colour marks, all in
a new `assets/config/ui_theme.ron` (`sf_data::ui_theme`) that `menu_look.ron`, `sidebar.ron`, `ui.ron` and the
view looks refer to by name. Menus **and** the existing HUD (column, top bar, minimap frame) are restyled
**without moving anything**, so no layout test and no e2e coordinate changes. Selection and health colours move
from constants to `selection_look.ron`. Extra proof beside the menu plan's: sidebar pixel tests read their colours
from the theme; CVD test over the state colours; accent share of HUD pixels at most 3 %; no colour constant left
in `hud.rs` and `selection_view.rs`. Mutations: a state without its mark; the accent used as a fill.

### 4.2 New packages

**`wp/11.17g-ui-one-draw`** (7 h). `sf_ui` only: a per-vertex mode replaces the `Sprites` bind group; the minimap
image lives in an atlas rectangle with sub-rectangle upload on fog or paint change; world layer and panels drawn
as one range; `UiRenderer::draw_calls` pinned for a full match frame. Files: `sf_ui/src/{draw,gpu,minimap,atlas,
cursor}.rs`, `assets/shaders/ui.wgsl`, `hud.rs` (minimap attach). Proof: a full HUD frame with cursor and a
selection = 1 draw (hard pin at most 2); pictures equal before and after on the software adapter for the sidebar,
cursor and minimap tests; the `minimap_textures_created` rule restated; the atlas does not grow during a match
frame after warm-up. Mutations: the cursor back on its own bind group (count rises); a fog change uploads the
whole atlas (an upload-size pin fails).

**`wp/11.17h-hud-pictures`** (10 h). `sf_icon_gen --pictures`: offscreen render of each priced role's own GLB,
the post step, `assets/ui/pictures/*.png` and `pictures.ron`; loader into the atlas; the tile (and later the
portrait) draws the picture, the coloured tile stays as fallback; run-time team tint by mask. Files:
`tools/sf_icon_gen/`, new `crates/sf_data/src/pictures.rs`, `sidebar_view.rs` (`draw_tile`), `sf_asset_check`,
`docs/rules/sidebar.md`, new `docs/pipeline/hud_pictures.md`. No `unit_defs.ron` and no `sf_model_gen` edit.
Proof: every priced role with a GLB has a picture and a fresh hash; the picture's alpha box is centred and fills
70 to 92 % of the well; mean saturation under a cap; a stale hash fails the check; no two roles share a picture
(the decoy may, by an explicit entry, as with the icons); with a picture the short label is not drawn over it.
Mutations: the wrong role's file; a stale hash accepted. *Not verified*: whether software adapters give
byte-stable pictures; fallback is "check the hash of the inputs, do not byte-compare PNGs".

**`wp/11.17i-hud-deck`** (14 h; a hard WP, so mark it [xhigh] in PLAN.md). The layout of §3.1: new pure
`crates/sf_game/src/hud_layout.rs` (blocks from window, scale, look; compact metrics; the 16:9 HUD frame; the play
rectangle) and `assets/config/hud.ron`; the column's parts move into the deck and the top-right plate
(`sidebar_layout.rs` becomes the deck's inner layout; `Hit` unchanged in meaning); top bar removed, debug numbers
behind `--debug-ui`; notice strip and mission cluster; dots toggle on the minimap strip; camera centring on the
play rectangle; `--no-hud` for shots; `docs/rules/sidebar.md` rewritten as `hud.md`. Files: `hud.rs`,
`hud_layout.rs`, `sidebar_layout.rs`, `sidebar_view.rs`, `mission_notes.rs`, `match_view.rs`, `money_view.rs`,
small hooks in `runner.rs` (centring, flag), `args.rs`, `scripts/menus_e2e.py` (tile position from the layout
rule), the GPU sidebar tests' rectangles. Proof:
- **hit-test table**: for 1920 x 1080, 1536 x 864, 3440 x 1440 and 800 x 600 at scales 0.75, 1, 1.25 and 2: the
  centre and four corners of every block and control give the expected `Hit`, a point 1 px outside gives none; the
  open middle and the 4 px band on all four edges are never the UI's;
- **layout pins** at the three resolutions: the exact rectangles of §3.1, no two blocks overlap, everything inside
  the HUD frame, coverage under the budget, open middle at least 300 px, text at least 12 physical px;
- every field of today's `SidebarModel` still reaches the screen (table test: credits, power, tools, tabs, each
  item's price, progress, count, waiting word, loop sign, chosen ring, empty hint);
- **one golden**: the frozen frame of match m1 at a fixed tick, 1920 x 1080, software adapter, compared with a
  tolerance; committed pictures at the three resolutions in `docs/screenshots/wp11.17i/`;
- **e2e**: `menus_e2e.py` gains a HUD scenario: click a tab, queue a unit from a tile, right-click cancel, click
  the minimap (camera moves), press in the open middle (a selection starts), press on the deck (none starts), each
  with and without the pause menu;
- the `sidebar_cost.rs` quad bound restated.
Mutations: a block reaches into the edge band; compact metrics never switch on; centring ignores the play
rectangle; the tile hit grid is off by one column.

**`wp/11.17j-hud-selection-panel`** (12 h). The three forms and the enemy form, group tabs, the queue wells with
cancel, tooltips; the left-edge production readout is removed (its words move). Files: new `selection_panel.rs`
(pure model from snapshot and selection) and `selection_panel_view.rs`, `production_view.rs`, `hud.rs`, `hud.ron`.
Proof: model table (one unit, many of mixed kinds, a factory in each `FactoryStatus`, an enemy, nothing); a click
on a kind selects that kind, shift removes it; a queue-well right click sends the same `CancelUnit` the tile
sends today; the free harvester cannot be cancelled; tooltip numbers equal the simulation's price and time
tables; the panel never shows data of an unseen enemy (the WP8.4 rule). Mutations: an enemy panel offers a
cancel; the panel shows a unit that left the selection.

**`wp/11.17k-hud-alerts-motion-sound`** (8 h). Alert lines from the announcement events, minimap pings, "go to
last event", HUD motion and sounds on the menu clock, key hints and (if H7 says yes) tab and tile keys in
`input.ron`. Files: `announce.rs` (a text hook only), new `hud_alerts.rs` and `hud_motion.rs`,
`sf_ui/src/minimap.rs` (ping), `assets/audio/ui/*`, `assets/LICENSES.md`, `input.ron`. Proof: one line per spoken
event and none without; ping position = the event's cell; curve values at start, half and end; Reduce motion
gives the end state at t = 0; a key hint shown = the key bound. Mutations: an alert for an enemy's event; the
ping at the camera focus.

### 4.3 Order, lanes, gate

```
a ui-skin -+- b menu-backdrop -- c menu-flow -- d menu-motion-sound -- e pause-loading -- 10.5b-1 -- f faction-backdrops
           +- g ui-one-draw --+
           +- h hud-pictures -+- i hud-deck -- LOOK GATE -- j selection-panel -- k alerts-motion-sound
```
- a first (everything reads its theme). g and h are independent of each other and of b; i needs a, g and h; e
  (pause) comes after i; d and k share the motion and sound code: the second reuses the first's module.
- Recommended sequence on one builder slot: **a, h, g, i, [gate], b, c, j, d, k, e, 10.5b-1, f**. The HUD is on
  screen every minute of play and the owner's correction was about it. Total new HUD hours 51 (+3 on a).
- **Beside the engine and structures lanes**: a, g (`sf_ui` and its shader only), h (`tools/sf_icon_gen`, not
  `sf_model_gen`; it reads the structures lane's GLBs, so pictures are regenerated after each structures merge:
  one command, the asset check says when) and j touch neither lane. i and k touch `runner.rs` (hot): small hooks,
  merge the join before review. `hud.rs` and `sidebar_view.rs` are touched by a, h, i and j in turn, so the HUD
  packages run **one after another**, never two at once; the HUD takes one of the two builder slots.
- **Look gate** (after i, with h's pictures in): frozen frames of m1 at 1920 x 1080, 1536 x 864 and 3440 x 1440,
  over grass, snow and a fight, both accents, next to the chosen Gemini concept; the owner decides deck size, tile
  size, alpha and accent strength. j and k start after it; b and c go on meanwhile (project rule "build on without
  asking").
- Per PR: Fable-low sweep before the first review, reviewer Opus medium, pictures in `docs/screenshots/wp11.17x/`,
  the rules doc in the same PR, words only in RON (B8).

## 5. Owner decisions (with my recommendation)

- H1 **Layout**: low deck in three blocks (minimap left, selection beside it, build deck right), no column?
  Recommend yes; the alternative is to keep the right column and only reskin it (about 14 h cheaper, less like the
  leading reference).
- H2 **Coverage budget** 14 % at 1080p and 16.5 % on the laptop (today 11.1 % and 14.0 %)? Recommend yes; the
  extra is the selection panel, drawn only when something is selected.
- H3 **Pictures**: rendered by a tool from the game's own models and committed (stale ones fail the asset check),
  or rendered at game start? Recommend the tool: no engine change, pictures can be reviewed; start-time rendering
  later if the refresh burdens the structures lane.
- H4 **21:9**: HUD inside the centred 16:9 frame, with a setting to push it to the screen edges? Recommend yes.
- H5 **Developer numbers** (fps, units, tick) off the player's HUD, behind `--debug-ui`? Recommend yes.
- H6 **Order**: HUD first (a, h, g, i), then the menu backdrop and flow? Recommend yes.
- H7 **Keys** for tabs and tiles now, or hints only? Recommend: the hint slot in i, the keys in k after you pick
  the letters.
- H8 **Health and selection colours** muted, with shape marks, moved to data? Recommend yes (it re-tunes the
  `selection_screenshot` pixel checks; no sim change).
- H9 **Golden**: one golden of the frozen HUD frame at 1080p plus pixel checks elsewhere? Recommend yes.

## 6. Not verified

- The article through a summarising fetch: wording may not be exact; I did not see its HUD picture itself.
- UI draw calls today (about 5) are counted from `gpu.rs` and `hud.rs`, not measured.
- Whether an offscreen `Renderer` in a tool can draw one model on a transparent background as is; whether software
  adapters give byte-stable pictures; how many priced roles have a GLB in the join (30 roles have a
  `build_picture`).
- Whether the Inter subset has tabular figures; whether `sf_sound_gen` can make UI clicks; the display-face licence
  (menu plan).
- What 1536 x 864 is on the owner's laptop (logical at 125 % or physical); both are in the pins.
- Item counts per tab (whether 16 visible tiles end scrolling in every tab); the wheel scroll stays.
- Objectives: I saw timed messages only (`mission_notes.rs`); an objectives list needs a source in the mission
  data (`mission.md` not read in full). Chat and mission timers have no source in the game today.
- Coverage numbers are sums of rectangles at scale 1.0; they grow with the UI scale setting.
- WP numbers 11.17g to k: free in the remote branches I listed (only 11.16 branches matched); PLAN.md not searched
  for every letter.

## Correction by the orchestrator (owner, 18-12-2026): menu and HUD sounds
The owner points out the repo already has sound tools: `tools/sf_sound_gen` (own Rust generator, with tests), `tools/sf_music_gen`, `tools/sf_voice_gen`, the bank `assets/audio/bank.ron`, `crates/sf_audio`, `crates/sf_game/src/{fx_sound,sound_browser}.rs`, `docs/rules/audio.md`. Packages 11.17d and 11.17k therefore generate their UI sounds (hover, press, back, error, tab, confirm, alert, ambience loop) with `sf_sound_gen` and register them in the bank; no downloaded CC0 files. This replaces the "CC0 menu sounds" decision in menu-plan.md.
