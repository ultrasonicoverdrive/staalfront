# Neutral buildings, map objects, extra infantry: plan (Fable low, 17-12-2026, read-only)
Decision (mine, 17-12): ore crystals blue-grey, re-tint flecks + minimap in the same game PR (list moved pins).
Key facts: 11.12l l0/l1 not built yet (all waits on them); no 11.13 work exists; neutral_ files: no team, fully
opaque; network_ files (automated_gun, unmanned_artillery) need team; named remains (_burnt_out/_destroyed/_rubble)
unwired, generic rubble 60 s; fuel depot death blast unapplied (11.14f); bridge = terrain type 5, bridge_segment
entity unused and would block; ore = terrain type 4 + amount, ore_field entity unused.
Objects: relay 2600 tris, fuel depot 2900 (+burnt_out wear 3), archive 5200 (+ruin), generator 1900 (fit 4x4 m),
evidence crate 700, automated gun 2400 (team, turret node), unmanned artillery 3000 (team off-net, barrel clearance),
bridge modules 4 m self-tiling pony truss, rail gauge 1435, 7 sleepers/4 m, trench props 4 shapes indestructible.
Rail yard props: track straight/curve/buffer, box_car 3x1 (+_ns kind, own track, fallen = wreck, Sink then Roll),
crate_stack_tarp, barrier_gate, guard_hut, water_tower (Tip), loading_platform.
Ore: per-cell hashed crystal instances (presentation only) driven by OreView fill levels.
Infantry: sniper ghillie = opaque skinned shell + rag strips; neutral technician/civilian armband plain cloth;
prone clips built in 11.13e, shown only with cover+prone sim posture.
Packages: n1 kit additions (Sonnet 7h) -> n2a depot+burnt, generator, crate (8h) -> n2b relay, archive (8h) ->
u trench+rail yard props+data (10h) -> n3 guns (7h) -> n4 bridge/rail_spur/ore models (6h); game: ore crystals +
bridge dressing (slot A after join, 6h); 11.14l remains add-on (HEAVY +4h); Roll fall style (3h); 11.13c/g and 11.13e
add-ons (6h+5h); sim: death blast (11.14f), walk-over bridge [xhigh] 10-14h, cover+prone [xhigh]. Wrecks v6 n5 4h.
