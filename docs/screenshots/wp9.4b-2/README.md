# WP9.4b-2: the start menu on the fourth level

* `start_menu_level_unfair.png`: the start menu drawn by the real renderer on a software adapter (1280 x 720) by the test
  `crates/sf_game/tests/menu_screenshot.rs` `the_start_menu_shows_the_unfair_level`
  (`SF_SAVE_SHOTS=docs/screenshots/wp9.4b-2 cargo test -p sf_game --test menu_screenshot unfair`), with the saved level
  `unfair`. The level button reads "Computer level: Unfair"; a click goes on to Easy. This is the test harness's frame, not the
  game window: the full game under Xvfb (`sf_game --menu start --shots`, as in `docs/screenshots/wp9.4c/`) could not be run in
  this session, the container lacks `libxkbcommon-x11`. No match was played by a person: the level's strength is measured in
  `docs/rules/ai.md` "The unfair level (WP9.4b-2)", not seen.
