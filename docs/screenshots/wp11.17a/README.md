# WP11.17a screenshots (the UI theme: menus and HUD)

All from **the real game** (`sf_game ... --shots <dir> --windowed --resolution 1600x900`) on Windows with the hardware
adapter, the close-up shot. The window is 1600 x 900 logical; the pictures are 1920 x 1080 because the desktop's scale
factor is 1.2. Each pair was made with the binary of the base (`origin/join/look-v2` at b07b36fa, "before") and of this
branch ("after"), with a settings file that sets only `ui_scale: 1.0` (`STAALFRONT_SETTINGS`). The tick is in the file
name and in the HUD's top bar.

* `start_menu_before_t00001.png`, `start_menu_after_t00001.png`: `sf_game --menu start`. After: the panel is canvas with a
  dark seam and a stitched line, the title upper case and spaced, the eight buttons steel plates (clipped top-right
  corner, bevel lit from above, worn edges) with upper-case spaced labels; "Watch last game" is disabled (no last match):
  darker, translucent, grey label and the three hatch strokes at its right end. No button moved.
* `start_menu_after_first_pass_t00001.png`: the first pass before the one improvement made after comparing with the look
  references (the plates read flat): the steel had no bevel. The bevel (2 texels, 24 levels) is the improvement.
* `pause_menu_before_t00100.png`, `pause_menu_after_t00100.png`: `sf_game --match m1_ai --menu pause --shots-tick 100
  --focus 60,275`: the pause menu over the dimmed match.
* `settings_graphics_before_t00100.png`, `settings_graphics_after_t00100.png`: the same with `--menu graphics`: the tabs and
  the choices as steel plates; the current choice keeps its ring (now ochre) and gets the accent underline.
* `hud_before_t00119.png`, `hud_after_t00119.png`: `sf_game --match m1_ai --shots-tick 100 --focus 60,275`, no menu: the
  top bar and the sidebar column are canvas, the Dots button steel, the minimap bed the dark recess (the map is still
  shrouded there), the sidebar's tabs and mode buttons in the drab family with the ochre line under the shown tab, the
  text off-white.
