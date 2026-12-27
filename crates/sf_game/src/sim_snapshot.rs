//! What the presentation reads of the simulation (WP1.15).
//!
//! The simulation runs on its own thread ([`crate::sim_thread`]) and owns the
//! [`World`]. Nothing on the main thread may touch the world; it reads a
//! [`SimSnapshot`] instead: an immutable copy of what the picture, the
//! selection, the cursor, the minimap and the F1 panel ask of the world,
//! published by the sim thread after every tick.
//!
//! # What is in it
//!
//! * every live entity as an [`EntityView`] (id and generation, kind, owner,
//!   previous and current position and facing, hit points), in ascending slot
//!   order, so the previous tick and the current one are both in the snapshot
//!   and the renderer interpolates inside it;
//! * the current [`Order`] of each entity (the F1 panel names the hovered one's), and the
//!   tick at which it last gave an order up for being stuck, if it did (WP4.7);
//! * the unit table, shared and never changing, so that an entity's
//!   [`UnitStats`] (class, movement class, weapon range, full hit points) are
//!   one lookup by kind, exactly what [`World::stats_of`] answers;
//! * the passability of every cell for every movement class, which is all the
//!   cursor asks of the terrain ([`Statics`]: shared, read once);
//! * the tick number, the checksum of the world after that tick and how the
//!   tick went ([`Pace`]);
//! * the answer to the placement question the presentation asked last
//!   ([`GhostAnswer`], WP6.2): the sim thread asks the world, the rules stay in the
//!   simulation, and the picture only paints what comes back.
//!
//! The methods carry the names of the [`World`] methods they stand in for
//! (`get`, `is_alive`, `stats_of`, `order_of`, `cell_at`, `passable`), so the
//! selection and cursor code reads the same as when it held the world.

use std::sync::Arc;
use std::time::{Duration, Instant};

use sf_math::Vec2;
use sf_sim::{
    BuildingFunction, Cell, Construction, Death, EntityId, EntityView, FactoryView, Kind, Order,
    PlacementPreview, PlayerId, ProjectileView, RepairStatus, SaleProgress, Side, Tick, UnitBuild,
    UnitStats, UnitTable, Visibility, World, WreckView,
};

/// What the factories can build and which structure is which factory (WP6.5): read from the world
/// once, shared by every snapshot. The queue readout and the keys that queue a unit ask it; the
/// rules (who may build what) stay in the simulation, which refuses what is not allowed.
#[derive(Clone, Debug, Default)]
pub struct ProductionMenu {
    builds: Vec<UnitBuild>,
    factories: Vec<(Kind, BuildingFunction)>,
    /// The side of the footprint a factory's units come out on, by structure kind (WP6.9: the
    /// rally line starts at the exit cell).
    exit_sides: Vec<(Kind, Side)>,
}

impl ProductionMenu {
    /// Reads the menu of `world`; empty for a world without production rules.
    pub fn of(world: &World) -> ProductionMenu {
        let Some(table) = world.production_table() else {
            return ProductionMenu::default();
        };
        ProductionMenu {
            builds: table.iter().cloned().collect(),
            factories: world
                .building_table()
                .iter()
                .filter(|b| b.function.is_factory())
                .map(|b| (b.kind, b.function))
                .collect(),
            exit_sides: world
                .building_table()
                .iter()
                .filter(|b| b.function.is_factory())
                .filter_map(|b| Some((b.kind, b.exit_side?)))
                .collect(),
        }
    }

    /// The side of its footprint the factory kind `kind` sends its units out on.
    pub fn exit_side(&self, kind: Kind) -> Option<Side> {
        self.exit_sides
            .iter()
            .find(|&&(k, _)| k == kind)
            .map(|&(_, s)| s)
    }

    /// The function of the structure kind `kind` if it is a factory.
    pub fn factory_function(&self, kind: Kind) -> Option<BuildingFunction> {
        self.factories
            .iter()
            .find(|&&(k, _)| k == kind)
            .map(|&(_, f)| f)
    }

    /// The unit kinds a factory of `function` builds for a player of the faction `faction_bit`, ascending
    /// by kind.
    pub fn units_for(&self, function: BuildingFunction, faction_bit: u8) -> Vec<Kind> {
        self.builds
            .iter()
            .filter(|b| b.factory == function && b.factions & faction_bit != 0)
            .map(|b| b.kind)
            .collect()
    }

    /// The price and build time of a unit: `(credits, ticks)`.
    pub fn price_of(&self, kind: Kind) -> Option<(u32, u32)> {
        self.builds
            .iter()
            .find(|b| b.kind == kind)
            .map(|b| (b.cost, b.build_ticks))
    }
}

/// A placement question for the ghost under the cursor (WP6.2): may `player` build `kind` with
/// its footprint anchored on `cell`? The sim thread answers it against the world as it is, with
/// `World::preview_placement`, in every snapshot until the question changes.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct GhostQuery {
    /// What would be built.
    pub kind: Kind,
    /// The anchor cell (smallest x and y).
    pub cell: Cell,
    /// Who would build it.
    pub player: PlayerId,
}

/// The answer to a [`GhostQuery`], from the world of the snapshot's tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GhostAnswer {
    /// The question that was asked.
    pub query: GhostQuery,
    /// What the simulation said.
    pub preview: PlacementPreview,
}

/// How a tick went, for the interpolation and the F1 panel.
#[derive(Copy, Clone, Debug)]
pub struct Pace {
    /// When the last tick of this snapshot was due on the sim thread's clock.
    /// The picture shows that tick's result [`crate::sim_thread::INTERP_DELAY`]
    /// later ([`crate::sim_thread::interpolation_alpha`]).
    pub due: Instant,
    /// How long the last tick took (the step, plus an artificial delay when
    /// `--sim-delay-ms` asked for one).
    pub step: Duration,
    /// How far behind its clock the sim thread was when it published this
    /// snapshot; zero when it keeps up.
    pub lag: Duration,
    /// The length of a tick on the clock this snapshot was made under (WP13.2b: a replay's speed can change, so
    /// the picture reads it from the snapshot and not from the handle). At Max speed it is the time of a pass.
    pub period: Duration,
}

impl Pace {
    /// A pace for a snapshot taken outside the sim thread: due now, instant.
    pub fn now() -> Pace {
        Pace::at(Instant::now(), crate::sim_thread::TICK_PERIOD)
    }

    /// A pace whose last tick was due at `due` on a clock with ticks of `period`, with no lag and an instant step.
    pub fn at(due: Instant, period: Duration) -> Pace {
        Pace {
            due,
            step: Duration::ZERO,
            lag: Duration::ZERO,
            period,
        }
    }
}

