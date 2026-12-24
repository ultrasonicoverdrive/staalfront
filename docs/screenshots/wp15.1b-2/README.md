# WP15.1b-2 screenshots (the map choice)

* `game_1600x900_s1.0.jpg`: `sf_game --menu skirmish`, the real game on the hardware adapter, UI scale 1.0. The panel,
  five maps, the chosen one lit and saying "Chosen", the picture of the map with its name below.
* `game_broken_listing_1600x900.jpg`: the same with two broken listings in a scratch assets folder (a match that is not there, a file that
  does not parse): both say "This map cannot be played", no path.
* `skirmish_800x480_s1.jpg`: the menu through the HUD's frame path (`gpu::menu_screenshot`, software adapter, plain background) at
  800x480: no picture (no room), the rows keep the whole width.

The blocks behind the menu in the first two are the old demo world; they get their own package.
