//! The command buttons in the runner (WP11.17m-5): a button sends the commands its key sends, no more and no less;
//! the aim takes the next click and ends as it says; nothing leaves a replay.

use std::path::Path;

use sf_engine::Bindings;
use sf_engine::winit::event::ElementState;
use sf_engine::winit::event::MouseButton as Button;
use sf_engine::winit::keyboard::KeyCode;
use sf_sim::{Command, PlayerId, Tick};

use super::save_tests::{runner, scratch, step_to};
use super::*;

/// The input of a frame with `keys` down and `button` pressed at `at`.
fn frame_of(keys: &[KeyCode], button: Option<Button>, at: (f64, f64)) -> (InputState, ActionState) {
    let mut input = InputState::new();
    input.set_window_size(1280, 720);
    input.cursor_moved(at.0, at.1);
    for &k in keys {
        input.key_event(k, ElementState::Pressed, false);
    }
    if let Some(b) = button {
        input.mouse_button(b, ElementState::Pressed);
    }
    let mut actions = ActionState::default();
    actions.update(&input, &Bindings::builtin());
    (input, actions)
}

/// One frame of the handlers, as the runner calls them; the selection's own is left out (it needs a window).
fn frame(r: &mut Runner, keys: &[KeyCode], button: Option<Button>) {
    let (input, actions) = frame_of(keys, button, (640.0, 300.0));
    let keys = Keys::new(&input, &actions);
    let right_click = RightClick::for_frame(r.build.is_active(), r.mode_is_on());
    r.handle_play_before_selection(&keys, Instant::now());
    r.handle_play_after_selection(&keys, right_click);
}

fn click(r: &mut Runner, button: CommandButton, keys: &[KeyCode]) {
    r.hud.push_command_click_for_test(button);
    frame(r, keys, None);
}

/// The commands of the human so far.
fn sent(r: &Runner) -> Vec<Command> {
    let saved = r.sim.save(std::time::Duration::from_secs(120)).unwrap();
    let ours = saved.log.into_iter().filter(|c| c.player == PlayerId(0));
    ours.map(|c| c.command).collect()
}

/// What `act` sent.
fn sends(r: &mut Runner, act: impl FnOnce(&mut Runner)) -> Vec<Command> {
    let before = sent(r).len();
    act(r);
    sent(r).split_off(before)
}

/// A match with a rifleman and a construction centre of ours and a rifleman of theirs; ours selected.
fn small_match() -> Runner {
    let mission = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/scenarios/trigger_actions_defs/mission_game.ron")
        .canonicalize()
        .unwrap();
    let mut r = runner(&format!("--match {}", mission.display()));
    r.camera.set_viewport(1280, 720);
    r.viewport = (1280, 720);
    let (snap, id) = (r.snap.clone(), man(&r, commands::LOCAL_PLAYER));
    r.selection.click(&snap, Some(id), false);
    r
}

fn man(r: &Runner, owner: PlayerId) -> sf_sim::EntityId {
    let mobile = |v: &&EntityView| {
        v.owner == owner
            && crate::selection::facts(&r.snap, v.id)
                .is_some_and(|f| f.class == sf_sim::UnitClass::Mobile)
    };
    r.snap.views().iter().find(mobile).expect("a man").id
}

fn over_ground(r: &mut Runner) {
    r.hover = Hover::ground(sf_sim::Cell::new(60, 40));
}

/// Stop, hold and scatter: the button sends what the key sends, with the queue key too.
#[test]
fn a_button_that_acts_at_once_sends_what_its_key_sends() {
    let mut r = small_match();
    for (button, key) in [
        (CommandButton::Stop, KeyCode::KeyC),
        (CommandButton::Hold, KeyCode::KeyH),
        (CommandButton::Scatter, KeyCode::KeyX),
    ] {
        for shift in [vec![], vec![KeyCode::ShiftLeft]] {
            let with_key = [shift.clone(), vec![key]].concat();
            let by_key = sends(&mut r, |r| frame(r, &with_key, None));
            let by_button = sends(&mut r, |r| click(r, button, &shift));
            assert_eq!(by_key.len(), 1, "{button:?}");
            assert_eq!(by_button, by_key, "{button:?} {shift:?}");
            assert!(r.aim.is_none());
            assert!(sends(&mut r, |r| frame(r, &[], None)).is_empty(), "once");
        }
    }
}