/// An immutable copy of the world for the presentation. See the module
/// documentation.
pub struct SimSnapshot {
    tick: Tick,
    checksum: Option<u64>,
    map_size: (u32, u32),
    views: Vec<EntityView>,
    orders: Vec<Order>,
    gave_up: Vec<Option<Tick>>,
    /// Every cell a structure occupies (WP2.4), in entity order.
    structures: Vec<(u32, u32)>,
    /// The ore of the world (WP7.1): its version, the cell maximum and every field cell with what
    /// it holds, `(x, y, amount)` in row-major order. Copied only when the version changed.
    ore_version: Option<u64>,
    ore_max: u16,
    ore: Vec<(u32, u32, u16)>,
    /// The ore each harvester carries (WP7.2), parallel to `views`; `None` for everything that is
    /// not a harvester. Empty (all `None`) in a world without harvest rules.
    cargo: Vec<Option<u16>>,
    /// The most a harvester carries (`HarvestRules::capacity`); zero without harvest rules.
    cargo_capacity: u16,
    /// Per view: whether it is a harvester that is taking ore this tick (`HarvestStage::Mining`, WP11.11o:
    /// the scoop roller turns). Parallel to `views` like `cargo`; empty without harvest rules.
    mining: Vec<bool>,
    /// The ore storage (WP7.3): per player that stores or can store anything, ascending, the ore
    /// stored and the capacity. Empty without storage rules.
    storage: Vec<(PlayerId, u64, u64)>,
    /// The standing structures that store ore, ascending by slot: each carries the fill bar of
    /// its owner's store.
    stores: Vec<EntityId>,
    /// Whether the world has money rules (WP7.4): then the store of a player is its credits.
    has_money: bool,
    /// The credits of every player that holds any (WP7.4), ascending by player; read from the
    /// world for every possible player, so a player that owns no entity still has its money.
    credits: Vec<(PlayerId, u64)>,
    /// The structures under construction that wait for money (WP7.4), ascending by slot.
    stalled: Vec<EntityId>,
    /// The units that are unseen where they stand (WP12.9-7, `World::is_hidden`), ascending by slot; empty
    /// in a world without cover.
    hidden: Vec<EntityId>,
    /// Whether the world has power rules (WP6.4).
    has_power: bool,
    /// Per player that owns an entity, ascending: what it makes, what it uses and the speed that
    /// follows (WP6.4), as the world counted them at the start of the last step. Empty without power
    /// rules.
    power: Vec<(PlayerId, u64, u64, u32)>,
    /// The queue of every structure that has one or a rally point (WP6.5), ascending by slot.
    factories: Vec<(EntityId, FactoryView)>,
    /// What the factories can build (WP6.5); shared.
    menu: Arc<ProductionMenu>,
    /// The wrecks and the rubble that lie in the world (WP5.5), by where they lie.
    wrecks: Vec<WreckView>,
    /// What was destroyed in the last step (WP5.5); lossy, see [`SimSnapshot::deaths`].
    deaths: Vec<Death>,
    /// The projectiles in flight (WP5.2), for the tracers (WP5.6a).
    projectiles: Vec<ProjectileView>,
    /// Which kinds cannot do anything to which, as in [`Statics`].
    harmless: Arc<Vec<(Kind, Kind)>>,
    units: Arc<UnitTable>,
    ground: Arc<GroundMap>,
    pace: Pace,
    /// The answer to the placement question being asked, if one is (WP6.2).
    ghost: Option<GhostAnswer>,
    /// The structures under construction and how far along they are (WP6.3), ascending by slot.
    /// Usually empty. The picture picks the stage model and the progress bar from this and nothing
    /// else: the state is the simulation's.
    builds: Vec<(EntityId, Construction)>,
    /// The decided result of the match (WP7.6); `None` before, and in a world without match rules.
    result: Option<sf_sim::MatchResult>,
    /// The variables of the mission's triggers, in file order (WP12.8-8: the states of its objectives are
    /// among them). Empty without triggers.
    variables: Vec<i32>,
    /// What the local player and the other players of a decided match lost so far (WP12.8-6); zero before.
    losses: (u64, u64),
    /// Whether the world has repair and sale rules (WP6.6).
    has_repair: bool,
    /// The structures that are being repaired and what the repair is doing (WP6.6), ascending by
    /// slot. Usually empty.
    repairs: Vec<(EntityId, RepairStatus)>,
    /// The structures that are being sold and how far the sale is (WP6.6), ascending by slot.
    sales: Vec<(EntityId, SaleProgress)>,
    /// What the local player sees and has seen (WP8.1): the version of the world's picture of it
    /// (`None` in a world without vision rules) and the two bitsets, bit `y * width + x`. The bitsets
    /// are copied only when the version changed, like the ore. Empty bitsets mean nothing seen yet.
    fog_version: Option<u64>,
    fog_visible: Vec<u64>,
    fog_explored: Vec<u64>,
    /// Whether the local player sees each view (WP8.1), parallel to `views`: its own objects always,
    /// the others when the cell they stand on (a structure: any cell of its footprint) is visible.
    /// Empty in a world without vision rules.
    seen: Vec<bool>,
    /// The player whose sight this is (WP8.3): `seen` is for this player, and nothing of its own is
    /// ever hidden from it. With the whole map shown ([`SimSnapshot::watching`] is `None`) it is the local player.
    local: PlayerId,
    /// Whose fog this snapshot carries (WP13.2b): a player, or `None` for the whole map (no fog at all).
    watching: Option<PlayerId>,
    /// The footprint of each structure view, `(anchor cell, width, height)`, parallel to `views`
    /// (`None` for a unit). Filled only in a world with vision rules: the ghosts (WP8.3) remember it.
    foot: Vec<Option<(Cell, u8, u8)>>,
    /// Per view: whether it is a structure (it has a footprint), in every world; the picture
    /// draws structures at their own scale (zoom fix round 3).
    structure: Vec<bool>,
    /// Every structure view's footprint, `(view index, anchor cell, width, height)`, in view order, in every
    /// world (the aprons of the ground decals, WP11.11e, are laid under them).
    plinths: Vec<(u32, Cell, u8, u8)>,
}

impl SimSnapshot {
    /// An empty snapshot of nothing; the sim thread refills such a buffer
    /// with [`SimSnapshot::fill`].
    pub(crate) fn blank() -> SimSnapshot {
        SimSnapshot {
            tick: Tick::ZERO,
            checksum: None,
            map_size: (0, 0),
            views: Vec::new(),
            orders: Vec::new(),
            gave_up: Vec::new(),
            structures: Vec::new(),
            ore_version: None,
            ore_max: 0,
            ore: Vec::new(),
            cargo: Vec::new(),
            cargo_capacity: 0,
            mining: Vec::new(),
            storage: Vec::new(),
            stores: Vec::new(),
            has_money: false,
            credits: Vec::new(),
            stalled: Vec::new(),
            hidden: Vec::new(),
            has_power: false,
            power: Vec::new(),
            factories: Vec::new(),
            menu: Arc::new(ProductionMenu::default()),
            wrecks: Vec::new(),
            deaths: Vec::new(),
            projectiles: Vec::new(),
            units: Arc::new(UnitTable::empty()),
            harmless: Arc::default(),
            ground: Arc::new(GroundMap::open(0, 0)),
            pace: Pace::now(),
            ghost: None,
            builds: Vec::new(),
            variables: Vec::new(),
            result: None,
            losses: (0, 0),
            has_repair: false,
            repairs: Vec::new(),
            sales: Vec::new(),
            fog_version: None,
            fog_visible: Vec::new(),
            fog_explored: Vec::new(),
            seen: Vec::new(),
            local: crate::commands::LOCAL_PLAYER,
            watching: Some(crate::commands::LOCAL_PLAYER),
            foot: Vec::new(),
            structure: Vec::new(),
            plinths: Vec::new(),
        }
    }

    /// A snapshot of exactly these views (ascending by slot) over this unit table, for a test of how the
    /// picture maps hit points: the damage stage needs a chosen number of hit points, which a world
    /// only reaches by fighting.
    #[cfg(test)]
    pub(crate) fn of_views(views: Vec<EntityView>, units: Arc<UnitTable>) -> SimSnapshot {
        let mut snap = SimSnapshot::blank();
        snap.orders = vec![Order::Idle; views.len()];
        snap.gave_up = vec![None; views.len()];
        snap.views = views;
        snap.units = units;
        snap
    }

    /// Sets the footprints of the structure views (tests of what reads them): `(view index, anchor cell,
    /// width, height)`.
    #[cfg(test)]
    pub(crate) fn set_plinths_for_test(&mut self, plinths: Vec<(u32, Cell, u8, u8)>) {
        self.structure = (0..self.views.len())
            .map(|i| plinths.iter().any(|p| p.0 as usize == i))
            .collect();
        self.plinths = plinths;
    }

    /// The views, for a test that moves one (tests of what reads them).
    #[cfg(test)]
    pub(crate) fn views_mut_for_test(&mut self) -> &mut [EntityView] {
        &mut self.views
    }

