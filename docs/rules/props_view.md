# Map props drawn (WP11.14i)

The game loads the props a mission names and draws them. Presentation only: nothing here reaches `sf_sim`, no checksum,
no `.expected` and no `golden.rs` constant moved. The sim side is `props.md`.

## Loading

`matchplay::with_props(world, def, defs, assets)` reads `assets/maps/<map>/<def.props>` and gives the world its props through
`sf_bridge::prop_rules` and `World::with_props`, with the kinds of the shipped `prop_defs.ron`. A mission without a `props` field gets its
world back as it was (test `the_demo_match_gives_the_world_its_props_and_a_match_without_a_props_file_is_untouched`: same checksum). A file that
is missing or does not fit is an error naming the file (`a_props_file_that_is_missing_or_wrong_is_an_error_naming_the_file`); the game then does not
start, like any other bad match file. `runner::match_fresh` calls it after `matchplay::configure`, so a loaded game, a replay and a restart build their
world the same way. The demo match `assets/matches/props_demo.ron` (the match m1 plus `maps/m1/props_demo.ron`, 55 props) exists to look at them
close to the base; the matches `m1`, `m1_ai` and `m2_ai` have the props of their map (WP11.14g, `props.md`). No pinned scenario reads it.

## The table once, then what changed (no copy per frame)

* The snapshot carries **no** props. `prop_events::table_of(&world)` reads every prop once when the sim thread is made (a new game or a loaded one) and
  again after a jump of a replay; the main thread takes it with the first `SimHandle::drain_props` after (`runner::take_props` installs it in the
  `PropBook`).
* After every `World::step` (not in a jump) the sim thread calls `prop_events::record`: for every prop of the tick's `PropReport` (hurt or fallen) one
  `PropEvent { tick, index, hp, fell }`, the prop's state now. A second event of the same prop **replaces** the first, so the queue holds at most
  one entry per prop and drops none. This is the difference from the effects queue `FxQueue` (cap 4,096, drops the oldest). Test
  `events_taken_a_few_ticks_at_a_time_leave_the_book_as_the_world_is`: the real shelling of `props_shelling`, the main thread taking the queue every
  7th tick, ends with every prop's hit points and fall direction equal to the world's. `a_prop_keeps_its_newest_event_and_nothing_is_dropped`: 20,000 props,
  none dropped.
* `the_sim_thread_gives_the_table_once_and_then_only_what_changed`: the first drain has the table, the second nothing, then only events.
* A world without props pays nothing: the sim thread checks `prop_count() > 0` before it takes the queue's lock.

## What is drawn

`PropBook::update(snap, looks)` runs once per new snapshot; `runner::scene_motions_with` adds its motions after the entities, wrecks and ghosts.

* **Last seen.** In a world with vision rules a prop is drawn as the local player **last saw** it. A prop with a visible cell is written into the book as
  it is now; a prop whose cells are only explored (fog) keeps what was last written; a prop whose cells were never explored is not drawn. A tree that falls
  out of sight therefore stands until its cell is seen again (`a_tree_that_falls_out_of_sight_stands_until_its_cell_is_seen_again`: a scout leaves, the tree
  falls, it still stands, the scout returns, the moment the cell is visible it lies). Approximation: a prop on explored ground that the book never saw (a
  loaded game, or a moment lost between two snapshots of a catch-up pass) is taken as it is. Without vision rules every prop is shown as it is
  (`without_vision_every_prop_is_shown_as_it_is`). Props in fog are drawn in their own colours, not the ghost colour.
* **Stage.** A standing prop's stage comes from its hit points over its kind's maximum by the thresholds of `damage.ron` (`Damage::stage`, the one function
  structures use): at or below 660 per mille damaged, at or below 330 heavily damaged. The stage's model is the finished model's file with the suffix of
  `damage.ron` when that file exists; a stage without a file keeps the finished model. Since WP11.12o every destructible kind has a damaged and a heavily damaged model in art set v6
  (`a_prop_takes_the_stage_of_its_hit_points_and_a_fallen_one_lies_where_it_fell` proves the choice with the shipped looks; `docs/rules/props_v6.md`). Smoke on damaged houses: WP11.14j, below.
* **Fallen.** The look of what it left (`fallen` in `prop_looks.ron`: a lying trunk for trees, a low box for broken hedges and fences, rubble for stone and
  houses), turned `direction x 16` steps of 256 (16 directions, step 0 along +x, the way `Facing` counts). It lies at once unless its fall was watched (WP11.14j, below):
  Indestructible kinds have no fallen look.
