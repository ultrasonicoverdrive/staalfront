//! The dust of a structure that comes down and when its rubble burns (WP11.14l-3), through the same `FxPlayer` the game
//! calls, and what the fog hides of it. Above each test is the mutation it is there to catch.

use super::sprite_tests::{now, of, play, player_of, roomy};
use super::tests::vision_snapshot;
use super::*;
use crate::collapse::DustFrom;
use sf_data::sprite_table::SpriteTable;
use sf_render::FlatGround;
use sf_render::sprite::SpriteInstance;
use sf_sim::{Cell, Footprint, PlayerId, Tick, WreckKind, WreckView};

const LONG: u64 = 1200;

/// Rubble of `owner` on (`x`, `y`) and the cells after it, `lain` ticks old.
fn rubble(owner: u8, (x, y): (u32, u32), (width, height): (u8, u8), lain: u64) -> WreckView {
    let two = sf_math::Fx::from_int(2);
    let middle = |at: u32, n: u8| sf_math::Fx::from_int((2 * at + u32::from(n)) as i32) / two;
    WreckView {
        kind: WreckKind::Rubble,
        unit: sf_sim::Kind(UnitDefs::embedded().kind_of("power_plant").unwrap()),
        owner: PlayerId(owner),
        pos: sf_math::Vec2::new(middle(x, width), middle(y, height)),
        facing: sf_math::Facing::default(),
        size: sf_math::Fx::ZERO,
        footprint: Some(Footprint { width, height }),
        anchor: Some(Cell::new(x, y)),
        born: Tick(1000),
        ticks_left: LONG - lain,
        lifetime: LONG,
    }
}

fn show(p: &mut FxPlayer, wrecks: Vec<WreckView>, lain: u64, ground: &dyn Ground, f: &FxFrame) {
    let (views, table) = super::tests::damaged_views(&[]);
    let mut snap = SimSnapshot::of_views(views, table);
    snap.set_tick_for_test(1000 + lain);
    snap.set_wrecks_for_test(wrecks);
    p.frame_with(&snap, ground, &NoAnchors, f);
}

/// The cloud `lain` ticks after the death of one structure on (1, 1), for a player who has seen nothing before.
/// The rubble gives off no smoke of its own, which has the same entry.
fn cloud(size: (u8, u8), lain: u64, f: &FxFrame) -> FxPlayer {
    let mut table = roomy();
    table.flames.rubble.emitters.clear();
    let mut p = player_of(&table);
    let one = vec![rubble(0, (1, 1), size, lain)];
    show(&mut p, one, lain, &FlatGround::default(), f);
    p
}

fn dust(p: &FxPlayer) -> Vec<SpriteInstance> {
    of(p, "dust")
}

/// Mutations: all pieces in the middle; a side without dust; no way outward; as many for a small as for a large one.
#[test]
fn the_dust_starts_low_along_all_four_sides_and_rolls_outward() {
    let long = f32::from(4u8) * METRES_PER_CELL;
    let early = dust(&cloud((4, 4), 5, &now()));
    let mid = 1.0 * METRES_PER_CELL + 0.5 * long;
    let off = |s: &SpriteInstance| (s.pos_scale[0] - mid, s.pos_scale[2] - mid);
    let from_middle = |s: &SpriteInstance| off(s).0.abs().max(off(s).1.abs());
    for (name, on) in [
        ("left", (|(x, z)| -x > z.abs()) as fn((f32, f32)) -> bool),
        ("right", |(x, z)| x > z.abs()),
        ("far", |(x, z)| -z > x.abs()),
        ("near", |(x, z)| z > x.abs()),
    ] {
        assert!(early.iter().filter(|s| on(off(s))).count() >= 3, "{name}");
    }
    for s in &early {
        assert!(
            from_middle(s) >= 0.5 * long - 1e-3,
            "round the house, not in it"
        );
        assert!(s.pos_scale[1] < 3.0, "low");
    }
    let mean =
        |list: &[SpriteInstance]| list.iter().map(from_middle).sum::<f32>() / list.len() as f32;
    let later = dust(&cloud((4, 4), 26, &now()));
    assert!(mean(&later) > mean(&early) + 1.0);
    assert!(dust(&cloud((1, 1), 5, &now())).len() * 2 < early.len());
}