    /// Sets the wrecks that lie (tests of what draws them).
    #[cfg(test)]
    pub(crate) fn set_wrecks_for_test(&mut self, wrecks: Vec<WreckView>) {
        self.wrecks = wrecks;
    }

    /// Puts these views in the place of the snapshot's own and keeps its sight (tests of what the fog hides).
    #[cfg(test)]
    pub(crate) fn set_views_for_test(&mut self, views: Vec<EntityView>, units: Arc<UnitTable>) {
        self.orders = vec![Order::Idle; views.len()];
        self.gave_up = vec![None; views.len()];
        let seen = |v: &EntityView| {
            v.owner == self.local || self.cell_at(v.pos).is_some_and(|c| self.is_visible(c))
        };
        self.seen = views.iter().map(seen).collect();
        self.structure = Vec::new();
        self.views = views;
        self.units = units;
    }

    /// Sets the tick the snapshot says it is at (tests of what reads it).
    #[cfg(test)]
    pub(crate) fn set_tick_for_test(&mut self, tick: u64) {
        self.tick = Tick(tick);
    }

    /// Sets which views are seen (tests of what the fog hides).
    #[cfg(test)]
    pub(crate) fn set_seen_for_test(&mut self, seen: Vec<bool>) {
        self.seen = seen;
    }

    /// Sets whose sight the snapshot says it carries.
    #[cfg(test)]
    pub(crate) fn set_watching_for_test(&mut self, watching: Option<PlayerId>) {
        self.watching = watching;
    }

    /// Sets the hit points of the view of `id` (tests of what reads them; a sim of the tests may
    /// have no rules that take hit points away).
    #[cfg(test)]
    pub(crate) fn set_hp_for_test(&mut self, id: EntityId, hp: u32) {
        let v = self
            .views
            .iter_mut()
            .find(|v| v.id == id)
            .expect("a live id");
        v.hp = hp;
    }

    /// Marks `id` as being repaired in this snapshot (tests of what reads it).
    #[cfg(test)]
    pub(crate) fn set_repair_for_test(&mut self, id: EntityId, status: RepairStatus) {
        self.repairs.push((id, status));
    }

    /// Marks `id` as under construction, and as waiting for credits when `stalled` (tests of what reads it).
    #[cfg(test)]
    pub(crate) fn set_construction_for_test(
        &mut self,
        id: EntityId,
        state: Construction,
        stalled: bool,
    ) {
        self.builds.push((id, state));
        if stalled {
            self.stalled.push(id);
        }
    }

    /// Marks `id` as being sold in this snapshot (tests of what reads it).
    #[cfg(test)]
    pub(crate) fn set_sale_for_test(&mut self, id: EntityId, sale: SaleProgress) {
        self.sales.push((id, sale));
    }

    /// Gives `player` the power `made`, `used` and the speed that follows (tests of what reads it).
    #[cfg(test)]
    pub(crate) fn set_power_for_test(
        &mut self,
        player: PlayerId,
        (made, used): (u64, u64),
        speed: u32,
    ) {
        self.has_power = true;
        self.power = vec![(player, made, used, speed)];
    }

    /// The views of live objects `(role id, owner, cell x, cell y, hit points)` in ascending slots, the
    /// middle of the cell, with the hit points as given, and the shipped unit table: the input of
    /// [`SimSnapshot::of_views`].
    #[cfg(test)]
    pub(crate) fn test_views(
        items: &[(&str, u8, i32, i32, u32)],
    ) -> (Vec<EntityView>, Arc<UnitTable>) {
        let defs = sf_data::units::UnitDefs::embedded();
        let table = Arc::new(sf_bridge::unit_table(&defs).unwrap());
        let views = items
            .iter()
            .enumerate()
            .map(|(slot, &(role, owner, x, y, hp))| {
                let at = Vec2::from_ints(x, y) + Vec2::new(sf_math::Fx::HALF, sf_math::Fx::HALF);
                EntityView {
                    id: EntityId::new(slot as u32, 0),
                    kind: sf_sim::Kind(defs.kind_of(role).unwrap()),
                    owner: sf_sim::PlayerId(owner),
                    prev_pos: at,
                    pos: at,
                    prev_facing: sf_math::Facing::default(),
                    facing: sf_math::Facing::default(),
                    has_stats: true,
                    hp,
                    turret: None,
                }
            })
            .collect();
        (views, table)
    }

    /// A snapshot of `world` as it is. Used for the first snapshot, in tests
    /// and wherever there is no sim thread; the sim thread itself reuses its
    /// buffers with [`SimSnapshot::fill`].
    pub fn capture(world: &World) -> SimSnapshot {
        let mut snap = SimSnapshot::blank();
        snap.fill(world, &Statics::new(world), Pace::now());
        snap
    }

