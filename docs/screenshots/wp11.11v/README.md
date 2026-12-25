# WP11.11v: the start behind the menu

Pictures of `sf_game` on a GTX 1650 (DX12): its own menu and ground, no third-party material. The first three were taken from the window while it ran
(`SF_GPU_TRACE=1`), seconds after the program began; the last one is drawn by a test:

* `window_fill.png`: the window as it is from its first frame, 0.7 s after the start, until the menu comes. The scene, the sound and the UI are being made on threads.
* `menu_before_scene.png`: the menu, usable from 2.6 s; the ground's pipelines are still being made.
* `menu_after_scene.png`: from 8.1 s: the ground can be drawn, and the scene stands behind the menu.
* `loading_screen.png`: a game that was started before its ground is there waits here, Back leaves it. Eight of the nine steps of the set-up are done; the mark moves over the last one, the shaders of the
  ground. From `gpu::menu_screenshot::the_window_keeps_its_colour_when_the_menu_comes_before_the_scene` (`SF_SAVE_SHOTS`), not from the window.

Times differ from run to run with the load of the machine (the traces in the PR text).
