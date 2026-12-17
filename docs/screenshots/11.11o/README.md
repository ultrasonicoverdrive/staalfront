# WP11.11o pictures

Made on a Windows PC with the release build, `SF_ASSETS` pointing at the worktree `assets/`.

* `gear_tick<NNNN>_zoom<z>.png`: `sf_game --crowd --fight --focus 512,512 --gear-trial --shots <dir> --shots-zooms 0.06,0.12 --shots-tick <NNNN>`. The number in the
  name is the `--shots-tick` argument; the tick the picture was really taken at is drawn in its HUD (for example 40 -> 92 at zoom 0.12, 160 -> 207).
  Tracked roles are the probe tank (wheel spokes, track shoes, a team-coloured hull), wheeled roles the probe truck. Hulls are turned at different angles and the
  spokes differ from picture to picture: the gear is driven by the units' motion.
* `probe/gear_tank_phase0.png`, `probe/gear_tank_phased.png`: the probe tank by `crates/sf_render/tests/gear_gpu.rs` (phase 0 and left 0.9 m, right -0.55 m, aux 0.4 m).
* `recoil_v6/v6_heavy_tank_fight_tick<NNNN>_zoom0.12.png`: the v6 heavy tank (`set_v6/meridian_heavy_tank.glb` of branch `wp/11.12j-heavy-tank-look`, copied into a scratch
  assets directory, not into this PR) drawn by `--vehicle-trial` in the fight. Barrels and muzzle flashes go through the unchanged recoil path.
