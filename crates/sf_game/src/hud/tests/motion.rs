//! The motion of the HUD (WP11.17m-6, `docs/rules/hud.md`, "Motion"), at clocks the tests give: what moves is where the
//! table says at that time, the same film twice is the same, and without a clock nothing moves.

use super::*;
use crate::hud_motion::shipped as motion;
use sf_ui::Texture;
use sf_ui::draw::Vertex;

const SIZE: (u32, u32) = (1920, 1080);
/// A clock at which the slow wave of the chosen tile stands at its full light.
const START: u64 = 160_000;

/// One frame at `ms`, or without a clock.
fn play(hud: &mut Hud, ms: Option<u64>, input: UiInput, stats: &HudStats) {
    let stats = HudStats {
        motion_ms: ms,
        ..stats.clone()
    };
    run(hud, SIZE, 1.0, input, stats);
}

fn quiet(hud: &mut Hud, ms: u64, stats: &HudStats) {
    play(hud, Some(ms), UiInput::default(), stats);
}

fn pointer(at: (f32, f32)) -> UiInput {
    UiInput {
        cursor: Some(at),
        ..UiInput::default()
    }
}

/// All that is drawn but the map with its beam.
fn drawn(hud: &Hud) -> Vec<(Vec<Vertex>, Option<sf_ui::BoxParams>)> {
    hud.drawn_for_test()
}

fn slot(hud: &Hud) -> Rect {
    hud.layout().unwrap().selection_slot.unwrap()
}

/// The plate of the selection in the last frame, and its alpha.
fn plate(hud: &Hud) -> Option<(Rect, u8)> {
    let (slot, list) = (slot(hud), hud.ui.draw_list());
    let quads = list.vertices.chunks_exact(4);
    let mut plates = quads
        .filter(|q| q[0].texture() == Texture::Box)
        .filter(|q| list.boxes[q[0].index()].is(&material().block))
        .map(|q| (list.boxes[q[0].index()].rect(), q[0].color[3]))
        .filter(|(r, _)| slot.contains(r.center().0, r.center().1));
    plates.next()
}

fn unit(health: u32) -> HudStats {
    HudStats {
        selected: 1,
        panel: Some(Panel::One(one("rifleman", Some((health, 100)), None))),
        ..sidebar_stats()
    }
}

/// The first frame with a clock is the frame without one: nothing flies in when a match begins. After a change,
/// once every time of the table is over, the frame is the one without a clock again; and "Reduce motion" in the
/// middle of a movement puts everything at its end in that frame.
#[test]
fn at_rest_the_hud_is_the_one_without_motion() {
    let (from, mut to) = (full_stats(), full_stats());
    to.panel = Some(kinds(3));
    to.commands = Some(bar(false, true));
    to.alert = Some("Base under attack".to_owned());
    to.sidebar.as_mut().unwrap().credits = Some(4000);
    let mut hud = hud_with_minimap();
    // The letters of both, so that the atlas is the same from here on.
    play(&mut hud, None, UiInput::default(), &to);
    let end = drawn(&hud);
    play(&mut hud, None, UiInput::default(), &from);
    let begin = drawn(&hud);
    quiet(&mut hud, START, &from);
    assert!(drawn(&hud) == begin, "the first frame moves");
    quiet(&mut hud, START + 20, &to);
    assert!(drawn(&hud) != end, "nothing moves");
    quiet(&mut hud, START + 60, &to);
    quiet(&mut hud, START + 1600, &to);
    assert!(drawn(&hud) == end, "something still moves");
    quiet(&mut hud, START + 1620, &from);
    play(&mut hud, None, UiInput::default(), &from);
    assert!(drawn(&hud) == begin, "it moves without a clock");
}