/// The same orders at the same ticks, once by the keys and once by the buttons: the logs (what a save, a replay and
/// another player's machine get) are equal to the tick and the player, and so is the world after them.
#[test]
fn a_match_by_the_buttons_is_the_match_by_the_keys() {
    let play = |by_button: bool| {
        let mut r = small_match();
        let ground = |x, y| Hover::ground(sf_sim::Cell::new(x, y));
        let on = |id| Hover {
            entity: Some(id),
            ..ground(12, 12)
        };
        let foe = man(&r, PlayerId(1));
        let base = r
            .snap
            .views()
            .iter()
            .find(|v| v.owner == commands::LOCAL_PLAYER && !r.selection.ids().contains(&v.id));
        let base = base.expect("our construction centre").id;
        let shift = [KeyCode::ShiftLeft];
        let orders = [
            (
                CommandButton::Attack,
                Some(KeyCode::KeyF),
                ground(60, 40),
                &[][..],
            ),
            (CommandButton::Guard, None, on(base), &shift[..]),
            (
                CommandButton::Scatter,
                Some(KeyCode::KeyX),
                ground(1, 1),
                &[],
            ),
            (CommandButton::Hold, Some(KeyCode::KeyH), ground(1, 1), &[]),
            (
                CommandButton::Fire,
                Some(KeyCode::ControlLeft),
                ground(50, 44),
                &[],
            ),
            (CommandButton::Attack, Some(KeyCode::KeyF), on(foe), &[]),
            (CommandButton::Stop, Some(KeyCode::KeyC), ground(1, 1), &[]),
        ];
        let mut sums = Vec::new();
        for (i, (button, key, hover, held)) in orders.into_iter().enumerate() {
            r.hover = hover;
            let aimed = button.aim().is_some();
            if by_button {
                click(&mut r, button, held);
                if aimed {
                    frame(&mut r, held, Some(Button::Left));
                }
            } else {
                let keys: Vec<_> = held.iter().copied().chain(key).collect();
                frame(&mut r, &keys, aimed.then_some(Button::Right));
            }
            frame(&mut r, &[], None);
            assert!(r.aim.is_none(), "{button:?}");
            step_to(&mut r, 20 * (i as u64 + 1));
            sums.push(r.sim.latest().checksum());
        }
        let log = r.sim.save(std::time::Duration::from_secs(120)).unwrap().log;
        let ours = log.iter().filter(|c| c.player == PlayerId(0)).count();
        assert_eq!(ours, orders.len(), "one command for each");
        (format!("{log:?}"), sums)
    };
    let (by_key, by_button) = (play(false), play(true));
    assert_eq!(by_button.0, by_key.0);
    assert_eq!(by_button.1, by_key.1);
}

/// A press on a button of the drawn HUD is the button's: it starts no selection, and with an aim on it is no order on
/// the ground behind the plate, on a button and between two. The same press beside
/// the plate is the order.
#[test]
fn a_press_on_the_plate_never_reaches_the_field() {
    let mut r = small_match();
    let map = r.map.clone();
    r.hud.bake_minimap_for_test(&map);
    over_ground(&mut r);
    let draw = |r: &mut Runner, at: (f32, f32), down: bool| {
        let mut stats = r.frame_stats(Instant::now(), 1.0);
        stats.commands = r.command_bar(&Bindings::builtin());
        let mut input = sf_ui::UiInput {
            cursor: Some(at),
            ..sf_ui::UiInput::default()
        };
        (input.pressed[0], input.down[0]) = (down, down);
        let ghosts = crate::fog_view::GhostBook::new();
        let (camera, snap) = (&mut r.camera, r.snap.clone());
        r.hud.frame_from(
            input,
            (1920, 1080),
            1.0,
            camera,
            &snap,
            &ghosts,
            stats,
            None,
        );
    };
    draw(&mut r, (960.0, 400.0), false);
    let slot = r.hud.layout().unwrap().selection_slot.unwrap();
    let look = &crate::hud_material::shipped().button;
    let places = r.hud.boxes_of(look).into_iter();
    let places: Vec<_> = places
        .filter(|b| slot.contains(b.center().0, b.center().1))
        .collect();
    assert_eq!(places.len(), 6);
    let between = (places[0].right() + 1.0, places[0].center().1);
    draw(&mut r, places[0].center(), true);
    assert!(r.hud.pointer_over_ui());
    let got = sends(&mut r, |r| frame(r, &[], Some(Button::Left)));
    assert!(got.is_empty(), "{got:?}");
    assert_eq!(r.aim.as_ref().map(|a| a.what), Some(Aim::Attack));
    draw(&mut r, between, true);
    assert!(r.hud.pointer_over_ui());
    let got = sends(&mut r, |r| frame(r, &[], Some(Button::Left)));
    assert!(got.is_empty() && r.aim.is_some(), "{got:?}");
    let ui_busy = r.hud.pointer_over_ui();
    assert!(!select_press_starts_selection(ui_busy, false, false));
    draw(&mut r, (960.0, 400.0), true);
    let got = sends(&mut r, |r| frame(r, &[], Some(Button::Left)));
    assert!(matches!(got[..], [Command::Order { .. }]), "{got:?}");
}

