#!/bin/sh
# The pictures of WP11.18c4: shoot.sh <sf_game executable> <folder>, from the root of the repo. Every scene in the day light (clear_day)
# and in the low evening sun: that is the light `low_dusk`; `dusk` is a high warm sun, brighter than the day, and looks like one.
set -e
game=$1
out=$2
here=docs/screenshots/wp11.18c4
base=docs/screenshots/wp11.18c2/base.ron
shot() { # name, match, focus, tick, zooms
    for light in clear_day low_dusk; do
        "$game" --match "$2" --focus "$3" --shots-tick "$4" --shots-zooms "$5" --light "$light" \
            --windowed --resolution 1600x900 --no-hud --shots "$out/$1_$light" >/dev/null 2>&1
    done
}
shot bridge "$here/bridge.ron" 224,118 20 0.30,0.12
shot bridge_end "$here/bridge.ron" 208,118 20 0.12,0.05
shot shore "$here/shore.ron" 208,166 20 0.30,0.12
shot road docs/screenshots/wp11.18c3/road.ron 188,118 20 0.30,0.12
shot base600 "$base" 300,108 600 0.30,0.12
# The door side of the factory lies to the east, its back to the west.
shot factory_door "$base" 330,108 600 0.30,0.12
shot factory_back "$base" 308,108 600 0.30,0.12
# A puddle by the door of the barracks, by the hash of its cell.
shot puddle "$base" 345,112 1 0.12,0.03
# The way of the harvesters from the dock of the refinery to the ore.
shot harvest "$base" 280,117 600 0.30,0.12
