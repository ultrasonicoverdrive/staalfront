# WP11.17m-4: painted cards and tile states

Made on the software adapter. The HUD pictures come from `hud_pictures::the_hud_wears_the_colour_of_each_side` of `sf_game` (`--test gpu`) with `SF_SAVE_SHOTS=<dir>`, through the drawing path of the game; the state of
the queue, the credits, the clock and the messages are example values, set so that every state of a tile is in one picture. The match under the HUD is the first player's, also under the HUD of the other side, so the
team colour is red in both.

* `cards_<side>_before`, `cards_<side>_after`: the masters of `assets/ui/pictures` with a red team colour laid over them, on `main` and here.
* `hud_<side>_1920x1080`, `hud_<side>_1366x768`: the whole HUD. `hud_<side>_scale2`: the same at 1920 x 1080 with a UI scale of 2.
* `decks`: the four decks cut out, at 1920 x 1080 (above, enlarged) and 1366 x 768.
* `queue_percent_80`: the selection panel at 1366 x 768 with the front of the queue at 80 %, being built (above) and waiting for credits (below), three times enlarged.
* `swimming_trucks`: the masters of the two that swim, three times enlarged, without a team colour.
