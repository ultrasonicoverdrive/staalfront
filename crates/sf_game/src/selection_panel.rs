//! What the selection slot's panel shows (WP11.17i part two): the model, built from the snapshot, the
//! selection and the factory's queue. Pure: no drawing here ([`crate::selection_panel_view`]) and no
//! numbers of a look. Presentation only: nothing in the simulation reads it.
//!
//! Three forms: **one** unit or structure (its picture, name, health and what it is doing; a factory also
//! has its queue as tiles), **a group** (a picture and a count for each kind), and one thing of **someone
//! else's** that is being inspected (the one form with a tag, enemy or neutral, and no orders).

use std::collections::BTreeMap;

use sf_data::hud_look::Words;
use sf_data::units::Faction;
use sf_sim::{EntityId, EntityView, FactoryStatus, Kind, Order, PlayerId, RepairStatus};
use sf_ui::Color;

use crate::cursor::{Relation, relation};
use crate::production_view::{self, Line, Part, Tone};
use crate::selection::Selection;
use crate::sim_snapshot::SimSnapshot;

/// The panel of one frame.
#[derive(Clone, Debug, PartialEq, Eq)]
// One value per frame, made and dropped at once: boxing the one would only add a pointer to every use.
#[allow(clippy::large_enum_variant)]
pub enum Panel {
    One(One),
    Group(Group),
}

/// Whose picture a thing has: its owner's faction, and the owner's team colour on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Livery {
    pub faction: Faction,
    /// [`crate::sidebar_pictures::tint`] of the owner's colour.
    pub tint: Color,
}

/// One thing: a unit, a structure or a factory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct One {
    /// Which one it is; `None` = nothing of it moves on from one frame to the next.
    pub id: Option<EntityId>,
    pub kind: Kind,
    pub name: String,
    /// The faction and the colour of its picture; `None` for an owner without a seat. The neutral
    /// owner has a livery ([`Faction::Neutral`]), but no pictures.
    pub livery: Option<Livery>,
    /// Not ours: inspected. Whose it is.
    pub other: Option<Other>,
    /// Hit points and the most it has.
    pub health: Option<(u32, u32)>,
    /// What it is doing, in words ("moving", "cargo 120 / 500", "being repaired"); `None` for a structure
    /// with nothing to say.
    pub state: Option<String>,
    /// "first of 3 selected": the readout is the first factory's of several things selected.
    pub tag: Option<String>,
    /// A factory: its status and its queue.
    pub queue: Option<Queue>,
}

/// The tag of a thing that is not ours.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Other {
    /// "enemy" or "neutral".
    pub word: String,
    /// It is an enemy's: the tag and the name are in the warning colours. Nothing neutral is.
    pub hostile: bool,
}

/// The queue of a factory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Queue {
    /// The status line, without the factory's name (the panel has that): "waiting for credits", and in
    /// short "waiting: credits".
    pub status: Line,
    /// The items in order, the front one first.
    pub tiles: Vec<Tile>,
    /// The credits paid for the front item so far.
    pub front_paid: u64,
    /// The factory has a rally point.
    pub rally: bool,
}

impl Queue {
    /// The queue of a factory that has none and no rally point: the snapshot has no view of it.
    pub fn idle() -> Queue {
        let none = |_: Kind| String::new();
        let status = production_view::status_words(FactoryStatus::Idle, &none);
        Queue {
            status: Line::new(Part::Status, status, Tone::Plain),
            tiles: Vec::new(),
            front_paid: 0,
            rally: false,
        }
    }
}

/// One queued item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tile {
    pub kind: Kind,
    pub name: String,
    /// The front item's progress in permille while it has any to show; the others have none.
    pub permille: Option<u16>,
    /// The factory is not gaining progress.
    pub waits: bool,
}

/// Several things.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// How many are selected, all kinds together.
    pub total: usize,
    /// The kinds, the most numerous first, equal counts by kind number.
    pub entries: Vec<Entry>,
}

impl Group {
    /// The kind whose portrait stands for the group, when that of `shown` stood there last: the most numerous one;
    /// of equal ones the one that is shown, else the first.
    pub fn leader(&self, shown: Option<Kind>) -> Option<Kind> {
        let first = self.entries.first()?;
        let mut most = self.entries.iter().filter(|e| e.count == first.count);
        let kept = most.find(|e| Some(e.kind) == shown);
        Some(kept.unwrap_or(first).kind)
    }
}

