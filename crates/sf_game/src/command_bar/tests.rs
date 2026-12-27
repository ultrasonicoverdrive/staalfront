//! The command buttons without a window (WP11.17m-5): which a selection has and which are off, and that an aimed
//! click is the order of its key or nothing.

use super::*;
use crate::commands::{LOCAL_PLAYER, right_click};
use crate::cursor::tests::Scene;
use crate::sandbox::{MERIDIAN, VEYRAN};
use sf_sim::{Cell, Command, Order};

fn bar(world: &SimSnapshot, sel: &Selection, kinds: usize) -> Option<CommandBar> {
    build(world, sel, kinds, None, &Bindings::builtin())
}

/// The scene with the rules under which a barracks is a factory.
fn with_factories() -> Scene {
    use crate::playfield::{with_buildings, with_production, with_repair};
    let Scene { world, defs } = Scene::new();
    let world = with_repair(with_production(with_buildings(world, &defs), &defs));
    Scene { world, defs }
}

fn live(bar: &CommandBar) -> Vec<CommandButton> {
    let on = bar.items.iter().filter(|i| i.live);
    on.map(|i| i.what).collect()
}

/// Units have the six orders of units, a harvester and an engineer (without a weapon) with the attack and the fire
/// off, in their places; a structure, an enemy and nothing have none.
#[test]
fn the_buttons_are_those_the_selection_can_use() {
    use CommandButton as B;
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 10, 10);
    let harvester = s.unit("harvester", MERIDIAN, 12, 10);
    let foe = s.unit("light_tank", VEYRAN, 14, 10);
    let plant = s.structure("power_plant", MERIDIAN, 5, 20);
    let snap = s.snap();
    let what = |b: &CommandBar| b.items.iter().map(|i| i.what).collect::<Vec<_>>();
    for ids in [vec![tank], vec![tank, harvester]] {
        let b = bar(&snap, &s.drag(&ids), 0).unwrap();
        assert!(!b.factory);
        assert_eq!(what(&b), B::UNITS);
        assert_eq!(live(&b), B::UNITS);
    }
    let b = bar(&snap, &s.drag(&[harvester]), 0).unwrap();
    assert_eq!(what(&b), B::UNITS, "the places do not change");
    assert_eq!(live(&b), [B::Stop, B::Hold, B::Guard, B::Scatter]);
    for id in [plant, foe] {
        assert_eq!(bar(&snap, &s.click(id), 0), None);
    }
    assert_eq!(bar(&snap, &Selection::new(LOCAL_PLAYER), 0), None);
}

/// A demolition team is used up by its charge and never fires at a point: "Fire at" is off for teams alone and
/// an aim on it ends; one other armed unit keeps it. "Attack" stays, for structures.
#[test]
fn demolition_teams_alone_have_no_fire_at() {
    use CommandButton as B;
    let Scene { world, defs } = Scene::new();
    let world = crate::playfield::with_combat(world, &defs);
    let mut s = Scene { world, defs };
    let team = s.unit("demolition_team", MERIDIAN, 10, 10);
    let rifle = s.unit("rifleman", MERIDIAN, 11, 10);
    let snap = s.snap();
    let alone = s.drag(&[team]);
    assert_eq!(
        live(&bar(&snap, &alone, 0).unwrap()),
        [B::Attack, B::Stop, B::Hold, B::Guard, B::Scatter]
    );
    assert!(!Aiming::new(Aim::Fire, &alone).holds(&snap, &alone));
    let mixed = s.drag(&[team, rifle]);
    assert_eq!(live(&bar(&snap, &mixed, 0).unwrap()), B::UNITS);
    assert!(Aiming::new(Aim::Fire, &mixed).holds(&snap, &mixed));
}