    /// Replaces the contents with the state of `world`, reusing the
    /// allocations. `statics` is what the world's snapshots share.
    pub(crate) fn fill(&mut self, world: &World, statics: &Statics, pace: Pace) {
        self.tick = world.tick();
        self.checksum = world.checksum_history().last().copied();
        self.map_size = world.map_size();
        self.views.clear();
        self.views.extend(world.snapshot().iter());
        self.orders.clear();
        self.orders.extend(
            self.views
                .iter()
                .map(|v| world.order_of(v.id).unwrap_or(Order::Idle)),
        );
        self.gave_up.clear();
        self.gave_up
            .extend(self.views.iter().map(|v| world.gave_up_at(v.id)));
        self.structure.clear();
        self.plinths.clear();
        for (i, v) in self.views.iter().enumerate() {
            let footprint = world.footprint_of(v.id);
            self.structure.push(footprint.is_some());
            if let (Some(fp), Some(at)) = (footprint, world.cell_of(v.id)) {
                self.plinths.push((i as u32, at, fp.width, fp.height));
            }
        }
        // The occupancy, for the cell grid overlay: nothing to look up in a
        // world without structures (the crowd benchmark).
        self.structures.clear();
        if world.occupied_cells() > 0 {
            for v in &self.views {
                if let (Some(at), Some(fp)) = (world.cell_of(v.id), world.footprint_of(v.id)) {
                    for dy in 0..u32::from(fp.height) {
                        for dx in 0..u32::from(fp.width) {
                            self.structures.push((at.x + dx, at.y + dy));
                        }
                    }
                }
            }
        }
        // The constructions (WP6.3), read from the state of this tick like everything else.
        self.builds.clear();
        self.builds.extend(world.constructions());
        // The ore: the amounts are copied only when something changed since this buffer was last
        // filled (a take, a growth), so a field at rest costs one comparison.
        match world.ore() {
            Some(ore) => {
                if self.ore_version != Some(ore.version()) {
                    self.ore_version = Some(ore.version());
                    self.ore_max = ore.rules().max;
                    self.ore.clear();
                    self.ore
                        .extend(ore.cells().map(|(c, amount)| (c.x, c.y, amount)));
                }
            }
            None => {
                self.ore_version = None;
                self.ore.clear();
            }
        }
        // The harvesters' loads (WP7.2): nothing to look up in a world without harvest rules.
        self.cargo.clear();
        self.mining.clear();
        self.cargo_capacity = world.harvest_rules().map_or(0, |r| r.capacity);
        if self.cargo_capacity > 0 {
            self.mining.extend(self.views.iter().map(|v| {
                world
                    .harvester_of(v.id)
                    .is_some_and(|h| h.stage == sf_sim::HarvestStage::Mining)
            }));
            self.cargo.extend(
                self.views
                    .iter()
                    .map(|v| world.harvester_of(v.id).map(|h| h.load)),
            );
        }
        // The storage (WP7.3): nothing to look up in a world without storage rules.
        self.storage.clear();
        self.stores.clear();
        if world.has_storage() {
            let mut players: Vec<PlayerId> = self.views.iter().map(|v| v.owner).collect();
            players.sort_unstable();
            players.dedup();
            for p in players {
                let (stored, capacity) = (world.ore_stored(p), world.storage_capacity(p));
                if stored > 0 || capacity > 0 {
                    self.storage.push((p, stored, capacity));
                }
            }
            self.stores.extend(
                self.views
                    .iter()
                    .filter(|v| world.storage_of_kind(v.kind) > 0 && world.stands(v.id))
                    .map(|v| v.id),
            );
        }
        // The money (WP7.4): the credits are the stored amount above; what waits for them.
        self.has_money = world.has_money();
        self.credits.clear();
        if self.has_money {
            // Every id a player can have: the money is the world's, not the views'.
            self.credits.extend(
                (0..=u8::MAX)
                    .map(|p| (PlayerId(p), world.credits(PlayerId(p))))
                    .filter(|&(_, c)| c > 0),
            );
        }
        self.stalled.clear();
        self.stalled.extend_from_slice(world.stalled());
        self.hidden.clear();
        if world.has_cover() {
            let ids = self.views.iter().map(|v| v.id);
            self.hidden.extend(ids.filter(|&id| world.is_hidden(id)));
        }
        // Power (WP6.4): what each player makes and uses, and the speed that follows. The numbers are
        // the world's; nothing is counted here.
        self.has_power = world.power_rules().is_some();
        self.power.clear();
        if self.has_power {
            let mut players: Vec<PlayerId> = self.views.iter().map(|v| v.owner).collect();
            players.sort_unstable();
            players.dedup();
            for p in players {
                if let Some(t) = world.power_of(p) {
                    self.power
                        .push((p, t.made, t.used, world.power_speed_permille(p)));
                }
            }
        }
        // Repair and sale (WP6.6): the simulation's state of this tick; usually nothing.
        self.has_repair = world.repair_rules().is_some();
        self.repairs.clear();
        self.repairs.extend(
            world
                .repairing()
                .filter_map(|id| world.repair_status(id).map(|s| (id, s))),
        );
        self.sales.clear();
        self.sales.extend(world.sales_in_progress());
        // Vision (WP8.1): what the local player sees. The bitsets are copied only when the world's
        // version of them changed; `seen` is worked out for every view from the world's own answer.
        let changed = self.watching != statics.local;
        self.watching = statics.local;
        match statics.local {
            Some(local) => self.fill_fog(world, local, changed),
            None => self.fill_whole_map(),
        }
        // The match (WP7.6): the result once it is decided.
        self.result = world.match_result();
        self.variables.clear();
        self.variables.extend_from_slice(world.trigger_variables());
        self.losses = (0, 0);
        if self.result.is_some() {
            for &player in world.match_players() {
                let lost = u64::from(world.tally_of(player).losses);
                if player == crate::commands::LOCAL_PLAYER {
                    self.losses.0 += lost;
                } else {
                    self.losses.1 += lost;
                }
            }
        }
        // The queues (WP6.5): the simulation's state of this tick, a handful of records.
        self.factories.clear();
        self.factories.extend(
            world
                .factories()
                .filter_map(|id| world.production_of(id).map(|v| (id, v))),
        );
        self.menu = Arc::clone(&statics.menu);
        self.wrecks.clear();
        self.wrecks.extend(world.snapshot().wrecks());
        self.deaths.clear();
        self.deaths.extend_from_slice(world.snapshot().deaths());
        world
            .snapshot()
            .collect_projectiles_into(&mut self.projectiles);
        // The table never changes after the world is made: share one copy.
        self.units = Arc::clone(&statics.units);
        self.harmless = Arc::clone(&statics.harmless);
        self.ground = Arc::clone(&statics.ground);
        self.pace = pace;
        // A refilled buffer answers nothing until it is asked ([`SimSnapshot::answer`]).
        self.ghost = None;
    }

    /// The vision part of [`SimSnapshot::fill`] when the whole map is shown (WP13.2b): no fog at all, as in a world
    /// without vision rules, whatever the world has.
    fn fill_whole_map(&mut self) {
        self.seen.clear();
        self.foot.clear();
        self.local = crate::commands::LOCAL_PLAYER;
        self.fog_version = None;
        self.fog_visible.clear();
        self.fog_explored.clear();
    }

    /// The vision part of [`SimSnapshot::fill`] for the player `local`. `changed`: this buffer carried another
    /// player's fog (or none) before, so what it holds is not this player's even where the version is the same
    /// (the world counts the versions of each player on its own).
    fn fill_fog(&mut self, world: &World, local: PlayerId, changed: bool) {
        self.seen.clear();
        self.foot.clear();
        self.local = local;
        if changed {
            self.fog_version = None;
        }
        match world.fog_version(local) {
            None => {
                self.fog_version = None;
                self.fog_visible.clear();
                self.fog_explored.clear();
            }
            Some(version) => {
                if self.fog_version != Some(version) {
                    self.fog_version = Some(version);
                    self.fog_visible.clear();
                    self.fog_explored.clear();
                    if let Some((visible, explored)) = world.fog_words(local) {
                        self.fog_visible.extend_from_slice(visible);
                        self.fog_explored.extend_from_slice(explored);
                    }
                }
                for v in &self.views {
                    self.foot.push(
                        world
                            .cell_of(v.id)
                            .zip(world.footprint_of(v.id))
                            .map(|(at, fp)| (at, fp.width, fp.height)),
                    );
                    let seen = v.owner == local
                        || match (world.cell_of(v.id), world.footprint_of(v.id)) {
                            (Some(at), Some(fp)) => (0..u32::from(fp.height)).any(|dy| {
                                (0..u32::from(fp.width)).any(|dx| {
                                    world.visibility(local, Cell::new(at.x + dx, at.y + dy))
                                        == Visibility::Visible
                                })
                            }),
                            _ => self
                                .cell_at(v.pos)
                                .is_some_and(|c| world.visibility(local, c) == Visibility::Visible),
                        };
                    self.seen.push(seen);
                }
            }
        }
    }

    /// The version of what the local player sees (WP8.1); `None` in a world without vision rules.
    /// Changes exactly when the visible or explored cells do.
    pub fn fog_version(&self) -> Option<u64> {
        self.fog_version
    }

    /// Overwrites the copied fog bitsets with all-clear (tests of what refills them).
    #[cfg(test)]
    pub(crate) fn poison_fog_for_test(&mut self) {
        self.fog_visible.iter_mut().for_each(|w| *w = 0);
        self.fog_explored.iter_mut().for_each(|w| *w = 0);
    }

    /// What the local player knows about `cell` (WP8.1), from the bitsets copied with this snapshot.
    /// [`Visibility::Visible`] in a world without vision rules; shroud outside the map.
    pub fn visibility(&self, cell: Cell) -> Visibility {
        if self.fog_version.is_none() {
            return Visibility::Visible;
        }
        if cell.x >= self.map_size.0 || cell.y >= self.map_size.1 {
            return Visibility::Shroud;
        }
        let i = cell.y as usize * self.map_size.0 as usize + cell.x as usize;
        let bit = |words: &[u64]| words.get(i / 64).is_some_and(|w| w >> (i % 64) & 1 == 1);
        if bit(&self.fog_visible) {
            Visibility::Visible
        } else if bit(&self.fog_explored) {
            Visibility::Fog
        } else {
            Visibility::Shroud
        }
    }

    /// Whether the local player sees the entity `id` now (WP8.1): its own objects always, the
    /// others when their cell is visible. True in a world without vision rules; false for a stale id.
    /// The picture hides what is not seen with it (WP8.3, WP8.4: [`SimSnapshot::view_shown`]).
    pub fn seen(&self, id: EntityId) -> bool {
        let Some(at) = self.find(id) else {
            return false;
        };
        self.seen.get(at).copied().unwrap_or(true)
    }

    /// The player whose sight this snapshot carries (WP8.3).
    pub fn local_player(&self) -> PlayerId {
        self.local
    }

