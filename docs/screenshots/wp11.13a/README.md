# WP11.13a: the painted rifleman

Game window, release build, map `m1`, 1600 x 900 points: `sf_game --match scene.ron --shots DIR --shots-tick 1
--shots-zooms Z --focus 212,126 [--light dusk]`. Left or upper: set v3 (the riflemen of `unit_defs.ron` pointed back at the set v3 files, everything else of this head, so the ground is the same in both); right or lower: this package. Every picture but `firing.jpg` is of the files of the head
that carries it. The game shots of the second round are of the development build. The men fire at tick 1, so some shots show a flash or the glow of a hit.

| Picture | Shows |
|---|---|
| `day_before_after.jpg`, `dusk_before_after.jpg` | the start zoom (0.30, level 1) on top, zoom 0.05 (level 0) below |
| `start_zoom_pixels.jpg` | a Meridian and a Veyran man at the start zoom, every screen pixel enlarged four times; rows: day before, day after, dusk before, dusk after |
| `levels.jpg` | a plain CPU viewer, not the game's light (one lamp, back faces culled as the game culls them, so an open end or a triangle wound inward would show as a hole; the team areas in a plain red and blue, brighter than the game's worn paint). Per faction: level 0 from four sides, level 1 from the front, from behind and from the game's pitch of 52.6 degrees, level 2; below them the size of the start zoom enlarged three times, levels 0, 1 and 2, four sides each. The shipped files of this head |
| `fix_round_level1.jpg` | the start zoom (level 1), every screen pixel enlarged 7 times, four men (rows), day (left two columns) and dusk (right two): in each pair the files of the first round after the review (shoulders, bed roll and boot heels open at level 1) and the files now (closed). The difference is a few dark pixels at the shoulder |
| `firing.jpg` | a Meridian rifle flash at the barrel tip (day, `--shots-tick 17`, zoom 0.05, enlarged twice). **Not redone in the second round:** three runs caught the glow of hits but no flash. It shows the files of the first round after the review; the muzzle node did not move (`the_muzzle_is_at_the_barrel_tip_at_every_level`) |
| `hud_before_after.jpg` | the build pictures of both factions at the three sizes, before (upper row) and after, without the team tint, on mid grey |

What is weaker than before: the old red and blue scarves were larger and brighter patches. The team colour is now muted
and worn as asked, about a tenth of the visible area; seen from the side that is in shade, the red reads as dark red.
The men are static: they slide when they walk.