/// Units selected with a factory keep their buttons: a right click orders them as well as the factory.
#[test]
fn units_selected_with_a_factory_have_their_buttons() {
    let mut s = with_factories();
    let tank = s.unit("light_tank", MERIDIAN, 10, 10);
    let barracks = s.structure("barracks", MERIDIAN, 5, 20);
    let snap = s.snap();
    let mut sel = s.click(barracks);
    sel.click(&snap, Some(tank), true);
    assert_eq!(sel.len(), 2);
    assert!(selected_factory(&snap, &sel).is_some(), "the panel is its");
    let b = bar(&snap, &sel, 2).unwrap();
    assert!(!b.factory);
    assert_eq!(live(&b), CommandButton::UNITS);
}

/// Every order a player can give, with the key it has, and its button or why it has none. A new action of the
/// orders or a new order of the simulation that is not here fails.
#[test]
fn every_order_has_a_button_or_a_reason_for_none() {
    use Action as A;
    use CommandButton as B;
    type Row = (
        &'static str,
        Option<Action>,
        Result<CommandButton, &'static str>,
    );
    let rail = Err("on the rail, for structures of any selection");
    let table: [Row; 17] = [
        ("move", Some(A::OrderMove), Err("the plain right click")),
        (
            "queue",
            Some(A::OrderQueue),
            Err("held with any of the others, a button too"),
        ),
        ("attack", Some(A::OrderAttackMove), Ok(B::Attack)),
        ("fire", Some(A::OrderForceFire), Ok(B::Fire)),
        ("guard", None, Ok(B::Guard)),
        ("stop", Some(A::OrderStop), Ok(B::Stop)),
        ("hold", Some(A::OrderHold), Ok(B::Hold)),
        ("scatter", Some(A::OrderScatter), Ok(B::Scatter)),
        ("rally", Some(A::RallySet), Ok(B::Rally)),
        ("add a unit", Some(A::ProduceQueue), Ok(B::Add)),
        ("next kind", Some(A::ProduceCycle), Ok(B::Next)),
        ("cancel a unit", Some(A::ProduceCancel), Ok(B::Cancel)),
        (
            "clear the rally point",
            None,
            Err("a right click on the factory itself"),
        ),
        ("repair", None, rail),
        ("sell", None, rail),
        ("loop", None, rail),
        (
            "pursue",
            None,
            Err("the simulation gives it, never the player"),
        ),
    ];
    assert!(table.iter().all(|r| r.2.err() != Some("")));
    for action in Action::ALL {
        let name = format!("{action:?}");
        let order = ["Order", "Produce", "Rally"]
            .iter()
            .any(|p| name.starts_with(p));
        let rows = table.iter().filter(|r| r.1 == Some(action)).count();
        assert_eq!(rows, usize::from(order), "{name}");
    }
    for button in B::UNITS.into_iter().chain(B::FACTORY) {
        let rows: Vec<_> = table.iter().filter(|r| r.2 == Ok(button)).collect();
        assert_eq!(rows.len(), 1, "{button:?}");
        assert_eq!(rows[0].1, button.action(), "{button:?}");
    }
    // No wildcard: a new order does not compile until it is given a row.
    let row = |order: &Order| match order {
        Order::Idle => "stop",
        Order::HoldPosition => "hold",
        Order::Move(_) => "move",
        Order::Attack(_) | Order::AttackMove(_) => "attack",
        Order::Guard(_) => "guard",
        Order::Scatter => "scatter",
        Order::Pursue(_) => "pursue",
        Order::AttackGround(_) | Order::AttackProp { .. } => "fire",
    };
    for order in [Order::Idle, Order::HoldPosition, Order::Scatter] {
        assert!(table.iter().any(|r| r.0 == row(&order) && r.2.is_ok()));
    }
}