* **Place and size** (WP11.14g). A tree stands off the middle of its cell, up to 0.35 of a cell along x and along y, and is drawn at 0.85 to 1.15 of its model (a
  sapling 0.75 to 1.15). A rock has less room: a small one stands up to 0.1 of a cell off and is 0.7 to 1.0 of its model, a large one stands in the middle and is 0.9 to 1.02. Both are
  fixed by a hash of its cell (`loose` in `prop_looks.ron`, `Loose::of`), so a wood shows no rows. How
  it is turned was already in the props file. The model, its sun shadow, the fall, what it leaves, the dust and the smoke all take the one place (`Row::at`) and size
  (`Motion::with_size`, which the box, the level of detail and the culling follow). The trunk and the rocks stay inside the cell, and the roots of a broadleaf may
  reach 1.6 m into the next one (`the_rocks_and_the_trunk_stay_inside_the_cell`; a rock is measured by its farthest point from its middle, so at every turn it stays wholly inside, 0 m over the line). A click finds the prop by that cell as before. What joins its neighbours
  (hedge, fence, walls), houses, cliffs and tank traps stand in the middle at the model's size. Test: `trees_stand_loose_in_their_cells_and_hedges_in_the_middle`.
* **Ids.** A prop's id is `(PROP_SLOT_BASE + index, PROP_GENERATION)` = `(1 << 20 + index, u32::MAX - 2)`. `PROP_SLOT_BASE` is `MAX_ENTITIES`, so no
  entity can have the slot; the instancer's level-of-detail state is per slot, so a prop keeps one level for the whole game. `prop_view::prop_index_of(id)` reads
  the index back (force-fire, WP11.14k). A pick of a prop names no entity of the snapshot (`props_in_sight_are_drawn_...`).
* **No icon.** `Motion::with_no_icon` (sf_render): a prop is drawn and picked as a model while models are drawn; it is never an icon, never picked as one and not
  found by the icon part of a drag. In the strategic zoom, where models fade into icons, props therefore fade out and the terrain is left bare (test
  `a_no_icon_motion_is_a_model_and_never_an_icon`). Props are drawn at the structure scale and cast no contact shadow.
* **LOD.** A model prop uses the level-of-detail chain of its pack (`models.ron` `lod_px`, the same as every model); the box fallback has one level.

## `prop_looks.ron`

Compiled in like `wrecks.ron`, checked when parsed and against `prop_defs.ron` (`PropLooks::check_against`): every kind has one look, a destructible kind has
a `fallen` look and an indestructible one none, names and colours exist, models are relative `.glb` paths, heights 1 to 200 tenths of a metre. Each look is a
model (fitted to the kind's footprint like a structure's) or a box of the footprint at `height_tenths` in a palette colour; a model that is missing or does
not load falls back to the box with a warning. The palette (8 colours) goes into the style after the wreck and ghost colours (`PROP_COLOUR_BASE` = 6). The shipped
values are pinned as literals (`the_shipped_prop_looks_are_valid_and_pinned`), each broken edit is refused (`a_broken_prop_looks_file_is_refused`). Since WP11.12o all 13 kinds
name a model of set v6 (`set_v6/neutral_prop_<id>.glb`, `natural_size: true`: made in true metres, not fitted to the footprint); the v5 stand-ins
(one broadleaf model for all trees, boxes for houses, walls and hedges) are gone. A look without `natural_size` is fitted to the footprint as before.
The real looks are WP11.12o (done, see above).

## Scrub and growth (WP12.9-8, picture only)
A map's props file may name `scrub` and `ditches` rectangles (refused when empty or off the map).

* `scrub` in `prop_looks.ron`: a prop of kind `of` (the hedge) inside a `scrub` rectangle is drawn as the listed bushes,
  scattered up to `spread` per mille of a cell, each of its own size and `tone`. All have the prop's id. Seen being
  crushed or shot down the bushes go down with the fall pose of the prop; once down it is the broken hedge.
* `reeds` in `prop_looks.ron`: clusters along both long sides of a `ditches` rectangle (`step`, `gaps`, `tufts`, `bushy`,
  `long`, `wander`, sizes `size` and `bush`), none on or beside a bridge. No prop and no cover; dark in the fog, hidden
  in the shroud. They take the slots from the far end of the dressing range.

