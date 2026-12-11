# Test fixtures of `sf_headless`

- `ai_raid_970_v6.sfsave`: the save file of `ai_raid` at tick 970 in world format 6 (55,296 bytes, FNV-1a 64
  `0xb055_9a31_a09b_10d1`, the v6 value of `PINNED` in `save_game.rs`). Made by our own build at commit
  `0bcb1ccf52195ed6574f6ffb5ec0d4fcec1b42a6` (main before WP10.2c), with a temporary ignored test in
  `save_game.rs` that wrote `save_at("ai_raid", 970).1` to a file, run with
  `cargo test --release -p sf_headless --test save_game write_the_v6_fixture -- --ignored`. Kept as written,
  never edited by hand; the input of the v6 -> v7 migration of WP13.3b-2. Self-generated; no Red Alert material.
- `normal_*.ron`: AI profiles of the AI tests (see the tests that read them).
