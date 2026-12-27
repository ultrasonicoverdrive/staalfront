//! The command buttons of the selection panel (WP11.17m-5, `docs/rules/hud.md` "The commands"): which
//! buttons a selection has, which of them can be used, and the **aim**, the mode in which the next click on
//! the field is the order's target.
//!
//! **No order is made here that the keys do not make.** A button without a target is given to the handler of
//! its key (`Runner::handle_orders`, `Runner::handle_production`). A button with a target holds the key's
//! modifier for one click: the cursor is [`cursor_context`] and the click goes through `Runner::order_click`, as
//! a right click does, the rally point of a factory selected with the units included. The aim adds one thing, a
//! refusal: a click that would give an order of another name (a guard while the player aims an attack) does nothing.
//!
//! Presentation only: nothing here is in the simulation, a save or a replay; the orders are.

use sf_data::hud_look::{CommandWord, CommandWords};
use sf_engine::Action;
use sf_engine::input::Bindings;
use sf_sim::EntityId;
use sf_ui::Sign;

use crate::cursor::{CursorKind, Hover, Modifiers, cursor_context};
use crate::production_view::selected_factory;
use crate::selection::Selection;
use crate::sim_snapshot::SimSnapshot;

/// A command button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandButton {
    Attack,
    Stop,
    Hold,
    Guard,
    Scatter,
    Fire,
    Rally,
    Add,
    Next,
    Cancel,
}

impl CommandButton {
    /// The buttons of units, in rows of three.
    pub const UNITS: [CommandButton; 6] = [
        CommandButton::Attack,
        CommandButton::Stop,
        CommandButton::Hold,
        CommandButton::Guard,
        CommandButton::Scatter,
        CommandButton::Fire,
    ];
    /// The buttons of a factory, in one row.
    pub const FACTORY: [CommandButton; 4] = [
        CommandButton::Rally,
        CommandButton::Add,
        CommandButton::Next,
        CommandButton::Cancel,
    ];

    /// The action whose key does the same; `None` for the guard, which is a right click on one of ours.
    pub const fn action(self) -> Option<Action> {
        Some(match self {
            CommandButton::Attack => Action::OrderAttackMove,
            CommandButton::Stop => Action::OrderStop,
            CommandButton::Hold => Action::OrderHold,
            CommandButton::Guard => return None,
            CommandButton::Scatter => Action::OrderScatter,
            CommandButton::Fire => Action::OrderForceFire,
            CommandButton::Rally => Action::RallySet,
            CommandButton::Add => Action::ProduceQueue,
            CommandButton::Next => Action::ProduceCycle,
            CommandButton::Cancel => Action::ProduceCancel,
        })
    }

    /// Whether it is off for units that have no weapon.
    pub const fn needs_weapon(self) -> bool {
        matches!(self, CommandButton::Attack | CommandButton::Fire)
    }

    /// What the next click is aimed for; `None` for a button that acts at once.
    pub const fn aim(self) -> Option<Aim> {
        match self {
            CommandButton::Attack => Some(Aim::Attack),
            CommandButton::Guard => Some(Aim::Guard),
            CommandButton::Fire => Some(Aim::Fire),
            CommandButton::Rally => Some(Aim::Rally),
            _ => None,
        }
    }

    pub const fn sign(self) -> Sign {
        match self {
            CommandButton::Attack => Sign::Attack,
            CommandButton::Stop => Sign::Stop,
            CommandButton::Hold => Sign::Hold,
            CommandButton::Guard => Sign::Guard,
            CommandButton::Scatter => Sign::Scatter,
            CommandButton::Fire => Sign::Fire,
            CommandButton::Rally => Sign::Rally,
            CommandButton::Add => Sign::Add,
            CommandButton::Next => Sign::Next,
            CommandButton::Cancel => Sign::Cancel,
        }
    }

    pub const fn word(self, words: &CommandWords) -> &CommandWord {
        match self {
            CommandButton::Attack => &words.attack,
            CommandButton::Stop => &words.stop,
            CommandButton::Hold => &words.hold,
            CommandButton::Guard => &words.guard,
            CommandButton::Scatter => &words.scatter,
            CommandButton::Fire => &words.fire,
            CommandButton::Rally => &words.rally,
            CommandButton::Add => &words.add,
            CommandButton::Next => &words.next,
            CommandButton::Cancel => &words.cancel,
        }
    }
}