/// A factory has its four: nothing to take out of an empty queue, no next kind with one, none to add with
/// none; the rally button says that a point is set.
#[test]
fn the_buttons_of_a_factory_follow_its_queue_and_its_menu() {
    use CommandButton as B;
    let mut s = with_factories();
    s.structure("power_plant", MERIDIAN, 5, 30);
    let barracks = s.structure("barracks", MERIDIAN, 5, 20);
    let sel = s.click(barracks);
    for (kinds, want) in [
        (0, vec![B::Rally]),
        (1, vec![B::Rally, B::Add]),
        (2, vec![B::Rally, B::Add, B::Next]),
    ] {
        let b = bar(&s.snap(), &sel, kinds).unwrap();
        assert!(b.factory);
        assert_eq!(live(&b), want, "{kinds}");
        assert!(b.items.iter().all(|i| !i.set));
    }
    let tick = s.world.tick();
    let set = Command::SetRally {
        factory: barracks,
        cell: Some(Cell::new(12, 25)),
    };
    s.world.schedule(tick, LOCAL_PLAYER, set).unwrap();
    s.world.step();
    let b = bar(&s.snap(), &sel, 1).unwrap();
    let set: Vec<_> = b.items.iter().filter(|i| i.set).map(|i| i.what).collect();
    assert_eq!(set, [B::Rally]);
}

/// Two factories, the first of them being sold: nothing can be added to its queue, but the rally button is live
/// for the other, and the key and the button give the point to that one alone. With both standing each gets it;
/// with none the button is off and nothing is sent.
#[test]
fn rally_is_live_while_any_selected_factory_can_take_a_point() {
    use CommandButton as B;
    let mut s = with_factories();
    s.structure("power_plant", MERIDIAN, 5, 30);
    let first = s.structure("barracks", MERIDIAN, 5, 20);
    let second = s.structure("barracks", MERIDIAN, 15, 20);
    let mut sel = s.click(first);
    sel.click(&s.snap(), Some(second), true);
    assert_eq!(sel.ids(), [first, second]);
    let cell = Cell::new(12, 30);
    let sent = |s: &Scene| -> Vec<EntityId> {
        let all = crate::rally::set_all(&s.snap(), &sel, cell);
        let factory = |c: &Command| match *c {
            Command::SetRally { factory, cell: to } if to == Some(cell) => factory,
            _ => panic!("{c:?}"),
        };
        all.iter().map(factory).collect()
    };
    let sell = |s: &mut Scene, id| {
        let (tick, command) = (s.world.tick(), Command::Sell { structure: id });
        s.world.schedule(tick, LOCAL_PLAYER, command).unwrap();
        s.world.step();
        assert!(s.snap().is_alive(id), "it is still there");
    };
    assert_eq!(sent(&s), [first, second]);
    assert_eq!(live(&bar(&s.snap(), &sel, 1).unwrap()), [B::Rally, B::Add]);
    sell(&mut s, first);
    assert_eq!(sent(&s), [second]);
    assert_eq!(live(&bar(&s.snap(), &sel, 1).unwrap()), [B::Rally]);
    assert!(Aiming::new(Aim::Rally, &sel).holds(&s.snap(), &sel));
    sell(&mut s, second);
    assert_eq!(sent(&s), []);
    assert_eq!(live(&bar(&s.snap(), &sel, 1).unwrap()), []);
    assert!(!Aiming::new(Aim::Rally, &sel).holds(&s.snap(), &sel));
}