/// Mutations: the second ring with the first; the dust stays; the chunks hang in the air.
#[test]
fn a_second_ring_follows_and_after_the_last_row_nothing_is_left() {
    let looks = &crate::wreck_looks::WreckLooks::shipped().collapse;
    let rings: Vec<_> = looks
        .dust
        .iter()
        .filter(|d| d.entry == "wisp" && d.from == DustFrom::Sides)
        .collect();
    assert_eq!(rings.len(), 2);
    let first = rings[0].delay_ms + rings[0].jitter_ms;
    let both = rings[1].delay_ms + rings[1].jitter_ms;
    assert!(first <= rings[1].delay_ms, "one after the other");
    let at = |ms: u32| u64::from(ms * sf_math::TICKS_PER_SECOND / 1000) + 1;
    let n = |lain| of(&cloud((4, 4), lain, &now()), "wisp").len();
    let ring = 16.0 * METRES_PER_CELL / rings[1].every_m;
    assert!(n(at(both)) - n(at(first)) >= ring as usize);
    let end = (looks.dust_seconds() * sf_math::TICKS_PER_SECOND as f32).ceil() as u64;
    assert!(
        (60..=80).contains(&end),
        "about three and a half seconds: {end}"
    );
    let left = cloud((4, 4), end + 1, &now());
    for entry in ["dust", "wisp", "chunk"] {
        assert!(of(&left, entry).is_empty(), "{entry}");
    }
    let height = |lain| {
        let c = of(&cloud((4, 4), lain, &now()), "chunk");
        c.iter().map(|s| s.pos_scale[1]).fold(0.0, f32::max)
    };
    assert!(height(14) > 1.0 && height(32) < 0.5 * height(14));
}

/// Mutation: the height of the middle for all of them.
#[test]
fn the_dust_stands_on_the_ground_under_it() {
    #[derive(Debug)]
    struct Slope;
    impl Ground for Slope {
        fn height(&self, x: f64, _: f64) -> f64 {
            x
        }

        fn raycast(&self, _: sf_render::glam::DVec3, _: sf_render::glam::DVec3) -> Option<f64> {
            None
        }

        fn max_height(&self) -> f64 {
            256.0
        }
    }
    let mut p = player_of(&roomy());
    show(
        &mut p,
        vec![rubble(0, (1, 1), (4, 4), 2)],
        2,
        &Slope,
        &now(),
    );
    let low = dust(&p);
    assert!(low.len() > 5);
    for s in low {
        assert!((s.pos_scale[1] - s.pos_scale[0]).abs() < 3.0, "{s:?}");
    }
}

/// Mutation: anything kept from the frames before.
#[test]
fn the_same_tick_gives_the_same_dust_whatever_came_before() {
    let one = |lain| vec![rubble(0, (1, 1), (3, 4), lain)];
    let flat = FlatGround::default();
    let half = FxFrame {
        alpha: 0.5,
        ..now()
    };
    let mut fresh = player_of(&roomy());
    show(&mut fresh, one(55), 55, &flat, &half);
    let mut played = player_of(&roomy());
    for lain in 1..55 {
        for alpha in [0.2, 0.9] {
            let f = FxFrame { alpha, ..now() };
            show(&mut played, one(lain), lain, &flat, &f);
        }
    }
    show(&mut played, one(55), 55, &flat, &half);
    // The smoke of the rubble too: what lies has no memory.
    assert_eq!(
        format!("{:?}", played.sprites_and_lights().0),
        format!("{:?}", fresh.sprites_and_lights().0)
    );
    assert!(!of(&fresh, "wisp").is_empty() && !of(&fresh, "flame").is_empty());
    let next = cloud((3, 4), 20, &now());
    let fresh = cloud((3, 4), 20, &half);
    assert_ne!(
        format!("{:?}", dust(&next)),
        format!("{:?}", dust(&fresh)),
        "it moves between two ticks"
    );
}

/// Mutations: the budget of the dust not kept; a piece drawn larger than it is counted.
#[test]
fn many_collapses_stay_within_the_budget_of_the_dust() {
    let looks = &crate::wreck_looks::WreckLooks::shipped().collapse;
    let f = play(0.17, 86.0, 80.0);
    let fill = |n: u32, lain: u64| {
        let mut p = player_of(&roomy());
        let all = (0..n).map(|i| rubble(0, (14 + 3 * (i % 5), 14 + 3 * (i / 5)), (3, 3), lain));
        show(&mut p, all.collect(), lain, &FlatGround::default(), &f);
        p.sprites.as_ref().unwrap().drawn_px(&f) / (1920.0 * 1080.0)
    };
    for lain in [4, 8, 12] {
        let (one, many) = (fill(1, lain), fill(20, lain));
        assert!(one > 0.0 && many > one, "{lain}: {one} {many}");
        // A puff is counted before it is made smaller for the budget; then more of it lies on the screen.
        assert!(many < 1.1 * looks.dust_fill_screens, "{lain}: {many}");
    }
}

