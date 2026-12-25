# WP11.19c: the bridge on the map, and lower water

1920 x 1080, made on a GTX 1650 by the engine's own renderer with the ignored picture test `the_bridges_and_the_banks`
(`SF_SAVE_SHOTS=<dir> cargo test -p sf_game --test gpu bridge_pictures::the_bridges_and_the_banks -- --ignored --test-threads 1`),
the shipped look, after the round that brought the frame cost down. The same pictures before and after that round differ by at most 1 of 255 in at most 29 pixels.

| Picture | Shows |
|---|---|
| `m2_day_012.jpg`, `m2_day_030.jpg`, `m2_day_060.jpg` | the south bridge of `m2` by day at zoom 0.12, 0.30 and 0.60 |
| `m7_day_012.jpg`, `m7_day_030.jpg`, `m7_day_060.jpg` | a bridge of `m7` that runs north to south, the same zooms |
| `m2_dusk_030.jpg` | `low_dusk` at zoom 0.30 |
| `corner.jpg` | the corner of the bridge at zoom 0.12, with the tufts and the mud down to the waterline |
| `boat_through.jpg` | a gunboat that goes through the bridge: it stands on the deck |
| `shipyard.jpg` | a shipyard on the outermost cells of the land |
| `bank_030.jpg` | the bank of the lake of `m1` at zoom 0.30 |

Known gaps seen in them: a boat climbs onto the deck and hides the kerb (weakest of all); the deck is clean and even, without mud, tracks or wear; at the north end of the bridge
of `m7` the bank lies against the side of the deck for one cell, with a square end and no kerb; no reeds on the banks.