/// Attack, guard and fire: the button sends nothing, the next left click sends what the key held with a right
/// click sends, and the aim is over; a click that is not the order sends nothing and the aim stays.
#[test]
fn an_aimed_button_and_a_click_send_what_the_key_and_a_right_click_send() {
    let mut r = small_match();
    let foe = man(&r, PlayerId(1));
    let base = r.snap.views().iter().map(|v| (v.id, v.owner));
    let base = base
        .filter(|v| v.1 == commands::LOCAL_PLAYER && !r.selection.ids().contains(&v.0))
        .map(|v| v.0)
        .next()
        .expect("our construction centre");
    let ground = Hover::ground(sf_sim::Cell::new(60, 40));
    let on = |id| Hover {
        entity: Some(id),
        ..ground
    };
    for (button, key, good, bad) in [
        (CommandButton::Attack, Some(KeyCode::KeyF), ground, on(base)),
        (
            CommandButton::Attack,
            Some(KeyCode::KeyF),
            on(foe),
            on(base),
        ),
        (CommandButton::Guard, None, on(base), ground),
        (
            CommandButton::Fire,
            Some(KeyCode::ControlLeft),
            ground,
            Hover::default(),
        ),
    ] {
        r.hover = good;
        let keys: Vec<_> = key.into_iter().collect();
        let by_key = sends(&mut r, |r| frame(r, &keys, Some(Button::Right)));
        assert_eq!(by_key.len(), 1, "{button:?}");
        assert!(sends(&mut r, |r| click(r, button, &[])).is_empty());
        assert_eq!(r.aim.as_ref().map(|a| Some(a.what)), Some(button.aim()));
        assert!(
            r.build_line(Instant::now()).is_some(),
            "it says what it waits for"
        );
        r.hover = bad;
        assert!(sends(&mut r, |r| frame(r, &[], Some(Button::Left))).is_empty());
        assert!(r.aim.is_some(), "{button:?} still waits");
        r.hover = good;
        let by_button = sends(&mut r, |r| frame(r, &[], Some(Button::Left)));
        assert_eq!(by_button, by_key, "{button:?}");
        assert!(r.aim.is_none(), "{button:?} is over");
        let more = sends(&mut r, |r| frame(r, &[], Some(Button::Left)));
        assert!(more.is_empty(), "a left click is no order any more");
    }
}