/// A new scene begins as the first one did: in the middle of the old one's movements (a plate that is there, the foot
/// on its way to another tab, the credits counting) the first frame after [`Hud::reset_sidebar`] is the one without a
/// clock, and so are the next ones. Without the reset the old plate, the foot and the credits move on.
#[test]
fn nothing_of_the_old_match_moves_on_into_the_next() {
    let mut old = unit(80);
    old.sidebar.as_mut().unwrap().credits = Some(4000);
    let new = with_credits(10_000);
    for cleared in [false, true] {
        let mut hud = hud_with_minimap();
        // The letters of both, so that the atlas is the same from here on.
        play(&mut hud, None, UiInput::default(), &old);
        play(&mut hud, None, UiInput::default(), &new);
        let rest = drawn(&hud);
        quiet(&mut hud, START, &sidebar_stats());
        hud.show_sidebar_tab(crate::sidebar::Tab::Vehicles);
        quiet(&mut hud, START + 20, &old);
        quiet(&mut hud, START + 120, &old);
        match cleared {
            true => hud.reset_sidebar(),
            false => hud.set_sidebar_state(Default::default()),
        }
        for ms in [140, 160, 200] {
            quiet(&mut hud, START + ms, &new);
            assert_eq!(drawn(&hud) == rest, cleared, "{ms}, cleared: {cleared}");
        }
    }
}

/// The same clocks and the same input give the same frames.
#[test]
fn the_same_film_is_the_same_twice() {
    let film = || {
        let mut hud = hud_with_minimap();
        let mut frames = Vec::new();
        let (none, some) = (sidebar_stats(), unit(80));
        for (i, stats) in [&none, &some, &some, &none, &none, &some]
            .iter()
            .enumerate()
        {
            let input = pointer((1450.0 + 30.0 * i as f32, 940.0));
            play(&mut hud, Some(START + 37 * i as u64), input, stats);
            frames.push(drawn(&hud));
        }
        frames
    };
    assert!(film() == film());
}

/// The plate of the selection rises 12 px to its place in 160 ms and fades in 100 ms where it stood; it takes the
/// pointer from its first frame on in its place, and none once it goes.
#[test]
fn the_plate_of_the_selection_comes_and_goes() {
    let mut hud = hud_with_minimap();
    let (none, some) = (sidebar_stats(), unit(80));
    quiet(&mut hud, START, &none);
    assert_eq!(plate(&hud), None);
    quiet(&mut hud, START + 1000, &some);
    let foot = slot(&hud).bottom();
    let (at, alpha) = plate(&hud).unwrap();
    assert_eq!((at.bottom(), alpha), (foot + 12.0, 0));
    let x = at.center().0;
    assert!(hud.ui.blocks_pointer_at(x, foot - 2.0));
    quiet(&mut hud, START + 1080, &some);
    let (at, alpha) = plate(&hud).unwrap();
    // Half the time of a cubic: seven eighths of the way.
    assert_eq!((at.bottom(), alpha), (foot + 1.5, 223));
    quiet(&mut hud, START + 1160, &some);
    let (at, alpha) = plate(&hud).unwrap();
    assert_eq!((at.bottom(), alpha), (foot, 255));
    quiet(&mut hud, START + 1200, &none);
    assert_eq!(plate(&hud), Some((at, 255)));
    assert!(!hud.ui.blocks_pointer_at(x, foot - 2.0));
    quiet(&mut hud, START + 1250, &none);
    assert_eq!(plate(&hud), Some((at, 32)));
    quiet(&mut hud, START + 1300, &none);
    assert_eq!(plate(&hud), None);
}

/// The alpha of the name on the plate of the selection.
fn name_alpha(hud: &Hud) -> u8 {
    let slot = slot(hud);
    let list = hud.ui.draw_list();
    let ink = material().ink.bone.to_array();
    let quads = list.vertices.chunks_exact(4);
    let own = quads.filter(|q| {
        q[0].texture() == Texture::Atlas
            && slot.contains(q[0].pos[0], q[0].pos[1])
            && q[0].color[..3] == ink[..3]
    });
    own.map(|q| q[0].color[3]).max().unwrap()
}

/// Another thing on the plate: the plate stands, its content comes up in 100 ms. A change of the same thing's
/// health is no other thing.
#[test]
fn another_things_content_comes_up_on_the_standing_plate() {
    let mut hud = hud_with_minimap();
    quiet(&mut hud, START, &unit(80));
    quiet(&mut hud, START + 10, &unit(60));
    assert_eq!(name_alpha(&hud), 255);
    let mut other = unit(80);
    if let Some(Panel::One(thing)) = &mut other.panel {
        thing.id = Some(sf_sim::EntityId::new(2, 0));
    }
    for (ms, want) in [(100, 0), (150, 128), (200, 255)] {
        quiet(&mut hud, START + ms, &other);
        assert_eq!(name_alpha(&hud), want, "{ms}");
        assert_eq!(plate(&hud).unwrap().1, 255, "the plate stands");
    }
}

