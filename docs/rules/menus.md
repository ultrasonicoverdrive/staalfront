# Menus and settings

Work package **WP11.5a** (PLAN.md phase 11): the start menu, the pause menu with restart, and a settings screen for keys,
graphics and accessibility. The sound settings are **WP11.5b** (decision of the orchestrator, 03-11-2026: the sound is
built later, in agreement with the audio work; built 11-11-2026, see "Sound" below). Presentation only:
**no `sf_sim` code changed**, no pin moved, nothing in the menus is a command (pausing is not one, see below).
Code: `crates/sf_game/src/{menu.rs, menu_view.rs, menu_look.rs, settings.rs, palette.rs}` (new) with small hooks in
`runner.rs`, `hud.rs`, `args.rs`, `lib.rs`, `sim_thread.rs`; `sf_engine` (bindings and frame cap can be set while the
game runs), `sf_ui` (`Ui::set_input`, `Ui::block_rect`) and `sf_render` (`Style::with_palette`, `Instancer::set_palette`,
`Renderer::set_present`). Data: `assets/config/menu_look.ron`, `assets/config/palette_colour_blind.ron`. Pictures:
`docs/screenshots/wp11.5a/`. Rules in our own words (clean-room, B5); no Red Alert material or look (B11).

**Look** (WP11.17a, since WP11.17n in the dark steel of the HUD; `docs/rules/ui_theme.md`): panels and buttons are plates of the
theme with a mark per state, labels upper case and spaced, headings upper case, the colours of `menu_look.ron` those of the theme
(`the_menu_colours_are_the_theme_s`). What is chosen is gold; the button that goes on (Start) is the light primary plate and
Back a plain one; every row of a list has a band behind it. No screen has a style of its own.

## What the player gets

* **The start menu** when `sf_game` starts with no flag that names what to run: **Campaign** (WP12.8-6, "The campaign" below), **Match** (the M1 match,
  `assets/matches/m1.ron`, a static opponent), **Match against the computer** (WP9.4c; since WP15.1b-2 it opens the setup screen, "The map choice" below), **Computer level: Normal**
  (a button that cycles Easy, Normal, Hard), **Sandbox**, **Load game** (the list of saved games, WP13.3b-1), **Watch last game** (WP13.2c: plays `saves/last_match.sfsg`, greyed out without the file), **Settings**, **Quit** (nine buttons). Behind it stands the
  backdrop ("The backdrop" below).
* **The pause menu** on **Esc** in the sandbox or the match: **Resume**, **Quick save**, **Load game** (the list of saved games; WP13.3b-1 replaced
  WP13.3a's "Load latest save", F9 keeps that quick action), **Restart**, **Settings**, **Main menu**, **Quit** (seven buttons). The simulation takes no tick while it is open.
* **After the match is decided** (the Victory, Defeat or Draw banner of `match.md`) two buttons stand under the banner,
  **Restart** and **Main menu**; Esc still opens the pause menu as well. The game keeps running behind the banner. A mission of the
  campaign has a result screen instead ("The campaign").
* **HUD position** (WP11.17i part two): a row of the Accessibility page, "Centred" or "Screen edges", saved as `hud_edges` (default off; a file without it loads off).
  On a window wider than 16:9 the HUD stands in the centred 16:9 frame or at the window's edges (`docs/rules/hud.md`).
* **Reduce motion** (WP11.17m-3): the last row of the Accessibility page, "Off" or "On", saved as `reduce_motion` (default off; a file without it loads off, `reduce_motion_is_saved_and_an_old_file_loads_with_it_off`).
  It does two things: the beam of the radar map does not turn and everything in the HUD that moves is at its end at once (`docs/rules/hud.md`, "Motion"); and the water stands still (WP11.19a, `reduce_motion_holds_the_water`).
* **The settings screen** with four tabs: **Keys**, **Graphics**, **Accessibility** and **Sound** (the volumes and the original
  Red Alert audio switch, WP11.5b). It opens from either menu and **Back** (or Esc) returns to the one it came from.
  Every change is applied at once and written to the user's settings file.

All words, sizes and colours are `menu_look.ron` (`sf_game::menu_look`, checked when it parses and pinned by
`the_shipped_look_is_pinned`; `a_look_that_cannot_work_is_refused` tries fifteen broken variants).

## The backdrop

Work package **WP11.17d**. Behind the start menu of the plain `sf_game` stands a staged scene, not a match: a Meridian base
by the river of the map `m2` in late dusk (the staged light `menu_dusk`, listed under `staged` in `light_look.ron`: only the backdrop uses it), close on the vehicle factory with vehicles parked
before it, soldiers, sandbags, tank traps, walls, fences, lit lamps and smoking chimneys. Presentation only; no
`sf_sim` change.

* **Data.** `assets/config/menu_backdrop.ron` names the scene file, the light preset, the tick it is held at, the camera
  (focus, zoom, drift) and the menu's place and shade. The scene is `assets/menu/backdrop_scene.ron` (a match file, outside
  `matches/`: it is no match to play) with the props `assets/maps/m2/props_menu.ron`. The data file is compiled in and
  checked when it parses (`the_shipped_backdrop_is_pinned`, `a_backdrop_that_cannot_work_is_refused`); the two files of the
  scene are read from disk. If they cannot be, the reason goes to stderr and the menu lies over the sandbox as before.
* **Held.** Its sim only steps when told to: it runs to the hold tick and stands. Effects run on the frame clock, so smoke
  goes on; idle smoke, lamps and fires, which are a function of the match clock, get the time the backdrop has stood
  added (`set_held_seconds`, not with "Reduce motion"). Water, foliage and unit animations stand still.