/// Mutations: the first ones take all the room; a piece that is in or out by what is in the air; no thinning.
#[test]
fn five_large_collapses_share_the_room_evenly() {
    let f = play(0.17, 98.0, 80.0);
    let at = |lain| {
        let mut p = player_of(&roomy());
        let all = (0..5).map(|i| rubble(0, (15 + 4 * i, 18), (3, 4), lain));
        show(&mut p, all.collect(), lain, &FlatGround::default(), &f);
        p.sprites.as_ref().unwrap().cloud_places()
    };
    // Every row has begun and none has ended.
    let places = at(10);
    let mut counts = std::collections::BTreeMap::new();
    for (of, _) in &places {
        *counts.entry(of[0] as i32).or_insert(0) += 1;
    }
    assert_eq!(counts.len(), 5, "each has dust");
    let (least, most) = (counts.values().min(), counts.values().max());
    assert!(*least.unwrap() >= 85 && most.unwrap() - least.unwrap() <= 12);
    assert_eq!(places, at(12), "the same pieces two ticks later");
}

/// Mutation: a collapse off the screen takes room from one on it.
#[test]
fn what_falls_off_the_screen_takes_no_room() {
    let f = play(0.17, 78.0, 80.0);
    let run = |far: u32| {
        let mut all: Vec<_> = (0..far)
            .map(|i| rubble(0, (150 + 6 * i, 150), (4, 5), 10))
            .collect();
        all.push(rubble(0, (18, 18), (3, 4), 10));
        let mut p = player_of(&roomy());
        show(&mut p, all, 10, &FlatGround::default(), &f);
        p.sprites.as_ref().unwrap().cloud_places()
    };
    assert!(!run(0).is_empty());
    assert_eq!(run(6), run(0));
}

/// Mutations: the dust is there at full size at once, or goes at once; the fires give up nothing for it; a piece drawn
/// larger than it is counted.
#[test]
fn the_standing_fires_make_room_for_dust_little_by_little() {
    let mut table = SpriteTable::embedded();
    // So small a share that the fires alone fill it.
    table.fill.max_fill_screens = 1.9;
    let screen = 1920.0 * 1080.0;
    let mut fires = Vec::new();
    let mut taken = Vec::new();
    let mut drawn = Vec::new();
    for lain in 0..90 {
        for alpha in [0.5, 1.0] {
            let f = FxFrame {
                alpha,
                ..play(0.17, 80.0, 74.0)
            };
            let mut all: Vec<_> = (0..15)
                .map(|i| rubble(0, (16 + 2 * (i % 5), 16 + 2 * (i / 5)), (2, 2), 100 + lain))
                .collect();
            all.push(rubble(1, (18, 17), (4, 4), lain));
            // Nothing is kept from frame to frame.
            let mut p = player_of(&table);
            show(&mut p, all, 100 + lain, &FlatGround::default(), &f);
            let book = p.sprites.as_ref().unwrap();
            let [a, b] = book.standing_and_dust_px();
            fires.push(a / screen);
            taken.push(b / screen);
            drawn.push(book.drawn_px(&f) / screen);
        }
    }
    let most = collapse_looks().dust_fill_screens;
    assert_eq!((taken[0], taken[taken.len() - 1]), (0.0, 0.0));
    assert!(taken.iter().any(|t| *t > 0.95 * most));
    // A fortieth of a second a step: not in one, but in about twenty.
    assert!(taken.windows(2).all(|t| (t[1] - t[0]).abs() < 0.15 * most));
    assert!(
        fires
            .windows(2)
            .all(|t| (t[1] - t[0]).abs() < 0.2 * fires[0])
    );
    let share = table.fill.max_fill_screens * table.flames.share;
    assert!(fires.iter().zip(&taken).all(|(a, b)| a + b < 1.001 * share));
    // Pieces are counted before they are made smaller; then more of them lies on the screen.
    let largest = drawn.iter().copied().fold(0.0, f32::max);
    assert!(largest < 1.15 * share, "{largest} of {share}");
    let least = fires.iter().copied().fold(f32::MAX, f32::min);
    assert!(least < 0.6 * fires[0]);
    assert!(fires[fires.len() - 1] > 0.8 * fires[0]);
}