/// Two kinds of a group that change places as units die leave the content as it stands, in that frame and in the
/// middle of the time a new content takes. A kind that is really gone brings new content.
#[test]
fn a_group_whose_kinds_change_places_does_not_blink() {
    let mut hud = hud_with_minimap();
    let (tank, man) = ("heavy_tank", "rifleman");
    quiet(&mut hud, START, &group_of(&[(tank, 5), (man, 4)]));
    for (ms, group) in [
        (100, [(man, 4), (tank, 3)]),
        (150, [(man, 4), (tank, 3)]),
        (200, [(tank, 3), (man, 2)]),
    ] {
        quiet(&mut hud, START + ms, &group_of(&group));
        assert_eq!(name_alpha(&hud), 255, "{ms}");
    }
    for (ms, want) in [(300, 0), (350, 128), (400, 255)] {
        quiet(&mut hud, START + ms, &group_of(&[(tank, 3)]));
        assert_eq!(name_alpha(&hud), want, "{ms}");
    }
}

/// A hit: the bar goes down in 80 ms, and what it took (nothing yet in the first frame) stands beside it for 250 ms and is gone 400 ms later. The
/// figures say the new health at once. Another unit's health is no hit.
#[test]
fn a_hit_leaves_a_trail_on_the_health_bar() {
    let mut hud = hud_with_minimap();
    hud.ui.record_texts();
    quiet(&mut hud, START, &unit(100));
    let slot = slot(&hud);
    let bed = |hud: &Hud| {
        let mut all = hud.ui.boxes_of(&material().bar_bed).into_iter();
        all.find(|r| slot.contains(r.x, r.y)).unwrap()
    };
    let bed = bed(&hud);
    let trail = |hud: &Hud| -> f32 {
        let color = motion().trail.color.to_array();
        let quads = hud.ui.draw_list().vertices.chunks_exact(4);
        let own = quads.filter(|q| q[0].color == color);
        own.map(|q| q[2].pos[0] - bed.x).sum::<f32>() / bed.w
    };
    assert_eq!(trail(&hud), 0.0);
    for (ms, end) in [(10, 0.0), (90, 1.0), (260, 1.0), (460, 0.7), (660, 0.0)] {
        quiet(&mut hud, START + ms, &unit(60));
        assert!((trail(&hud) - end).abs() < 0.01, "{ms}: {}", trail(&hud));
        assert!(slot_words(&hud).contains(&"60".to_owned()), "{ms}");
    }
    let mut other = unit(20);
    if let Some(Panel::One(thing)) = &mut other.panel {
        thing.id = Some(sf_sim::EntityId::new(2, 0));
    }
    quiet(&mut hud, START + 700, &other);
    assert_eq!(trail(&hud), 0.0);
}

/// The lit figures of the credits in the last frame: which they are, and the left edge of the last one.
fn figures(hud: &Hud) -> (Vec<[f32; 2]>, f32) {
    let ink = &material().ink;
    let at = hud.layout().unwrap().credits;
    let lit = [ink.credits.to_array(), ink.credits_short.to_array()];
    let quads = hud.ui.draw_list().vertices.chunks_exact(4);
    let own: Vec<_> = quads
        .filter(|q| lit.contains(&q[0].color) && at.contains(q[0].pos[0], q[0].pos[1]))
        .collect();
    let right = own.iter().map(|q| q[0].pos[0]).fold(0.0, f32::max);
    (own.iter().map(|q| q[0].uv).collect(), right)
}

fn with_credits(credits: u64) -> HudStats {
    let mut stats = sidebar_stats();
    stats.sidebar.as_mut().unwrap().credits = Some(credits);
    stats
}

