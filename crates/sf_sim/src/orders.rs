//! Orders as state (WP3.4).
//!
//! A command is something a player *asks*; an order is what a unit *has*. A
//! unit stores its current [`Order`] and a short queue of the orders that come
//! after it, and carries them out on its own, tick after tick, until it is
//! done, loses its target or is given something else (receiving an order does
//! not mean the action is completed). Nothing here depends on the click that
//! created the order.
//!
//! # The orders
//!
//! | Order | The unit... | Ends when |
//! |---|---|---|
//! | [`Order::Idle`] | has no order (the command that puts a unit there is `Stop`) | never; any other order replaces it |
//! | [`Order::HoldPosition`] | stands still on purpose and never moves | never by itself; it blocks the queue behind it |
//! | [`Order::Move`] | goes to a point | it is within [`ARRIVE_TOLERANCE`] of the point |
//! | [`Order::Attack`] | goes toward an entity until it is within its first weapon's reach, then faces it | the target is gone (dead, despawned, stale id) |
//! | [`Order::AttackMove`] | goes to a point and, in a world with targeting (WP5.4), stops to fight what it meets in reach on the way | it is within [`ARRIVE_TOLERANCE`] of the point |
//! | [`Order::Guard`] | goes to a point and stays there, or follows an entity and stays near it | a point guard never ends by itself; an entity guard ends when the entity is gone |
//! | [`Order::Scatter`] | takes a short step in a deterministic direction | it is within [`ARRIVE_TOLERANCE`] of the spot |
//! | [`Order::AttackGround`], [`Order::AttackProp`] | goes toward a point (or a prop) until it is within its first weapon's reach and fires at it; inside that weapon's minimum range it first steps back (WP5.7) | a point never ends by itself, a prop when it has fallen; both when there is no spot to step back to, or none the unit can reach |
//! | [`Order::Pursue`] | what an `Attack` does, on a target the unit chose itself (WP5.4); a player cannot give it | the target is gone, at zero hit points or (for a unit that may not follow) out of reach; the unit then goes back to the order it had |
//!
//! `Scatter` is a *command-time* order: when it becomes current it is replaced
//! by the [`Order::Move`] to the spot it picked (a pure function of the unit's
//! id and the tick, see [`scatter_offset`]), so a unit never has `Scatter` as
//! its current order, only in its queue.
//!
//! # The queue
//!
//! Each unit has a ring of [`ORDER_QUEUE_CAP`] orders in its own storage: no
//! allocation, no growth. A command with `queued: false` replaces the current
//! order and empties the queue; with `queued: true` it is appended (it becomes
//! the current order at once when the unit is idle). An append to a full queue
//! is refused for that unit, like any other order the unit cannot take. When
//! the current order ends, the next one in the queue starts on the following
//! tick; with an empty queue the unit goes idle.
//!
//! # Destination and route
//!
//! The order holds the *destination*: where the unit wants to be. The *route*
//! is how it gets there, and it is not part of the order: the unit has a
//! [`Route`](crate::path) of its own (WP4.2), reset whenever its order changes or
//! ends. The unit keeps the point it is steering at (the next waypoint) in its
//! `target` column, and `Pathing::steer` is the only place that decides it. A
//! unit that terrain binds asks for a route on the first tick of a walk, stands
//! still until it has one, and then follows the waypoints of its ring; aircraft
//! and the legacy walks steer straight at the destination. Arrival is always
//! judged against the destination, never against the waypoint, and a destination
//! that cannot be reached leaves the order as it is: the route ends in the
//! nearest cell that can be reached and says so (`World::route_of`).
//!
//! # Terrain (WP4.1)
//!
//! The walk toward the waypoint is bound by the unit's movement class
//! ([`crate::movement`]): it goes at the speed of the cell it stands in and
//! does not enter a cell the class cannot cross. A routed unit goes round such
//! cells; a step the terrain still refuses (a smoothed route that grazed a
//! corner) makes it ask for a route cell by cell, and a refusal on that leaves
//! it **standing with the order kept**: nothing ends the order and the queue
//! behind it waits, until a new order replaces it. Noticing that a route is
//! blocked later is the replan's (WP4.7, below).
//!
//! # Crowds (WP4.4)
//!
//! The walk of an order is the unit's own step; the bodies of the units are dealt
//! with afterwards by the crowd pass ([`crate::crowd`]). Two things happen here,
//! in [`go_to`], because they change what the order does: a unit that is blocked
//! by units that have arrived, near where it is going, counts as **arrived**
//! (the crowd is standing on its spot), and a unit that is **stuck** replaces its
//! walk for a few ticks by a step to a free neighbouring spot. A new order, or the
//! end of one, forgets all of it (`CrowdState::reset_progress`).
//!
//! # Replanning (WP4.7)
//!
//! The destination stays in the order; the route is made again when it stops being the
//! way (`docs/rules/pathfinding.md`, "Replanning"). A change of the map near the route and
//! a target that moved are noticed by [`Pathing::steer`] (the second behind a cooldown); a
//! unit that is stuck asks for a new route round the bodies that stand still, from the crowd
//! pass; and a unit that has asked `ReplanConfig::max` times in this order and is stuck
//! still **gives the order up** (`CrowdState::give_up`, carried out at the top of [`run`]):
//! it ends as if it were done, the next queued order starts or the unit is idle where it
//! stands. A target that is gone ends an `Attack` or a `Guard` of an entity by the
//! generation of its id ([`live_slot`]). A unit in reach of its target keeps the route it
//! has, so that a target that steps out of reach again and again is not a request for a
//! route each time.
//!
//! # Turning (WP4.5)
//!
//! The walk toward the waypoint turns the hull the way the unit's movement class does
//! ([`crate::turning`]): infantry at once, tanks on the spot, wheeled vehicles, hovercraft and
//! vessels only while they move. A waypoint that is not the last counts as reached a quarter of a
//! cell short for the classes that have to move to turn, which cannot land within a step of a
//! point off their line. An [`Order::Attack`] in reach turns the hull of a unit without a turret
//! toward the victim, and leaves the hull of a unit with one to the turret
//! ([`crate::turret`]), which aims at the victim from the tick of the order.
//!
//! # Formations (WP4.6)
//!
//! A unit of a formation ([`crate::formation`]) has a `Move` order like any other, but [`go_to`]
//! asks the formation first what it does this tick: walk straight to its slot, stand, or go on with
//! the order's own walk (the leader at the pace of the formation; a unit that cannot see its slot).
//! Any new order or the end of one takes the unit out of its formation (`begin`, `clear`).
//!
//! # Choosing targets (WP5.4)
//!
//! A world with targeting ([`crate::targeting`], `docs/rules/targeting.md`) lets an idle unit, a
//! unit on `HoldPosition`, a guard and a unit on attack-move pick a target in reach, and fire back
//! at whoever shoots them. The unit puts itself on an [`Order::Pursue`] on the target and keeps the
//! order it had; when the target is gone the order is begun again. [`Order::Pursue`] is walked like an
//! [`Order::Attack`], except that it heads for the place where the target stood at the end of the
//! last tick (so that the slot order cannot matter) and, for a unit that may not follow its target
//! (everything but an idle unit or a guard that was shot at from beyond its reach), it never walks.
//! A move order is never interrupted. The reach used for [`Order::Attack`] is
//! `UnitStats::weapon_range`, the first weapon's range (WP5.1); `Pursue` uses the range of the
//! weapon that chose the target, from the weapon table. `UnitStats::weapon_range` stays because the
//! pinned scenarios without a weapon table hash it and `sf_game` has no table yet; the world
//! refuses a table whose first weapons disagree with it.