/// Over the ground, an enemy, one of ours, a selected one and off the map, with every key held or not: an aimed
/// click is the order the same right click gives with the button's own key held, or nothing; and the cursor
/// says which.
#[test]
fn an_aimed_click_is_the_order_of_its_key_or_nothing() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 10, 10);
    let friend = s.unit("rifleman", MERIDIAN, 12, 10);
    let foe = s.unit("light_tank", VEYRAN, 14, 10);
    let snap = s.snap();
    let sel = s.drag(&[tank]);
    let on = |id| Hover {
        entity: Some(id),
        ..Hover::ground(Cell::new(12, 12))
    };
    let ground = Hover::ground(Cell::new(15, 15));
    let nowhere = Hover::default();
    let hovers = [ground, on(foe), on(friend), on(tank), nowhere];
    let mut given = Vec::new();
    for aim in [Aim::Attack, Aim::Guard, Aim::Fire] {
        for bits in 0..8 {
            let held = Modifiers {
                queue: bits & 1 != 0,
                attack_move: bits & 2 != 0,
                force_fire: bits & 4 != 0,
            };
            for (i, hover) in hovers.iter().enumerate() {
                let key = Modifiers {
                    queue: held.queue,
                    attack_move: aim == Aim::Attack,
                    force_fire: aim == Aim::Fire,
                };
                let click = aim.click(&snap, &sel, hover, held);
                let got = click.and_then(|m| right_click(&snap, &sel, hover, m));
                let cursor = aim.cursor(&snap, &sel, hover, held);
                assert_eq!(got.is_none(), cursor == CursorKind::NoGo, "{aim:?} {i}");
                let Some(got) = got else { continue };
                assert_eq!(Some(&got), right_click(&snap, &sel, hover, key).as_ref());
                let Command::Order { ids, order, queued } = got else {
                    panic!("{got:?}")
                };
                assert_eq!(ids, [tank]);
                assert_eq!(queued, held.queue, "{aim:?} {i}");
                if bits == 0 {
                    given.push((aim, i, order));
                }
            }
        }
    }
    let kind = |o: &Order| match o {
        Order::AttackMove(_) => "attack move",
        Order::Attack(id) if *id == foe => "attack",
        Order::Guard(sf_sim::GuardTarget::Entity(id)) if *id == friend => "guard",
        Order::AttackGround(_) => "fire",
        _ => "other",
    };
    let given: Vec<_> = given.iter().map(|(a, i, o)| (*a, *i, kind(o))).collect();
    // What a forced shot at one of ours is, is the cursor's decision (`cursor.md`).
    let fire: Vec<_> = given.iter().filter(|g| g.0 == Aim::Fire).collect();
    assert!(fire.contains(&&(Aim::Fire, 0, "fire")) && fire.contains(&&(Aim::Fire, 1, "attack")));
    let rest: Vec<_> = given.iter().filter(|g| g.0 != Aim::Fire).collect();
    assert_eq!(
        rest,
        [
            &(Aim::Attack, 0, "attack move"),
            &(Aim::Attack, 1, "attack"),
            // The only one selected is ground to its own order (`cursor.md`).
            &(Aim::Attack, 3, "attack move"),
            &(Aim::Guard, 2, "guard"),
        ]
    );
}

/// The edge arrows win while aiming; the rally cursor stands on the map alone.
#[test]
fn the_cursor_of_an_aim_keeps_the_scroll_arrows() {
    let mut s = Scene::new();
    let barracks = s.structure("barracks", MERIDIAN, 5, 20);
    let (snap, sel) = (s.snap(), s.click(barracks));
    let mut hover = Hover::ground(Cell::new(15, 15));
    let held = Modifiers::default();
    assert_eq!(
        Aim::Rally.cursor(&snap, &sel, &hover, held),
        CursorKind::Rally
    );
    hover.edges.left = true;
    for aim in [Aim::Rally, Aim::Attack] {
        assert_eq!(aim.cursor(&snap, &sel, &hover, held), CursorKind::ScrollW);
    }
    let off = Hover {
        point: Some(sf_math::Vec2::from_ints(500, 500)),
        ..Hover::default()
    };
    assert_eq!(Aim::Rally.cursor(&snap, &sel, &off, held), CursorKind::NoGo);
}

fn gone(s: &mut Scene, id: EntityId) {
    let tick = s.world.tick();
    let command = Command::Despawn { id };
    s.world.schedule(tick, LOCAL_PLAYER, command).unwrap();
    s.world.step();
}