    /// Whose fog this snapshot carries (WP13.2b): a player, or `None` for the whole map, which has no fog.
    /// A viewer that shows a snapshot of another one than the picture before must put the fog on anew.
    pub fn watching(&self) -> Option<PlayerId> {
        self.watching
    }

    /// Whether the view at `index` of [`SimSnapshot::views`] is drawn, iconised, picked and counted on
    /// the minimap (WP8.3, WP8.4): always in a world without vision rules, always for the local
    /// player's own, else when it is seen. An index beyond the views is shown (nothing to hide).
    pub fn view_shown(&self, index: usize) -> bool {
        self.seen.get(index).copied().unwrap_or(true)
    }

    /// The two fog bitsets `(visible, explored)` of the local player (bit `y * width + x`); empty
    /// slices in a world without vision rules.
    pub fn fog_words(&self) -> (&[u64], &[u64]) {
        (&self.fog_visible, &self.fog_explored)
    }

    /// The footprint `(anchor cell, width, height)` of the structure view at `index`, if it is one and
    /// the world has vision rules (the ghosts remember it).
    pub fn footprint_at(&self, index: usize) -> Option<(Cell, u8, u8)> {
        self.foot.get(index).copied().flatten()
    }

    /// The footprint of every structure view, `(view index, anchor cell, width, height)`, in view order
    /// (WP11.11e: the ground decals put a pad under each).
    pub fn plinths(&self) -> &[(u32, Cell, u8, u8)] {
        &self.plinths
    }

    /// Whether the view at `index` is a structure (it has a footprint), in every world.
    pub fn is_structure_at(&self, index: usize) -> bool {
        self.structure.get(index).copied().unwrap_or(false)
    }

    /// Whether the cell `cell` is visible to the local player now; true in a world without vision rules.
    pub fn is_visible(&self, cell: Cell) -> bool {
        self.visibility(cell) == Visibility::Visible
    }

    /// Whether a thing at `pos` (metres, `[x, z]`) is shown (WP8.3): in a world without vision rules
    /// always, the local player's own things always (`player`), else when the cell it is in is visible.
    /// The test of effects: a flash, a hit, a death, a tracer. A position off the map is hidden.
    pub fn shown_at_metres(&self, pos: [f32; 2], player: PlayerId) -> bool {
        player == self.local || self.seen_at_metres(pos)
    }

    /// Whether the local player sees the cell at `pos` (metres, `[x, z]`) now, whoever has something there: always in a
    /// world without vision rules, never off the map.
    pub fn seen_at_metres(&self, pos: [f32; 2]) -> bool {
        if self.fog_version.is_none() {
            return true;
        }
        let cell = sf_math::render_bridge::METRES_PER_CELL;
        if pos[0] < 0.0 || pos[1] < 0.0 {
            return false;
        }
        self.is_visible(Cell::new(
            (pos[0] / cell).floor() as u32,
            (pos[1] / cell).floor() as u32,
        ))
    }

    /// Whether a wreck or a pile of rubble is shown: its owner's own always, else when the cell it lies
    /// on (rubble: any cell of its footprint) is visible. A wreck in fog is hidden until it is seen again.
    pub fn wreck_shown(&self, w: &WreckView) -> bool {
        if self.fog_version.is_none() || w.owner == self.local {
            return true;
        }
        match (w.footprint, w.anchor) {
            (Some(fp), Some(at)) => (0..u32::from(fp.height)).any(|dy| {
                (0..u32::from(fp.width)).any(|dx| self.is_visible(Cell::new(at.x + dx, at.y + dy)))
            }),
            _ => self.cell_at(w.pos).is_some_and(|c| self.is_visible(c)),
        }
    }

    /// Whether a projectile in flight is shown: the local player's own always, else when the ground
    /// under it is in a visible cell.
    pub fn projectile_shown(&self, p: &ProjectileView) -> bool {
        if self.fog_version.is_none() || p.player == self.local {
            return true;
        }
        self.cell_at(p.pos).is_some_and(|c| self.is_visible(c))
    }

    /// Asks `world` the placement question `query` and keeps the answer in this snapshot (WP6.2).
    /// The one place the presentation's ghost gets its verdict: `World::preview_placement`, the
    /// function the `BuildStructure` command runs.
    pub(crate) fn answer(&mut self, world: &World, query: GhostQuery) {
        let preview = world.preview_placement(query.kind, query.cell, query.player);
        self.ghost = Some(GhostAnswer { query, preview });
    }

    /// How far along the structure `id` is, or `None` when it is complete (or no structure): the
    /// state of the snapshot's tick (WP6.3).
    pub fn construction_of(&self, id: EntityId) -> Option<Construction> {
        // Nearly always empty, and a handful of entries when not: a scan is the cheap way.
        self.builds.iter().find(|(b, _)| *b == id).map(|(_, c)| *c)
    }

    /// Whether the world has repair and sale rules (WP6.6): the sidebar shows its buttons only then.
    pub fn has_repair(&self) -> bool {
        self.has_repair
    }

    /// What the repair of `id` is doing, or `None` when it is not being repaired (WP6.6).
    pub fn repair_of(&self, id: EntityId) -> Option<RepairStatus> {
        self.repairs.iter().find(|(r, _)| *r == id).map(|(_, s)| *s)
    }

    /// Every structure that is being repaired, ascending by slot.
    pub fn repairs(&self) -> &[(EntityId, RepairStatus)] {
        &self.repairs
    }

    /// How far the sale of `id` is, or `None` when it is not being sold (WP6.6).
    pub fn sale_of(&self, id: EntityId) -> Option<SaleProgress> {
        self.sales.iter().find(|(s, _)| *s == id).map(|(_, p)| *p)
    }

    /// Every structure that is being sold with its progress, ascending by slot.
    pub fn sales(&self) -> &[(EntityId, SaleProgress)] {
        &self.sales
    }

    /// Every structure under construction, ascending by slot.
    pub fn constructions(&self) -> &[(EntityId, Construction)] {
        &self.builds
    }

    /// The simulation's answer to the placement question asked last, if one was asked
    /// ([`GhostQuery`]).
    pub fn ghost(&self) -> Option<&GhostAnswer> {
        self.ghost.as_ref()
    }

    /// Ticks executed so far: also the number of the next tick, as
    /// [`World::tick`]. `pos` in the views is the state after tick
    /// `tick() - 1`.
    pub fn tick(&self) -> Tick {
        self.tick
    }

    /// The checksum of the world right after the last tick; `None` before
    /// the first.
    pub fn checksum(&self) -> Option<u64> {
        self.checksum
    }

    /// The map size in cells, `(width, height)`.
    pub fn map_size(&self) -> (u32, u32) {
        self.map_size
    }

    /// How the last tick went.
    pub fn pace(&self) -> &Pace {
        &self.pace
    }

    /// The number of live entities the local player is shown (WP8.3): all of them without vision rules,
    /// else its own and the others it sees. What a counter on the screen may say.
    pub fn shown_count(&self) -> usize {
        if self.fog_version.is_none() {
            return self.views.len();
        }
        self.seen.iter().filter(|&&s| s).count()
    }

    /// The number of live entities.
    pub fn len(&self) -> usize {
        self.views.len()
    }

    /// True if there are no live entities.
    pub fn is_empty(&self) -> bool {
        self.views.is_empty()
    }

    /// Every live entity, in ascending slot order.
    pub fn views(&self) -> &[EntityView] {
        &self.views
    }

    /// The ore harvester `id` carries and the most it can carry (WP7.2); `None` for anything that
    /// is not a harvester of this snapshot, and for a stale id.
    pub fn cargo_of(&self, id: EntityId) -> Option<(u16, u16)> {
        let load = (*self.cargo.get(self.find(id)?)?)?;
        Some((load, self.cargo_capacity))
    }