/// The credits count to a new number and are there after 300 ms, by however much they changed.
#[test]
fn the_credits_count_in_300_ms_at_most() {
    let mut hud = hud_with_minimap();
    let mut said = |credits: u64| {
        play(&mut hud, None, UiInput::default(), &with_credits(credits));
        figures(&hud).0
    };
    let (half, end) = (said(5500), said(4000));
    quiet(&mut hud, START, &with_credits(10_000));
    quiet(&mut hud, START + 100, &with_credits(4000));
    quiet(&mut hud, START + 250, &with_credits(4000));
    // Three quarters of the way at half the time.
    assert_eq!(figures(&hud).0, half);
    quiet(&mut hud, START + 400, &with_credits(4000));
    assert_eq!(figures(&hud).0, end);
}

/// A click on an item that costs more than there is: the credits take their short colour and shake, 3 px at most,
/// for 180 ms. A click on one that can be paid does nothing to them.
#[test]
fn the_credits_shake_when_they_do_not_suffice() {
    for dear in [true, false] {
        let mut hud = hud_with_minimap();
        let mut stats = with_credits(5000);
        stats.sidebar.as_mut().unwrap().items[0].affordable = !dear;
        quiet(&mut hud, START, &stats);
        let rest = figures(&hud).1;
        let deck = crate::sidebar_layout::layout(window(&hud), 1.0, 4.0, true);
        let mut click = pointer(deck.slot(0).center());
        (click.pressed[0], click.down[0]) = (true, true);
        play(&mut hud, Some(START + 100), click, &stats);
        let short = material().ink.credits_short.to_array();
        let mut most: f32 = 0.0;
        for ms in (110..280).step_by(10) {
            quiet(&mut hud, START + ms, &stats);
            let mut quads = hud.ui.draw_list().vertices.chunks_exact(4);
            assert_eq!(quads.any(|q| q[0].color == short), dear, "{ms}");
            most = most.max((figures(&hud).1 - rest).abs());
        }
        assert_eq!((1.0..=3.0).contains(&most), dear, "{most}");
        quiet(&mut hud, START + 280, &stats);
        assert_eq!(figures(&hud).1, rest);
    }
}

/// An alert comes in from the left and stands within 160 ms; another one comes in in its place; the message under
/// it is where it belongs all the time.
#[test]
fn an_alert_slides_in_within_160_ms() {
    let mut hud = hud_with_minimap();
    let mut stats = sidebar_stats();
    stats.mission_lines = vec!["Hold the bridge".to_owned()];
    quiet(&mut hud, START, &stats);
    let x = hud.layout().unwrap().mission.x;
    let mut start = START;
    for text in ["Base under attack", "Harvester under attack"] {
        stats.alert = Some(text.to_owned());
        start += 1000;
        for (ms, off) in [(0, 24.0), (80, 3.0), (160, 0.0), (900, 0.0)] {
            quiet(&mut hud, start + ms, &stats);
            let plates = hud.ui.boxes_of(&material().alert_plate);
            assert_eq!(plates.len(), 1);
            assert_eq!(plates[0].x, x - off, "{text} at {ms}");
            assert_eq!(hud.ui.boxes_of(&material().text_plate)[0].x, x);
        }
    }
    stats.alert = None;
    quiet(&mut hud, start + 950, &stats);
    assert!(hud.ui.boxes_of(&material().alert_plate).is_empty());
}

