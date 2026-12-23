# WP11.11l2: small-arms glow

Game window, release build, map `m1`, 1600 x 900 points, camera zoom 0.05, focus on four riflemen of each faction
(Meridian red scarf, Veyran blue) 3 to 4 cells apart; `sf_game --match FILE --shots DIR --shots-tick 1 --shots-zooms 0.05
--focus X,Z [--light dusk]`. Each picture is a crop of two runs, left `origin/main`, right this branch, with the tick shown
in the HUD. The screenshot is taken on wall-clock time, so the two halves are not the same tick and the shots of a burst
differ from run to run: the day picture shows the biggest lamps seen in the before runs, the others are smaller.

| Picture | Light | Shows |
|---|---|---|
| `riflemen_day.jpg` | day | before: pale discs round the feet of both riflemen; after: small dim sparks |
| `riflemen_day_2.jpg` | day | a second pair; the disc is dimmer after, not narrower, so it proves little about size |
| `riflemen_dusk.jpg` | dusk | the same at dusk (dusk bloom untouched): dimmer discs, little about size |

Not shown: the rifle flash. The runs drew 1 to 7 frames a second; a new particle is moved by the frame time (at most
0.1 s) before it is first drawn and the flash lives 0.08 s, so it was gone. The discs are hit sparks. The new size of the
flash rests on the numbers (13 to 16 pixels at the default zoom on 1920 x 1080) until someone looks at it in play.

Not shown: a tank flash. The screenshots come about 0.2 s after the first volley, when the 0.14 s tank flash is gone, so
none was caught. Tank, shell and blast effects and the bloom gain are not changed by this package.