/// What the next click on the field is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    Attack,
    Guard,
    Fire,
    Rally,
}

impl Aim {
    /// The modifiers of the click: those of the order's key, whatever is held, and the queue key as it is.
    pub const fn modifiers(self, held: Modifiers) -> Modifiers {
        Modifiers {
            queue: held.queue,
            attack_move: matches!(self, Aim::Attack),
            force_fire: matches!(self, Aim::Fire),
        }
    }

    /// Whether a click under the cursor `kind` is this order. An enemy under the pointer is attacked with
    /// either key held, so both take it.
    const fn takes(self, kind: CursorKind) -> bool {
        match self {
            Aim::Attack => matches!(kind, CursorKind::Attack | CursorKind::AttackMove),
            Aim::Guard => matches!(kind, CursorKind::Guard),
            Aim::Fire => matches!(
                kind,
                CursorKind::ForceFire | CursorKind::ForceFireProp | CursorKind::Attack
            ),
            Aim::Rally => matches!(kind, CursorKind::Rally),
        }
    }

    /// The cursor while aiming: what the click will do, or the forbidden sign where it does nothing. The
    /// scroll arrows of the screen's edge stay.
    pub fn cursor(
        self,
        world: &SimSnapshot,
        selection: &Selection,
        hover: &Hover,
        held: Modifiers,
    ) -> CursorKind {
        let kind = match self {
            // The rally key sets the point on the cell under the pointer, whatever stands there.
            Aim::Rally => match crate::cursor::scroll_cursor(hover.edges) {
                Some(scroll) => scroll,
                None if hover.point.and_then(|p| world.cell_at(p)).is_some() => CursorKind::Rally,
                None => CursorKind::NoGo,
            },
            _ => cursor_context(world, selection, hover, self.modifiers(held)),
        };
        match kind.is_scroll() || self.takes(kind) {
            true => kind,
            false => CursorKind::NoGo,
        }
    }

    /// The modifiers with which a click counts as a right click, those of the order's key; `None` where that right
    /// click is another order. The rally point has a handler of its own.
    pub fn click(
        self,
        world: &SimSnapshot,
        selection: &Selection,
        hover: &Hover,
        held: Modifiers,
    ) -> Option<Modifiers> {
        let modifiers = self.modifiers(held);
        self.takes(cursor_context(world, selection, hover, modifiers))
            .then_some(modifiers)
    }
}

/// An aim that is on, and for whom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Aiming {
    pub what: Aim,
    ids: Vec<EntityId>,
    /// An order was given with the queue key held: the aim stays until the key is let go.
    kept: bool,
}

impl Aiming {
    pub fn new(what: Aim, selection: &Selection) -> Aiming {
        Aiming {
            what,
            ids: selection.ids().to_vec(),
            kept: false,
        }
    }

    /// Whether the aim goes on after its order was given: with the queue key held it takes the next click too.
    pub fn after_order(&mut self, queue: bool) -> bool {
        self.kept = queue;
        queue
    }

    /// Whether the aim was kept by the queue key and that key is up now.
    pub const fn let_go(&self, queue: bool) -> bool {
        self.kept && !queue
    }

    /// Whether what is selected is still what the aim began with. One that died since does not count: a loss
    /// in a fight must not take the aim out of the player's hand. The last one that could take the order does: its
    /// button is off then, or not there any more.
    pub fn holds(&self, world: &SimSnapshot, selection: &Selection) -> bool {
        let alive = |id: &&EntityId| world.is_alive(**id);
        !selection.is_empty()
            && self
                .ids
                .iter()
                .filter(alive)
                .eq(selection.ids().iter().filter(alive))
            && offers(world, selection, 0).is_some_and(|(_, all)| {
                all.iter()
                    .any(|o| o.live && o.what.aim() == Some(self.what))
            })
    }
}

/// One button of this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandItem {
    pub what: CommandButton,
    /// It can be used now.
    pub live: bool,
    /// The next click is for it.
    pub aiming: bool,
    /// What it sets is set: the factory has a rally point. The tooltip says so; the button looks the same.
    pub set: bool,
    /// The key that does the same, as the player reads it; `None` without one.
    pub key: Option<String>,
}

