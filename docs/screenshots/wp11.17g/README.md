# WP11.17g screenshots (the HUD in one draw from one atlas)

Nothing is meant to look different: the package changes how the UI reaches the GPU, not what it draws.

* `hud_before_t00119.jpg`, `hud_after_t00117.jpg`: **the real game**, `sf_game --match m1_ai --shots <dir> --shots-tick
  100 --focus 60,275 --windowed --resolution 1600x900`, DX12 on the laptop's GPU, desktop scale 1.2 (so 1920 x 1080),
  a settings file with only `ui_scale: 1.0`. Before = the binary of the base (`wp/11.17h-hud-pictures` at 7726e8f2),
  after = this branch. The tick is in the name and the top bar. The HUD's pixels are equal: the absolute difference is
  zero over the sidebar column, the minimap and the top bar's plate; what differs is the top bar's numbers (fps, tick)
  and the scene behind it (the animated film grain and a later tick).
* `pause_menu_before_t00101.jpg`, `pause_menu_after_t00101.jpg`: the same with `--menu pause`: the pause menu over the
  HUD. `pause_menu_diff_x16.png` is the absolute difference of the two PNGs times 16: black except the top bar's
  numbers (fps 22 against 20; max 111 there). The menu, the sidebar and the minimap are byte-equal.
* `draw_calls_game_frame.jpg`: the GPU test `gpu::hud_draw_calls` (software adapter, 1280 x 720): the game's own frame
  (`Hud::frame_from`) with the top bar, a build line, the sidebar with the build pictures, a production line, a
  mission note, the minimap with fog, dots and its view frame, a ring and a bar on the world layer, a cursor, and the
  pause menu over it. **1 UI draw call.**
* `atlas_1024.png`: the game's atlas after that test (1024 x 1024; opaque texels in colour, the rest as their alpha in
  grey): the four materials and the white texel top left, the minimap's slot (258 x 258), the build pictures of one
  faction (picture and mask), the cursors, the glyphs of both faces. About half the rows are free.

Draw calls of the UI, printed by the game (a scratch print of `UiRenderer::draw_calls` per frame, not committed), the
same scene and binary pairs as above: **5 before, 1 after**, in every frame, with and without the pause menu. Texels
uploaded per frame after: the whole atlas (1,048,576) on the first frame, 0 on most frames, 140 to 165 when new glyphs
come in (the fps and tick numbers); a fog or ore update of the minimap uploads its slot, 66,564 texels (258 x 258), where
before every change of anything in the atlas uploaded the whole atlas and the minimap had its own 256 x 256 texture.
