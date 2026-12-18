Screenshots for WP11.17h (build pictures rendered from each role's own model).

* `pictures_meridian.png`, `pictures_veyran.png`: contact sheets of the committed tile pictures
  (`cargo run -p sf_icon_gen -- --sheet docs/screenshots/wp11.17h`). Per picture: the 60 x 44 tile picture at 1:1, and
  the same pixels at 4 times (each pixel a 4 x 4 block); on the sidebar's tile back (`sidebar.ron` `tile_back`), the team
  area tinted a red player colour through the mask. Order (alphabetical by role), Meridian: advanced defences, amphibious
  transport, barracks, decoy emplacement, defence tower, engineer, harvester, heavy tank, light tank, light transport, ore
  silo, power plant, radar, refinery, repair truck, rifleman, rocket trooper, scout, shipyard, siege artillery, sniper,
  vehicle factory. Veyran: advanced defences, barracks, combat engineer, defence tower, demolition team, engineer,
  fortified bunker, gunboat, harvester, heavy gun team, heavy tank, light tank, medic, ore silo, power plant, radar,
  refinery, repair truck, rifleman, rocket trooper, scout, shipyard, siege artillery, transport truck, vehicle factory.
  Infantry shows the top 58 % of the figure (the one improvement after the first look: whole figures were 15 px slivers
  and the kinds could not be told apart; now the rocket tube, the two figures of the demolition team and the medic's
  shape read). Still alike at tile size: rifleman, scout and combat engineer (the models themselves differ little).
* `sidebar_before_t00076.png`, `sidebar_after_t00116.png`: **the real game**, `sf_game --sandbox --windowed --shots <dir>
  --shots-tick 60 --shots-zooms 0.15`, 1600 x 900 window, DX12 on the laptop's GPU, the Meridian structures tab. Before
  (base `join/look-v2`, da9b4450): coloured tiles with short names. After (this branch): each tile shows its role's
  picture, the team area in the player's colour, the price under it. The tick differs because the frame was taken when
  the busy machine reached it (8 fps against 21 fps while another build ran). `*_column_x2.png`: the column cut out at 2
  times (nearest) to see the tiles. The well is 114 x 38 here, so the 60 x 44 picture is drawn at 52 x 38 (the
  WP11.17i deck has 60 x 44 wells).