/// One kind of a group.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub kind: Kind,
    pub name: String,
    pub count: u32,
    /// The hit points of all of the kind together, and the most they have.
    pub hp: u64,
    pub max_hp: u64,
    /// The health of each of them in permille of its most, the best first.
    pub units: Vec<u16>,
}

impl Panel {
    /// The same number while the same thing is shown, or a group of the same kinds: its health, orders and queue
    /// may change, and so may the counts of a group and with them the order of its kinds.
    pub fn face(&self) -> u64 {
        let id = |i: &EntityId| (i.index(), i.generation());
        crate::hud_motion::version(match self {
            Panel::One(one) => (one.id.as_ref().map(id), vec![one.kind]),
            Panel::Group(g) => {
                let mut kinds: Vec<Kind> = g.entries.iter().map(|e| e.kind).collect();
                kinds.sort();
                (None, kinds)
            }
        })
    }
}

/// The health, in permille of the most, rounded down; 0 for nothing to measure against.
pub fn permille(hp: u64, max: u64) -> u16 {
    if max == 0 {
        return 0;
    }
    (hp.min(max) * 1000 / max) as u16
}

/// The queue of a factory with `view`: its status line without the factory's name, and a tile for each
/// item, the front one with its progress. The one place that turns a [`sf_sim::FactoryView`] into the
/// panel's queue (the game and the pictures both call it).
pub fn queue_of(f: &sf_sim::FactoryView, name: &dyn Fn(Kind) -> String) -> Queue {
    let text = production_view::status_words(f.status, name);
    let mut status = Line::new(Part::Status, text, production_view::status_tone(f));
    status.brief = Some(production_view::status_short(f.status, name));
    Queue {
        status,
        tiles: f
            .queue
            .iter()
            .enumerate()
            .map(|(i, q)| Tile {
                kind: q.kind,
                name: name(q.kind),
                permille: (i == 0 && f.front_ticks > 0).then_some(f.front_permille),
                waits: production_view::bar_waits(f.status),
            })
            .collect(),
        front_paid: f.front_paid,
        rally: f.rally.is_some(),
    }
}

/// The word of an order. No catch-all: a new order must be given its word here.
fn order_word(order: Order, words: &Words) -> &str {
    match order {
        Order::Idle => &words.idle,
        Order::HoldPosition => &words.holding,
        Order::Move(_) | Order::AttackMove(_) | Order::Scatter => &words.moving,
        Order::Guard(_) => &words.guarding,
        // Each goes for a target and fires at it: a thing, one the unit chose itself, the ground, a prop.
        Order::Attack(_) | Order::Pursue(_) | Order::AttackGround(_) | Order::AttackProp { .. } => {
            &words.attacking
        }
    }
}

/// What an own structure is going through: it is being sold, goes up or is being repaired, and it has too
/// little power. `None` when there is nothing to say: a structure that stands is not "idle". Whether a
/// tower is firing is not in the snapshot (its order is always `Idle`), so nothing is said of it.
fn structure_words(snap: &SimSnapshot, v: &EntityView, words: &Words) -> Option<String> {
    let w = &words.structure;
    if snap.sale_of(v.id).is_some() {
        // A sale is not slowed by a shortage (`repair_sell.md`).
        return Some(w.selling.clone());
    }
    let doing = match (snap.construction_of(v.id), snap.repair_of(v.id)) {
        (Some(c), _) => {
            let words = match snap.stalled().contains(&v.id) {
                true => &w.constructing_waits,
                false => &w.constructing,
            };
            Some(words.replace("{percent}", &(c.permille() / 10).to_string()))
        }
        (None, Some(RepairStatus::Repairing)) => Some(w.repairing.clone()),
        (None, Some(RepairStatus::WaitingForMoney)) => Some(w.repair_waits.clone()),
        (None, None) => None,
    };
    match (doing, snap.power_speed(v.owner) < 1000) {
        (Some(doing), true) => Some(format!("{doing}, {}", w.low_power)),
        (None, true) => Some(w.low_power.clone()),
        (doing, false) => doing,
    }
}