use sf_math::{Facing, Fx, Vec2};

use crate::behavior::{Motion, Walk, walk};
use crate::crowd::{
    CROWD_ARRIVE, CROWD_ARRIVE_ALONE, CROWD_ARRIVE_DISC, CROWD_ARRIVE_STEP, Claim, WAYPOINT_CROWD,
};
use crate::entities::{Entities, NO_DEF};
use crate::formation::{self, Member};
use crate::ids::{EntityId, Tick};
use crate::movement::Ground;
use crate::path::{Aim, Pathing, RouteState, Steer};
use crate::targeting;
use crate::turning::{self, Turning};
use crate::turret;
use crate::units::{UnitClass, UnitStats, UnitTable};
use crate::weapons::{self, Arsenal};
use crate::world::mix64;

/// How many orders wait behind the current one. A queue append beyond it is
/// refused. A constant, not data: it sizes every unit's storage.
pub const ORDER_QUEUE_CAP: usize = 8;

/// How near to its destination a unit counts as arrived, in cells: an eighth
/// of a cell is half a metre. A unit that is within one step of the
/// destination snaps onto it, as the legacy `MoveTo` does.
pub const ARRIVE_TOLERANCE: Fx = Fx::from_ratio(1, 8);

/// Ticks a unit must have been held up by units that have arrived, all told, to count
/// as one more sidestep when it is judged to have arrived in the crowd (the sidesteps
/// themselves come every `stuck_ticks`, 60 as shipped).
const PRESSED_PER_STEP: u32 = 60;

/// A guard that follows an entity stops when it is this near the entity's edge,
/// in cells.
pub const GUARD_CLOSE: Fx = Fx::from_ratio(3, 2);

/// A guard that stands near an entity starts following again when it is this
/// far from the entity's edge, in cells. Bigger than [`GUARD_CLOSE`], so a
/// guard does not shuffle back and forth at the boundary.
pub const GUARD_LEASH: Fx = Fx::from_ratio(5, 2);

/// The shortest step of a scatter, in cells.
pub const SCATTER_MIN: Fx = Fx::ONE;

/// The longest step of a scatter, in cells.
pub const SCATTER_MAX: Fx = Fx::from_int(3);

/// What a guard watches over.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum GuardTarget {
    /// A spot on the map, in cells.
    Point(Vec2),
    /// An entity, followed wherever it goes.
    Entity(EntityId),
}

