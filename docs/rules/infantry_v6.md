# Infantry of art set v6

WP11.13a. The rifleman of both factions, painted, in one ready stance: `assets/set_v6/meridian_rifleman.glb` and
`veyran_rifleman.glb`. Presentation only: size, footprint, speed and every checksum are those of before. The other infantry
roles still use set v3.

- **Data.** `assets/design/infantry_v6.ron` holds everything: the named joints of the stance, the parts, the palettes and
  the paint. `tools/sf_model_gen/src/v6/infantry` reads and checks it. Write the files with
  `cargo run -p sf_model_gen -- --set v6 --only infantry` (`--check` compares).
- **A part is a loft**: a skin over rings along a path. A ring names its joint, an offset, two half sizes, the last level
  that keeps it and the material up to the next ring. A limb is one bent tube, so knees and elbows have no gap or ball.
- **Levels.** 1500 / 250 / 60 triangles at most. The start zoom (0.30) shows level 1, about 35 px a man; level 0 comes in
  closer. Pouches, straps, belt, canteen, magazine, nose and chin strap are level 0 only. Level 2 keeps the body, the
  legs, the helmet, the pack and the rifle; the arms are gone.
- **Widths.** A pixel at the start zoom is about 50 mm, so no limb is thinner than 100 mm there. The rifle is thicker than
  life on purpose.
- **Muzzle.** Every level has an empty node `muzzle` at the barrel tip. The rifle flash starts there instead of at the
  fallback of `effects.ron`.
- **Factions.** Meridian: sand tunic, green-grey trousers, light webbing, olive helmet with a round brim, a bed roll. Veyran: slate cloth, dark
  webbing, a darker flat-topped helmet with a neck skirt, a canister under the pack.
- **Team colour.** Worn paint on the helmet band, both shoulder patches and the pack flap, nowhere else. The mask is
  carried 8 texels into the gaps between the charts, so the small mips of the start zoom keep it. At levels 0 and 1 it is
  7 to 12 % of what the camera sees, over eight headings (`fast::infantry::the_team_mask_shows_from_above`).
- **Readability.** The Meridian cloth lies between two grounds: a warmer or lighter cloth comes too close to the cracked
  earth (limit 12, now 13.05 at the worst), a greener one to the hazed grass. Measure with `terrain_readability` after
  every change of the palette.
- **Not there yet.** No skeleton and no clips: the figure slides when it walks and does not fall when it dies.