/// What a unit is doing, in the words of `hud.ron`.
pub fn state_words(snap: &SimSnapshot, id: EntityId, words: &Words) -> Option<String> {
    let order = snap.order_of(id)?;
    // A unit that is unseen says so: its order (none, hold or guard) matters less.
    let mut text = match snap.is_hidden(id) {
        true => words.hidden.clone(),
        false => order_word(order, words).to_owned(),
    };
    if let Some((held, capacity)) = snap.cargo_of(id) {
        let cargo = words
            .cargo
            .replace("{held}", &held.to_string())
            .replace("{capacity}", &capacity.to_string());
        text = format!("{text}, {cargo}");
    }
    Some(text)
}

/// The panel for the selection, `None` when there is nothing to show: nothing selected or inspected.
/// `name` turns a kind into its name, `livery` an owner into its faction and colour (`None` for an owner
/// without a faction).
pub fn build(
    snap: &SimSnapshot,
    selection: &Selection,
    words: &Words,
    name: &dyn Fn(Kind) -> String,
    livery: &dyn Fn(PlayerId) -> Option<Livery>,
) -> Option<Panel> {
    let own = selection.ids();
    if own.is_empty() {
        let id = selection.inspected()?;
        let v = snap.get(id)?;
        return Some(Panel::One(One {
            id: Some(id),
            kind: v.kind,
            name: name(v.kind),
            livery: livery(v.owner),
            other: match relation(selection, v.owner) {
                Relation::Own => None,
                Relation::Neutral => Some(Other {
                    word: words.neutral.clone(),
                    hostile: false,
                }),
                Relation::Enemy => Some(Other {
                    word: words.enemy.clone(),
                    hostile: true,
                }),
            },
            health: health_of(snap, id),
            state: None,
            tag: None,
            queue: None,
        }));
    }
    // A selection with a factory in it shows the first factory (the lowest id), as the readout always did.
    if let Some((id, _)) = production_view::selected_factory(snap, selection) {
        let v = snap.get(id)?;
        let tag = (own.len() > 1).then(|| words.first_of.replace("{n}", &own.len().to_string()));
        // A factory without a view has no queue and no rally point.
        let view = snap.factory_of(id);
        let mut queue = view.map_or_else(Queue::idle, |f| queue_of(f, name));
        let mut state = structure_words(snap, &v, words);
        // One that does not stand produces nothing: what it is going through is its status.
        if (snap.construction_of(id).is_some() || snap.sale_of(id).is_some())
            && let Some(state) = state.take()
        {
            queue.status = Line::new(Part::Status, state, Tone::Plain);
        }
        return Some(Panel::One(One {
            id: Some(id),
            kind: v.kind,
            name: name(v.kind),
            livery: livery(v.owner),
            other: None,
            health: health_of(snap, id),
            state,
            tag,
            queue: Some(queue),
        }));
    }
    if own.len() == 1 {
        let id = own[0];
        let v = snap.get(id)?;
        return Some(Panel::One(One {
            id: Some(id),
            kind: v.kind,
            name: name(v.kind),
            livery: livery(v.owner),
            other: None,
            health: health_of(snap, id),
            state: match snap.stats_of(id).is_some_and(|s| s.footprint.is_some()) {
                true => structure_words(snap, &v, words),
                false => state_words(snap, id, words),
            },
            tag: None,
            queue: None,
        }));
    }
    let mut by_kind: BTreeMap<Kind, Entry> = BTreeMap::new();
    for &id in own {
        let Some(v) = snap.get(id) else { continue };
        let e = by_kind.entry(v.kind).or_insert_with(|| Entry {
            kind: v.kind,
            name: name(v.kind),
            count: 0,
            hp: 0,
            max_hp: 0,
            units: Vec::new(),
        });
        let max = u64::from(snap.max_hp(&v));
        e.count += 1;
        e.hp += u64::from(v.hp);
        e.max_hp += max;
        e.units.push(permille(u64::from(v.hp), max));
    }
    let mut entries: Vec<Entry> = by_kind.into_values().collect();
    for e in &mut entries {
        e.units.sort_by(|a, b| b.cmp(a));
    }
    entries.sort_by(|a, b| b.count.cmp(&a.count).then(a.kind.cmp(&b.kind)));
    Some(Panel::Group(Group {
        total: own.len(),
        entries,
    }))
}