    /// Whether the harvester `id` is taking ore this tick (WP11.11o); false for anything else, for a
    /// stale id and in a world without harvest rules.
    pub fn is_mining(&self, id: EntityId) -> bool {
        self.find(id)
            .is_some_and(|i| self.mining.get(i).copied().unwrap_or(false))
    }

    /// The ore `player` has stored and the capacity of its standing buildings (WP7.3); `None`
    /// without storage rules or for a player with neither.
    pub fn storage_of(&self, player: PlayerId) -> Option<(u64, u64)> {
        self.storage
            .iter()
            .find(|&&(p, _, _)| p == player)
            .map(|&(_, s, c)| (s, c))
    }

    /// Every player's store as `(player, stored, capacity)`, ascending by player (WP7.3).
    pub fn storage(&self) -> &[(PlayerId, u64, u64)] {
        &self.storage
    }

    /// The credits `player` holds (WP7.4), straight from [`World::credits`], also for a player
    /// that owns no entity; `None` in a world without money rules.
    pub fn credits_of(&self, player: PlayerId) -> Option<u64> {
        self.has_money.then(|| {
            self.credits
                .binary_search_by_key(&player, |&(p, _)| p)
                .map_or(0, |k| self.credits[k].1)
        })
    }

    /// What `player` makes and uses (WP6.4), straight from [`World::power_of`]; `None` in a world
    /// without power rules. A player that owns nothing makes and uses nothing.
    pub fn power_of(&self, player: PlayerId) -> Option<(u64, u64)> {
        self.has_power.then(|| {
            self.power
                .binary_search_by_key(&player, |&(p, ..)| p)
                .map_or((0, 0), |k| (self.power[k].1, self.power[k].2))
        })
    }

    /// The speed power gives the structures and factories of `player`, in thousandths (WP6.4):
    /// 1000 in a world without power rules and for a player without a shortage.
    pub fn power_speed(&self, player: PlayerId) -> u32 {
        self.power
            .binary_search_by_key(&player, |&(p, ..)| p)
            .map_or(1000, |k| self.power[k].3)
    }

    /// The result of the match, once decided (WP7.6); straight from [`World::match_result`].
    pub fn match_result(&self) -> Option<sf_sim::MatchResult> {
        self.result
    }

    /// The units and structures lost by the local player and by the other players of the match together (WP5.5's tally),
    /// for the result of a mission (WP12.8-6). Zero until the match is decided.
    pub fn match_losses(&self) -> (u64, u64) {
        self.losses
    }

    /// The structures under construction that wait for money (WP7.4), ascending by slot.
    pub fn stalled(&self) -> &[EntityId] {
        &self.stalled
    }

    /// The queue of the factory `id`, if it has one or a rally point (WP6.5).
    pub fn factory_of(&self, id: EntityId) -> Option<&FactoryView> {
        self.factories
            .binary_search_by_key(&id.index(), |(f, _)| f.index())
            .ok()
            .map(|k| &self.factories[k])
            .filter(|(f, _)| *f == id)
            .map(|(_, v)| v)
    }

    /// Every factory with a queue or a rally point, ascending by slot (WP6.5).
    pub fn factories(&self) -> &[(EntityId, FactoryView)] {
        &self.factories
    }

    /// What the factories can build (WP6.5).
    pub fn menu(&self) -> &ProductionMenu {
        &self.menu
    }

    /// The variables of the mission's triggers, in file order; empty without triggers.
    pub fn trigger_variables(&self) -> &[i32] {
        &self.variables
    }

    /// Whether any structure of `player` under construction waits for money (WP7.4).
    pub fn waits_for_money(&self, player: PlayerId) -> bool {
        self.stalled
            .iter()
            .any(|&id| self.get(id).is_some_and(|v| v.owner == player))
    }

    /// The standing structures that store ore (WP7.3), ascending by slot.
    pub fn stores(&self) -> &[EntityId] {
        &self.stores
    }

    /// Whether this snapshot has any harvester: the cargo bars skip their pass when it has none.
    pub fn has_harvesters(&self) -> bool {
        self.cargo.iter().any(Option::is_some)
    }

    /// The wrecks and the rubble that lie in the world (WP5.5), by where they lie. Not entities: they
    /// cannot be picked or ordered.
    pub fn wrecks(&self) -> &[WreckView] {
        &self.wrecks
    }

    /// What was destroyed in the last step before this snapshot (WP5.5): where, what, how big, who did it.
    /// Lossy: the sim thread publishes once per pass of up to `1 + max_catch_up` steps, so the deaths of
    /// the earlier steps of a catch-up pass are in no snapshot, and reading every snapshot does not
    /// recover them. The effects do not read it: they use the lossless queue of [`crate::fx_events`]
    /// (WP5.6a), filled in the sim thread right after every `world.step()`. It stays for the F1 panel.
    pub fn deaths(&self) -> &[Death] {
        &self.deaths
    }

    /// The projectiles in flight at the end of the last step (WP5.2): drawn as tracers (WP5.6a), each with
    /// the ground position and height of the previous and the current tick to interpolate between.
    pub fn projectiles(&self) -> &[ProjectileView] {
        &self.projectiles
    }

    /// The position of `id` in [`SimSnapshot::views`]; `None` for a stale id.
    fn find(&self, id: EntityId) -> Option<usize> {
        let at = self
            .views
            .binary_search_by_key(&id.index(), |v| v.id.index())
            .ok()?;
        (self.views[at].id == id).then_some(at)
    }

    /// The entity `id` names, or `None` if it is gone or the id is stale
    /// (the generation check).
    pub fn get(&self, id: EntityId) -> Option<EntityView> {
        self.find(id).map(|i| self.views[i])
    }

    /// True if `id` names a live entity.
    pub fn is_alive(&self, id: EntityId) -> bool {
        self.find(id).is_some()
    }

    /// [`World::can_harm`].
    pub fn can_harm(&self, attacker: Kind, target: Kind) -> bool {
        self.harmless.binary_search(&(attacker, target)).is_err()
    }

    /// Whether a kind may fire at a spot or a prop: not one that is used up by its charge.
    pub fn fires_at_points(&self, kind: Kind) -> bool {
        !self.units.consumed().contains(&kind)
    }

    /// The unit table entry an entity was spawned from; `None` for a stale id
    /// and for an entity made by the legacy `Spawn` or `Place`.
    pub fn stats_of(&self, id: EntityId) -> Option<&UnitStats> {
        let view = self.get(id)?;
        if view.has_stats {
            self.units.get(view.kind)
        } else {
            None
        }
    }

    /// The most hit points an entity of this kind can have (WP6.8): the unit table's `hp`, zero for
    /// an entity made without the table (a placeholder) and for a kind that cannot be damaged. With
    /// `EntityView::hp` this is all the picture needs to tell how damaged an object is.
    pub fn max_hp(&self, v: &EntityView) -> u32 {
        self.stats_for(v).map_or(0, |s| s.hp)
    }

    /// The unit table entry of a view of this snapshot (no lookup of the id); `None` for an entity
    /// made without the table.
    pub fn stats_for(&self, v: &EntityView) -> Option<&UnitStats> {
        if v.has_stats {
            self.units.get(v.kind)
        } else {
            None
        }
    }

    /// How damaged an entity looks (WP6.8): its hit points over its kind's maximum, by the thresholds
    /// of `damage`. The one place that turns the snapshot's hit points into a stage; the model
    /// choice (`Looks::shape_in_state`) and the smoke and fire (`FxPlayer`) both call it.
    pub fn damage_stage(
        &self,
        damage: &sf_data::damage::Damage,
        v: &EntityView,
    ) -> sf_data::damage::Stage {
        damage.stage(v.hp, self.max_hp(v))
    }

    /// Whether the entity is unseen by other players where it stands (WP12.9-7).
    pub fn is_hidden(&self, id: EntityId) -> bool {
        self.hidden.contains(&id)
    }

