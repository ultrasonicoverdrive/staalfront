# WP11.17i-2: the HUD, second part

Made by the GPU test `hud_pictures` (`SF_SAVE_SHOTS=<dir>`, software adapter), through the same drawing path as the game. The size is in the name.

* `one_unit_*`: a rifleman, picture on its dark plate (filtered to its exact size, 1:1), name, health, state.
* `idle_factory_*`: a barracks with nothing queued; at 1280 x 720 its name has no room beside a picture, so the picture gives way.
* `enemy_inspected_*`: an enemy's rifleman: the Veyran model in its owner's colour, the tag, no orders.
* `mixed_group_*`: nine selected, a picture and a count for each kind, health bar under each.
* `full_queue_*`: a vehicle factory with a full queue: status, rally, next, queue tiles with the front item's percent in the strip.
* `factory_selected_*`, `nothing_selected_*`, `tooltip_waiting_*`: the other states of the first part under the new look.
* `ui_scale_2_*`: UI scale 2; the panel gives way to the text readout where it does not fit. `wide_window_3440x1440`: the frame centred on a wide window.
* `no_hud_1920x1080`: `--no-hud`, the world as it is.
