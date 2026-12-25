# WP11.11t: the start behind the menu

Pictures of `sf_game` on a GTX 1650 (DX12): its own menu and ground, no third-party material, taken from the window while it ran
(`SF_GPU_TRACE=1`), seconds after the program began:

* `window_fill.png`: the window as it is from its first frame, 0.7 s after the start, until the menu comes. The scene, the sound and the UI are being made on threads.
* `menu_before_scene.png`: the menu, usable from 2.6 s; the ground's pipelines are still being made.
* `menu_after_scene.png`: from 8.1 s: the ground can be drawn, and the scene stands behind the menu.
* `loading_screen.png`: `--match --loading-screen`: a game started before its ground is there waits on "Loading / Preparing the ground", Back leaves it.

Times differ from run to run with the load of the machine (the traces in the PR text).