/// A tooltip rises 4 px and is there in 120 ms; from one tile to the next it stands; it is gone 80 ms after the
/// pointer left. The light on the tile comes in 90 ms and goes in 140.
#[test]
fn the_tooltip_and_the_light_follow_the_pointer() {
    let mut hud = hud_with_minimap();
    let stats = sidebar_stats();
    quiet(&mut hud, START, &stats);
    let deck = crate::sidebar_layout::layout(window(&hud), 1.0, 4.0, true);
    let on = |i: usize| pointer(deck.slot(i).center());
    let of = |hud: &Hud, look: &sf_ui::BoxLook| -> Vec<(f32, u8)> {
        let list = hud.ui.draw_list();
        let quads = list.vertices.chunks_exact(4);
        quads
            .filter(|q| q[0].texture() == Texture::Box && list.boxes[q[0].index()].is(look))
            .map(|q| (list.boxes[q[0].index()].rect().y, q[0].color[3]))
            .collect()
    };
    let m = material();
    play(&mut hud, Some(START + 100), on(0), &stats);
    let (low, alpha) = of(&hud, &m.tooltip)[0];
    assert_eq!((alpha, of(&hud, &m.tile_hover).len()), (0, 0));
    play(&mut hud, Some(START + 145), on(0), &stats);
    assert_eq!(of(&hud, &m.tile_hover)[0].1, 191, "three quarters");
    play(&mut hud, Some(START + 220), on(0), &stats);
    let (there, alpha) = of(&hud, &m.tooltip)[0];
    assert_eq!((low - there, alpha), (4.0, 255));
    // The next tile: its own light comes while the first one's goes; the tooltip stands.
    play(&mut hud, Some(START + 230), on(1), &stats);
    play(&mut hud, Some(START + 275), on(1), &stats);
    assert_eq!(of(&hud, &m.tooltip).len(), 1);
    assert_eq!(of(&hud, &m.tooltip)[0].1, 255);
    assert_eq!(of(&hud, &m.tile_hover).len(), 2);
    quiet(&mut hud, START + 400, &stats);
    quiet(&mut hud, START + 440, &stats);
    let fading = of(&hud, &m.tooltip)[0].1;
    assert!(fading > 0 && fading < 64, "{fading}");
    quiet(&mut hud, START + 480, &stats);
    assert!(of(&hud, &m.tooltip).is_empty());
    quiet(&mut hud, START + 540, &stats);
    assert!(of(&hud, &m.tile_hover).is_empty());
}

/// The bright foot goes from the last tab to the one that is shown in 160 ms, and is one all the way.
#[test]
fn the_foot_goes_to_the_tab_that_is_shown() {
    let mut hud = hud_with_minimap();
    let stats = sidebar_stats();
    quiet(&mut hud, START, &stats);
    let tabs = crate::sidebar_layout::layout(window(&hud), 1.0, 4.0, true).tabs;
    hud.show_sidebar_tab(crate::sidebar::Tab::Vehicles);
    for (ms, x) in [
        (10, tabs[0].x + 1.0),
        (90, tabs[1].x + 1.0),
        (170, tabs[2].x + 1.0),
    ] {
        quiet(&mut hud, START + ms, &stats);
        let feet = hud.ui.boxes_of(&material().foot);
        assert_eq!(feet.len(), 1, "{ms}");
        assert!((feet[0].x - x).abs() <= 1.0, "{ms}: {:?} for {x}", feet[0]);
    }
}

/// A tile that is being built follows its progress over a tick and never runs back; one that is done lights up for
/// 220 ms, one that is cancelled does not.
#[test]
fn a_tile_follows_its_progress_and_lights_up_when_it_is_done() {
    let light = motion().done.light;
    let lit = |hud: &Hud| {
        let quads = hud.ui.draw_list().vertices.chunks_exact(4);
        let own = quads.map(|q| q[0].color);
        own.filter(|c| c[..3] == light.to_array()[..3])
            .map(|c| c[3])
            .max()
    };
    for (last, done) in [(990, true), (500, false)] {
        let mut hud = hud_with_minimap();
        let with = |permille: Option<u16>| {
            let mut stats = sidebar_stats();
            stats.sidebar.as_mut().unwrap().items[0].progress = permille;
            stats
        };
        let bar = |hud: &Hud| hud.ui.boxes_of(&material().bar_good)[0].w;
        quiet(&mut hud, START, &with(Some(200)));
        let begin = bar(&hud);
        quiet(&mut hud, START + 100, &with(Some(last)));
        assert_eq!(bar(&hud), begin);
        quiet(&mut hud, START + 125, &with(Some(last)));
        let half = bar(&hud);
        quiet(&mut hud, START + 150, &with(Some(last)));
        assert!(begin < half && half < bar(&hud));
        assert_eq!(lit(&hud), None, "not while it is built");
        quiet(&mut hud, START + 200, &with(None));
        assert_eq!(lit(&hud), done.then_some(light.3), "{last}");
        quiet(&mut hud, START + 310, &with(None));
        let faint = lit(&hud);
        assert_eq!(faint.is_some_and(|a| a > 0 && a < light.3 / 2), done);
        quiet(&mut hud, START + 420, &with(None));
        assert_eq!(lit(&hud), None);
        // The next of the same begins at its beginning.
        quiet(&mut hud, START + 430, &with(Some(900)));
        quiet(&mut hud, START + 440, &with(Some(200)));
        assert_eq!(bar(&hud), begin);
    }
}