    /// The current order of an entity; `None` for a stale id.
    pub fn order_of(&self, id: EntityId) -> Option<Order> {
        self.find(id).map(|i| self.orders[i])
    }

    /// The tick at which the entity last gave an order up because it was stuck (WP4.7,
    /// [`World::gave_up_at`]); `None` if it has not, or for a stale id. For the feedback
    /// the UI will show; nothing draws it yet.
    pub fn gave_up_at(&self, id: EntityId) -> Option<Tick> {
        self.find(id).and_then(|i| self.gave_up[i])
    }

    /// Every cell a structure occupies, as the sim's occupancy holds it
    /// (`World::occupant_at`), `(x, y)`. Units occupy no cells.
    pub fn structure_cells(&self) -> &[(u32, u32)] {
        &self.structures
    }

    /// The version of the world's ore state as of this snapshot (`Ore::version`); `None` for a
    /// world without ore. Equal versions mean equal amounts.
    pub fn ore_version(&self) -> Option<u64> {
        self.ore_version
    }

    /// The most a cell can hold (`OreRules::max`); zero for a world without ore.
    pub fn ore_max(&self) -> u16 {
        self.ore_max
    }

    /// Every field cell with the ore it holds, `(x, y, amount)`, row-major.
    pub fn ore_cells(&self) -> &[(u32, u32, u16)] {
        &self.ore
    }

    /// The cell a position lies in; `None` outside the map.
    pub fn cell_at(&self, pos: Vec2) -> Option<Cell> {
        let (x, y) = pos.cell();
        let (x, y) = (u32::try_from(x).ok()?, u32::try_from(y).ok()?);
        (x < self.map_size.0 && y < self.map_size.1).then_some(Cell::new(x, y))
    }

    /// Whether a unit of movement class `class` may enter `cell`, as
    /// [`World::passable`] answered when this snapshot was taken.
    pub fn passable(&self, class: u16, cell: Cell) -> bool {
        self.ground.passable(class, cell)
    }
}

/// Which cells each movement class may enter, one bit per cell.
///
/// A class the unit table does not use is not stored: the world treats an
/// unknown class as open ground, and so does [`GroundMap::passable`].
#[derive(Clone)]
pub struct GroundMap {
    width: u32,
    height: u32,
    /// Ascending class numbers.
    classes: Vec<u16>,
    /// One bit set per class, row by row: set = passable.
    bits: Vec<Vec<u64>>,
}

impl GroundMap {
    /// A map on which every cell is passable for no class at all.
    fn open(width: u32, height: u32) -> GroundMap {
        GroundMap {
            width,
            height,
            classes: Vec::new(),
            bits: Vec::new(),
        }
    }

    fn index(&self, cell: Cell) -> Option<usize> {
        (cell.x < self.width && cell.y < self.height)
            .then(|| cell.y as usize * self.width as usize + cell.x as usize)
    }

    /// See [`SimSnapshot::passable`].
    pub fn passable(&self, class: u16, cell: Cell) -> bool {
        let Some(i) = self.index(cell) else {
            return false;
        };
        match self.classes.binary_search(&class) {
            Ok(k) => self.bits[k][i / 64] >> (i % 64) & 1 == 1,
            Err(_) => true,
        }
    }

    fn set(&mut self, k: usize, i: usize, passable: bool) {
        let word = &mut self.bits[k][i / 64];
        let bit = 1_u64 << (i % 64);
        if passable {
            *word |= bit;
        } else {
            *word &= !bit;
        }
    }
}

/// What every snapshot of one world shares and no tick changes: the unit table
/// and the ground. Made once, when the world moves to the sim thread.
///
/// The ground is the terrain's: [`World::passable`] answers from the terrain
/// and the movement table alone (occupancy is not part of it; the path
/// service asks about structures itself), and neither changes after the world
/// is made. If `passable` ever starts to depend on what stands on a cell, this
/// is the place to update the map per tick;
/// `passable_does_not_depend_on_structures` in the tests fails when it does.
pub(crate) struct Statics {
    units: Arc<UnitTable>,
    harmless: Arc<Vec<(Kind, Kind)>>,
    ground: Arc<GroundMap>,
    menu: Arc<ProductionMenu>,
    /// The player whose sight the snapshots carry (WP8.1); `None` shows the whole map (WP13.2b, a replay's viewer).
    local: Option<PlayerId>,
}

impl Statics {
    /// Reads the unit table and the whole ground of `world` once.
    pub(crate) fn new(world: &World) -> Statics {
        let (width, height) = world.map_size();
        let mut classes: Vec<u16> = world
            .unit_table()
            .iter()
            .filter_map(|s| s.movement_class)
            .collect();
        classes.sort_unstable();
        classes.dedup();
        let words = (width as usize * height as usize).div_ceil(64);
        let mut map = GroundMap {
            width,
            height,
            bits: vec![vec![0; words]; classes.len()],
            classes,
        };
        for y in 0..height {
            for x in 0..width {
                let i = y as usize * width as usize + x as usize;
                for k in 0..map.classes.len() {
                    map.set(k, i, world.passable(map.classes[k], Cell::new(x, y)));
                }
            }
        }
        Statics {
            units: Arc::new(world.unit_table().clone()),
            harmless: Arc::new(harmless_pairs(world)),
            ground: Arc::new(map),
            menu: Arc::new(ProductionMenu::of(world)),
            local: Some(crate::commands::LOCAL_PLAYER),
        }
    }

    /// Whose sight the next snapshots carry: a player, or `None` for the whole map (WP13.2b).
    pub(crate) fn set_local(&mut self, local: Option<PlayerId>) {
        self.local = local;
    }
}

