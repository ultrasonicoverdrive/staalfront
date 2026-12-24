# WP11.17m-2: the HUD in worn steel

Made by GPU tests of `sf_game` with `SF_SAVE_SHOTS=<dir>` on the software adapter, through the drawing path of the game. The clock, the groups, the alert, the credits and the states of the tiles are example values.

* `meridian_1920x1080`, `veyran_1920x1080`, `meridian_1366x768`: the whole HUD with a factory selected and tiles in every state (`hud_pictures::the_hud_wears_the_colour_of_each_side`). The world is the same
  Meridian base in both; only the HUD, the pictures of the tiles and the frame change with the side.
* `meridian_group_1920x1080`: a mixed group selected.
* `marks_x1`, `marks_x2`: a selected squad on ore, dry earth and grass, a tank and a structure, at UI scale 1 and 2 (`hud_pictures::the_marks_stand_off_from_ore_earth_and_grass`). One man has the pointer on him and so his bar.
* `squad_before`, `squad_after`: twelve selected men at the start zoom; before is `../wp11.13c/squad_selected_0.30.jpg` (`infantry_clips::a_selected_squad_at_the_start_zoom`, run by hand).