/// An aim lasts as long as what it was begun for is selected; a loss does not end it, the last one does.
#[test]
fn an_aim_ends_with_another_selection_and_not_with_a_loss() {
    let mut s = Scene::new();
    let a = s.unit("light_tank", MERIDIAN, 10, 10);
    let b = s.unit("rifleman", MERIDIAN, 12, 10);
    let mut both = s.drag(&[a, b]);
    let aim = Aiming::new(Aim::Attack, &both);
    assert!(aim.holds(&s.snap(), &both));
    assert!(!aim.holds(&s.snap(), &s.drag(&[a])), "another selection");
    assert!(!aim.holds(&s.snap(), &Selection::new(LOCAL_PLAYER)));
    gone(&mut s, b);
    let snap = s.snap();
    assert!(!snap.is_alive(b));
    both.forget_the_dead(&snap);
    assert_eq!(both.ids(), [a]);
    assert!(aim.holds(&snap, &both), "a loss");
    gone(&mut s, a);
    let snap = s.snap();
    both.forget_the_dead(&snap);
    assert!(!aim.holds(&snap, &both), "nobody left");
}

/// When the last one with a weapon dies the attack goes off and its aim ends with it; the guard of the harvester that is
/// left goes on.
#[test]
fn an_aim_ends_when_its_button_goes_off() {
    let mut s = Scene::new();
    let tank = s.unit("light_tank", MERIDIAN, 10, 10);
    let harvester = s.unit("harvester", MERIDIAN, 12, 10);
    let sel = s.drag(&[tank, harvester]);
    let aims = [Aim::Attack, Aim::Fire, Aim::Guard].map(|a| Aiming::new(a, &sel));
    assert_eq!(aims.each_ref().map(|a| a.holds(&s.snap(), &sel)), [true; 3]);
    gone(&mut s, tank);
    let snap = s.snap();
    let still = aims.each_ref().map(|a| a.holds(&snap, &sel));
    assert_eq!(still, [false, false, true]);
}

/// The tooltip says the name, the player's own key and why a button is off; the corner of the button has the key
/// without its side.
#[test]
fn a_tooltip_says_the_name_the_key_and_the_reason() {
    let words = &crate::hud_layout::shipped_look().words.commands;
    let mut item = CommandItem {
        what: CommandButton::Fire,
        live: true,
        aiming: false,
        set: false,
        key: Some("Left Ctrl".to_owned()),
    };
    let lines = tooltip_lines(&item, words);
    assert_eq!(lines, ["Fire at", "Hold Left Ctrl and right click"]);
    item.set = true;
    assert_eq!(tooltip_lines(&item, words)[2], "Rally point set");
    (item.live, item.set) = (false, false);
    let lines = tooltip_lines(&item, words);
    assert_eq!(lines, ["Fire at", "Nothing selected can fire at a spot"]);
    (item.what, item.key, item.live) = (CommandButton::Stop, None, true);
    assert_eq!(tooltip_lines(&item, words), ["Stop", "Key: none set"]);
    assert_eq!(
        ["Left Ctrl", "Right Shift", "C", "Left"].map(short_key),
        ["Ctrl", "Shift", "C", "Left"]
    );
}

/// Each button has a sign, a word and, but for the guard, a key of its own.
#[test]
fn no_two_buttons_share_a_sign_a_name_or_a_key() {
    let words = &crate::hud_layout::shipped_look().words.commands;
    let all: Vec<_> = CommandButton::UNITS
        .into_iter()
        .chain(CommandButton::FACTORY)
        .collect();
    let bindings = Bindings::builtin();
    for (i, a) in all.iter().enumerate() {
        let key = a
            .action()
            .and_then(|k| crate::settings::primary_key_name(&bindings, k));
        assert_eq!(key.is_none(), *a == CommandButton::Guard, "{a:?}");
        for b in &all[i + 1..] {
            assert_ne!(a.sign(), b.sign());
            assert_ne!(a.word(words).name, b.word(words).name);
            assert_ne!(a.action(), b.action());
        }
    }
}