/// One order. See the [module documentation](self) for what each does.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Order {
    /// No order. Phase 5 lets an idle unit react (return fire, auto-acquire).
    Idle,
    /// Stand still on purpose: the unit never moves, not to chase and not to
    /// get closer. Phase 5 may fire from it at what is in range, but it never
    /// moves by itself. It never ends by itself and a queued order behind it
    /// waits until it is replaced or stopped.
    HoldPosition,
    /// Go to a point, in cells.
    Move(Vec2),
    /// Go for an entity until it is in weapon reach.
    Attack(EntityId),
    /// Go to a point, engaging what is met on the way (phase 5).
    AttackMove(Vec2),
    /// Watch over a point or an entity.
    Guard(GuardTarget),
    /// A short step in a deterministic direction.
    Scatter,
    /// Go for an entity the unit chose itself (WP5.4): an `Attack` that a unit gives itself and
    /// that a player cannot. The order the unit had is kept in its engagement and begun again when this
    /// one ends.
    Pursue(EntityId),
    /// Force fire on the ground (WP11.14k): go until the point is within the first weapon's reach, face it and
    /// fire every weapon that reaches at it, again and again. A point on the map, in cells. It never ends by
    /// itself (like a hold): a new order or a stop does. Units never choose it.
    AttackGround(Vec2),
    /// Force fire on a prop (WP11.14k, `docs/rules/props.md`): what an `AttackGround` does at the middle `at` of the
    /// footprint of prop `index`, with the reach measured to `edge` (half the longer side of the footprint) the way
    /// an attack on a structure measures it. Ends when the prop has fallen. The world fills `at` and `edge` from
    /// the prop when the command runs; they are part of the order so that walking and firing need no props.
    AttackProp {
        /// The prop: its place in the props file.
        index: u32,
        /// The middle of its footprint, in cells.
        at: Vec2,
        /// Half the longer side of its footprint, in cells.
        edge: Fx,
    },
}

impl Order {
    /// The point a force-fire order shoots at and the reach added to the weapon's for it; `None` for every
    /// other order.
    pub(crate) fn force_aim(self) -> Option<(Vec2, Fx)> {
        match self {
            Order::AttackGround(p) => Some((p, Fx::ZERO)),
            Order::AttackProp { at, edge, .. } => Some((at, edge)),
            _ => None,
        }
    }

    /// Writes the order into a hash: a tag, then its fields. Stable.
    pub(crate) fn write_hash(self, h: &mut sf_math::hash::Fnv1a64) {
        match self {
            Order::Idle => h.write_u8(0),
            Order::Move(p) => {
                h.write_u8(1);
                h.write_vec2(p);
            }
            Order::Attack(id) => {
                h.write_u8(2);
                h.write_u32(id.index());
                h.write_u32(id.generation());
            }
            Order::AttackMove(p) => {
                h.write_u8(3);
                h.write_vec2(p);
            }
            Order::Guard(GuardTarget::Point(p)) => {
                h.write_u8(4);
                h.write_vec2(p);
            }
            Order::Guard(GuardTarget::Entity(id)) => {
                h.write_u8(5);
                h.write_u32(id.index());
                h.write_u32(id.generation());
            }
            Order::Scatter => h.write_u8(6),
            Order::HoldPosition => h.write_u8(7),
            Order::Pursue(id) => {
                h.write_u8(8);
                h.write_u32(id.index());
                h.write_u32(id.generation());
            }
            Order::AttackGround(p) => {
                h.write_u8(9);
                h.write_vec2(p);
            }
            Order::AttackProp { index, at, edge } => {
                h.write_u8(10);
                h.write_u32(index);
                h.write_vec2(at);
                h.write_fx(edge);
            }
        }
    }
}

/// The orders waiting behind a unit's current one: a fixed-size ring.
///
/// Two queues are equal when they hold the same orders in the same order,
/// wherever the ring happens to start.
#[derive(Copy, Clone, Debug)]
pub(crate) struct OrderQueue {
    items: [Order; ORDER_QUEUE_CAP],
    head: u8,
    len: u8,
}

impl OrderQueue {
    pub(crate) const EMPTY: OrderQueue = OrderQueue {
        items: [Order::Idle; ORDER_QUEUE_CAP],
        head: 0,
        len: 0,
    };

    pub(crate) fn len(&self) -> usize {
        usize::from(self.len)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Appends an order; false (and nothing changes) if the ring is full.
    pub(crate) fn push_back(&mut self, order: Order) -> bool {
        if self.len() >= ORDER_QUEUE_CAP {
            return false;
        }
        let at = (usize::from(self.head) + self.len()) % ORDER_QUEUE_CAP;
        self.items[at] = order;
        self.len += 1;
        true
    }

    /// Takes the order at the front.
    pub(crate) fn pop_front(&mut self) -> Option<Order> {
        if self.is_empty() {
            return None;
        }
        let order = self.items[usize::from(self.head)];
        // A neutral value in the vacated place, so no stale order lingers.
        self.items[usize::from(self.head)] = Order::Idle;
        self.head = ((usize::from(self.head) + 1) % ORDER_QUEUE_CAP) as u8;
        self.len -= 1;
        Some(order)
    }

    /// The orders, front first.
    pub(crate) fn iter(&self) -> impl Iterator<Item = Order> + '_ {
        (0..self.len()).map(|k| self.items[(usize::from(self.head) + k) % ORDER_QUEUE_CAP])
    }
}

impl PartialEq for OrderQueue {
    fn eq(&self, other: &OrderQueue) -> bool {
        self.iter().eq(other.iter())
    }
}

impl Eq for OrderQueue {}