/// Mutation: the dust not taken off the share of the standing fires (they would eat what shots and hits have).
#[test]
fn dust_and_fires_together_leave_the_fight_its_share() {
    let mut table = SpriteTable::embedded();
    let entries = super::sprite_tests::entries();
    let f = play(0.17, 80.0, 74.0);
    let screens = |table: &SpriteTable, young: u64| {
        let mut p = player_of(table);
        let mut all: Vec<_> = (0..15)
            .map(|i| rubble(0, (16 + 2 * (i % 5), 16 + 2 * (i / 5)), (2, 2), 100))
            .collect();
        all.push(rubble(1, (18, 17), (3, 3), young));
        show(&mut p, all, 100, &FlatGround::default(), &f);
        let px =
            |s: &SpriteInstance| s.fill_px(&entries[s.anim[0] as usize], f.view_proj, (1920, 1080));
        p.sprites_and_lights().0.iter().map(px).sum::<f32>() / (1920.0 * 1080.0)
    };
    // So small a share that the fires alone fill it.
    table.fill.max_fill_screens = 1.9;
    let share = table.fill.max_fill_screens * table.flames.share;
    for lain in [8, 20] {
        let both = screens(&table, lain);
        // A little of it lies past the edge of the screen, where it costs nothing.
        assert!(both < 1.25 * share, "{both} of {share}");
    }
}

/// Mutations: the rubble burns while the structure still comes down; its fire is there at full size at once.
#[test]
fn the_fire_of_the_rubble_starts_late_and_small() {
    let c = collapse_looks();
    let (from, full) = (c.fire_from_ticks, c.fire_from_ticks + c.fire_grow_ticks);
    let lies = u64::from(from);
    let flames = |lain| of(&cloud((3, 3), lain, &now()), "flame").len();
    for lain in 1..lies {
        assert_eq!(flames(lain), 0, "at {lain}");
    }
    assert!(flames(lies + 2) > 0);
    assert!(c.fire_share(from as f32 + 2.0) < 0.2);
    assert_eq!(c.fire_share(full as f32), 1.0);
    assert_eq!(c.fire_share(from as f32), 0.0);
    // The flames themselves are smaller at first.
    let widest = |lain| {
        let all = of(&cloud((3, 3), lain, &now()), "flame");
        all.iter().map(|s| s.pos_scale[3]).fold(0.0, f32::max)
    };
    assert!(widest(lies + 2) < 0.8 * widest(u64::from(full)));
}

/// Mutations: no question to the fog for the dust, for the shell.
#[test]
fn nothing_comes_down_under_the_fog() {
    let looks = crate::collapse::sandbox_looks();
    let run = |scout| {
        let mut snap = vision_snapshot(scout);
        let before = crate::runner::motions_of(&looks, &snap).count();
        snap.set_wrecks_for_test(vec![rubble(1, (4, 4), (2, 2), 10)]);
        let mut p = player_of(&roomy());
        p.frame(&snap, &FlatGround::default(), &now());
        let drawn = crate::runner::motions_of(&looks, &snap).count() - before;
        (drawn, dust(&p).is_empty())
    };
    assert_eq!(run((5, 5)), (2, false), "in sight: shell, rubble and dust");
    assert_eq!(run((40, 40)), (0, true), "out of sight");
}

/// Not a check: what the dust of one structure covers, in screens, by age and zoom (docs/rules/effects.md).
#[test]
#[ignore = "prints a table"]
fn what_the_dust_covers() {
    let entries = super::sprite_tests::entries();
    for (name, size) in [("2x3", (2, 3)), ("4x4", (4, 4))] {
        for zoom in [0.12, 0.17, 0.30] {
            let f = play(zoom, 84.0, 86.0);
            let fill = [5, 10, 20, 30, 40, 50].map(|lain| {
                let mut table = roomy();
                table.flames.rubble.emitters.clear();
                table.flames.rubble.flames_max = 1;
                table.flames.rubble.flames_min = 1;
                let mut p = player_of(&table);
                let one = vec![rubble(0, (20, 20), size, lain)];
                show(&mut p, one, lain, &FlatGround::default(), &f);
                let px = |s: &SpriteInstance| {
                    s.fill_px(&entries[s.anim[0] as usize], f.view_proj, (1920, 1080))
                };
                let all = p.sprites_and_lights().0;
                let screens = all.iter().map(px).sum::<f32>() / (1920.0 * 1080.0);
                (all.len(), (screens * 100.0).round() / 100.0)
            });
            println!("{name} at {zoom}: {fill:?}");
        }
    }
}