## Cost

Numbers in `docs/progress.md` (WP11.14i). Nothing is rebuilt while nothing changes (`rebuilds()` stays; test
`nothing_is_rebuilt_while_nothing_changes_and_the_cost_is_measured`): an idle `update` compares the fog version and a flag. A changed prop rebuilds the
motion list of all props (one pass), a hit that does not change a prop's stage does not.

## Fall, dust and smoke (WP11.14j)

Data: `assets/config/prop_fx.ron` (`sf_game::prop_fx`, checked when parsed and against `prop_defs.ron` and `effects.ron`; shipped values pinned as
literals in `the_shipped_file_is_valid_and_pinned`, each broken edit refused in `a_broken_file_is_refused`). Code: `prop_view.rs` (`PropBook`: the fall state, the
landings, the smoke sources), `fx/props.rs` (`FxPlayer::prop_effects`, called by `Runner::build_effects` before `frame_with`), `sf_render` `Motion::with_fall`
and `posed_matrix`. Tests: `props_view.rs` (the last five), `props_screenshot.rs` (`trees_fall_with_dust_and_a_hurt_house_smokes`), `prop_fx.rs`,
`instancing::tests::a_posed_matrix_tips_about_the_foot_toward_the_facing_and_sinks`.

* **A fall is only played when it is watched.** The event that brings a prop down carries the tick it fell (`PropEvent::tick`). When the book sees a prop go from
  standing to down on a cell the local player sees now, and the snapshot's tick is less than the kind's `ticks` after that tick, the fall is played. A prop that is
  down when it is first seen, a fall seen after its time is over (a table read late, a loaded game) and a fall out of sight (the fog rule above) lie at once, with no
  dust. The pose is a function of the snapshot's tick and the event tick only (`elapsed = tick - fell_tick`), so a replay shows the same fall.
* **Tip and Sink.** While it falls the prop is drawn with the model of the stage it stood in. A `Tip` kind (trees, fence) is turned toward the fall direction and
  tips about its foot up to `tip_degrees`; a `Sink` kind (hedge, walls, houses) keeps its facing and sinks `sink_m` metres. The angle or depth is the end value times
  `p * p` for `p = elapsed / ticks` (it speeds up like a fall). The pose of the tick before and of this tick go into the motion (`Motion::with_fall`) and the
  instancer interpolates them with the frame's alpha, like the position. `posed_matrix` rotates before it scales, so a tipped model is not sheared. A model that stands
  uses the same matrix as before (`model_matrix`), so nothing else moved.
* **Landing.** When `ticks` are over the prop is drawn as what it left and the book files one `Impact` (prop index, middle of the footprint, `dust_count`,
  `dust_radius_m`), if the prop is in sight at that moment. `FxPlayer::prop_effects` takes the impacts every frame (also when it draws nothing, so a landing seen from
  the strategic zoom does not come back as dust) and spawns `dust_count` puffs of `dust_effect` of `effects.ron` (`dust_puff`) in a disc of `dust_radius_m`; at the
  middle zoom the share of `middle_factor`, none at strategic zoom.
* **Smoke.** A kind in `burning` (the houses) that the local player sees now gives off, while it stands in the damaged or heavily damaged stage, the smoke and fire puffs
  and rates `damage.ron` has for a structure (the same ones `FxPlayer::damage_smoke` uses for player structures: `damage_smoke_structure`, `damage_fire_structure`),
  from the middle of the footprint by the fallback rule of `damage.ron`. While it falls it keeps the smoke of its stage. When it lies in ruins it gives off puffs of
  the wreck smoke of `effects.ron` for `rubble_smoke_ticks` after it fell, fading over the last `rubble_fade_fraction`; a house that was already down when the table
  was read (fall tick unknown) does not smoke. Nothing at the strategic zoom, the middle factor at the middle zoom, sources off the screen skipped, at most `max_sources`
  of `damage.ron` in a frame (`prop_smoke_capped` counts the rest). Smoke over a house under fog or shroud is not made.