/// With a factory selected among the units the right click also sets its rally point, and so does the click for a
/// button: attack on the ground and guard on one of ours, once and queued. Over an enemy neither moves the point.
#[test]
fn units_with_a_factory_get_from_a_button_what_the_key_gives_them() {
    let mut r = small_match();
    let kind = sf_data::units::UnitDefs::embedded().kind_of("barracks");
    let place = Command::PlaceStructure {
        kind: sf_sim::Kind(kind.unwrap()),
        cell: sf_sim::Cell::new(20, 66),
        owner: commands::LOCAL_PLAYER,
    };
    let now = r.sim.latest().tick().0;
    r.sim.send_at(Tick(now + 1), commands::LOCAL_PLAYER, place);
    step_to(&mut r, now + 3);
    r.pull_snapshot(Instant::now());
    let (snap, unit) = (r.snap.clone(), man(&r, commands::LOCAL_PLAYER));
    let ours = |v: &&EntityView| v.owner == commands::LOCAL_PLAYER && v.id != unit;
    let (mut factory, mut base) = (None, None);
    for v in snap.views().iter().filter(ours) {
        r.selection.click(&snap, Some(v.id), false);
        match crate::production_view::selected_factory(&snap, &r.selection) {
            Some(_) => factory = Some(v.id),
            None => base = Some(v.id),
        }
    }
    let (factory, base) = (factory.expect("a barracks"), base.expect("a centre"));
    r.selection.click(&snap, Some(factory), false);
    r.selection.click(&snap, Some(unit), true);
    assert_eq!(r.selection.ids().len(), 2);
    let ground = Hover::ground(sf_sim::Cell::new(60, 40));
    let on = |id| Hover {
        entity: Some(id),
        ..ground
    };
    let foe = man(&r, PlayerId(1));
    let shift = [KeyCode::ShiftLeft];
    for (button, key, hover, rally) in [
        (CommandButton::Attack, Some(KeyCode::KeyF), ground, true),
        (CommandButton::Guard, None, on(base), true),
        (CommandButton::Attack, Some(KeyCode::KeyF), on(foe), false),
    ] {
        for held in [&[][..], &shift[..]] {
            r.hover = hover;
            let keys: Vec<_> = held.iter().copied().chain(key).collect();
            let by_key = sends(&mut r, |r| frame(r, &keys, Some(Button::Right)));
            assert!(sends(&mut r, |r| click(r, button, held)).is_empty());
            let by_button = sends(&mut r, |r| frame(r, held, Some(Button::Left)));
            assert_eq!(by_button, by_key, "{button:?} {held:?}");
            assert!(matches!(by_key[0], Command::Order { .. }), "{by_key:?}");
            let set = |c: &Command| matches!(c, Command::SetRally { factory: f, cell: Some(_) } if *f == factory);
            assert_eq!(
                by_key[1..].iter().filter(|c| set(c)).count(),
                usize::from(rally)
            );
            assert_eq!(by_key.len(), 1 + usize::from(rally), "{by_key:?}");
            frame(&mut r, &[], None);
            assert!(r.aim.is_none(), "{button:?}");
        }
    }
}

/// With the queue key held an order does not end the aim: each click sends one more, queued, as the key with
/// queued right clicks does. The release of the key ends it; the right click does too. Letting go before any order
/// was given ends nothing.
#[test]
fn the_queue_key_keeps_the_aim_until_it_is_let_go() {
    let shift = [KeyCode::ShiftLeft];
    let mut r = small_match();
    over_ground(&mut r);
    let keys = [KeyCode::ShiftLeft, KeyCode::KeyF];
    let by_key = sends(&mut r, |r| frame(r, &keys, Some(Button::Right)));
    assert!(matches!(by_key[..], [Command::Order { queued: true, .. }]));
    click(&mut r, CommandButton::Attack, &shift);
    frame(&mut r, &[], None);
    assert!(r.aim.is_some(), "no order yet: letting go ends nothing");
    for n in 0..3 {
        let got = sends(&mut r, |r| frame(r, &shift, Some(Button::Left)));
        assert_eq!(got, by_key, "click {n}");
        assert!(r.aim.is_some(), "click {n}");
    }
    frame(&mut r, &shift, None);
    assert!(r.aim.is_some());
    // Let go in the same frame as a click: the click is no order any more.
    let got = sends(&mut r, |r| frame(r, &[], Some(Button::Left)));
    assert!(got.is_empty() && r.aim.is_none());
    // The right click leaves with the key still held.
    click(&mut r, CommandButton::Attack, &shift);
    frame(&mut r, &shift, Some(Button::Left));
    let got = sends(&mut r, |r| frame(r, &shift, Some(Button::Right)));
    assert!(got.is_empty() && r.aim.is_none());
}

