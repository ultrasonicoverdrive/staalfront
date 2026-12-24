# WP11.20w-1: cheaper and better woods

Made by the GPU test `foliage_gpu` of `sf_render` on the software adapter (not by the game: no display was available
for the game), 1920x1080 cut to the middle, 4 samples, the `day` light with its sun shadow, one pine, oak, sapling and
hedge (left to right) 7 m apart on flat ground, each on the level its own switch sizes give at that zoom.

* `plants_zoom_<z>_before_above_after_below.jpg`: zoom 0.12, 0.30 and 0.60. Above the files of main, below these files.
  At 0.30 the trees are on their finest level in both (the look is the same, the oak now has its trunk up into the crown and
  limbs); the hedge is on level 1. At 0.60 (cut to the middle and enlarged four times) the trees of these files are on level 1 and the hedge on
  level 2. Above, the trees are still on the old **level 0** (it held down to 60 px; the oak is about 88 px there, the
  pine 74): what is seen is that the finest level thins out and gets holes when it is drawn small, where the new level 1 is full.
  The hedge is on level 2 in both: a few dots before, a strip now.
* `level_change_<tree>_zoom_steps.jpg`: six zoom steps round the zoom where the oak and the pine (both 0.540) change
  from level 0 to level 1, three on each level, on black, enlarged twice. The mean colour and the cover do not jump (1.6 and 0.008
  across the change for the oak); the shape does: level 1 has no visible trunk and its crown is made of clumps.

Made with `SF_ASSETS_BEFORE=<main's assets> SF_SAVE_SHOTS=<dir> cargo test -p sf_render --test gpu -- the_pictures_of_the_plants_before_and_after`
and `SF_SAVE_SHOTS=<dir> ... -- a_tree_changes_level`.
