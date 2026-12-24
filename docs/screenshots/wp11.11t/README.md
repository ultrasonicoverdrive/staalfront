# WP11.11t: the start behind the menu

Pictures of `sf_game` on a GTX 1650 (DX12): its own menu and ground, no third-party material, taken from the window while it ran
(`SF_GPU_TRACE=1`), seconds after the program began:

* `menu_first_frame.png`: the window shows the fill and the start menu on the same colour, 3.9 s after the start. Nothing of the scene is there yet.
* `menu_before_scene.png`: 6.5 s after the start: the menu is usable, the ground's pipelines are still being made on their threads.
* `menu_after_scene.png`: 15.5 s: the ground can be drawn, and the scene stands behind the menu.
* `loading_screen.png`: `--match --loading-screen`, 3.3 s: a game started before its ground is there waits on "Loading / Preparing the ground", Back leaves it.

Times differ from run to run with the load of the machine (the traces in the PR text).