fn health_of(snap: &SimSnapshot, id: EntityId) -> Option<(u32, u32)> {
    let v = snap.get(id)?;
    v.has_stats.then(|| (v.hp, snap.max_hp(&v)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_data::units::UnitDefs;
    use sf_sim::PlayerId;

    const P0: PlayerId = PlayerId(0);

    fn words() -> Words {
        crate::hud_layout::shipped_look().words.clone()
    }

    fn name(k: Kind) -> String {
        format!("kind{}", k.0)
    }

    /// The seats of the sandbox, each owner in a colour of its own.
    fn livery(p: PlayerId) -> Option<Livery> {
        crate::sandbox::faction_of_owner(p.0).map(|faction| Livery {
            faction,
            tint: Color(p.0, 1, 2, 255),
        })
    }

    #[test]
    fn health_is_rounded_down_and_bounded() {
        assert_eq!(permille(0, 0), 0);
        assert_eq!(permille(50, 200), 250);
        assert_eq!(permille(199, 200), 995);
        assert_eq!(permille(300, 200), 1000);
    }

    /// The selection of `ids` of the snapshot of these views.
    fn select(snap: &SimSnapshot, ids: &[EntityId]) -> Selection {
        let mut s = Selection::new(P0);
        for (i, &id) in ids.iter().enumerate() {
            s.click(snap, Some(id), i > 0);
        }
        s
    }

    /// One unit: its kind, name and health as the snapshot has them, and what it does; the enemy form
    /// has the tag and no state.
    #[test]
    fn one_unit_has_its_name_health_and_state_and_an_enemy_has_a_tag() {
        let (views, table) =
            SimSnapshot::test_views(&[("rifleman", 0, 3, 3, 35), ("rifleman", 1, 9, 9, 20)]);
        let snap = SimSnapshot::of_views(views, table);
        let (own, enemy) = (snap.views()[0].id, snap.views()[1].id);
        let defs = UnitDefs::embedded();
        let rifleman = Kind(defs.kind_of("rifleman").unwrap());
        let max = snap.max_hp(&snap.views()[0]);
        let sel = select(&snap, &[own]);
        let Some(Panel::One(one)) = build(&snap, &sel, &words(), &name, &livery) else {
            panic!("one unit is the one form")
        };
        assert_eq!(
            (
                one.kind,
                one.name.as_str(),
                one.health,
                one.state.as_deref()
            ),
            (
                rifleman,
                name(rifleman).as_str(),
                Some((35, max)),
                Some("idle")
            )
        );
        assert!(one.other.is_none() && one.queue.is_none() && one.tag.is_none());
        // An inspected enemy: the tag, its health, no orders.
        let mut sel = Selection::new(P0);
        sel.click(&snap, Some(enemy), false);
        let Some(Panel::One(e)) = build(&snap, &sel, &words(), &name, &livery) else {
            panic!("an inspected enemy is the one form")
        };
        let tag = |o: &One| o.other.clone().map(|o| (o.word, o.hostile));
        assert_eq!(tag(&e), Some(("enemy".to_owned(), true)));
        assert_eq!(e.state, None);
        assert_eq!(e.health.map(|h| h.0), Some(20));
        // Nothing selected, nothing shown.
        assert_eq!(
            build(&snap, &Selection::new(P0), &words(), &name, &livery),
            None
        );
    }

    /// A neutral thing (a civilian, a fuel depot) that is inspected is nobody's enemy: its own word, not
    /// in the warning tone.
    #[test]
    fn an_inspected_neutral_thing_is_not_tagged_as_an_enemy() {
        use crate::sandbox::{NEUTRAL, VEYRAN};
        let (views, table) = SimSnapshot::test_views(&[
            ("civilian", NEUTRAL, 3, 3, 10),
            ("fuel_depot", NEUTRAL, 9, 9, 50),
            ("rifleman", VEYRAN, 20, 9, 50),
        ]);
        let snap = SimSnapshot::of_views(views, table);
        for (view, want) in
            snap.views()
                .iter()
                .zip([("neutral", false), ("neutral", false), ("enemy", true)])
        {
            let mut sel = Selection::new(P0);
            sel.click(&snap, Some(view.id), false);
            let Some(Panel::One(one)) = build(&snap, &sel, &words(), &name, &livery) else {
                panic!("an inspected thing is the one form")
            };
            let other = one.other.expect("it is not ours");
            assert_eq!((other.word.as_str(), other.hostile), want);
        }
    }

    /// Every order has its own word; a new order does not compile without one (`order_word`).
    #[test]
    fn every_order_has_its_word() {
        use sf_math::{Fx, Vec2};
        use sf_sim::GuardTarget;
        let w = words();
        let (at, id) = (Vec2::from_ints(3, 4), EntityId::new(0, 0));
        for (order, want) in [
            (Order::Idle, "idle"),
            (Order::HoldPosition, "holding"),
            (Order::Move(at), "moving"),
            (Order::AttackMove(at), "moving"),
            (Order::Scatter, "moving"),
            (Order::Guard(GuardTarget::Point(at)), "guarding"),
            (Order::Guard(GuardTarget::Entity(id)), "guarding"),
            (Order::Attack(id), "attacking"),
            (Order::Pursue(id), "attacking"),
            (Order::AttackGround(at), "attacking"),
            (
                Order::AttackProp {
                    index: 0,
                    at,
                    edge: Fx::HALF,
                },
                "attacking",
            ),
        ] {
            assert_eq!(order_word(order, &w), want, "{order:?}");
        }
    }

    /// A group: one entry per kind, the most numerous first, equal counts by kind number, the health of
    /// a kind summed.
    #[test]
    fn a_group_has_a_count_for_each_kind_the_most_numerous_first() {
        let (views, table) = SimSnapshot::test_views(&[
            ("light_tank", 0, 3, 3, 100),
            ("rifleman", 0, 4, 3, 10),
            ("rifleman", 0, 5, 3, 20),
            ("rifleman", 0, 6, 3, 30),
            ("harvester", 0, 7, 3, 50),
        ]);
        let snap = SimSnapshot::of_views(views, table);
        let ids: Vec<EntityId> = snap.views().iter().map(|v| v.id).collect();
        let Some(Panel::Group(g)) = build(&snap, &select(&snap, &ids), &words(), &name, &livery)
        else {
            panic!("five things are a group")
        };
        let defs = UnitDefs::embedded();
        let kind = |r: &str| Kind(defs.kind_of(r).unwrap());
        assert_eq!(g.total, 5);
        let counts: Vec<(Kind, u32)> = g.entries.iter().map(|e| (e.kind, e.count)).collect();
        let mut singles = [kind("light_tank"), kind("harvester")];
        singles.sort();
        assert_eq!(
            counts,
            [(kind("rifleman"), 3), (singles[0], 1), (singles[1], 1)]
        );
        assert_eq!(g.entries[0].hp, 60);
        // The health of each, the best first.
        let of = |hp: u64| permille(hp, g.entries[0].max_hp / 3);
        assert_eq!(g.entries[0].units, [30, 20, 10].map(of));
    }

    /// The group of `units` (role and how many) as the snapshot gives it.
    fn group_of(units: &[(&'static str, usize)]) -> Panel {
        let each = units.iter().flat_map(|&(role, n)| vec![role; n]);
        let items: Vec<_> = each
            .enumerate()
            .map(|(i, role)| (role, 0, i as i32 + 3, 3, 10))
            .collect();
        let (views, table) = SimSnapshot::test_views(&items);
        let snap = SimSnapshot::of_views(views, table);
        let ids: Vec<EntityId> = snap.views().iter().map(|v| v.id).collect();
        build(&snap, &select(&snap, &ids), &words(), &name, &livery).expect("a group")
    }

    /// Two kinds that change places by their counts are the same group; one without a kind it had, or with
    /// another one, is not.
    #[test]
    fn the_face_of_a_group_is_its_kinds_and_not_their_order() {
        let order = |p: &Panel| match p {
            Panel::Group(g) => g.entries.iter().map(|e| e.kind).collect::<Vec<_>>(),
            Panel::One(_) => panic!("a group"),
        };
        let tanks = group_of(&[("light_tank", 3), ("rifleman", 2)]);
        let men = group_of(&[("light_tank", 2), ("rifleman", 3)]);
        assert_ne!(order(&tanks), order(&men), "they change places");
        assert_eq!(tanks.face(), men.face());
        assert_ne!(tanks.face(), group_of(&[("light_tank", 3)]).face());
        let other = group_of(&[("light_tank", 3), ("harvester", 2)]);
        assert_ne!(tanks.face(), other.face());
    }

    /// A factory: its queue as tiles with the front one's progress, its status without the name, and the
    /// first of several selected carries the tag.
    #[test]
    fn a_factory_has_its_queue_as_tiles_and_the_first_of_several_has_a_tag() {
        let snap = match_at_740();
        let defs = UnitDefs::embedded();
        let barracks = Kind(defs.kind_of("barracks").unwrap());
        let id = barracks_of(&snap);
        let view = snap.factory_of(id).expect("a factory view").clone();
        assert!(!view.queue.is_empty());
        let Some(Panel::One(one)) = build(&snap, &select(&snap, &[id]), &words(), &name, &livery)
        else {
            panic!("one factory is the one form")
        };
        let q = one.queue.expect("a queue");
        assert_eq!(q.tiles.len(), view.queue.len());
        assert_eq!(
            q.tiles.iter().map(|t| t.kind).collect::<Vec<_>>(),
            view.queue.iter().map(|i| i.kind).collect::<Vec<_>>()
        );
        assert_eq!(
            q.tiles[0].permille,
            (view.front_ticks > 0).then_some(view.front_permille)
        );
        assert!(q.tiles[1..].iter().all(|t| t.permille.is_none()));
        assert!(
            !q.status.text.contains(&one.name),
            "the name is the panel's"
        );
        assert_eq!(one.tag, None);
        // The power plant and the barracks together: the barracks' readout, tagged.
        let plant = snap
            .views()
            .iter()
            .find(|v| v.owner == P0 && v.kind == Kind(defs.kind_of("power_plant").unwrap()))
            .expect("a power plant")
            .id;
        let Some(Panel::One(two)) = build(
            &snap,
            &select(&snap, &[plant, id]),
            &words(),
            &name,
            &livery,
        ) else {
            panic!("a factory among several keeps the factory form")
        };
        assert_eq!(two.kind, barracks);
        assert_eq!(two.tag.as_deref(), Some("first of 2 selected"));
    }

    /// The one thing of a panel for `id` of `snap`.
    fn one_of(snap: &SimSnapshot, id: EntityId) -> One {
        match build(snap, &select(snap, &[id]), &words(), &name, &livery) {
            Some(Panel::One(one)) => one,
            other => panic!("one thing is the one form: {other:?}"),
        }
    }

    /// An inspected thing has the faction and the colour of its owner, not the player's, the neutral
    /// owner too; an owner without a seat has none.
    #[test]
    fn a_thing_has_the_picture_of_its_owners_faction_and_colour() {
        use crate::sandbox::{MERIDIAN, NEUTRAL, VEYRAN};
        let (views, table) = SimSnapshot::test_views(&[
            ("rifleman", MERIDIAN, 3, 3, 50),
            ("rifleman", VEYRAN, 9, 9, 50),
            ("medic", VEYRAN, 20, 9, 50),
            ("rifleman", NEUTRAL, 25, 9, 50),
            ("rifleman", 7, 30, 9, 50),
        ]);
        let snap = SimSnapshot::of_views(views, table);
        for (view, want) in snap.views().iter().zip([
            Some((Faction::Meridian, MERIDIAN)),
            Some((Faction::Veyran, VEYRAN)),
            Some((Faction::Veyran, VEYRAN)),
            Some((Faction::Neutral, NEUTRAL)),
            None,
        ]) {
            let got = one_of(&snap, view.id).livery;
            assert_eq!(got.map(|l| (l.faction, l.tint.0)), want, "{view:?}");
        }
    }

    /// A structure says what it is going through, and nothing when there is nothing to say: no tower is
    /// "idle". What the owner of too little power has says so.
    #[test]
    fn a_structure_says_what_it_is_going_through_and_is_never_idle() {
        use sf_sim::{Construction, SaleProgress};
        let snap = || {
            let (views, table) = SimSnapshot::test_views(&[("defence_tower", 0, 3, 3, 100)]);
            let snap = SimSnapshot::of_views(views, table);
            let id = snap.views()[0].id;
            (snap, id)
        };
        let state = |snap: &SimSnapshot, id| one_of(snap, id).state;
        let (s, id) = snap();
        assert_eq!(state(&s, id), None);
        let going_up = Construction {
            left: 58,
            total: 100,
        };
        let (mut s, id) = snap();
        s.set_construction_for_test(id, going_up, false);
        assert_eq!(state(&s, id).as_deref(), Some("under construction 42%"));
        s.set_power_for_test(P0, (100, 200), 500);
        assert_eq!(
            state(&s, id).as_deref(),
            Some("under construction 42%, low power")
        );
        let (mut s, id) = snap();
        s.set_construction_for_test(id, going_up, true);
        assert_eq!(
            state(&s, id).as_deref(),
            Some("under construction 42%, waiting for credits")
        );
        for (status, want) in [
            (RepairStatus::Repairing, "being repaired"),
            (RepairStatus::WaitingForMoney, "repair waits for credits"),
        ] {
            let (mut s, id) = snap();
            s.set_repair_for_test(id, status);
            assert_eq!(state(&s, id).as_deref(), Some(want));
        }
        let (mut s, id) = snap();
        s.set_power_for_test(P0, (100, 200), 500);
        assert_eq!(state(&s, id).as_deref(), Some("low power"));
        s.set_sale_for_test(id, SaleProgress { left: 5, total: 10 });
        assert_eq!(state(&s, id).as_deref(), Some("being sold"));
        // Enough power, or another player's shortage: nothing.
        let (mut s, id) = snap();
        s.set_power_for_test(P0, (200, 200), 1000);
        assert_eq!(state(&s, id), None);
        s.set_power_for_test(PlayerId(1), (100, 200), 500);
        assert_eq!(state(&s, id), None);
    }

    /// A factory that goes up or is being sold has that as its status, in the panel and in the text
    /// readout; one that is being repaired keeps its own status and has a line more.
    #[test]
    fn a_factory_that_does_not_stand_says_why_instead_of_idle() {
        use sf_sim::{Construction, SaleProgress};
        let mut s = match_at_740();
        s.set_power_for_test(P0, (200, 100), 1000);
        let id = barracks_of(&s);
        s.set_repair_for_test(id, RepairStatus::Repairing);
        let one = one_of(&s, id);
        assert_eq!(one.state.as_deref(), Some("being repaired"));
        let queue = one.queue.as_ref().unwrap();
        let lines = production_view::factory_lines("barracks", one.state.as_deref(), queue, None);
        assert_eq!(lines[0].text, format!("barracks: {}", queue.status.text));
        assert_eq!(lines[1].text, "being repaired");
        s.set_construction_for_test(
            id,
            Construction {
                left: 58,
                total: 100,
            },
            false,
        );
        let one = one_of(&s, id);
        let status = |one: &One| one.queue.as_ref().unwrap().status.text.clone();
        assert_eq!(status(&one), "under construction 42%");
        assert_eq!(one.state, None);
        s.set_sale_for_test(id, SaleProgress { left: 5, total: 10 });
        assert_eq!(status(&one_of(&s, id)), "being sold");
    }

    /// The shipped match once its base stands.
    fn match_at_740() -> SimSnapshot {
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/scenarios/match.ron");
        let scenario = sf_headless::scenario::Scenario::load(&file).unwrap();
        let mut world = scenario.build_world().unwrap();
        while world.tick().0 < 740 {
            world.step();
        }
        SimSnapshot::capture(&world)
    }

    fn barracks_of(snap: &SimSnapshot) -> EntityId {
        let barracks = Kind(UnitDefs::embedded().kind_of("barracks").unwrap());
        let mut views = snap.views().iter();
        let own = views.find(|v| v.owner == P0 && v.kind == barracks);
        own.expect("the barracks stands at tick 740").id
    }
}