* **Cost** (WP11.17d, measured on the first staging of the scene, before the closer camera and darker light; dev profile, the builder's laptop with other builds running, two runs each): the menu's first frame
  came at 3.9 and 4.1 s with the backdrop and at 6.1 and 7.7 s with the sandbox behind it; the scene behind the menu at
  7.8 and 7.9 s against 10.7 and 12.1 s. Frames settle at the 60 fps cap in both (16.66 ms), so no per-frame cost was
  measured; the laptop benchmarks are not run.
* **No HUD** behind the start menu and the screens opened from it, and no bars or marks in the world. The pause menu is as it
  was.
* **The menu** stands at the left, over a light blue dim and a darker fade from the left edge. The screens opened from it keep
  their place in the middle and the usual dim.
* **The drift** is a slow pan to and fro. It is off on a software adapter, in `--shots` pictures (where the clock of smoke and lamps stands
  too) and with "Reduce motion".
* **Nothing is inherited.** Whatever the menu starts (match, campaign, sandbox, load, replay) builds a new scene from the
  options of the session, with its own light. **Main menu** brings the backdrop back. A run named by a flag, `--map` or
  `--models` has no backdrop. The test `a_game_from_the_menu_inherits_nothing_from_the_backdrop_and_main_menu_brings_it_back`
  covers a match and the sandbox (options, HUD, light, held clock); campaign, load and replay have no test of this.

**Known gaps.** The camera has a fixed direction and looks down, so there is no horizon or sky. The drift has no turn. One
scene for every player: none per faction. A match or sandbox chosen from the start menu is now always built when chosen
(before, the one the program started with stood ready).
The clutter is what the game has as props and building models; there is no wreck and no loose crate prop.

**Landmarks.** The development landmarks (`world_markers`: a grid of coloured pillars every 16 m and a few blocks, drawn
in a world without fog) are not shown in a session that opens on the start menu (`Options::landmarks`), so the menu's
**Sandbox** shows none. A run that names its scene keeps them.

## When the start menu shows

Only for the plain `sf_game`. Every existing flag keeps its old behaviour and **skips the menu**, so scripts, the CI smoke test
(`sf_game --shots dir`) and the benchmarks do not change: `--sandbox`, `--match [FILE]`, `--crowd`, `--fight`, `--harvest`,
`--build`, `--build-at`, `--units`, `--bench`, `--shots`, `--exit-after`, and the engine demo `sf_demo` never has one.
(`the_start_menu_is_for_the_plain_game_and_every_flag_that_names_a_run_skips_it`.) Window flags (`--windowed`, `--present`,
`--ra-audio`, `--debug-ui`, ...) are not about what to run and leave the menu in place.

For screenshots and checks: `--menu start|pause|saves|skirmish|campaign|keys|graphics|accessibility|sound` opens that menu. `start` opens at the start
(also with `--exit-after`); the others open over the scene **once the sim has reached `--shots-tick`** (so the picture shows
the game at a tick) and hold it there. In a scene without menus (`--crowd`, a benchmark, the demo) the flag does nothing and
**Esc still ends the program**, as it always did.

## While the ground is made

The graphics driver takes seconds over the three pipelines of the ground (dry land, shores and bridges, moving water; `docs/rules/terrain.md`), so the start does not wait for them (WP11.11v, `runner/ground_start.rs`).

* **The window comes first** (`runner/boot.rs`). Reading the map and the models, opening the sound and compiling the UI's shader take seconds, so each has a thread of its own from the start of the
  program (the UI from the moment there is a graphics device). When the scene and the UI are there the runner takes the window over (`Boot`, `Parts`); the sound is taken when it comes, at the latest
  before the scene is drawn, with what the player chose meanwhile (`Runner::take_sound`). A map, match file or model that cannot be read is told as before, on stderr with exit code 1; the window
  has then been open for a moment. What the options, the settings file, `--load` and `--replay` say is still checked before there is a window.
* The window shows one dark colour as soon as there is a graphics device (`MenuLook::dimmed_fill`: the `loading.fill` of `menu_look.ron` through the menu's `dim`), then the menu
  on that same colour. The menu works. The rest of the renderer's set-up is done one step after each frame (`Step`), so a frame there can take as long as its step. The two
  long ones only take over what a thread made: the ground (`sf_render::GroundJob`: meshes, textures, tufts, the map of the water) and the mip chains of the models (`ModelMips`).
  The pictures of the decals and of the relief of the craters are read on the thread of the scene and go to the graphics card in the step `Marks`. Their pipeline is made once per sample count on a thread of
  its own, beside those of the ground (WP11.12t), and the ground is not drawn before it is there.
* The models go up in the step `Models`, a part each frame (`MODEL_UPLOAD_PER_FRAME`, 12 ms; a mesh that takes longer is finished), and none of them is drawn before all are there. The build pictures of the HUD
  are read in the step `Pictures`. A new scene after the start is done still uploads its models in one frame.
* The scene behind the menu appears when all of it can be drawn. Until then the HUD's panels are not drawn.
* A game that is started, loaded or watched before that stands ready but its sim is not started: the **loading screen** (`Screen::Loading`) waits for the ground. **Back** or Esc gives it up and
  opens the start menu. When the ground is there the screen closes and the game runs from its first tick (or the tick it was saved at).
* If a pipeline fails, or is not done after ten minutes, the reason goes to stderr, the menu says "The ground cannot be drawn", no game starts and the program's exit code is not 0. Closing the window
  never waits for the driver.
* Only a start with the start menu goes this way. `--match`, `--sandbox`, `--shots`, `--bench`, `--gpu-times` and the demo do all of it and wait for all three pipelines before the first frame, so pictures and
  measurements are what they were. `--loading-screen` gives a start without a menu the loading screen too (not with `--shots`, `--bench` or `--gpu-times`).
* `SF_GPU_TRACE=1` prints `sf_render start: <what> at <ms> ms` for the first frame, the menu, the ground, the scene behind the menu and the match.

**The loading screen** has a bar under its title with one part for each step of the set-up (`Step`, eleven): light when the step is done, so it is no estimate of the time (most of
the time goes into the ground and into the last part, its pipelines). A new scene sends the set-up back to the ground, and the bar with it. A small mark goes to and fro over the part that is being made, on the
clock of the frames, never the sim's; with "Reduce motion" it stands still in the middle. The line "Preparing the ground" stands in the middle between the bar and Back. Sizes, time and
paint are `loading.bar` in `menu_look.ron`. A step that is done in a frame of its own holds the mark for as long as that frame takes.

**What is waited for without a limit.** The ten minutes hold for the pipelines of the ground alone, also where the main thread waits for one (another map or another sample count once a ground was there,
`Renderer::make_ground_pipelines`; it does not wait for one that is there already, `the_same_sample_count_waits_for_no_pipeline`). Everything else the start waits for has no time limit:

| Waited for | Where | Why it ends |
|---|---|---|
| the graphics device | main thread, before the first colour (`Gpu`, `Renderer::for_window`) | one answer of the driver; one that never answers holds the window, as it did before WP11.11v |
| the scene and the UI | looked at every 5 ms (`Boot::look`), never waited for: the window keeps its colour and can be closed | they read files, compute and compile one shader, and wait for no other thread but their own helpers |
| the sound | main thread, in the step `Scene` (`take_sound(true)`), if it is not there by then | it reads files and opens the device; a sound device that hangs holds the window there, as it did before WP11.11v |
| the ground and the mip chains | behind the menu looked at after every frame; the ground's thread waits for that of the mip chains. A start without a menu waits for both on the main thread (`start_step` with `wait`) | they read files, compute and fill textures; neither waits for the main thread or for a pipeline |
| the threads of a scene that was left | looked at after every frame (`Start::ground_may_start`) | the same two threads |
| the sim of the scene that is left | main thread, when another scene is begun | it ends after the tick it is at |

No thread waits for the main thread, so they cannot hold one another. A thread that panics ends the wait: its panic is the panic of the game (`boot::joined`), and that of a pipeline an error text.

**Threads.** However many maps are chosen while the ground is made, one pair of threads (ground and mip chains) is at work: the pair of the last choice starts when that of the first is done
(`Start::ground_may_start`), and what the first one made is dropped. So there is never more than one ground in the making, beside the one that is drawn.

Tests: `runner/ground_start_tests.rs`, `runner/boot.rs`, `gpu::ground_start_gpu` (sf_render), `gpu::menu_screenshot::the_window_keeps_its_colour_when_the_menu_comes_before_the_scene`,
`menu_view::tests::the_loading_bar_shows_the_steps_that_are_done`. `Boot`, `Runner::open`, `start_step`, `go_on_starting`, `ground_job` and `render` need a window and are reached by no `cargo test`; the smoke job of CI
runs them (`ci.yml`, "Start smoke test"): `--menu start` and `--match --loading-screen` must show the menu first and then the scene, with models, terrain and draw calls in it, and end with exit code 0; the match must also have run more than one tick; and a map that cannot be read must end with 1. A line that
is missing prints the whole output of that run.

## Fullscreen key

F11 (`ToggleFullscreen`) switches the window **only with no menu open** (`fullscreen_key_works(menu_open)`, which the runner calls).
With a menu open, the wait for a key to rebind included (a menu is open then), F11 does nothing: while a key is awaited the press
belongs to the menu, which can take F11 as the new key. The window mode is changed in the settings with the mouse then.
Test: `f11_does_not_switch_the_window_while_a_menu_is_open` (the pure function). Checked by reading only, not by a test: the call
of `fullscreen_key_works` at the F11 line in `runner.rs`, and the load of the shipped `config/input.ron` in `lib.rs::run` (both need
a live window/event loop to reach).

## Esc

Esc is the action `Quit` of `input.ron`, which is also **the menu key and cannot be rebound** (the key list shows it as a
fixed row "Menu / back: Esc", and Esc can never be given to another action). With menus (sandbox and match):

| State | Esc does |
|---|---|
| no menu open | opens the pause menu (and holds the sim) |
| a key is awaited in the key list | ends the wait, nothing else |
| a settings page | goes back to the menu it was opened from |
| the pause menu | closes it and lets the game go on |
| the load list, the setup screen, the campaign screen | goes back one screen |
| the result of a mission | nothing (the mission is over; one of its buttons leaves it) |
| the start menu | nothing (there is nothing under it) |
| no menu open, but a Repair or Sell mode of the sidebar (WP6.6) or the aim of a command button (WP11.17m-5) is on | ends the mode; the next Esc opens the pause menu (`esc_ends_a_repair_or_sell_mode_before_it_opens_the_pause_menu`) |

(`esc_closes_the_pause_menu_and_lets_the_game_go_on`, `esc_goes_back_one_screen_at_a_time_and_the_start_menu_stays`,
`esc_while_a_key_is_awaited_ends_the_wait_and_nothing_else`.) The menus pile up as a stack (`Menu::stack`): the settings lie on
the start or the pause menu. **Back** always leaves the page, also while a key is awaited
(`the_back_button_leaves_the_settings_even_while_a_key_is_awaited`). Esc does not cancel a structure that is chosen to build
(it opens the menu): not done, see the end.

## Pause: no tick, no command, same game

Pausing is **not** a sim command and the world never hears of it. `SimHandle::set_paused(bool)` sends a message to the sim
thread, in order with the commands. While it is held the thread steps **no tick**, neither on its own clock nor for
`advance` (`a_held_sim_steps_nothing_not_even_by_hand_and_goes_on_where_it_was`); commands that are sent meanwhile still reach
the world's queue for their tick. **On release the clock starts again from that moment**, so the wall time spent in the menu is not
owed as ticks (no burst of catching up, no clock reset, no skipped or repeated tick).

`a_paused_run_has_the_checksums_of_an_uninterrupted_one` runs the scenario `orders` in real time (commands in before the
clock starts, so when a command arrives cannot differ between two runs), once straight to tick 150 and once with a hold of
0.9 s after tick 30 (on a 20 ms clock, 45 periods, more than the 20 the sim would forgive as lag): no tick runs while held, no snapshot is published, the clock is
not reset (`clock_resets == 0`), no pass is longer than `1 + MAX_CATCH_UP_TICKS`, and **the checksum after every one of the 150
ticks equals the uninterrupted run's**. The runner's own wiring (`Outcome::Paused` holds the sim, `Resumed` lets it go) is
`pausing_holds_the_sim_and_resuming_goes_on_where_it_was`, which compares the checksum at the same tick of a straight run and
a paused one on a real `Runner` (sandbox).

## The computer's level (WP9.4c)

The level button of the start menu (`Item::CycleAiLevel`) goes to the next level of `assets/config/ai_levels.ron` on each click,
wraps from the last to the first, and is saved at once (`Change::AiLevel`: written to the settings file, nothing else to
apply). The words are `menu_look.ron` (`start_ai_match`, `ai_level` with a `{level}` place, `ai_level_names`); `MenuLook::check`
refuses a file whose names are not exactly the shipped levels. Until WP15.1b-2 `Item::StartAiMatch` closed the menu and gave
`Outcome::StartAiMatch { level }`, the runner played `m1_ai` at that level
(`Runner::begin(Some(Scene::Match), Some(level))`, the same path `--match m1_ai --ai LEVEL` takes through `match_scene`); the outcome and
that path stay (the tests start it), the menu's button now opens the setup screen (below), whose Start gives the same thing for the chosen map. A scene
nobody has played is reused only when it is already that match at that level. The settings field is `ai_level` (absent =
default Normal; an unknown name reads as Normal). Since WP9.4b-2 the cycle is Easy, Normal, Hard, Unfair (`menu_look.ron`
`ai_level_names` names all four, checked against `ai_levels.ron`). Rules and the command line: `ai.md`, "Choosing the level in the game".
Tests: `the_ai_level_is_chosen_in_the_start_menu_and_carried_by_the_outcome_that_starts_the_match`,
`the_start_menu_starts_the_match_against_the_computer_at_the_chosen_level`; picture: `docs/screenshots/wp9.4c/`.

## The map choice (WP15.1b-2)

**Built and tested in phase 2 (filtered tests of `sf_game`, mutations below, pictures in `docs/screenshots/wp15.1b-2/`). `scripts/menus_e2e.py` walks through this screen (Back, Choose, Start), but it was not run since: it
needs Linux, Xvfb and lavapipe and is in no CI workflow. Its click positions are checked against the layout by
`the_clicks_of_the_end_to_end_script_meet_their_buttons`.**

**What the player gets.** "Match against the computer" on the start menu opens the setup screen (`Screen::Skirmish`, a `Kind::List`
screen with the load list's widgets and panel): a line **Computer level** with the same button as the start menu's (same
setting, `Change::AiLevel`), a row for each map (its name, "96 x 96, 2 players" as plain text and a **Choose** button; the chosen map has the
lit plate of the HUD's active tab (`ButtonState::Lit`: brackets at the corners and the underline), its button says **Chosen** and its name is in the
heading colour), **Start** and **Back**; beside the rows a small picture of the chosen map. Esc and Back go
back one level (to the start menu); Start closes the menu and plays the map. The start menu keeps its own level button for now
(both change the one setting); retiring it is a later decision.

**Where the list comes from.** `assets/skirmish/*.ron`, one listing file for each map (`sf_game::map_list::MapListing`:
`match_file`, the bare match name as `--match` takes it; `name`, what the player reads; `order`, a sort number). A match with no
listing is never shown, whatever it is called: the test, duel, demo and bench matches (`m1`, `m1_duel`, `m2_duel`, `m1_props`,
`props_demo`) have none. A new map is added by its listing file and nothing else (its match file and map are the ones it names).
The list is sorted by `order`, then by the listing file's name. `read_list` reads the folder once, when the screen opens
(`Outcome::ListMaps`, `Runner::refresh_maps`), never per frame. The names (Lakeside Ridges `m1`, Two Bridges `m2`, Ring Road Fields `m3`, Three Passes `m4`, River Island `m5`, Longridge Flats `m6`,
Twin Eyot Reach `m7`) are our own plain descriptions.

**What a row shows.** The size and the number of seats come from the match file and its map, not from the listing. Each listed
match is checked as the game starts it: the match file reads, its map loads, `matchplay::check` passes for the local player
(player 0, the human at the keyboard), some seat has a computer controller, and the props file the match names, if any, reads and fits
the map (`matchplay::prop_rules`, the same function the start uses). A listing that fails any of that, or a listing file
that does not parse (also one with a path or an extension in `match_file`, an empty name or an unknown field), is a **row that cannot be
started**: its line says "This map cannot be played" (no reason, no path: the reason names files of the player's computer and goes to the log),
it has no Choose button, a click on its index does nothing, and a line with the reason is
written to stderr (`a_map_that_cannot_be_played_has_no_button_and_start_is_off_when_none_can`: no `/`, `\\` or `:` in what the menu shows). Nothing crashes the menu. If no row can be played, Start is greyed out and the notice line says so. A missing or
empty `assets/skirmish/` is an empty list ("No maps are listed").

**What is chosen.** The map last chosen is saved at once (`Settings::skirmish_map`, the listing's file name without `.ron`;
`Change::SkirmishMap`, written like the level; a file without it loads as "never chosen"). The chosen row is that one if it is listed and
can be played, else the first row that can be played. The computer level is the existing `ai_level` setting, so the last level is
remembered too (it was already).

**What Start does.** `Outcome::StartSkirmish { map, level }` makes `Runner::begin_with(Scene::Match, Some(level), Some(<the row's match file>))`:
the options are exactly those of `--match <file> --ai <level>` (`options.match_file = Some(Some(<file>))`, `options.ai_level`), so
the game, its record and its saves are the same, and a restart keeps the map and the level. A scene nobody has played is reused
only when it already is that file at that level. A match that cannot be built goes back to the start menu, which says "This map cannot be played"; the reason is a
line on stderr (`a_start_that_fails_says_so_on_the_start_menu`).

**The picture.** The radar's own picture of the ground (`sf_ui::Ui::map_picture`: the same painter, terrain kinds and colours as the HUD's
map, no fog, no ore amounts), a texel a pixel, drawn as one quad from a texture of its own. It is painted when another map is chosen or its
size or the scale changes, not per frame, and the texture is freed by the first frame that does not draw it
(`a_map_picture_is_painted_once_and_freed_when_it_is_not_drawn`). No image file. On it stands a square at the first object of each
player, in the colour of that player's dots on the radar (`hud::dot_color`, so the colour-blind set of the settings counts here too), and
the word **You** centred just below the player's own (above it at the bottom edge), so that the colour is not the only sign. Below the picture stands the map's name when the window is high enough for the
panel with that line (`Layout::preview_caption`; the panel grows by one line, else the line is left out:
`the_map_name_stands_under_the_picture_only_where_there_is_room`). The picture is shown only where the window has `preview.min_rows` rows of
room and two columns of the key list (`menu_view::fit`), because the panel is otherwise too narrow; there the rows keep the whole width.

**Room for many maps.** The rows that fit the window (`fit.rows`, at least 3) are shared out: the level takes one, and when the maps do
not all fit a page row (Previous, Next, "Page n of m") takes one more and the maps go on pages of the rest, as the key list does. The panel keeps
its height from page to page. The first page shown is the one with the chosen map. Ten maps need at most ten pages at the smallest fit and one page from 11
rows (`ten_maps_are_all_reachable_by_pages_at_any_height`, `ten_maps_fit_every_window_and_scale_with_a_button_for_each`).
**Known gap (expected, not drawn or measured):** like the load list, the screen cannot make the window higher than it is: at 800x480 and UI scale 2.0 the panel
(title, level, one map, page row, footer) is expected to be higher than the window; the test allows that case as the other menus' tests do (scale 2.0 below 1080 px high) and checks only
that nothing sticks out sideways and every map is still on a page. A size line that is wider than its cell is cut short with "..."; it does not run
under the button. What a map says of itself and its button share the row 3 to 5, so there is no empty middle between them
(`the_columns_of_the_map_list_leave_no_empty_middle`).

**All words and numbers** are the `skirmish` block of `menu_look.ron` (words, the row's label width and weights, the picture's
size, minimum rows, marks, word, colours), checked when it parses (`check_skirmish`) and pinned by `the_setup_screen_block_is_pinned_and_checked`.
The one engine constant in code: the folder name `skirmish` under assets.

**Tests** (run, filtered `sf_game` lib; the picture test `gpu::menu_screenshot` draws the screen at five windows): `map_list/tests.rs` (the shipped list pinned: ids, names, sizes, seats; every listed map playable by the local player; no unlisted file shows;
appears by its listing only; sort order; a broken listing or match is a row that cannot start, nine cases; empty folder; a broken props file; the picture of each shipped map is its own ground with its start places);
`menu/tests.rs` (the screen's model, the default choice, a remembered map gone or broken, a broken row has no button, an empty list, Start only on the screen, Back and Esc, the level, ten maps by pages, the picture only where it fits);
`menu_view/tests.rs` (ten maps at six windows from 800x480 to 3440x1440 and every offered scale: inside the panel, no overlaps, every playable map has a button on some page; the picture beside the rows; the ground, the players' marks and the word on it in the draw list, covering no ore cell on the shipped maps, in both sets of colours; a press and a release on Choose; the clicks of `scripts/menus_e2e.py`);
`runner/map_choice_tests.rs` (**Start equals `--match <file> --ai <level>`: options and checksum at tick 40, every listed map at easy and unfair**; the pristine scene; the whole way by clicks with the setting saved at once; a start for a row that is gone starts nothing).

**Not done, on purpose:** credits, keyboard focus, the backdrop, motion and sound of the menu plan's package 3 (`11.17c-menu-flow`); a faction choice; the number of
players or start places chosen by the player; a map picture that shows ore amounts or props; scrolling with a wheel.

## The campaign (WP12.8-6)

The first half of WP10.5b; the briefing is a later package. The tests named below run in CI (the unit tests on Linux). The mutations were reasoned from the code, not run.

**What the player gets.** **Campaign**, the first button of the start menu, opens the missions of `assets/campaigns/f1.ron` in order
(`Screen::Campaign`, a `Kind::List` screen like the setup screen): of each its number and title, its place, how it stands and a **Choose** button; under
them the name of the chosen mission (where the window has room for it) and the line it is about; **Start** (the lit plate, so it stands out) and **Back**. Every mission can
be chosen, to read about it; Start is greyed out on one that cannot be played. The screen opens with the first open mission chosen, else the last that was
won, else the first. Esc and Back go to the start menu. In a low window the missions go on pages, as the maps of the setup screen do.

**Look rules of the lists (WP11.17n).** In a list (the campaign, the map choice, the result of a mission; `Model::row_pad`; the list of saved games has no room for it and is left as it was) the text of a row stands `row.pad_px` = 12 px (at scale 1.0) from the edge of its band, left and right: the label, the last button, a heading and the lines of a note
under it; on a narrow column the space is at most a twentieth of the column (`the_text_of_a_list_row_keeps_off_the_edge_of_its_band`; the layout tests at every window and scale stay green). The campaign panel keeps the lines of the
description's reserve (one more for the heading, two for the text) on every page and for every mission, so it does not jump when another mission is chosen; the band above Start is that reserve and stays. Heading rows are drawn at
125 % of the body size (`type_.heading_text_pct`).

| It says | When |
|---|---|
| Open | the first mission, or the one before it was won; not won yet |
| Done | won; it can be played again, and stays open whatever happens to the one before it |
| Locked | it has a mission file, but the one before it was not won |
| Not built yet | the campaign file names no mission file for it (`mission: None`), whatever was won |
| Cannot be played | its turn has come, but its file or its map fails the checks the game makes at the start (`campaign_list::check_mission`); the reason is on stderr, never on the screen |

(`campaign_list::rows`; only missions that are not locked are read, once when the screen opens.) Today F1-M01 and F1-M02 have a mission file ([`mission_f1_m01.md`](mission_f1_m01.md),
[`mission_f1_m02.md`](mission_f1_m02.md)); the other eight say "Not built yet".

**Difficulty** (WP12.8-9, `mission.md`): a button beside Start cycles Easy, Normal and Hard; Normal is the default and
plays as before. "Continue" of a result goes on at the level that was played.

**Start** plays the mission file as `--match <file>` would, with no computer level (`Runner::start_mission`, then `Runner::play_mission`, then `begin_with`). A mission that
does not start after all brings the list back, which says "This mission cannot be played". **The place of the briefing is `Runner::start_mission`**: a later
package plays the script there and calls `play_mission` at its end. Start and Continue go through it, Try again does not.

**The end of a mission.** The runner looks once per frame (`Runner::poll_mission_end`). The first frame with a result writes a win to the progress file and takes the
losses; the HUD's banner and its two buttons do not show for a mission (`Runner::banner_result`). `delay_ticks` ticks after the end (2 s) the
result opens and holds the game (`Screen::MissionResult`); a menu that is open then is waited for. It says "Mission accomplished" or "Mission failed" (a draw is a failure), the mission's
name, its closing line, the game time and the losses of the player and of the other players of the match (units and structures, `World::tally_of`). The closing line is the
mission's newest `Message`, if it came at most `closing_ticks` ticks before the end, or after the end and before the screen opens (`MissionView::last_message`), else a sentence of `menu_look.ron`. In a window with fewer than six rows of
room the three facts share a line. After a win: **Continue** (the next mission if it can be played, else the list), **Try again**, **Main menu**. After a loss:
**Try again**, **Missions** (the list), **Main menu**. The first one has the lit plate.

**Which match is a mission** is told by the name of its match file (the save's identity), so a mission that was saved and loaded, or started with
`--match`, is that mission too. A replay, a game that was loaded with its result and every other match keep the banner.

**The progress** is `campaign.ron` beside the settings file (`campaign_progress`, the name is `campaign.file` of `menu_look.ron`): `(format: 1, done: {"f1": ["F1-M01"]})`.

* It is written once, when a mission is won that is not in it: never for a replay, a game that was loaded with its result or a second win. A mission that is won after a load of an earlier
  moment counts.
* The file is read again when the list opens and before each write, and a write keeps the wins that are in it: with two games open, a win that one wrote before the other
  writes is kept. There is no lock, so of two wins written in the same moment one can be lost. Ids the game does not know stay in the file.
* It is written as the saved games are (`write_atomic`): a temporary file with the process id in its name, flushed to the disk, then renamed. A write that fails leaves the
  old file whole and no temporary file.
* **A broken file, or one of a higher format number**: a line on the campaign screen; nothing is written by looking. The next win copies it to `campaign.old-1.ron` (the first free
  number up to 99) and then writes a new one. Without that copy nothing is written.
* **A file that is there and cannot be read** (another program holds it, no permission) is never written over or copied: nobody knows what it says. The campaign screen says so, and the
  next win tries again.
* Wins this session has read or made stay known in all these cases, also when the file is gone, and are written with the next win that can be. A good file is
  the truth. A win that could not be stored counts until the game is left; the result and the list say so. Opening the list does not try to write.
* Who wants to start the campaign over deletes `campaign.ron` while the game is closed; there is no button for it.
* A run without a settings file (screenshots, a benchmark), or with settings that are kept in a file of that very name, keeps the progress for the session only.

**All words and numbers** are the `campaign` block of `menu_look.ron`, checked when it parses (`check_campaign`) and pinned by `the_campaign_block_is_pinned_and_checked`.

**Tests**: `campaign_progress.rs`, `campaign_list.rs` (the rule of what is open, the file check), `menu/tests.rs` and `menu_view/tests.rs` ("WP12.8-6": the screens, ten missions at six windows
from 800x480 to 3440x1440 at every offered scale), `runner/campaign_tests.rs` (the real F1-M01 started from the list; its win with one test trigger in front that gives the base and removes the camp; the whole way by clicks with two short test missions, a draw, saves, a replay, another match, a run without menus, a mission that does not start), `mission_notes.rs`
(the closing line), `sf_data/tests/campaign.rs`; `gpu::menu_screenshot` draws both screens at five windows.

**Known gaps.** What a mission offers to build stands in its own file (`roster`, WP12.8-8, `mission.md`); the list of the campaign (`roster_for`) is not applied. The variables a mission sets are not kept; `evidence_m01_schedule` needs no place of its own, because F1-M01 sets it in the trigger that wins it, so "F1-M01 done" implies it. One campaign only.
At 800x480 and UI scale 2.0 the panel is higher than the window, as with the other lists.

## Restart and the choice of a scene

**Restart** builds the world again from the same setup (the same match file or the same sandbox with the same flags, so the
same seed and the same starting objects) and plays it from its start. **Match** and **Sandbox** on the start menu build the
chosen scene. The mechanism (`Runner::begin`, `replace_scene`): a fresh runner is built by the same `Runner::with_sim` the
program starts with, and everything that belongs to a scene (the map and ground, the sim thread and its snapshot, the instancer,
the looks, the build mode, the catalog, the selection, the camera, the effects) is taken from it; the window, the renderer, the
audio, the HUD, the settings and the menu stay. **Every field of the runner is named in `replace_scene`**, so a field a later
WP adds has to be put on one side or the other before the code compiles. The old sim thread is stopped and joined as its handle
is dropped; the renderer gets the new terrain, the units' buffers and the minimap again (`attach_scene`).

* A scene nobody has played (the one under the start menu, whose clock never started) is not built again when it is the one
  chosen: the sandbox is simply started.
* A scene that cannot be built (a match file that does not load) is said on stderr and the start menu opens again.
  `--models` packs are handed to the new runner; if the new one fails they are gone (only a scene that cannot be built fails).
* The sounds' "last played" memory is reset for the new game (`FxSound::reset`, which exists for it); nothing of the audio code
  changed, and no menu sound exists.

Tests (`runner.rs`): `a_restart_equals_a_fresh_start` (sandbox and match: a runner plays 25 ticks, in the sandbox with an order
given, then restarts; the new world is at the tick a fresh one starts at, and **its checksum at tick 41 equals a fresh run's**),
`a_restart_keeps_the_scene_and_the_match_file`, `the_start_menu_chooses_the_scene`,
`the_outcomes_for_the_window_are_handed_back_not_swallowed`.

## Input is blocked under a menu

While a menu is open **no click, key or wheel reaches the map, the sidebar, the minimap, the camera or the orders**:

* The HUD builds the game's panels with an input that sees nothing (`menu_view::begin_frame`: no cursor, no button), then gives
  the UI the real input (`Ui::set_input`) for the menu, which also takes the **whole window** as one blocker
  (`Ui::block_rect`), so a click beside the panel is the UI's (`pointer_over_ui`). Tests: `a_menu_takes_the_whole_window_and_the_
  game_under_it_sees_nothing`, `a_press_and_release_on_a_button_gives_its_item` (the game has a button on the same spot),
  `ui::tests::a_blind_input_then_the_real_one_lets_only_the_later_widgets_react`.
* The runner skips `handle_sidebar`, `handle_build`, `handle_production`, `handle_selection` and `handle_orders` while a menu
  is open (and the frame in which it opened or closed), drops a drag that had begun, gives the camera no input (so no keys, no
  wheel and no screen-edge scroll), hides the game cursor (the system cursor is back, `cursor.md`), shows no hover, and does
  not play the click sound for a click on the map. The one thing left alone is the **T** test-sound key and the F1 panels
  (they are debug tools).
* The sim is held while a menu is open, so nothing moves behind it either.
* **A low window** (WP9.4c fix round 0): when the button column of the start or pause menu does not fit between the margins
  (six buttons are about 700 px at UI scale 2), the buttons and their gaps shrink together until it does, so Quit never ends
  below the window edge; a menu that fits is laid out as before (`the_start_menu_fits_a_low_window_at_every_scale`, down to
  800 x 480 at every UI scale).

Checked on a real window (`scripts/menus_e2e.py`, Xvfb and lavapipe, real X events): with no menu open **B** gives the build line
and a click on the first tile of the sidebar gives the sidebar line (the controls); with the pause menu open the same keys,
**Ctrl+1**, clicks on the map and clicks on the sidebar produce **no** such line and no tick. With the gating taken out of
`render` the check fails ("13 of 14 checks passed": the build and group lines appear). Last run 24-11-2026 (WP9.4c fix round 0):
29 of 29 checks passed, with the start menu's six buttons (the script places them from the layout rule, `button_y`) and the
new check that the Computer level button is in the settings file at once.

## Settings file

`sf_game::settings`: RON, read once at the start, written whenever a setting changes, and replaced by the defaults when it
is missing or cannot be used. **Where:** Linux `$XDG_CONFIG_HOME/staalfront/settings.ron`, else
`$HOME/.config/staalfront/settings.ron`; Windows `%APPDATA%\Staalfront\settings.ron`; macOS
`$HOME/Library/Application Support/Staalfront/settings.ron`; the environment variable **`STAALFRONT_SETTINGS`** names another
file on every system (the tests and the screenshots use it) (`the_settings_file_is_where_each_system_keeps_its_configuration`,
`the_environment_variable_names_the_file_on_every_system`).

* **Missing file** = the first run: the defaults, no warning. **A file that cannot be read or parsed**
  (`this is not ron`, a wrong value, a directory) = the defaults and **one** warning on stderr that says the file is replaced on
  the next change; it is never a panic (`a_bad_file_gives_the_defaults_and_one_warning_and_never_a_panic`).
* **A partial file** keeps what it says (a file from before WP11.5b has no `sound`: see "Sound"); unknown fields are ignored
  (`a_partial_file_keeps_what_it_says_and_unknown_fields_are_ignored`). **Values the game cannot use** are changed into ones it
  can and said, one warning each: the UI scale to the nearest choice, a frame cap of 0 to "no cap" and one out of 10 to 1000 into
  it, key overrides for the menu key or with no key dropped (`values_the_game_cannot_use_are_changed_and_said`).
* **Writing** goes to a file beside the target that is renamed over it, so a crash cannot leave half a file; a write that fails
  is said once and never stops the game (`a_write_that_fails_is_said_once_and_does_not_stop_anything`). The round trip is
  `a_saved_file_reads_back_the_same_and_the_directory_is_made`.
* **Defaults** are `menu_look.ron` `defaults` (windowed, no frame cap, vsync on, UI scale 1.0, standard colours, no key changed) and, for the computer's level (WP9.4c), `ai_levels.ron` `default` (Normal) while `ai_level` is absent.
* **Who reads it.** The engine demo and any `--bench` run never read or write it; a `--shots` run only through
  `STAALFRONT_SETTINGS` (so a screenshot does not depend on who took it); every other run uses the user's file
  (`which_runs_read_the_users_settings_file`, `the_demo_and_the_benchmark_ignore_the_settings`).
* **Flag over setting over default**: `--windowed`, `--fullscreen`, `--resolution`, `--present` and `--frame-cap` win over the
  settings for that run, and are not written (`the_settings_start_the_window_and_a_flag_of_the_command_line_wins`).

## Keys

The key list shows **the 43 actions of `input.ron` that a key can be given to** (among them `ToggleObjectives`, M, "Objectives, open or folded", first under Window and tools, WP12.8-8) (`menu_look.ron` `key_groups`: Camera, Orders,
Building and production, Selection, Saving, Replay, Window and tools) plus the fixed menu key; `no_action_with_a_key_is_missing_from_the_list`
fails if `input.ron` gains a key action that is not listed (and if the list names one that has no key). Actions that are only on
the mouse, the wheel or the screen edge (zoom, drag, the select and order buttons) are not in the list and cannot be changed
here. The list is cut into pages of two columns that fit the window (`menu_view::fit`; a heading never stands alone at the
foot of a column, `a_heading_never_ends_a_column_and_the_pages_keep_every_row_in_order`).

**Rebinding.** Click the key of a row, press the new one. Decisions, all tested in `settings::tests` and `menu::tests`:

* **What is replaced:** the **first key binding** of the action (with its modifiers, if it had any) becomes the plain new key;
  the action's other keys, mouse, wheel and edge bindings stay (pan left keeps its arrow key and the screen edge when A is
  changed; fullscreen keeps Alt+Enter when F11 is changed) (`rebinding_replaces_the_first_key_and_keeps_the_rest_of_the_action`).
* **A key that another action already has is refused, not swapped.** The row stays waiting and says "W is already used for Pan
  up." (`a_key_that_is_taken_is_refused_with_the_name_of_its_action_and_the_wait_goes_on`). The test is on the trigger whatever its
  modifiers (Enter conflicts with Alt+Enter). There is **no exception**, not even for the pair that shares Shift in `input.ron`
  (queue orders and add to selection): rebinding either of them to Shift is refused, and **Reset** puts the shipped pair back.
  Why refuse and not swap: a swap changes a second action the player did not touch, and a mistaken key press is then not
  visible in the row that was clicked.
* **A hand-edited settings file follows the same rules** (`Settings::sanitize`): an override that gives an action Esc, or a key
  (not one of the action's own shipped keys) that another action has, is dropped as a whole, so the action keeps its shipped
  keys, and the load says so in one warning naming the actions. Overrides are taken in action order; one kept earlier counts as
  the other action's key for a later one (`a_hand_edited_file_cannot_give_esc_or_a_key_another_action_has`).
  The check is against the **`input.ron` the game runs with**, read from disk (`load_from(path, shipped)`; the built-in bindings only
  when the file cannot be read), and again when `input.ron` is hot-reloaded (`Menu::set_shipped` runs `Settings::sanitize_keys`
  against the new file and the runner prints what it dropped). A dropped override is gone from memory; the settings file keeps it
  until the next save (`overrides_are_checked_against_the_input_ron_that_was_loaded`,
  `a_hot_reloaded_input_ron_is_checked_against_the_overrides_again`, `a_reloaded_input_ron_drops_the_overrides_it_now_clashes_with`).
* **Esc** ends the wait and never becomes a binding; the menu key is not in the list.
* **Reset** (per row, enabled only when the row differs from `input.ron`) and **Reset all keys**. Giving an action its
  shipped key back leaves nothing in the file (`giving_an_action_its_shipped_key_back_leaves_nothing_in_the_file`).
* **The shipped `input.ron` is never edited.** The settings file keeps, for each changed action, its whole binding list;
  `Settings::effective_bindings(shipped)` puts those over the shipped ones and the engine runs with the result
  (`Context::set_bindings`; `the_player_s_key_fires_the_action_and_the_old_key_does_not` runs the engine's own `ActionState`
  with the new key and the old one). When `input.ron` is reloaded (debug builds) the player's keys go back over it.
  Checked on the real window: after rebinding "Choose structure" to N, **N gives the build line, B does not, and the same holds
  after the program is started again with the file** (`scripts/menus_e2e.py`).

## Graphics

* **Window**: windowed or borderless fullscreen, applied at once (`Context::set_fullscreen`). The row shows the window as it is
  (F11 changes it without the settings), the choice is what is written and what the next start opens with.
* **Frame cap**: off, 30, 60, 120, 144, applied at once (`Context::set_frame_cap`: the engine loop reads it every frame).
* **Vertical sync**: on or off, applied at once (`Renderer::set_present`: the present mode is chosen from what the surface
  supports, as at the start, and the surface is configured again). On the software adapter of the check, turning it off
  printed `present: Immediate` (`scripts/menus_e2e.py`); the choice of the mode is `Present::choose`, which has its own tests
  in `sf_render`. Nothing here needs "on restart".

## Accessibility

* **UI scale** 75, 100, 125, 150, 200 percent (`ui_scales` in `menu_look.ron`). It multiplies `ui.ron`'s scale (and the window's DPI
  factor) for **everything the UI draws: the sidebar, the top bar, the minimap frame, the strategic icons, the banner and the
  menus**, at once (`Hud::set_user_scale`). **The sidebar stays out of the edge-scroll band at every one of these scales**
  (`the_sidebar_keeps_out_of_the_edge_band_at_every_ui_scale_of_the_settings`, on top of `sidebar.md`'s own test) and every
  menu screen fits the window at every scale in 1280 x 720, 1920 x 1080 and 2560 x 1440 (the one exception: 200 percent in a
  720-pixel-high window is taller than the window; its width still fits)
  (`every_screen_fits_the_window_at_every_scale_the_settings_offer`). The tabs and the title stand still when another page is
  chosen (`the_tabs_and_the_title_stay_in_place_from_page_to_page`). **Found while taking the screenshots:** at 150 percent in a
  1280-pixel window the centred top bar ("Dots: on") lay over the credits of the sidebar; it is now narrowed to the room it has
  (`hud::top_bar_width`, `the_top_bar_does_not_reach_over_the_sidebar`: never over the column at 75 to 150 percent, still 520
  logical pixels at 100 percent). At 200 percent a 1280-pixel window is too narrow for the top bar's least width (300 logical
  pixels) beside the sidebar: use a larger window.
* **Player colours: Standard or Colour-blind safe.** The standard colours stay in `units.ron`; the second set is
  `palette_colour_blind.ron`, the same four players in the same order: vermilion (213, 94, 0), blue (0, 114, 178), yellow
  (240, 228, 66), reddish purple (204, 121, 167). It takes the place of the first four colours of the instancer's style, so it
  colours the models' team parts, the primitives, the strategic icons and the dots of the minimap, live
  (`Instancer::set_palette`: the colour of a unit is read from the style every frame, so nothing is re-bucketed). It does **not**
  touch the sidebar's tile colours, the banner or the credits colour (they are not player colours). The wreck colour
  (index 4) is kept. Pictures: `palette_standard_t00045.png` and `palette_colourblind_t00047.png`.
  **The check** (`crates/sf_game/tests/palette_cvd.rs`): each colour is turned to linear light, run through the
  colour-vision-deficiency matrix of Machado, Oliveira and Fernandes (2009, severity 1.0) for protanopia, deuteranopia and
  tritanopia, and turned to CIELAB (D65); the distance is CIE76 delta E; **the smallest distance between any two of the four
  players, for normal vision and for each deficiency, has to be at least 20**. The four colours are four of the seven of the
  Okabe-Ito palette, chosen by trying all 35 sets of four. Measured (smallest pair, delta E):

  | | normal | protanopia | deuteranopia | tritanopia |
  |---|---|---|---|---|
  | colour-blind safe set | 53.6 | 22.7 | 33.1 | 36.4 |
  | standard set (`units.ron`) | 48.3 | **11.0** (blue and magenta) | 36.1 | 43.4 |

  So the standard set is fine for most vision but its blue and magenta come together under protanopia, and the second set is
  at least 22 apart in all four cases; the test states both (`the_standard_set_is_not_safe_for_protanopia_which_is_why_there_
  is_a_second`), and a test checks that the matrices keep grey grey (a typo in a matrix would make every number meaningless).
  **What this is not:** a screening with the models of full dichromacy (the hardest case of each kind), on flat colours; it is
  not a clinical test and not a check of how the colours read against the terrain or in the dark parts of a model. The
  anomalous (weaker) forms are not simulated. Tell Tijmen if the standard set should change instead.

## Sound (WP11.5b)

Decisions of the orchestrator under Tijmen's rule "your proposal holds if I do not answer" (11-11-2026); the tab and its rows are
`menu::Menu::sound_rows`, the words are `menu_look.ron`.

**The page** has two columns (one in a narrow window). Left, **Volume**: four rows, **Master**, **Music**, **Effects** and **Unit
voices**, each `-`, the value in percent, `+` and (not for the music) **Test**; the music row keeps an empty, dead place where the button
would be (`Control::blank`, nothing drawn, nothing hit), so its `-`, value and `+` are as wide as and under those of the other
rows (`the_music_row_lines_up_with_the_other_volume_rows`). Right, **Original Red Alert audio**: **Use
original audio** On / Off, the folder, a hint ("Start once with --ra-audio FOLDER and click On to remember it.",
`the_folder_hint_says_to_start_once_with_the_flag_and_click_on`), and one status line. The tab bar and the panel stand where they stand on the other
pages (`the_tabs_and_the_title_stay_in_place_from_page_to_page`, four window sizes).

**The volume "sliders" are step buttons, not a draggable bar** (a deviation from the word "slider" in the brief): the menu is
click-driven and has no drag widget (`menus.md` "Not done"); `-` and `+` move the value by 5 points, 0 to 100, at once. A value
off the grid (a hand-edited 33) steps to the next multiple of 5 in the direction clicked; the buttons are dead at 0 and at 100
(`a_slider_steps_by_five_and_each_one_sets_its_own_volume`, `a_slider_stops_at_nothing_and_at_full_and_a_value_off_the_grid_steps_onto_it`).

**What each volume is** (`sf_audio`, `audio.md` "Volumes"): Master multiplies every group, the interface sounds included;
Effects is the `Sfx` group (shots, hits, deaths); Unit voices is the new `Voice` group (WP11.2's replies, which used to be part of
the effects); Music is the `Music` group (a running track follows at once). Each click goes to its own group
(`each_slider_reaches_its_own_category_and_the_voices_are_not_the_effects`, four different numbers).

**Applied at once and heard.** A click on `-` or `+` gives the audio the new mix and plays the test sound of that row (not for
the music: the shipped bank has no CC0 music, and a running track follows the slider anyway); **Test** plays it again without
changing anything. The test sound is `test_click` of the shipped CC0 bank, in the group of its row (Effects as an
effect, Unit voices as a voice, **Master in the interface group**, which only the master volume governs, so it is heard with Effects
and Unit voices at 0 %), never a Red Alert sound (`the_test_sounds_are_in_the_group_of_their_slider_and_the_music_has_none`,
`the_master_test_is_heard_with_the_effects_and_the_voices_at_zero`).
The call from the runner (`Runner::apply_change`, `apply_outcomes`) needs a window and is checked by reading; the functions it
calls (`fx_sound::apply_mix`, `play_test_sound`) are tested.

**Saved** in the settings file next to the rest, as `sound: (master: Some(85), music: ..., effects: ..., voices: ..., ra_enabled:
..., ra_path: ...)`. Every field is `None` until the player chooses, and then **the value of `audio.ron` stands** (the file on
disk, else the one compiled in): a player who never opens the page hears what they heard before, and a file from 11.5a (no
`sound`) loads without a warning (`an_old_settings_file_without_sound_keeps_the_numbers_of_audio_ron`,
`a_player_who_never_opened_the_page_hears_what_audio_ron_says`, `the_default_of_every_slider_is_the_value_of_audio_ron`). A hand-edited
volume that is not a step goes to the nearest step, at most 100, with one warning each
(`a_hand_edited_volume_is_moved_to_a_step_and_said`). The round trip with four different volumes and the switch is part of
`a_saved_file_reads_back_the_same_and_the_directory_is_made`.

**The Red Alert switch and `--ra-audio`.** Order of precedence at the start: `--ra-audio FOLDER` (on, that folder) over the saved
switch and folder over `audio.ron`'s `ra_audio` (`the_command_line_folder_wins_over_the_saved_red_alert_setting_for_the_run`,
`the_command_line_folder_wins_over_the_saved_switch_at_the_start`). The flag is not written. The folder is shown as text and
cannot be edited on the page (the menu has no text field; a file dialog is out of scope). **Clicking the switch** (On or Off) is
the player's own choice: from then on the flag has given way for the run, the choice is saved, and **with it the folder in use
(the flag's, else the saved one)**, so one run with `--ra-audio FOLDER` and a click on On keeps the folder for later runs
(`the_red_alert_switch_keeps_the_folder_and_the_command_line_gives_way_once_it_is_touched`). The switch reads the folder again at
once (`AudioSystem::enable_original_audio`). **B11:** only the path the player typed is stored; nothing from the Red Alert files
is copied, cached or written, in the settings file, the screenshots or the tests (the tests use a folder that does not exist).

**Status line** (only with the switch on): no folder set = "Red Alert files not found: no folder is set. The game's own sounds
play."; reading = "Reading the Red Alert files..."; read and nothing found = "Red Alert files not found in FOLDER. The game's own
sounds play."; found = "Red Alert audio is on: N game sounds use it." (`the_status_line_says_what_became_of_reading_the_red_alert_files`).
**Switch on without files is never an error and nothing breaks:** no original sound plays; the events keep the CC0 sound the
bank has for them and are silent where it has none, which is the WP11.7 fallback that already existed (the orchestrator's brief
said "silence"; the game's own sounds were kept rather than a new rule made) (`the_switch_on_without_files_reads_nothing_and_the_game_keeps_its_own_sounds`).
Known edge: if the loader thread cannot be started the status stays "Reading ..."; the audio already prints that failure once.

Pictures: `docs/screenshots/wp11.5b/` (see its README).

## Saving in the pause menu (WP13.3a)

The pause menu has two more buttons, after Resume: **Quick save** (the same action as the quick-save key, F5) and, until WP13.3b-1,
**Load latest save** (the same as quick load, F9; greyed out while no file existed, `Live::can_load`). WP13.3b-1 replaced the second
by **Load game** (the list below) and removed `Live::can_load`, `Item::LoadLatest` and `Outcome::QuickLoad`; F9 does the quick load
without a button. Quick save is an `Outcome` (`QuickSave`) that the runner carries out; the menu stays open after a save and says "Game saved" in a
line under the buttons (`Menu::say`, shown on the start and pause menus, gone when the menu changes screen), and closes after a
good load (`Menu::close_over_load`); a refused load keeps it open with the reason. In the sandbox, the crowd and a `--replay` the
buttons and keys only say why ("Only a match can be saved and loaded", "A replay cannot be saved or loaded"); with any menu open
the keys say "Close the menu to use the quick keys"; once the match has a result a save (key, button) says "The match is over,
nothing more to save", and a load asked for while a save is not yet written says "A save is still being made" (both in
`save.md`). The two keys are rows of the key list under a new heading "Saving" (so the
list had 33 rows when it was added; the Replay group of WP13.2b makes 41), rebindable and checked for collisions like the others. Every word is in `menu_look.ron`.
Tests: `the_pause_menu_offers_resume_saving_restart_settings_main_menu_and_quit`,
`the_pause_menus_save_entry_is_an_outcome_and_load_game_opens_the_list` (was `..._load_is_greyed_out_without_a_save`),
`what_a_save_said_shows_under_the_pause_buttons_until_the_menu_changes`, `the_pause_menu_entries_do_what_the_keys_do`.
Pictures (`docs/screenshots/wp13.3a/`, `sf_game --match m1_ai --menu pause --shots DIR --shots-tick 100` on lavapipe, close-up shot,
tick 100 in the top bar): `pause_menu_no_save_t00100.jpg` shows "Load latest save" greyed out (no file in the saves folder);
`pause_menu_with_save_t00100.jpg` the same with a `quick.sfsg` there, so the entry is live (both show the button WP13.3b-1 replaced; the pictures are kept as they were). Neither shows the "Game saved" line:
the screenshot run holds the game and clicks nothing (the line is tested through the menu model, not seen in a picture).

## Watching a replay (WP13.2b)

`sf_game --match --replay FILE` (WP13.2a) now has keys and a line on the screen. The keys are in the key list under **Replay** (eight more
rows: the list has 41 rows now, pinned by `the_shipped_look_is_pinned` and `the_replay_keys_are_pinned`) and work in a frame where no menu is open; they are
read from `input.ron` (`Action::Replay*`) and can be rebound like the others.

| Key | Action | Does |
|---|---|---|
| Space | `ReplayPause` | holds or lets go of the replay (the viewer's hold) |
| `-` / `+` (also numpad) | `ReplaySlower` / `ReplayFaster` | 0.5x, 1x, 2x, 4x, 8x, max |
| `.` | `ReplayStep` | holds the replay and steps one tick |
| Page Down / End | `ReplayJumpShort` / `ReplayJumpLong` | jump 1 / 5 minutes of game time forward (never past the end) |
| Home | `ReplayRestart` | plays the replay again from its start (the same file, through the same load path) |
| Tab | `ReplayWatch` | the next view: the local player, each other player, the whole map, the local player again |

* **The replay keys share a key only with what a replay skips.** The clash check of the settings (the shipped file, `rebind`, the load of
  `settings.ron`) lets a replay action share a key only with a game action whose handlers a replay skips: the orders (OrderMove, OrderStop,
  OrderScatter, OrderHold), BuildCycle, the production keys and RallySet (`Action::skipped_in_replay`, `Action::same_context`). Every other game
  action (camera, toggles, fullscreen, quick save/load, selection, groups, quit, the cursor's OrderQueue/OrderAttackMove) still clashes with a
  replay key and with two replay actions on one key, so in a replay a shared key does only the viewer's thing
  (`the_replay_keys_do_not_clash_with_the_keys_of_the_game`).
* **The viewer's hold and the pause menu's hold are separate.** Closing the pause menu does not let go of a replay the viewer paused, and Space
  does not let go of an open pause menu (`closing_the_pause_menu_does_not_resume_a_replay_the_viewer_paused`).
* **The line** in the notice strip: `REPLAY 4x (3.6x) · 12:40 / 30:00 · view: player 0` (asked speed, measured speed = ticks seen in the last
  second over 20, game time of the file, whose view), `REPLAY paused ...` (this one with `tick 15200`, since a held replay steps tick by tick), `REPLAY jumping ...`, `REPLAY ended ...`. At the end the verdict is
  drawn in 22 px: "Replay complete" (green), "Replay diverged at the end: this build plays the game differently" (red) or, for a record, "Replay complete:
  the file has no checksum, nothing was checked" (amber). All words, the speed labels, the colours and the two jump lengths are the `replay` block of
  `menu_look.ron` (pinned by `the_shipped_look_is_pinned`, refused when broken by `a_replay_block_that_cannot_work_is_refused`).
* **Nothing is played in a replay.** The sidebar, the credits, the production lines, the repair and sell modes, building, production and the order
  keys and clicks are skipped (`no_order_build_or_production_leaves_a_replay`); the sim thread still drops a command that arrives.
* **The announcer** speaks in a replay only at 2x or slower (`announcer_max_speed` of `menu_look.ron`), not during a jump, and only while the
  picture shows the file's own player (`LOCAL_PLAYER`): while the viewer watches another player or the whole map it is quiet, because its words are
  about the local player's base (`the_announcer_is_quiet_above_two_times_and_in_a_jump`, `the_announcer_is_quiet_for_the_view_of_another_player`).
  When it may speak again (back to 2x or slower, the end of a jump) it starts from the picture of that moment, and the fight sounds start afresh after
  a jump (`a_jump_and_the_return_from_quiet_reset_the_sounds_and_the_announcer`). The render runs it only in a game that is played and not quiet
  (`the_announcer_runs_only_when_a_match_is_not_quiet`).
* **Restart and new games.** Home plays the replay again and it stays a replay (`ReplayRestart`, the pause menu's Restart): `options.replay` is kept.
  A match or a sandbox started from the start or pause menu of a replay session clears it, so it is a game that is played, with its input, its saves and
  no viewer's line (`a_restart_keeps_the_replay_and_a_new_match_is_a_normal_one`).
* **The verdict strip** is as wide as its sentence needs (the sentence at its size plus the padding of the notice plates),
  and the sentence is made smaller only when the whole window is too narrow for it (`the_verdict_strip_fits_its_text`;
  `docs/screenshots/wp13.2b/replay_verdict_diverged_t01200.png`). The height, gap and padding of the plates are `hud.ron` (`notice`).
* **The viewer's keys are for a replay only**: in a game that is played they do nothing, and the sim thread ignores the messages
  (`a_normal_match_ignores_speed_messages`). The pause menu opens over a replay as over a match.

## The load list (WP13.3b-1)

**Load game** on the start menu (after Sandbox) and on the pause menu (where it replaces "Load latest save"; F9 keeps that quick action,
now only within the running match, `save.md`) opens `Screen::Saves`, one screen on top of the one it came from; **Back** and **Esc** go
back to it. Both menus had seven buttons then (the start menu had six; WP13.2c made the start menu eight; `the_start_menu_fits_a_low_window_at_every_scale` checks that every
button stays in the window at every UI scale). The game reads the saves folder **once when the list opens** (`Outcome::ListSaves`, then
`Runner::refresh_saves`, which counts its reads in `list_reads`) and once after a delete; the menu only shows the rows it was given
(`Menu::set_save_rows`) and never touches the disk, so a frame costs no file access (`the_list_is_read_once_and_not_every_frame`).

* **Rows.** Every `*.sfsg` in the folder (`quick_save::read_rows`; other files and folders are not rows), read with `savefile::read_header`.
  A row has the **label** of the file (`saves.names` in `menu_look.ron`: Quick save, Autosave 1 to 3, and `last_match.sfsg` "Last match",
  the last finished match, WP13.2c; a file that is not in the table shows under its file name), the **match** (the file stem of the path in section `I`,
  `m1_ai`) with the **level** (Easy, Normal, Hard, or "no computer") and the **game time** `mm:ss` (tick / 20), the **date and time
  the file was written**, and then its buttons. **The date is UTC** and says so: the standard library has no time zone and the
  game takes no dependency for one; this is a known deviation from "local time" in the WP brief.
* **Sorting.** Newest first: modification time, then the tick in the header (higher first), then the file name (`sort_rows`).
* **Status.** A row that cannot load shows a status in place of the Load button and has Delete only: **older version** / **newer version**
  (the container, world or AI format number is lower or higher than this build reads: a world of format 6 is migrated and reads as Ok since WP13.3b-2), **damaged** (cannot be read, fails its
  hash, is cut short, or is the save of a scenario), **match file not found** (the match path in `I` is not among the assets; the same
  plain-relative-path rule as `--load`). A row with no readable header shows "-" for the match. A save of another rules digest ("rules
  changed") cannot be seen from the header; it loads, is refused by `Runner::load` and the notice under the list says why, as for F9.
* **Buttons.** `quick_save::row_actions(kind, status)` is the one place that says which buttons a row has: **Load, Watch from start and Delete** for a row that
  can load, **Watch from start and Delete** for the last match's row (`FileKind::LastMatch`: a replay only, "replay only" stands where Load would be), Delete for every other.
  The menu also refuses a `LoadRow` click on a row without Load (`a_status_row_has_no_load_button_and_a_click_on_load_does_nothing`,
  `the_last_match_row_is_replay_only_and_watch_is_an_outcome`) and the runner refuses a Load of the last match's row in its own words
  (`load_replay_only`, `the_list_marks_the_last_match_replay_only_and_refuses_load`).
* **Watch from start** (WP13.2c) and **Watch last game** on the start menu send `Outcome::WatchSave(row)` / `Outcome::WatchLast`; the menu stays open until the game has built the replay
  (`Runner::watch`, `docs/rules/save.md` "WP13.2c"): then it closes, and a refused replay leaves the menu (the start menu or the list) open with "Cannot watch: <why>"
  and the game that runs untouched. The entry is greyed out, and a click does nothing, while the last match's file is not there; the game tells the menu
  (`Menu::set_last_match`) when the settings folder is known, when the list opens or a file is deleted, when a write ends and when the start menu opens; the menu never reads the disk.
  A Watch button of a row is hidden while its Delete asks. The pause menu has no such entry.
* **Load** goes through `Runner::load` directly (also from the start menu: the pristine scene is replaced like a restart does, the
  first load from it needed no change). It loads any file, whatever match is running. A refused load leaves the running game exactly as
  it was (same thread, tick and snapshot), keeps the list open and says "Load failed: <why>" under it; a good one closes the menu and
  says "Game loaded".
* **Delete** has no undo and needs a second click: the first turns the row's Load into "Delete?" and Delete into "Yes" (with the ring);
  the second, on the same row, removes the file, reads the folder again and says "Deleted <file>". Any other click (another row's Delete,
  a label, Back) takes the question back; leaving and opening the list again also does.
* **Refusals of a load from the list.** Only two, both with the menu's own words: a `--replay` ("A replay cannot be saved or loaded",
  `save_replay`, never the command line's text) and a save that is not written yet ("A save is still being made", `save_busy`). The
  list may load a match over the sandbox and the crowd scene and from the start menu (F9 refuses there: no match runs); pinned by
  `the_list_loads_a_match_over_the_sandbox_and_the_crowd_scene`.
* **Writes while the list is open.** The rows are read again when a quick save or autosave ends its write (once, on the frame where it
  ended), and Delete of a file that a write is on its way to (queued for the writer thread, WP13.3b-3) is refused ("<file> is still being
  saved; try again in a moment", `saves_delete_busy`), so that write cannot bring the file back. A save the sim thread has not answered yet
  chooses its autosave slot when it answers (an empty slot first), so it can still land in a slot the player emptied meanwhile; the
  writer thread does not change that, it only writes the file the render thread chose. With no saves folder at all the empty list says `save_no_folder`.
* **A full tie** (same time, same tick) puts the quick save first, then the autosave slots by slot index (their order in `saves.auto_files`,
  not their file names), then the other files by name: the top row is the file F9 takes.
* **More rows than fit.** The window's `fit.rows` rows are shown and a last line says "n more saved games are not shown". There is no paging
  yet: every `*.sfsg` of the folder is a row (the quick save, the autosaves and any file the player put there), so the list can be longer
  than the window.
* **Layout.** (WP13.2c: `panel.width_px` stays 760 for every screen; only the load list has its own width, `saves.list.width_px` (900, clamped to the window), so that five columns fit; every row has all five controls, an empty place (`Control::gap`, `blank`) stands where a row has no Watch, so the columns line up; pinned by `every_row_of_the_list_has_the_same_five_columns` and the alignment check in `menu_screenshot`; the picture is `docs/screenshots/wp13.2c/saves_list_ui_only.png`.) `Kind::List` uses the settings layout without tabs. The label column is `saves.list.label_px` (100), the five controls share the
  rest by the weights `info 5, when 5, action 4, watch 5, delete 2` (`saves.list`, `watch` added by WP13.2c), all in `menu_look.ron` and pinned by
  `the_known_files_have_their_names_and_an_unknown_one_its_own`.
* **Load after a watch.** A replay started from a menu (`Replay.from_menu`) is left by a Load from the list: `Runner::load` hands out the load flag only for a replay the command line started, and clears `options.replay` otherwise (`a_load_after_a_watch_leaves_the_replay`). Watching from a loaded game drops `options.load` (`watching_from_a_loaded_game_plays_the_replay`).
* **Preset.** `--menu saves` opens the list over the pause menu (screenshots).

Picture (`docs/screenshots/wp13.3b-1/`, `sf_game --match m1_ai --menu saves --shots DIR --shots-tick 100` on lavapipe, tick 102 in the top
bar): `load_list_t00102.jpg` shows five self-made files in a scratch settings folder (made with `--save-at` on `m1_ai` at "normal" and
"hard" and on `m1`; one patched to an older container version, one with a flipped byte): three loadable rows, "older version", "damaged".
The pause/start menus' new button count is in `the_start_menu_fits_a_low_window_at_every_scale`; no picture of the start menu was taken.

Tests: `menu/tests.rs` (`load_game_opens_the_list_and_back_and_esc_return_to_the_screen_it_came_from`, `an_empty_list_says_so`,
`a_row_shows_kind_match_level_game_time_and_date_and_offers_load_and_delete`,
`a_status_row_has_no_load_button_and_a_click_on_load_does_nothing`, `delete_asks_before_it_deletes`,
`a_long_list_says_how_many_rows_it_leaves_out`, `what_a_load_or_a_delete_said_shows_under_the_list`,
`the_saves_preset_opens_the_list_over_the_pause_menu`), `quick_save/tests.rs` (`only_a_row_that_can_load_has_a_load_button`,
`rows_are_sorted_newest_first_by_time_then_tick_then_name`, `game_time_is_minutes_and_seconds_at_twenty_ticks_a_second`,
`the_date_and_time_of_a_file_are_utc`, `only_sfsg_files_are_rows_and_a_missing_folder_has_none`), `runner/quick_save_tests.rs`
(`the_list_shows_every_save_file_newest_first_with_kind_match_level_and_game_time`, `files_written_at_the_same_time_are_listed_by_their_tick`,
`a_file_that_cannot_load_shows_why_instead_of_a_load_button`, `delete_takes_two_clicks_and_the_list_refreshes`,
`the_list_is_read_once_and_not_every_frame`, `load_from_the_list_in_a_running_match_and_a_refused_load_changes_nothing`,
`the_list_loads_a_file_of_another_match_than_the_running_one`, `the_list_loads_from_the_start_menu_where_no_match_runs`), and
`tests/menu_screenshot.rs` (`the_load_list_draws_live_buttons_and_a_greyed_out_status`; the pause-menu test of that file lost its
`Live::can_load` line, because the field is gone: the pause menu's Load game is always live). `scripts/menus_e2e.py` has the seven-button lists
(its pause list was already out of date since WP13.3a).

## What it costs

The menus cost nothing while closed beyond two calls per frame (`menu_view::begin_frame` and `finish_frame`): **10.4 ns a frame
without them and 14.7 ns with them** (`a_closed_menu_costs_a_frame_nothing_measurable`, `--ignored`, release, 200,000 frames,
best of five alternating runs; the machine had a load average of 2.6 to 3.8 on 4 cores with other agents running). An open menu
draws 89 quads (the start menu) to 1,069 (the key list; most are glyphs), measured by `a_menu_is_drawn_on_the_dimmed_window`. The
sim thread's loop gained one `paused` test and a counter per pass (**not timed on its own**: a tick takes milliseconds).
The scene swap builds a world, which takes what a start takes (about 6 s for the 256-cell sandbox map in a debug build: the map
generator is the cost; the match map is loaded, not generated).

## Verified how

* The unit tests named above; `tests/menu_screenshot.rs` through the real renderer (the dim and the buttons' colours at the
  layout's positions, the banner with its two buttons under it, both palettes' swatches in the choice); the real game on a
  software adapter for every picture in `docs/screenshots/wp11.5a/`; `scripts/menus_e2e.py` (29 checks, real X events, last run 24-11-2026 on the six-button start menu of WP9.4c).
* **Mutations** (a scratch edit, the test that fails, reverted): the menu closes instead of going back from the settings
  (`esc_goes_back_one_screen_at_a_time...`, `the_tabs_switch_the_page...`); Esc while a key is awaited also leaves the page
  (`esc_while_a_key_is_awaited...`); the conflict check removed (`a_key_another_action_has_is_refused...`,
  `a_key_that_is_taken_is_refused...`, `giving_an_action_its_shipped_key_back...`); a rebind replaces the whole list
  (`rebinding_replaces_the_first_key...`); the sim thread ignores the pause (`a_held_sim_steps_nothing...`,
  `a_paused_run_has_the_checksums...`); the clock not restarted on release (`a_paused_run_has_the_checksums...`, the
  `clock_resets` assertion); Restart does nothing (`a_restart_equals_a_fresh_start`); Paused does not hold the sim
  (`pausing_holds_the_sim...`); the game's panels built with the real input under a menu (`a_menu_takes_the_whole_window...`,
  `a_press_and_release_on_a_button...`, `a_menu_is_drawn_on_the_dimmed_window`); the window blocker removed
  (`a_menu_takes_the_whole_window...` after it was made to look beside the panel: **the first version of that test did not catch
  this mutation**, the game's own button had kept the pointer blocked; it does now); `Ui::set_input` a no-op
  (`ui::tests::a_blind_input...` and two menu_view tests); `--shots` not skipping the menu
  (`the_start_menu_is_for_the_plain_game...`); a flag not winning over the setting
  (`the_settings_start_the_window_and_a_flag...`); the top bar not narrowed (`the_top_bar_does_not_reach_over_the_sidebar`); the
  palette order swapped in the RON (`the_standard_choice_leaves_the_style_alone...`, `the_accessibility_page_sets_the_ui_scale_
  and_the_player_colours`); Match and Sandbox swapped (`every_button_of_the_pause_and_start_menus_does_what_it_says`);
  `Requests::apply` ignoring the bindings (`app::tests::requests_replace_the_bindings_and_the_frame_cap_once`); no spacer before a
  heading (`a_heading_never_ends_a_column...`); the banner's two buttons swapped (`the_banner_buttons_stand_under_the_banner_and_
  answer`); `Instancer::set_palette` discarding its colours (`a_new_palette_colours_the_next_frame...`); the UI scale not
  snapped to a choice (`values_the_game_cannot_use_are_changed_and_said`); and the menu gating taken out of `render`, which no unit
  test can reach (it needs a window): `scripts/menus_e2e.py` fails "keys, clicks and the sidebar under the menu do nothing".

## Not done, on purpose

* **Mute when the window loses focus** (WP11.5b, listed as not done): the engine does track the window focus (`InputState::set_focused`), but a mute
  needs a setting, a row on the page and a per-frame check in the runner: more than a one-line toggle.
* **A draggable volume bar and a text field or file dialog for the Red Alert folder** (WP11.5b): the menu has neither; see
  "Sound".
* **A test sound for the music** and **a volume for the interface sounds** (WP11.5b): the music has no CC0 track to play; the
  interface sounds follow the master volume only.
* **Keyboard and gamepad navigation of the menus**: they are mouse-driven (Esc and the key capture are the only keys). No
  tooltips, no confirmation for Quit or Restart (they act at once), no "are you sure".
* **Save and load** of a game (phase 13): the pause menu has no such entry.
* **Esc does not cancel a chosen structure**: it opens the pause menu (the right button still puts the structure away). A Repair or Sell mode of the sidebar (WP6.6) is different: Esc ends it first.
* **No menu sounds**, no animation, no music change in the menus.
* **Resolution choice and exclusive fullscreen**: only windowed and borderless fullscreen (`--resolution` stays a flag). A
  frame cap above 144 or an odd one can be written by hand in the file; the menu offers the five.
* **Window size and position are not remembered.**
* **Editing the settings file while the game runs** is not picked up: it is read once, at the start.
* **Two things the real window check cannot see**: the window mode switch on a system with a window manager (the check has none),
  and the pause menu over a match that has been decided (the banner buttons are tested on pixels and as a state machine, not
  clicked in a finished game, because no scripted way to win a match in the window exists yet).
* A player colour that is also a terrain colour (the second set's yellow on desert) has not been looked at beyond the pictures.