/// The (attacker, target) kinds where no weapon of the attacker does anything to the target, ascending.
fn harmless_pairs(world: &World) -> Vec<(Kind, Kind)> {
    let kinds: Vec<Kind> = world.unit_table().iter().map(|s| s.kind).collect();
    let mut pairs: Vec<(Kind, Kind)> = kinds
        .iter()
        .flat_map(|&a| kinds.iter().map(move |&t| (a, t)))
        .filter(|&(a, t)| !world.can_harm(a, t))
        .collect();
    pairs.sort_unstable();
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_data::movement::MovementCosts;
    use sf_data::terrain::TerrainTypes;
    use sf_data::units::UnitDefs;
    use sf_sim::{Command, Kind, PlayerId, Terrain, WorldConfig};

    const SIZE: u32 = 32;

    fn world() -> (World, UnitDefs) {
        let defs = UnitDefs::embedded();
        let types = TerrainTypes::embedded();
        let costs = MovementCosts::embedded();
        // Grass, with a river (water) down columns 10 to 12.
        let layer: Vec<u8> = (0..SIZE * SIZE)
            .map(|i| {
                if (10..=12).contains(&(i % SIZE)) {
                    2
                } else {
                    0
                }
            })
            .collect();
        let terrain =
            Terrain::from_layer(SIZE, SIZE, &layer, &sf_bridge::terrain_defs(&types, &costs))
                .expect("the layer is valid");
        let world = World::with_terrain(WorldConfig::new(3).with_map_size(SIZE, SIZE), terrain)
            .unwrap()
            .with_units(sf_bridge::unit_table(&defs).unwrap())
            .unwrap();
        (crate::playfield::with_movement(world, &defs), defs)
    }

    fn schedule(world: &mut World, command: Command) {
        world.schedule(world.tick(), PlayerId(0), command).unwrap();
        world.step();
    }

    fn same_ground(snap: &SimSnapshot, world: &World) {
        for class in 0..40_u16 {
            for y in 0..SIZE {
                for x in 0..SIZE {
                    let cell = Cell::new(x, y);
                    assert_eq!(
                        snap.passable(class, cell),
                        world.passable(class, cell),
                        "class {class} at {cell}"
                    );
                }
            }
        }
        // Off the map nothing is passable, and the snapshot does not guess.
        assert!(!snap.passable(1, Cell::new(SIZE, 0)));
        assert!(snap.cell_at(Vec2::from_ints(-1, 3)).is_none());
        assert_eq!(snap.cell_at(Vec2::from_ints(5, 7)), Some(Cell::new(5, 7)));
        assert!(snap.cell_at(Vec2::from_ints(SIZE as i32, 0)).is_none());
    }

    /// The snapshot's ground is the world's, cell by cell and class by class.
    /// And the world's `passable` is terrain only: a structure on a cell does
    /// not change it, which is why the ground is read once ([`Statics`]). If
    /// this test fails because `passable` now looks at occupancy, the ground
    /// has to be refreshed per tick.
    #[test]
    fn passable_does_not_depend_on_structures() {
        let (mut world, defs) = world();
        let statics = Statics::new(&world);
        let mut snap = SimSnapshot::blank();
        snap.fill(&world, &statics, Pace::now());
        same_ground(&snap, &world);
        // The river is impassable on foot and open to boats.
        let classes: Vec<u16> = world
            .unit_table()
            .iter()
            .filter_map(|s| s.movement_class)
            .collect();
        assert!(
            classes.iter().any(
                |&c| world.passable(c, Cell::new(5, 5)) && !world.passable(c, Cell::new(11, 5))
            ),
            "some class crosses grass and not water"
        );

        let kind = Kind(defs.kind_of("barracks").unwrap());
        schedule(
            &mut world,
            Command::PlaceStructure {
                kind,
                cell: Cell::new(4, 4),
                owner: PlayerId(0),
            },
        );
        assert!(world.is_occupied(Cell::new(4, 4)));
        snap.fill(&world, &statics, Pace::now());
        same_ground(&snap, &world);
    }

    /// The structure cells match the sim's occupancy exactly, cell by cell:
    /// `structure_cells` holds a cell iff `World::occupant_at` is `Some`.
    fn same_occupancy(snap: &SimSnapshot, world: &World) {
        let listed: std::collections::BTreeSet<(u32, u32)> =
            snap.structure_cells().iter().copied().collect();
        for y in 0..SIZE {
            for x in 0..SIZE {
                assert_eq!(
                    listed.contains(&(x, y)),
                    world.occupant_at(Cell::new(x, y)).is_some(),
                    "cell ({x}, {y})"
                );
            }
        }
    }

    /// The overlay's structure feed is the sim's occupancy, for footprints
    /// of more than one cell, before and after a despawn.
    #[test]
    fn structure_cells_follow_the_occupancy() {
        let (mut world, defs) = world();
        for (name, cell) in [
            ("barracks", Cell::new(2, 2)),
            ("barracks", Cell::new(16, 20)),
        ] {
            schedule(
                &mut world,
                Command::PlaceStructure {
                    kind: Kind(defs.kind_of(name).unwrap()),
                    cell,
                    owner: PlayerId(0),
                },
            );
        }
        let ids: Vec<EntityId> = world.snapshot().iter().map(|v| v.id).collect();
        assert_eq!(ids.len(), 2);
        let fp = world
            .footprint_of(ids[0])
            .expect("a structure has a footprint");
        assert!(
            fp.width >= 2 && fp.height >= 2,
            "a footprint of at least 2x2"
        );
        assert_eq!(
            world.occupied_cells(),
            2 * usize::from(fp.width) * usize::from(fp.height)
        );
        let snap = SimSnapshot::capture(&world);
        assert!(!snap.structure_cells().is_empty());
        same_occupancy(&snap, &world);

        schedule(&mut world, Command::Despawn { id: ids[0] });
        assert!(world.occupant_at(Cell::new(2, 2)).is_none());
        let snap = SimSnapshot::capture(&world);
        same_occupancy(&snap, &world);
    }

    /// The footprints for the ground decals are the sim's, view by view, and a unit has none.
    #[test]
    fn plinths_are_the_footprints_of_the_structures() {
        let (mut world, defs) = world();
        schedule(
            &mut world,
            Command::SpawnUnit {
                kind: Kind(defs.kind_of("rifleman").unwrap()),
                pos: Vec2::from_ints(9, 9),
                owner: PlayerId(0),
            },
        );
        schedule(
            &mut world,
            Command::PlaceStructure {
                kind: Kind(defs.kind_of("barracks").unwrap()),
                cell: Cell::new(2, 2),
                owner: PlayerId(0),
            },
        );
        let snap = SimSnapshot::capture(&world);
        let structures: Vec<usize> = (0..snap.views().len())
            .filter(|&i| snap.is_structure_at(i))
            .collect();
        assert_eq!(structures.len(), 1, "one structure and one unit");
        let plinths = snap.plinths();
        assert_eq!(plinths.len(), 1);
        let (i, at, w, h) = plinths[0];
        assert_eq!(i as usize, structures[0]);
        let fp = world.footprint_of(snap.views()[i as usize].id).unwrap();
        assert_eq!((at, w, h), (Cell::new(2, 2), fp.width, fp.height));
    }

    /// The overlay's unit feed is the cell of every entity's position.
    #[test]
    fn unit_cells_are_the_cells_of_the_positions() {
        let (mut world, defs) = world();
        let kind = Kind(defs.kind_of("rifleman").unwrap());
        for (x, y) in [(3, 3), (20, 7), (20, 7), (30, 1)] {
            schedule(
                &mut world,
                Command::SpawnUnit {
                    kind,
                    pos: Vec2::from_ints(x, y),
                    owner: PlayerId(0),
                },
            );
        }
        let snap = SimSnapshot::capture(&world);
        let mut got: Vec<(u32, u32)> = crate::cell_overlay::unit_cells(&snap).collect();
        let mut want: Vec<(u32, u32)> = snap
            .views()
            .iter()
            .map(|v| {
                let c = world.cell_at(v.pos).expect("on the map");
                (c.x, c.y)
            })
            .collect();
        got.sort_unstable();
        want.sort_unstable();
        assert_eq!(got.len(), 4);
        assert_eq!(got, want);
        assert!(got.contains(&(3, 3)) && got.contains(&(30, 1)));
    }

    /// The overlay's terrain layer is the world's terrain: grass open, the
    /// river (water) impassable, each with its type colour.
    #[test]
    fn layer_for_reads_the_world_terrain() {
        use sf_render::cell_overlay::CellState;
        let (world, _) = world();
        let layer = crate::cell_overlay::layer_for(&world).unwrap();
        assert_eq!(layer.size(), (SIZE, SIZE));
        assert_eq!(layer.texel(5, 5)[3], CellState::Open as u8);
        assert_eq!(layer.texel(11, 5)[3], CellState::Impassable as u8);
        assert_ne!(layer.texel(5, 5)[..3], layer.texel(11, 5)[..3]);
    }

    /// Lookups by id are the world's: a stale id is nothing.
    #[test]
    fn stale_ids_are_not_found() {
        let (mut world, defs) = world();
        let kind = Kind(defs.kind_of("rifleman").unwrap());
        schedule(
            &mut world,
            Command::SpawnUnit {
                kind,
                pos: Vec2::from_ints(3, 3),
                owner: PlayerId(0),
            },
        );
        let id = world.snapshot().iter().next().unwrap().id;
        let snap = SimSnapshot::capture(&world);
        assert!(snap.is_alive(id));
        assert_eq!(snap.stats_of(id).map(|s| s.kind), Some(kind));
        assert_eq!(snap.order_of(id), Some(Order::Idle));
        let stale = EntityId::new(id.index(), id.generation() + 1);
        assert!(!snap.is_alive(stale));
        assert!(snap.get(stale).is_none() && snap.stats_of(stale).is_none());
        assert!(snap.order_of(stale).is_none());
        assert!(!snap.is_alive(EntityId::new(900, 0)));
    }
}