/// The buttons of this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandBar {
    pub items: Vec<CommandItem>,
    /// They are a factory's.
    pub factory: bool,
}

/// What a selection has of one button.
struct Offer {
    what: CommandButton,
    live: bool,
    set: bool,
}

/// The buttons for the selection and whether they are a factory's: the units' when one of them can take an
/// order, a factory selected with them or not (its queue stays in the panel and its keys work); else the
/// factory's; `None` for anything else (a structure, something of someone else's, nothing). `kinds`: how many
/// kinds of units the factory offers now. A button that the selection cannot use stands in its place, off: the
/// places never change. The queue's buttons are for the first selected factory, whose queue the panel shows;
/// the rally button is for every selected one that stands ([`crate::rally::set_all`]).
fn offers(world: &SimSnapshot, selection: &Selection, kinds: usize) -> Option<(bool, Vec<Offer>)> {
    let item = |what: CommandButton, live: bool, set: bool| Offer { what, live, set };
    let (mut any, mut armed, mut aims) = (false, false, false);
    for id in selection.orderable_iter(world) {
        any = true;
        let has_weapon = world
            .stats_of(id)
            .is_some_and(|s| s.weapon_range > sf_math::Fx::ZERO);
        armed |= has_weapon;
        // The same rule as the cursor's force fire ([`SimSnapshot::fires_at_points`]).
        aims |= has_weapon
            && world
                .get(id)
                .is_some_and(|own| world.fires_at_points(own.kind));
    }
    if any {
        let all = CommandButton::UNITS.map(|b| {
            let live = match b {
                CommandButton::Fire => aims,
                _ => armed || !b.needs_weapon(),
            };
            item(b, live, false)
        });
        return Some((false, all.into()));
    }
    let (id, _) = selected_factory(world, selection)?;
    let standing = || crate::rally::selected_factories(world, selection);
    let works = standing().any(|(f, _)| f == id);
    let rallies = standing().next().is_some();
    let view = world.factory_of(id);
    let queued = view.map_or(0, |v| v.queue.len());
    let rally = view.is_some_and(|v| v.rally.is_some());
    let items = CommandButton::FACTORY.map(|what| {
        let live = match what {
            CommandButton::Rally => rallies,
            CommandButton::Add => works && kinds > 0,
            CommandButton::Next => kinds > 1,
            _ => queued > 0,
        };
        item(what, live, rally && what == CommandButton::Rally)
    });
    Some((true, items.into()))
}

/// The buttons of this frame ([`offers`]), with the player's keys and the aim that is on.
pub fn build(
    world: &SimSnapshot,
    selection: &Selection,
    kinds: usize,
    aiming: Option<Aim>,
    bindings: &Bindings,
) -> Option<CommandBar> {
    let (factory, all) = offers(world, selection, kinds)?;
    let item = |Offer { what, live, set }: Offer| CommandItem {
        what,
        live,
        aiming: aiming.is_some() && what.aim() == aiming,
        set,
        key: what
            .action()
            .and_then(|a| crate::settings::primary_key_name(bindings, a)),
    };
    Some(CommandBar {
        items: all.into_iter().map(item).collect(),
        factory,
    })
}

/// A key as it stands in the corner of a button: `Left Ctrl` is `Ctrl` there.
pub fn short_key(key: &str) -> &str {
    ["Left ", "Right "]
        .iter()
        .find_map(|side| key.strip_prefix(side))
        .unwrap_or(key)
}

/// The lines of the tooltip: the name and the key that does the same, or, when it is off, why (the order it
/// stands for cannot be given with the key either; a right click with that key held may still be a plain move); and
/// what is set.
pub fn tooltip_lines(item: &CommandItem, words: &CommandWords) -> Vec<String> {
    let word = item.what.word(words);
    let key = item.key.as_deref().unwrap_or(&words.no_key);
    let second = match item.live || word.off.is_empty() {
        true => word.key.replace("{key}", key),
        false => word.off.clone(),
    };
    let mut lines = vec![word.name.clone(), second];
    if item.set {
        let set = &crate::hud_layout::shipped_look().words.factory.rally_set;
        lines.push(crate::production_view::sentence(set));
    }
    lines
}

#[cfg(test)]
mod tests;