/// The light of the chosen structure that waits for its place goes between 70 % and all of it, once in 1.6 s.
#[test]
fn the_chosen_structure_breathes_slowly() {
    let mut hud = hud_with_minimap();
    let mut stats = sidebar_stats();
    let deck = stats.sidebar.as_mut().unwrap();
    deck.chosen = Some(deck.items[0].kind);
    let mut light = |ms: u64| {
        quiet(&mut hud, START + ms, &stats);
        let list = hud.ui.draw_list();
        let mut quads = list.vertices.chunks_exact(4);
        let look = &material().tile_chosen;
        let own = quads
            .find(|q| q[0].texture() == Texture::Box && list.boxes[q[0].index()].is(look))
            .unwrap();
        own[0].color[3]
    };
    let got = [0, 400, 800, 1200, 1600].map(&mut light);
    assert_eq!((got[0], got[4]), (255, 255));
    assert!(got[2].abs_diff(179) <= 1, "{got:?}");
    assert!(got[1].abs_diff(217) <= 1 && got[3].abs_diff(217) <= 1);
}

/// A button goes down by a pixel while it is held, with its sign and words; what takes the press does not move.
#[test]
fn a_held_button_goes_down() {
    let mut hud = hud_with_minimap();
    let stats = with_buttons(kinds(2), true);
    quiet(&mut hud, START, &stats);
    let places = |hud: &Hud| {
        let m = material();
        let slot = slot(hud);
        let all = [&m.button, &m.button_hover].map(|l| hud.ui.boxes_of(l));
        let mut all: Vec<Rect> = all.concat();
        all.retain(|r| slot.contains(r.center().0, r.center().1));
        all.iter().map(|r| r.y).fold(0.0, f32::max)
    };
    let slot = slot(&hud);
    let buttons = hud.ui.boxes_of(&material().button).into_iter();
    let mut buttons = buttons.filter(|r| slot.contains(r.x, r.y));
    let last = buttons.next_back().unwrap();
    let mut held = pointer(last.center());
    held.down[0] = true;
    let press = UiInput {
        pressed: [true, false, false],
        ..held
    };
    play(&mut hud, Some(START + 100), press, &stats);
    assert!(hud.take_command_click().is_some(), "it acts at once");
    play(&mut hud, Some(START + 110), held, &stats);
    play(&mut hud, Some(START + 150), held, &stats);
    assert_eq!(places(&hud), last.y + 1.0);
    play(&mut hud, Some(START + 160), pointer(last.center()), &stats);
    play(&mut hud, Some(START + 280), pointer(last.center()), &stats);
    assert_eq!(places(&hud), last.y);
}

/// What motion costs in quads: on the dearest HUD, with the pointer going from tile to tile and to the buttons in
/// 30 ms steps, the frame stays under the guard of the dearest one at rest. One tooltip stands at a time, so the
/// most is the second box of a button or a tile whose light goes.
#[test]
fn motion_stays_under_the_quads_of_the_dearest_hud() {
    let mut most = 0;
    for size in [SIZE, (1366, 768)] {
        let mut hud = hud_with_minimap();
        let stats = |ms: u64| HudStats {
            motion_ms: Some(ms),
            ..dearest_stats()
        };
        run(&mut hud, size, 1.0, UiInput::default(), stats(START));
        let slot = slot(&hud);
        let deck = crate::sidebar_layout::layout(window(&hud), 1.0, 4.0, true);
        let buttons = hud.ui.boxes_of(&material().button).into_iter();
        let mut stops: Vec<_> = (0..10).map(|i| deck.slot(i).center()).collect();
        stops.extend(
            buttons
                .map(|r| r.center())
                .filter(|c| slot.contains(c.0, c.1)),
        );
        stops.push((960.0, 300.0));
        for (i, at) in stops.iter().chain(stops.iter().rev()).enumerate() {
            let ms = START + 30 * (i as u64 + 1);
            run(&mut hud, size, 1.0, pointer(*at), stats(ms));
            most = most.max(hud.ui.draw_list().quad_count());
        }
    }
    println!("the dearest in motion: {most} quads");
    assert!(most < MOST_QUADS_DEAREST, "{most}");
}