* **Soft smoke (WP11.11f).** Written when 11.11f was not yet in the branch; `join/look-v2` has it now. The prop puffs go into the same particle pool as
  the damage and wreck smoke (`self.pool.spawn` in `fx/props.rs`), and with the soft smoke on (`FxPlayer::set_soft_smoke`) `frame_with` draws every
  smoke-class particle of that pool as a soft puff (`emit_soft`, `docs/rules/smoke_look.md`), so the prop smoke is soft too; no test pins that for a
  prop. What it does not have yet: anchors of its own (it starts at the fallback place of `damage.ron`) and the effects of particle v2. That port is
  folded into WP11.11q2 (effects). The crater and scorch decals of WP11.11e come from fx events only (`decal_feed.rs`): a prop's fall is not one,
  so a fallen prop leaves no scorch of its own.
* **Cost.** While any fall is being watched the book makes its motions anew every tick (one pass over all props). Numbers in `docs/progress.md` (WP11.14j).
* **Not done.** Splinters, leaves and brick chunks (a debris effect needs entries in `effects.ron` and art decisions); crater and scorch decals; a collapse that turns
  to rubble with a dust ring larger than the fall's dust (the ring is the dust burst, one disc); player structures (11.14l).

## Not done

Debris, crater and scorch decals (WP11.14j follow-up); force fire (WP11.14k); props on the minimap; the AI's view of props (WP11.14h); a game window run of `--match props_demo` (only the
headless renderer was run, see the screenshots).

## Ruins, closed walls and tracks (WP12.8-11)

Picture only; no rule changes.

* **Ruins.** A house inside a `ruins` patch of its map's props file is drawn in its broken stage with its fallen model as
  rubble, darkened by soot, on churned ground (`prop_looks.ron` `ruins`; the ground is the scrub litter). The barns of
  f1_m01 are the one patch. A ruin ignores its damage stage: hitting one changes nothing on the model, only the smoke
  comes. When it falls in sight the broken house sinks, sooted, and the sooted rubble stays where and as it was.
* **Walls.** Where the ends of two neighbouring `joined` props do not meet, a further piece is drawn between them, while
  both stand (`prop_looks.ron` `joined`). On every map with stone walls. A piece takes the damage stage of one end only (the first in cell order), and it is
  gone as soon as either wall starts to fall.
* **Tracks.** At a crossing the wheel bands keep their distance from the middle and fade, and a road gets a second lane
  only from one and three quarters of a lane (`road_map.rs`); the dark colour of the damp strip fades where they end
  (`terrain.wgsl`, no test pins this). The water in the strip is not faded: faded with it too, the roads of
  `standing_water_on_roads_stays_few` hold 0.099 % water, under its floor of 0.1 %; unfaded 0.106 %. On every map with roads. Known gap: where a road swells past
  that, the bands still hook into each other (south-west arm of the crossroads of f1_m01).

## Trees catch fire (WP11.12u)

Picture only; nothing reaches `sf_sim`. Data: `assets/config/tree_fire.ron` (every number of this section). Code:
`tree_fire.rs` (which tree, when), `prop_view.rs` (the look), `fx.rs` (the flames), `fx/props.rs` (splinters).

* **Ignition.** Only sapling, pine and broadleaf. A hit of a heavy damage type, the death of a large body, and a wreck or
  rubble that lies set trees within their radius alight, with their chance, after their delay. Chance and delay are a
  hash of the source's tick and the tree's cell; candidates are let in by (tick, prop). A tree burns once. At most
  `max_burning` burn at once; one more stays green.
* **Look.** The crown goes to the `singe` colour and loses leaves down to `leaves_left_permille` in clumps of about 0.3 m (a hash of
  the place in the model, never of the pixel; their shadows go with them), with flames all
  through it (`crown`, `crown_radius_m`); from `char_at_permille` of the burn the bare black model (`neutral_prop_*_burnt.glb`) stands;
  flames, embers, smoke and light are those of the sprite fires.
  The ground under a tree seen alight or charred gets a scorch mark (`scorch_m`), which fades as every scorch mark. The ground patch of the model itself turns to char with a rim pulled in
  and out, and specks of it glow while the tree burns (`scene.wgsl`; these pattern numbers are shader constants). A charred
  tree that falls lies blackened (`charred_log_dim_permille`); the leaves of a fallen
  model that have no sway weight (most of them) stay, black. Branches
  and splinters fly off a tree in sight that a hit lands close to.
* **Fog.** A fire nobody has seen is not shown. Once seen burning (or seen at all after it caught) the tree is charred
  when it is seen or remembered later.
* **Loaded games, replays.** Nothing is saved. After a load or a jump of a replay every tree is green; the wrecks that
  still lie set theirs alight again from their own tick, what impacts had burnt is green.