/// The ways out: a right click (which orders nothing), Esc, the button again, another selection, a tool of the
/// rail, a structure to build. While it is on a left click begins no selection.
#[test]
fn an_aim_is_left_in_every_way_without_an_order() {
    use crate::sidebar::Action as Side;
    type Way = (&'static str, fn(&mut Runner));
    let ways: [Way; 6] = [
        ("Esc", |r| {
            r.end_mode();
            let next = EscKey::for_frame(false, r.mode_is_on());
            assert_eq!(next, EscKey::OpenPause, "the next one");
        }),
        ("right click", |r| frame(r, &[], Some(Button::Right))),
        ("the button again", |r| click(r, CommandButton::Attack, &[])),
        ("another selection", |r| {
            r.selection = Selection::new(commands::LOCAL_PLAYER);
            frame(r, &[], Some(Button::Left));
        }),
        ("a mode of the rail", |r| {
            let repair = Side::ToggleMode(crate::repair_mode::ToolMode::Repair);
            r.hud.push_sidebar_action_for_test(repair);
            frame(r, &[], None);
            assert!(r.tool.is_some());
            r.tool = None;
        }),
        ("a structure to build", |r| {
            r.build.cycle();
            assert!(r.build.is_active());
            frame(r, &[], None);
            r.build.cancel();
        }),
    ];
    for (name, leave) in ways {
        let mut r = small_match();
        over_ground(&mut r);
        click(&mut r, CommandButton::Attack, &[]);
        assert_eq!(r.aim.as_ref().map(|a| a.what), Some(Aim::Attack));
        assert!(!select_press_starts_selection(
            false,
            r.build.is_active(),
            r.mode_is_on()
        ));
        assert_eq!(EscKey::for_frame(false, r.mode_is_on()), EscKey::EndMode);
        assert!(sends(&mut r, leave).is_empty(), "{name}");
        assert!(r.aim.is_none(), "{name}");
    }
    // The button puts away a tool and a structure that are on.
    let mut r = small_match();
    r.build.cycle();
    click(&mut r, CommandButton::Guard, &[]);
    assert!(!r.build.is_active() && r.aim.is_some());
}

/// The four buttons of a factory against their keys, in one match; and in a replay of it none sends anything.
#[test]
fn the_buttons_of_a_factory_send_what_their_keys_send() {
    let at = 2_500;
    let dir = scratch("commands");
    let file = dir.join("game.sfsave");
    let mut r = runner(&format!("--match m1_ai --save-at {at} {}", file.display()));
    super::replay_tests::play_to_a_barracks(&mut r, at + 30);
    let ready = |r: &mut Runner| {
        r.pull_snapshot(Instant::now());
        r.camera.set_viewport(1280, 720);
        r.viewport = (1280, 720);
        let snap = r.snap.clone();
        for v in snap.views() {
            if v.owner == commands::LOCAL_PLAYER {
                r.selection.click(&snap, Some(v.id), false);
                if crate::production_view::selected_factory(&snap, &r.selection).is_some() {
                    return;
                }
            }
        }
        panic!("an own factory stands");
    };
    ready(&mut r);
    let mut picks = Vec::new();
    for by_button in [false, true] {
        r.produce_pick = 0;
        match by_button {
            true => click(&mut r, CommandButton::Next, &[]),
            false => frame(&mut r, &[KeyCode::KeyI], None),
        }
        picks.push(r.produce_pick);
    }
    assert_eq!(picks[0], picks[1], "the next kind");
    let by_key = sends(&mut r, |r| frame(r, &[KeyCode::KeyU], None));
    let by_button = sends(&mut r, |r| click(r, CommandButton::Add, &[]));
    assert!(
        matches!(by_key[..], [Command::QueueUnit { .. }]),
        "{by_key:?}"
    );
    assert_eq!(by_button, by_key);
    let by_key = sends(&mut r, |r| frame(r, &[KeyCode::KeyG], None));
    let nothing = sends(&mut r, |r| click(r, CommandButton::Rally, &[]));
    assert!(nothing.is_empty() && r.aim.is_some());
    let by_button = sends(&mut r, |r| frame(r, &[], Some(Button::Left)));
    assert!(
        matches!(by_key[..], [Command::SetRally { cell: Some(_), .. }]),
        "{by_key:?}"
    );
    assert_eq!(by_button, by_key);
    assert!(r.aim.is_none());
    // The queue has something once the world has run the two commands.
    let now = r.sim.latest().tick().0;
    step_to(&mut r, now + 3);
    ready(&mut r);
    let by_key = sends(&mut r, |r| frame(r, &[KeyCode::KeyO], None));
    let by_button = sends(&mut r, |r| click(r, CommandButton::Cancel, &[]));
    assert!(
        matches!(by_key[..], [Command::CancelUnit { .. }]),
        "{by_key:?}"
    );
    assert_eq!(by_button, by_key);

    let mut r = runner(&format!("--match --replay {}", file.display()));
    step_to(&mut r, at);
    ready(&mut r);
    assert_eq!(r.command_bar(&Bindings::builtin()), None, "no buttons");
    for button in CommandButton::FACTORY {
        click(&mut r, button, &[]);
        frame(&mut r, &[], Some(Button::Left));
        assert!(r.aim.is_none(), "{button:?}");
    }
    let _ = r.sim.save(std::time::Duration::from_secs(120));
    assert_eq!(r.sim.counters().refused_in_replay, 0, "not even sent");
}
