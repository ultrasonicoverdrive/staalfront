# WP11.17m-5: signs and command buttons

Made on a graphics card (`signs` and `hints` on the software adapter) by `hud_pictures::the_sheet_of_signs` and `hud_pictures::the_command_buttons_of_each_selection` of `sf_game` (`--test gpu`) with `SF_SAVE_SHOTS=<dir>`, through the drawing path of the game. The
match under the HUD is the first player's, also under the HUD of the other side, so the team colour is red in both. The credits, the clock, the queue and the messages are example values.

* `signs`: every sign of the tabs, the rail and the commands: large, at the sizes of UI scale 2 and of scale 1 in both layouts, each as it can be used (left) and off (right).
* `hud_<side>_1920x1080`, `hud_<side>_1366x768`: the whole HUD with a mixed group selected.
* `panels_1920x1080`, `panels_1366x768`: the panels, each for both sides. Rows from the top: a soldier, a squad; a tank, a mixed group; the group while Attack waits for its click, the group with the pointer on a button; a harvester with
  the pointer on Attack, which is off, a factory with one unit in its queue; a factory with a full queue, a factory selected with units.
* `hints`: the hint of the waiting Attack button at 1920 x 1080 (above) and 1366 x 768.
* `before_after`: the lower part of the HUD at 1920 x 1080 with a factory selected, before (above, from `wp11.17m-4`) and with this change.
