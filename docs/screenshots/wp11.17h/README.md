Screenshots for WP11.17h (build pictures rendered from each role's own model).

* `pictures_meridian.png`, `pictures_veyran.png`: contact sheets of the committed tile pictures
  (`cargo run -p sf_icon_gen -- --sheet docs/screenshots/wp11.17h`), as of the fix round (recipe version 2). Per
  picture: the 60 x 44 tile picture at 1:1, and the same pixels at 4 times (each pixel a 4 x 4 block); on the sidebar's
  tile back (`sidebar.ron` `tile_back`), the team area tinted a red player colour through the mask. Order (alphabetical
  by role), Meridian: advanced defences, amphibious transport, barracks, decoy emplacement, defence tower, engineer,
  harvester, heavy tank, light tank, light transport, ore silo, power plant, radar, refinery, repair truck, rifleman,
  rocket trooper, scout, shipyard, siege artillery, sniper, vehicle factory. Veyran: advanced defences, barracks, combat
  engineer, defence tower, demolition team, engineer, fortified bunker, gunboat, harvester, heavy gun team, heavy tank,
  light tank, medic, ore silo, power plant, radar, refinery, repair truck, rifleman, rocket trooper, scout, shipyard,
  siege artillery, transport truck, vehicle factory. Infantry shows the top 58 % of the figure, except the heavy gun
  team (whole, its gun beside it), and carries its role's strategic icon bottom left. Filtered down by area (round 1
  used 4 x 4 point samples). The sheets of round 1 are in the history (commit 530ecf2b).
* `sidebar_before_t00076.jpg`, `sidebar_after_t00116.jpg`: **the real game**, `sf_game --sandbox --windowed --shots
  <dir> --shots-tick 60 --shots-zooms 0.15`, 1600 x 900 window, DX12 on the laptop's GPU, the Meridian structures tab,
  round 1. Before (base `join/look-v2`, da9b4450): coloured tiles with short names. After (round 1): each tile shows its
  role's picture, the team area in the player's colour, the price under it, no name. JPG since the fix round (the PNGs
  were 3.8 MB). `*_column_x2.png`: the column cut out at 2 times (nearest).
* `sidebar_round2_t00001.jpg`, `sidebar_round2_t00001_column_x2.png`: the fix round, from the GPU test
  `the_sidebar_shows_the_build_pictures_through_the_renderer` (`SF_SAVE_SHOTS`, software adapter, 1280 x 720, the
  Meridian structures tab at tick 1): each idle tile names its item on the right of the price line. The well is 114 x 38,
  so the 60 x 44 picture is drawn at 52 x 38 (exact-size drawing is WP11.17i).