/// The step a scatter takes, from the unit's id and the tick it starts on: a
/// direction (one of 256) and a length between [`SCATTER_MIN`] and
/// [`SCATTER_MAX`]. A pure function: the same unit on the same tick always
/// scatters the same way, on every machine, and it consumes no randomness
/// from the unit's own stream.
pub fn scatter_offset(id: EntityId, tick: Tick) -> Vec2 {
    let unit = u64::from(id.index()) | (u64::from(id.generation()) << 32);
    // The salt keeps the finalizer away from its fixed point at zero (unit 0
    // on tick 0 would otherwise always take the shortest step east).
    let bits =
        mix64(mix64(unit ^ 0xA5A5_5A5A_C3C3_3C3C) ^ tick.0.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let facing = Facing::new((bits >> 56) as u8);
    let span = (SCATTER_MAX.raw() - SCATTER_MIN.raw()) as u64 + 1;
    let length = Fx::from_raw(SCATTER_MIN.raw() + ((bits & 0xFFFF_FFFF) % span) as i64);
    Vec2::from_facing(facing, length)
}

/// Where the current order of unit `i` wants the unit to be: the point of a move, an
/// attack-move or a guard of a point, the live position of the entity of an attack or
/// a guard of an entity; `None` for an order that does not walk, or whose entity is gone.
/// For a force-fire order this is the point fired at, also while the unit steps back from
/// it (WP5.7): where it walks then is what its route was asked for
/// ([`Pathing::route_want`]).
pub(crate) fn destination_of(e: &Entities, i: usize) -> Option<Vec2> {
    match e.order[i] {
        Order::Move(p) | Order::AttackMove(p) | Order::Guard(GuardTarget::Point(p)) => Some(p),
        Order::AttackGround(p) => Some(p),
        Order::AttackProp { at, .. } => Some(at),
        Order::Attack(id) | Order::Guard(GuardTarget::Entity(id)) => {
            live_slot(e, id).map(|j| e.pos[j])
        }
        // Where the target stood at the end of the last tick, as `run` walks it.
        Order::Pursue(id) => live_slot(e, id).map(|_| e.eng[i].aim),
        Order::Idle | Order::HoldPosition | Order::Scatter => None,
    }
}

/// True if slot `j` holds the entity `id` names.
pub(crate) fn live_slot(e: &Entities, id: EntityId) -> Option<usize> {
    let j = id.index() as usize;
    (e.alive.get(j) == Some(&true) && e.generation[j] == id.generation()).then_some(j)
}

/// Half the width of what entity `j` is, in cells: the distance from its
/// middle to its edge, for a reach measured to the edge. For a structure the
/// shorter half side, which never overstates how close a unit is.
pub(crate) fn radius_of(e: &Entities, j: usize, units: &UnitTable) -> Fx {
    if e.def[j] == NO_DEF {
        return if e.cell[j] == crate::terrain::NO_CELL {
            Fx::ZERO
        } else {
            Fx::HALF
        };
    }
    radius_of_stats(units.at(e.def[j] as usize))
}

/// [`radius_of`] for a unit kind: half the `size`, for a structure the shorter half side.
pub(crate) fn radius_of_stats(stats: &UnitStats) -> Fx {
    match (stats.class(), stats.footprint) {
        (UnitClass::Structure, Some(fp)) => Fx::from_ratio(i64::from(fp.width.min(fp.height)), 2),
        _ => stats.size.div_int(2),
    }
}

/// The first weapon's range of entity `i`, zero if it has no entry or no weapon.
pub(crate) fn weapon_range_of(e: &Entities, i: usize, units: &UnitTable) -> Fx {
    if e.def[i] == NO_DEF {
        Fx::ZERO
    } else {
        units.at(e.def[i] as usize).weapon_range
    }
}

/// Starts `order` as the current order of unit `i` on tick `tick`. A scatter
/// turns into the move to the spot it picks; the spot is kept inside
/// `bounds` (the smallest and largest valid position).
pub(crate) fn begin(e: &mut Entities, i: usize, order: Order, tick: Tick, bounds: (Vec2, Vec2)) {
    let order = match order {
        Order::Scatter => {
            let id = EntityId::new(i as u32, e.generation[i]);
            Order::Move((e.pos[i] + scatter_offset(id, tick)).clamp(bounds.0, bounds.1))
        }
        other => other,
    };
    e.order[i] = order;
    e.target[i] = None;
    e.guard_walking[i] = false;
    // Any new order ends an engagement (WP5.4); the unit that engaged itself sets it again after.
    e.eng[i].forget();
    e.crowd[i].reset_progress();
    // A new order lets go of the arrival slot the unit stood on (WP4.4b).
    e.crowd[i].claim = Claim::default();
    e.crowd[i].disc = Fx::ZERO;
    e.crowd[i].home = None;
    e.crowd[i].home_wait = 0;
    e.crowd[i].home_rest = false;
    // A new order takes the unit out of its formation (WP4.6).
    e.form[i] = Member::NONE;
    e.route.reset(i);
    e.behavior[i] = if order == Order::Idle {
        crate::behavior::Behavior::Idle
    } else {
        crate::behavior::Behavior::Ordered
    };
}

/// Gives unit `i` an order: replaces the current one and empties the queue,
/// or, when `queued`, appends it (starting it at once if the unit is idle).
/// False (nothing changes) if the queue is full.
pub(crate) fn give(
    e: &mut Entities,
    i: usize,
    order: Order,
    queued: bool,
    tick: Tick,
    bounds: (Vec2, Vec2),
) -> bool {
    forget_give_up(e, i);
    if queued && e.order[i] != Order::Idle {
        return e.queue[i].push_back(order);
    }
    e.queue[i].clear_all();
    begin(e, i, order, tick, bounds);
    true
}

/// A command gives the unit an order (or stops it): the record that its last order was
/// given up (WP4.7, `World::gave_up_at`) is over.
pub(crate) fn forget_give_up(e: &mut Entities, i: usize) {
    e.crowd[i].gave_up_at = None;
}

/// Clears the current order and the queue: the unit stands still. The unit
/// keeps its facing and position.
pub(crate) fn clear(e: &mut Entities, i: usize) {
    e.order[i] = Order::Idle;
    e.queue[i] = OrderQueue::EMPTY;
    e.target[i] = None;
    e.guard_walking[i] = false;
    e.eng[i].forget();
    e.crowd[i].reset_progress();
    e.form[i] = Member::NONE;
    e.route.reset(i);
    e.behavior[i] = crate::behavior::Behavior::Idle;
}

/// The current order is done: the next queued order starts, or the unit goes
/// idle.
pub(crate) fn finish(e: &mut Entities, i: usize, tick: Tick, bounds: (Vec2, Vec2)) {
    match e.queue[i].pop_front() {
        Some(next) => begin(e, i, next, tick, bounds),
        None => {
            clear(e, i);
            e.crowd[i].settle = true;
        }
    }
}

/// How far from the point a unit held up by the crowd on its destination counts as
/// arrived, in cells (WP4.4, WP4.4b): `ring` (how far its own slot lies from the point,
/// zero without one) plus [`CROWD_ARRIVE`] and [`CROWD_ARRIVE_STEP`] more for each of
/// the `steps` it has sidestepped or been held up for. The growth is bounded by the
/// disc the group's bodies fill (`disc`, [`CrowdState::disc`](crate::crowd::CrowdState),
/// zero when the unit was not ordered with enough others to have one:
/// [`CROWD_ARRIVE_ALONE`] then): nobody counts as arrived farther out than
/// [`CROWD_ARRIVE_DISC`] times its radius, however long it has pressed. The slot itself
/// and the base slack round it count whatever the disc.
fn crowd_arrival_radius(ring: Fx, steps: u32, disc: Fx) -> Fx {
    let slack = CROWD_ARRIVE + CROWD_ARRIVE_STEP.mul_int(i64::from(steps));
    let bound = if disc.is_zero() {
        CROWD_ARRIVE_ALONE
    } else {
        disc.saturating_mul(CROWD_ARRIVE_DISC)
    };
    (ring + slack).min(bound.max(ring + CROWD_ARRIVE))
}

/// One tick of walking toward `destination` until within `stop_at` of it.
/// True when the unit has arrived. Steers at the next waypoint of the route
/// ([`Pathing::steer`]) and keeps it in the `target` column; arrival is judged
/// against the destination. A unit whose route is not there yet waits where it
/// stands; one whose route ended short of the destination (it cannot be
/// reached) stands at the end of it; neither is an arrival and the order is
/// kept.
fn go_to(
    e: &mut Entities,
    i: usize,
    destination: Vec2,
    stop_at: Fx,
    m: &Motion,
    ground: &Ground<'_>,
    path: &mut Pathing,
) -> bool {
    // The cooldowns of the replan run down while the unit walks its order (WP4.7).
    let c = &mut e.crowd[i];
    c.cool = c.cool.saturating_sub(1);
    c.retarget = c.retarget.saturating_sub(1);
    // A unit in a formation walks to its slot, stands, or (the leader, and a unit that
    // cannot see its slot) goes on with the order's walk, the leader at the pace of the
    // formation (WP4.6).
    let held;
    let m = if e.form[i].serial != 0 {
        match formation::drive(e, i, m, ground) {
            Some(motion) => {
                held = motion;
                &held
            }
            None => return false,
        }
    } else {
        m
    };
    // A member of a group with a flowfield stops at its own arrival slot, not
    // at the order's point (WP4.3).
    let at_slot = path.arrival_point(e, i);
    let arrival = at_slot.unwrap_or(destination);
    let off = (arrival - e.pos[i]).length_squared();
    if off <= stop_at.square() {
        e.target[i] = None;
        // A move is over and its route with it. A unit in reach of a target (an attack, a
        // guard of an entity) keeps the route it has (WP4.7): the target steps out of
        // reach again and again, and a new request each time is a replan storm; with the
        // route kept the unit steers on after it at once, and asks again for a route only
        // when the target has moved far from where the route was asked for, once in the
        // cooldown.
        if goes_to_the_spot_itself(stop_at) {
            e.route.reset(i);
        }
        e.crowd[i].home = at_slot.map(|_| destination);
        return true;
    }
    // A crowd stands on the spot (WP4.4): a unit that has been blocked for a while by
    // units that have arrived (an idle friend was in its way last tick), within a cell
    // and a half of where it is going, has arrived, and two cells more
    // for each sidestep it has tried since. A member of a group (it is going to its
    // slot, which lies some distance from the order's point) has arrived as soon as
    // it is as near the point as its slot is, plus the same: the crowd has filled
    // the ground between. Only for a plain move, not for a reach.
    if m.crowd_wait > 0
        && goes_to_the_spot_itself(stop_at)
        && e.crowd[i].quiet >= m.crowd_wait
        && e.crowd[i].idle_hit
    {
        let steps =
            u32::from(e.crowd[i].attempts).max(u32::from(e.crowd[i].pressed) / PRESSED_PER_STEP);
        // A unit that holds a slot has arrived when it is near that slot. One that
        // does not (it shares a slot, or none was handed out yet) has arrived when
        // it is as near the point as its slot is, plus the slack (WP4.4).
        let ring = (arrival - destination).length();
        let radius = crowd_arrival_radius(ring, steps, e.crowd[i].disc);
        if (destination - e.pos[i]).length_squared() <= radius.square() {
            e.target[i] = None;
            e.route.reset(i);
            e.crowd[i].home = at_slot.map(|_| destination);
            return true;
        }
    }
    // A sidestep to a free neighbouring spot (WP4.4) replaces the walk for a few
    // ticks.
    if let Some((spot, left)) = e.crowd[i].side {
        e.target[i] = Some(spot);
        let walked = walk(e, i, spot, m, ground);
        e.crowd[i].side = (walked == Walk::Moving && left > 1).then_some((spot, left - 1));
        return false;
    }
    match path.steer(e, i, destination, m.class) {
        Steer::Wait => {
            e.target[i] = None;
            false
        }
        Steer::Stranded => {
            e.target[i] = None;
            // A route that ends short because the goal cannot be reached is where the
            // unit waits (not stuck); one that was stranded by a refused step, or by a
            // request that found no way round a body (WP4.7), is stuck.
            e.crowd[i].stranded = !e.route[i].unreachable;
            false
        }
        Steer::Go(waypoint, aim) => {
            e.target[i] = Some(waypoint);
            // A unit that has been blocked for a while within a cell of a waypoint of
            // its route takes it as reached (WP4.4): the waypoints are the middles of
            // cells and bodies are as wide as one, so the unit in front is standing
            // on it and the rest would wait for it to leave. Only when the route has
            // another waypoint to go on to: the one a flowfield gives is chosen again
            // from where the unit stands, and would be this one.
            if aim == Aim::Waypoint
                && m.crowd_wait > 0
                && e.crowd[i].quiet >= m.crowd_wait
                && e.route[i].ring_len() >= 2
                && (waypoint - e.pos[i]).length_squared() <= WAYPOINT_CROWD.square()
            {
                path.reached(e, i);
                return false;
            }
            // A unit that has to move to turn cannot be told to land within a step of a
            // waypoint that lies off its line (it would circle it): a waypoint is a point
            // to pass, and it counts as reached a quarter of a cell short, the margin the
            // routes are smoothed with (WP4.5). Not the last waypoint of the ring (see above).
            if aim == Aim::Waypoint
                && e.route[i].ring_len() >= 2
                && m.class.is_some_and(|class| {
                    ground.movement.turning(class).mode == turning::TurnMode::Arc
                })
                && (waypoint - e.pos[i]).length_squared() <= turning::ARC_CAPTURE.square()
            {
                path.reached(e, i);
                return false;
            }
            e.crowd[i].walking = true;
            match walk(e, i, waypoint, m, ground) {
                Walk::Arrived if aim == Aim::Destination => {
                    e.target[i] = None;
                    e.crowd[i].home = at_slot.map(|_| destination);
                    true
                }
                Walk::Arrived => {
                    path.reached(e, i);
                    false
                }
                Walk::Moving => false,
                Walk::Blocked => {
                    e.crowd[i].refused = true;
                    path.blocked(e, i);
                    false
                }
            }
        }
    }
}

/// How far beyond the minimum range a unit that steps back heads (WP5.7), in cells: half a cell, or half the
/// band between minimum range and range when that is less.
const STEP_BACK_MARGIN: Fx = Fx::HALF;

/// `stop_at` of a step back: just over [`ARRIVE_TOLERANCE`], so that [`go_to`] does not count a unit that a
/// crowd holds up short of its spot as arrived (it would stand there, still too close to fire). It goes
/// round, asks for another route and in the end gives the order up, like a walk into reach.
const STEP_BACK_TOLERANCE: Fx = Fx::from_raw(ARRIVE_TOLERANCE.raw() + 1);
const _: () = assert!(!goes_to_the_spot_itself(STEP_BACK_TOLERANCE));

/// Whether a walk that stops at `stop_at` goes to the spot itself (a move, an attack-move, a guard of a point)
/// and not into reach of something. Only such a walk drops its route when it arrives, and only such a walk
/// may end early in a crowd that stands on the spot.
const fn goes_to_the_spot_itself(stop_at: Fx) -> bool {
    stop_at.raw() <= ARRIVE_TOLERANCE.raw()
}

/// How far the middle of a cell may be from the distance of a step back for the cell to hold its spot: just over
/// half the diagonal of a cell, so that no cell with a spot in it is refused. The cell of the point itself then
/// passes for one only when the spot is less than one and a half cells from the point.
const HELD_SPOT_SLACK: Fx = Fx::from_raw(Fx::ONE.raw() / 4 * 3);

/// The directions a step back tries, in facing steps from the line that leads straight away from the point.
const STEP_BACK_TURNS: [i32; 6] = [32, -32, 64, -64, 96, -96];

/// Whether unit `i`, on a force-fire order at `at` (`edge` from its middle to its edge), has to step back
/// before it can fire (WP5.7, `docs/rules/props.md`): the point is inside the minimum range of its first
/// weapon, no weapon reaches the point from here, and the unit can move. Then the distance from the point to
/// go to.
pub(crate) fn step_back_radius(
    e: &Entities,
    i: usize,
    at: Vec2,
    edge: Fx,
    m: &Motion,
    arsenal: &Arsenal,
) -> Option<Fx> {
    let def = e.def[i];
    if def == NO_DEF || arsenal.is_empty() || m.step.is_zero() {
        return None;
    }
    let first = arsenal.weapons_of(def).next()?;
    let d2 = (at - e.pos[i]).length_squared();
    // The other half of the minimum range test of `weapons::in_reach`: a unit that stops being too close here
    // can fire in the same tick.
    if first.min_range.is_zero()
        || d2 >= (first.min_range + edge).square()
        || arsenal
            .weapons_of(def)
            .any(|w| weapons::in_reach(w, d2, edge, Fx::ZERO))
    {
        return None;
    }
    let band = (first.range - first.min_range).div_int(2);
    Some(first.min_range + edge + STEP_BACK_MARGIN.min(band))
}

/// Whether `spot` lies on the map in a cell a unit with the motion `m` may stand in.
fn may_stand(spot: Vec2, m: &Motion, ground: &Ground<'_>) -> bool {
    // Off the map there is no cell, for a unit without a movement class as well.
    ground.cell_at(spot).is_some_and(|cell| {
        m.class
            .is_none_or(|class| ground.cost(class, cell).is_passable())
    })
}

/// The spot unit `i` is stepping back to already: in the cell its route was asked for, about `r` from the point
/// `at`. `None` without a route, for a route that leads elsewhere (to the point itself, from before the unit was
/// too close) and when that cell has been shut.
///
/// It is made from that cell alone, so it stays the same until the unit is there. The free directions of
/// [`step_back_spot`] shift as the unit goes, and one that was shut can open on the other side: a unit that chose
/// again would go to and fro, one that walks to a fixed spot gets there.
fn held_spot(
    e: &Entities,
    i: usize,
    at: Vec2,
    r: Fx,
    m: &Motion,
    ground: &Ground<'_>,
) -> Option<Vec2> {
    let route = &e.route[i];
    if route.state == RouteState::Idle {
        return None;
    }
    let width = ground.terrain.width();
    let corner = Vec2::from_ints((route.want % width) as i32, (route.want / width) as i32);
    let toward = corner + Vec2::splat(Fx::HALF) - at;
    if (toward.length() - r).abs() > HELD_SPOT_SLACK {
        return None;
    }
    // Kept in the cell: the next one may be shut. A cell with a spot at `r` in it loses less than a sixth of
    // a cell of the distance by that, which the margin covers.
    let last = Vec2::splat(Fx::from_raw(Fx::ONE.raw() - 1));
    let spot = (at + toward.with_length(r)).clamp(corner, corner + last);
    may_stand(spot, m, ground).then_some(spot)
}

/// Where unit `i` steps back to when it is not on its way yet, `r` from the point `at`: straight away from the
/// point, else the first of [`STEP_BACK_TURNS`] the unit may stand on. `None` when it may on none.
pub(crate) fn step_back_spot(
    e: &Entities,
    i: usize,
    at: Vec2,
    r: Fx,
    m: &Motion,
    ground: &Ground<'_>,
) -> Option<Vec2> {
    let away = e.pos[i] - at;
    let ray = if away.is_zero() {
        Vec2::from_facing(e.facing[i], r)
    } else {
        away.with_length(r)
    };
    [0].iter()
        .chain(&STEP_BACK_TURNS)
        .map(|&turn: &i32| at + ray.rotate(Facing::new(turn.rem_euclid(256) as u8)))
        .find(|&spot| may_stand(spot, m, ground))
}

/// One tick of the step back of unit `i` to `r` from the point `at`. False when there is nowhere to go: no spot
/// is free, or the terrain cuts the spot off and the unit stands at the end of its way, still too close.
fn step_back(
    e: &mut Entities,
    i: usize,
    at: Vec2,
    r: Fx,
    m: &Motion,
    ground: &Ground<'_>,
    path: &mut Pathing,
) -> bool {
    let spot = if let Some(spot) = held_spot(e, i, at, r, m, ground) {
        spot
    } else {
        // Any route it has leads the wrong way.
        e.route[i].reset();
        let Some(spot) = step_back_spot(e, i, at, r, m, ground) else {
            return false;
        };
        spot
    };
    go_to(e, i, spot, STEP_BACK_TOLERANCE, m, ground, path);
    // `unreachable` is the answer of the terrain. A search that fails on the bodies in the way strands the route
    // without it, and the stuck rule goes on from there.
    let route = &e.route[i];
    !(route.state == RouteState::Stranded && route.unreachable)
}

/// Runs one tick of the current order of unit `i`, which has
/// `Behavior::Ordered`. `m` is the unit's own motion.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run(
    e: &mut Entities,
    i: usize,
    m: &Motion,
    units: &UnitTable,
    arsenal: &Arsenal,
    ground: &Ground<'_>,
    path: &mut Pathing,
    tick: Tick,
) {
    let bounds = (m.pos_min, m.pos_max);
    // A unit that was stuck after all the replans it may ask for gives its order up
    // (WP4.7): the next order of its queue starts, or it stands idle where it is.
    if e.crowd[i].give_up {
        if let Order::Pursue(_) = e.order[i] {
            targeting::end_engagement(e, i, tick, bounds);
        } else {
            finish(e, i, tick, bounds);
        }
        // Kept for the presentation until the unit is given an order (below).
        e.crowd[i].gave_up_at = Some(tick);
        return;
    }
    match e.order[i] {
        // Not reachable through the invariant (a unit with no order is idle),
        // but a stray one settles instead of looping.
        Order::Idle | Order::Scatter => clear(e, i),
        // Never moves. It fires from here at what it picks in reach (WP5.4): its order is then a
        // `Pursue` that does not walk.
        Order::HoldPosition => {}
        Order::Move(destination) => {
            if go_to(e, i, destination, ARRIVE_TOLERANCE, m, ground, path) {
                finish(e, i, tick, bounds);
            }
        }
        Order::AttackMove(destination) => {
            if go_to(e, i, destination, ARRIVE_TOLERANCE, m, ground, path) {
                finish(e, i, tick, bounds);
            }
        }
        Order::Guard(GuardTarget::Point(post)) => {
            // Never ends by itself; a unit that has been moved off its post
            // walks back.
            go_to(e, i, post, ARRIVE_TOLERANCE, m, ground, path);
        }
        Order::Guard(GuardTarget::Entity(watched)) => {
            let Some(j) = live_slot(e, watched) else {
                finish(e, i, tick, bounds);
                return;
            };
            let radius = radius_of(e, j, units);
            let (close, leash) = (GUARD_CLOSE + radius, GUARD_LEASH + radius);
            // Hysteresis: a walking guard walks on until it is close; a
            // standing one waits until it is far. The switch is its own
            // field, not the waypoint, which the route will take over.
            let start = if e.guard_walking[i] { close } else { leash };
            if (e.pos[j] - e.pos[i]).length_squared() > start.square() {
                let at = e.pos[j];
                let arrived = go_to(e, i, at, close, m, ground, path);
                e.guard_walking[i] = !arrived;
            } else {
                e.guard_walking[i] = false;
                e.target[i] = None;
            }
        }
        Order::Attack(victim) => {
            let Some(j) = live_slot(e, victim) else {
                finish(e, i, tick, bounds);
                return;
            };
            let reach = crate::weapons::reach_to(
                weapon_range_of(e, i, units),
                radius_of(e, j, units),
                crate::weapons::contact_of(e, i, j, units),
            );
            let at = e.pos[j];
            if go_to(e, i, at, reach, m, ground, path)
                && let Some(wanted) = (at - e.pos[i]).facing()
                && !turret::has_turret(e, i, units)
            {
                // In reach: face the target the way the class turns on the spot
                // (WP4.5). A unit with a turret leaves that to the turret and
                // keeps its hull as it is. Firing comes in phase five.
                let turning = m
                    .class
                    .map_or(Turning::LEGACY, |class| ground.movement.turning(class));
                let (facing, carry) = turning::turn_in_place(
                    &turning,
                    e.facing[i],
                    e.turn_carry[i],
                    wanted,
                    m.turn_per_tick,
                );
                e.facing[i] = facing;
                e.turn_carry[i] = carry;
            }
        }
        Order::AttackGround(_) | Order::AttackProp { .. } => {
            let Some((at, edge)) = e.order[i].force_aim() else {
                return;
            };
            if let Some(r) = step_back_radius(e, i, at, edge, m, arsenal) {
                if !step_back(e, i, at, r, m, ground, path) {
                    // Nowhere to go: the order ends and is reported as one given up.
                    finish(e, i, tick, bounds);
                    e.crowd[i].gave_up_at = Some(tick);
                }
                return;
            }
            let reach = weapon_range_of(e, i, units) + edge;
            if go_to(e, i, at, reach, m, ground, path)
                && let Some(wanted) = (at - e.pos[i]).facing()
                && !turret::has_turret(e, i, units)
            {
                let turning = m
                    .class
                    .map_or(Turning::LEGACY, |class| ground.movement.turning(class));
                let (facing, carry) = turning::turn_in_place(
                    &turning,
                    e.facing[i],
                    e.turn_carry[i],
                    wanted,
                    m.turn_per_tick,
                );
                e.facing[i] = facing;
                e.turn_carry[i] = carry;
            }
        }
        Order::Pursue(victim) => {
            let Some(j) = live_slot(e, victim) else {
                targeting::end_engagement(e, i, tick, bounds);
                return;
            };
            // The place the target stood at the end of the last tick, not where it is now: a target
            // that already took its step this tick would make the walk depend on the slot order.
            let eng = e.eng[i];
            let at = eng.aim;
            // A unit that may follow walks into reach; one that may not stands (it was in reach when it
            // chose, and the targeting stage lets go of a target that left it).
            let in_reach = if eng.chase {
                let reach = crate::weapons::reach_to(
                    eng.reach,
                    radius_of(e, j, units),
                    crate::weapons::contact_of(e, i, j, units),
                );
                go_to(e, i, at, reach, m, ground, path)
            } else {
                e.target[i] = None;
                true
            };
            if in_reach
                && let Some(wanted) = (at - e.pos[i]).facing()
                && !turret::has_turret(e, i, units)
            {
                let turning = m
                    .class
                    .map_or(Turning::LEGACY, |class| ground.movement.turning(class));
                let (facing, carry) = turning::turn_in_place(
                    &turning,
                    e.facing[i],
                    e.turn_carry[i],
                    wanted,
                    m.turn_per_tick,
                );
                e.facing[i] = facing;
                e.turn_carry[i] = carry;
            }
        }
    }
}

impl OrderQueue {
    /// Empties the ring.
    pub(crate) fn clear_all(&mut self) {
        *self = OrderQueue::EMPTY;
    }

    /// Keeps only the orders for which `keep` is true, in their order (WP11.14k: force fire at a prop that fell).
    pub(crate) fn retain(&mut self, mut keep: impl FnMut(Order) -> bool) {
        let mut kept = OrderQueue::EMPTY;
        for o in self.iter() {
            if keep(o) {
                kept.push_back(o);
            }
        }
        *self = kept;
    }
}

#[cfg(test)]
mod tests;
