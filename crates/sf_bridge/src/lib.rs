//! The bridge between the unit definitions and the simulation (WP3.2).
//!
//! `sf_data` reads, checks and converts `assets/config/unit_defs.ron` (to
//! `SimUnitDef`: integers and fixed point in the simulation's units). `sf_sim`
//! takes its own, smaller [`UnitStats`] in a [`UnitTable`] and may not depend on
//! `sf_data`; `sf_data` may not depend on `sf_sim`. This crate is the one
//! function that copies the first into the second, so the game (`sf_game`) and
//! the headless runner (`sf_headless`) share it instead of each carrying a copy.
//! It has no logic of its own to get wrong: every field is a move or a rename.
//!
//! Why a crate and not a module of one of the consumers: the game and the
//! headless runner must not depend on each other (the runner may not pull in
//! rendering, and the game has no business linking a tool), and the other
//! crates that see both sides (`sf_ai`) are about something else.
//!
//! Since WP5.1 it also turns the weapon definitions into the simulation's [`WeaponTable`]
//! ([`weapon_table`]), and since WP5.3 that table carries the armor table (damage type times armor
//! type, and the armor type of every role) when the definitions have one ([`armor_table`]).
//!
//! Since WP6.1 it also turns the structure definitions (function, exit side, build time, price,
//! power, prerequisites) into the simulation's [`BuildingTable`] ([`building_table`]).
//!
//! Since WP4.1 it also carries the terrain half: [`movement_table`] copies the
//! terrain cost of every movement class into a [`MovementTable`], and
//! [`terrain_defs`] turns the terrain types into the simulation's definitions,
//! with the one flag that is derived from those costs.
//!
//! ```
//! use sf_data::units::UnitDefs;
//! use sf_sim::{Kind, World, WorldConfig};
//!
//! let table = sf_bridge::unit_table(&UnitDefs::embedded()).unwrap();
//! let world = World::new(WorldConfig::new(1)).unwrap().with_units(table).unwrap();
//! assert!(world.unit_table().get(Kind(12)).is_some()); // the rifleman
//! ```

use sf_data::ai_bonus::AiBonus;
use sf_data::harvest::HarvestSettings;
use sf_data::mission::MissionDef;
use sf_data::money::MoneySettings;
use sf_data::movement::MovementCosts;
use sf_data::ore::OreSettings;
use sf_data::power::PowerSettings;
use sf_data::production::ProductionSettings;
use sf_data::repair::RepairSettings;
use sf_data::sim_settings::SimSettings;
use sf_data::terrain::TerrainTypes;
use sf_data::units::{
    BuildingFunction as DataFunction, Projectile, Side as DataSide, SimBuildingDef, SimUnitDef,
    SimWeaponDef, TerrainCost, TurnMode, TurningDef, UnitDefs, WeaponMount,
};
use sf_data::vision::VisionSettings;
use sf_sim::{
    ArmorTable, BuildingFunction, BuildingStats, BuildingTable, ClassCosts, Cost, Footprint, Kind,
    Loadout, Mount, MovementTable, ProjectileKind, TerrainDef, TerrainFlags, TerrainId,
    TurnMode as SimTurnMode, Turning, UnitStats, UnitTable, WeaponStats, WeaponTable,
};

/// What the rules read about one role, copied from its converted definition.
/// `defs` is where its first weapon is looked up (the reach of an attack order).
pub fn unit_stats_of(defs: &UnitDefs, role: &SimUnitDef) -> UnitStats {
    UnitStats {
        kind: Kind(role.kind),
        hp: role.hp,
        movement_class: role.movement_class,
        speed_per_tick: role.speed_per_tick,
        turn_per_tick: role.turn_per_tick,
        size: role.size,
        footprint: role
            .footprint
            .map(|(width, height)| Footprint { width, height }),
        weapon_range: role
            .weapons
            .first()
            .and_then(|&kind| defs.sim_weapon(kind))
            .map(|weapon| weapon.range)
            .unwrap_or_default(),
        turret_per_tick: role.turret_per_tick,
    }
}

/// The stats of every role of `defs`, ascending by kind.
pub fn unit_stats(defs: &UnitDefs) -> Vec<UnitStats> {
    defs.sim_units()
        .iter()
        .map(|role| unit_stats_of(defs, role))
        .collect()
}

/// The simulation's unit table for `defs`, to hand to
/// [`World::with_units`](sf_sim::World::with_units). Fails with the
/// simulation's reason if the table is refused (the definitions' own checks
/// rule that out for any definitions that loaded).
pub fn unit_table(defs: &UnitDefs) -> Result<UnitTable, String> {
    let bodies: Vec<(Kind, sf_math::Fx)> = defs
        .sim_units()
        .iter()
        .filter(|u| u.body != u.size)
        .map(|u| (Kind(u.kind), u.body))
        .collect();
    let consumed: Vec<Kind> = defs
        .sim_units()
        .iter()
        .filter(|u| u.flags.consumed_on_use)
        .map(|u| Kind(u.kind))
        .collect();
    UnitTable::new(unit_stats(defs))
        .and_then(|t| t.with_bodies(&bodies))
        .map(|t| t.with_consumed(&consumed))
        .map_err(|e| e.to_string())
}

/// The function of a structure, renamed for the simulation.
pub fn building_function(function: DataFunction) -> BuildingFunction {
    match function {
        DataFunction::None => BuildingFunction::None,
        DataFunction::Anchor => BuildingFunction::Anchor,
        DataFunction::PowerPlant => BuildingFunction::PowerPlant,
        DataFunction::HarvesterDock => BuildingFunction::HarvesterDock,
        DataFunction::InfantryFactory => BuildingFunction::InfantryFactory,
        DataFunction::VehicleFactory => BuildingFunction::VehicleFactory,
        DataFunction::VesselFactory => BuildingFunction::VesselFactory,
        DataFunction::Radar => BuildingFunction::Radar,
        DataFunction::Defence => BuildingFunction::Defence,
        DataFunction::Decoy => BuildingFunction::Decoy,
    }
}

/// A side of a footprint, renamed for the simulation.
pub fn building_side(side: DataSide) -> sf_sim::Side {
    match side {
        DataSide::PosX => sf_sim::Side::PosX,
        DataSide::NegX => sf_sim::Side::NegX,
        DataSide::PosY => sf_sim::Side::PosY,
        DataSide::NegY => sf_sim::Side::NegY,
    }
}

/// One structure of the data, as the simulation has it (WP6.1): a rename of every field.
pub fn building_stats_of(building: &SimBuildingDef) -> BuildingStats {
    BuildingStats {
        kind: Kind(building.kind),
        footprint: Footprint {
            width: building.footprint.0,
            height: building.footprint.1,
        },
        function: building_function(building.function),
        exit_side: building.exit_side.map(building_side),
        build_ticks: building.build_ticks,
        cost: building.cost,
        power: building.power,
        factions: building.factions,
        requires: building.requires.iter().map(|&k| Kind(k)).collect(),
        // Whole cells: a fraction of a cell of radius does not count (docs/rules/buildings.md).
        build_radius: u16::try_from(building.build_radius.floor_int().max(0)).unwrap_or(u16::MAX),
    }
}

/// The simulation's building table for `defs`, to hand to
/// [`World::with_buildings`](sf_sim::World::with_buildings) after the unit table. Fails with the
/// simulation's reason if the table is refused (the definitions' own checks rule that out for
/// any definitions that loaded).
pub fn building_table(defs: &UnitDefs) -> Result<BuildingTable, String> {
    building_table_at(defs, sf_sim::BuildSpeed::FULL)
}

/// [`building_table`] with every build time scaled by `speed` ([`sf_sim::BuildSpeed::ticks`], the
/// rule `World::with_production` applies). For a world that has building rules but no production
/// rules, which would otherwise keep the data's own build times; never hand a table made here to a
/// world that gets `with_production` as well (it would be scaled twice).
pub fn building_table_at(
    defs: &UnitDefs,
    speed: sf_sim::BuildSpeed,
) -> Result<BuildingTable, String> {
    BuildingTable::new(
        defs.sim_buildings()
            .iter()
            .map(|b| {
                let mut stats = building_stats_of(b);
                stats.build_ticks = speed.ticks(stats.build_ticks);
                stats
            })
            .collect(),
    )
    .map_err(|e| e.to_string())
}

/// One weapon of the data, as the simulation has it (WP5.1): every number is already in cells,
/// fixed point and ticks in the converted definition, so this only renames.
pub fn weapon_stats_of(weapon: &SimWeaponDef) -> WeaponStats {
    WeaponStats {
        kind: weapon.kind,
        range: weapon.range,
        min_range: weapon.min_range,
        reload_ticks: weapon.reload_ticks,
        burst: weapon.burst,
        burst_delay_ticks: weapon.burst_delay_ticks,
        damage: weapon.damage,
        damage_type: weapon.damage_type,
        projectile: match weapon.projectile {
            Projectile::Instant => ProjectileKind::Instant,
            Projectile::Straight => ProjectileKind::Straight,
            Projectile::Arc => ProjectileKind::Arc,
            Projectile::Guided => ProjectileKind::Guided,
            Projectile::Falling => ProjectileKind::Falling,
        },
        projectile_speed_per_tick: weapon.projectile_speed_per_tick,
        flight_height: weapon.flight_height,
        guide_turn_per_tick: weapon.guide_turn_per_tick,
        splash_radius: weapon.splash_radius,
        splash_inner: weapon.splash_inner,
        friendly_fire: weapon.friendly_fire,
        mount: match weapon.mount {
            WeaponMount::Hull => Mount::Hull,
            WeaponMount::Turret => Mount::Turret,
        },
        fire_arc: weapon.fire_arc,
    }
}

/// The simulation's weapon table for `defs` (WP5.1), to hand to
/// [`World::with_weapons`](sf_sim::World::with_weapons) after the unit table: every weapon, and
/// for every role that has any, which it carries in slot order. Fails with the simulation's
/// reason if the table is refused (the definitions' own checks rule that out for any
/// definitions that loaded).
pub fn weapon_table(defs: &UnitDefs) -> Result<WeaponTable, String> {
    let weapons = defs.sim_weapons().iter().map(weapon_stats_of).collect();
    let loadouts = defs
        .sim_units()
        .iter()
        .filter(|role| !role.weapons.is_empty())
        .map(|role| Loadout {
            unit: Kind(role.kind),
            weapons: role.weapons.clone(),
        })
        .collect();
    let table = WeaponTable::new(weapons, loadouts).map_err(|e| e.to_string())?;
    match armor_table(defs)? {
        Some(armor) => table.with_armor(armor).map_err(|e| e.to_string()),
        None => Ok(table),
    }
}

/// The simulation's armor table for `defs` (WP5.3): the percentage of every damage type against every
/// armor type, and the armor type of every role. `None` when the definitions have no `armor_table`
/// (the frozen copies of the scenarios that predate it): a hit then does the weapon's damage.
/// [`weapon_table`] puts it into the weapon table. Fails with the simulation's reason if the table is
/// refused (the definitions' own checks rule that out for any definitions that loaded).
pub fn armor_table(defs: &UnitDefs) -> Result<Option<ArmorTable>, String> {
    let classes = defs.classes();
    if !classes.has_armor_table() {
        return Ok(None);
    }
    ArmorTable::new(
        classes.damage_types.iter().map(|d| d.kind).collect(),
        classes.armor_types.iter().map(|a| a.kind).collect(),
        classes.armor_percents.clone(),
        defs.sim_units()
            .iter()
            .map(|role| (Kind(role.kind), role.armor_type))
            .collect(),
    )
    .map(Some)
    .map_err(|e| e.to_string())
}

/// One cost of the data, as the simulation has it.
pub fn sim_cost(cost: TerrainCost) -> Cost {
    match cost {
        TerrainCost::Impassable => Cost::Impassable,
        TerrainCost::Speed(permille) => Cost::Speed(permille),
    }
}

/// One turning profile of the data, as the simulation has it (WP4.5).
pub fn sim_turning(def: &TurningDef) -> Turning {
    Turning {
        mode: match def.mode {
            TurnMode::Pivot => SimTurnMode::Pivot,
            TurnMode::Arc => SimTurnMode::Arc,
            TurnMode::Instant => SimTurnMode::Instant,
        },
        drive_tolerance: def.drive_tolerance,
        min_radius: def.min_radius.to_fx(),
        pivot_permille: def.pivot_permille,
    }
}

/// The simulation's movement table for `costs`, to hand to
/// [`World::with_movement`](sf_sim::World::with_movement): the terrain costs
/// and, since WP4.5, how each class turns. Fails with the simulation's reason
/// if the table is refused (the data's own checks rule that out for any costs
/// that were built).
pub fn movement_table(costs: &MovementCosts) -> Result<MovementTable, String> {
    MovementTable::new(
        costs
            .classes()
            .iter()
            .map(|class| ClassCosts {
                class: class.kind,
                costs: class
                    .costs()
                    .iter()
                    .map(|&(terrain, cost)| (TerrainId(terrain), sim_cost(cost)))
                    .collect(),
            })
            .collect(),
    )
    .and_then(|table| {
        table.with_turning(
            costs
                .classes()
                .iter()
                .map(|class| (class.kind, sim_turning(&class.turning)))
                .collect(),
        )
    })
    .map_err(|e| e.to_string())
}

/// The node budget of the path service per tick, from the settings of
/// `sim.ron`, to hand to [`World::with_path_budget`](sf_sim::World::with_path_budget)
/// (which refuses one below [`MIN_NODE_BUDGET`](sf_sim::MIN_NODE_BUDGET)).
pub fn path_budget(settings: &SimSettings) -> u32 {
    settings.path_node_budget
}

/// The flowfield threshold from the settings of `sim.ron`, to hand to
/// [`World::with_flowfield_threshold`](sf_sim::World::with_flowfield_threshold)
/// (which refuses one).
pub fn flowfield_threshold(settings: &SimSettings) -> u32 {
    settings.flowfield_threshold
}

/// The ore rules of the world (WP7.1) from the settings of `ore.ron`.
pub fn ore_rules(settings: &OreSettings) -> sf_sim::OreRules {
    sf_sim::OreRules {
        start: settings.start,
        max: settings.max,
        regrow_amount: settings.regrow_amount,
        regrow_period: settings.regrow_period,
    }
}

/// The harvest rules of the world (WP7.2) from the settings of `harvest.ron`.
pub fn harvest_rules(settings: &HarvestSettings) -> sf_sim::HarvestRules {
    sf_sim::HarvestRules {
        capacity: settings.capacity,
        mine_amount: settings.mine_amount,
        mine_period: settings.mine_period,
        unload_amount: settings.unload_amount,
        unload_period: settings.unload_period,
        search_radius: settings.search_radius,
        retry_period: settings.retry_period,
        call_range: settings.call_range,
        grant_timeout: settings.grant_timeout,
        call_timeout: settings.call_timeout,
        max_tries: settings.max_tries,
        park_distance: settings.park_distance,
        park_spread: settings.park_spread,
        park_near_tenths: settings.park_near_tenths,
        mine_start_tenths: settings.mine_start_tenths,
        mine_reach_tenths: settings.mine_reach_tenths,
        mine_lose_tenths: settings.mine_lose_tenths,
        dock_reach_tenths: settings.dock_reach_tenths,
        travel_cost: settings.travel_cost,
        queue_cost: settings.queue_cost,
        switch_margin: settings.switch_margin,
        recheck_period: settings.recheck_period,
        queue_gap: settings.queue_gap,
        queue_start: settings.queue_start,
        queue_step: settings.queue_step,
        queue_rows: settings.queue_rows,
    }
}

/// The storage capacities of the structures (WP7.3): every structure of `defs` with a `storage`
/// above zero, as `(kind, units of ore)`, ascending by kind. To hand to
/// [`World::with_storage`](sf_sim::World::with_storage) after the harvest rules.
pub fn storage_capacities(defs: &UnitDefs) -> Vec<(Kind, u32)> {
    defs.sim_buildings()
        .iter()
        .filter(|b| b.storage > 0)
        .map(|b| (Kind(b.kind), b.storage))
        .collect()
}

/// The money rules of the world (WP7.4) from the settings of `money.ron`. To hand to
/// [`World::with_money`](sf_sim::World::with_money) after the storage rules, with
/// [`starting_credits`].
pub fn money_rules(settings: &MoneySettings) -> sf_sim::MoneyRules {
    sf_sim::MoneyRules {
        credits_per_ore: settings.credits_per_ore,
    }
}

/// What each of `players` starts with (WP7.4): `starting_credits` of `money.ron` for every one.
pub fn starting_credits(
    settings: &MoneySettings,
    players: &[sf_sim::PlayerId],
) -> Vec<(sf_sim::PlayerId, u64)> {
    players
        .iter()
        .map(|&p| (p, settings.starting_credits))
        .collect()
}

/// The kinds that harvest (WP7.2): the roles of `defs` with the `harvests` flag, ascending by
/// kind. To hand to [`World::with_harvest`](sf_sim::World::with_harvest) with the rules.
pub fn harvester_kinds(defs: &UnitDefs) -> Vec<Kind> {
    defs.sim_units()
        .iter()
        .filter(|role| role.flags.harvests)
        .map(|role| Kind(role.kind))
        .collect()
}

/// The power rules of the world (WP6.4) from the settings of `power.ron`. To hand to
/// [`World::with_power`](sf_sim::World::with_power), after the unit and building tables and
/// before the match rules.
pub fn power_rules(settings: &PowerSettings) -> sf_sim::PowerRules {
    sf_sim::PowerRules {
        shortage_floor_permille: settings.shortage_floor_permille,
        defence_cutoff_permille: settings.defence_cutoff_permille,
    }
}

/// A sight in cells as the simulation keeps it, in thousandths of a cell (rounded; the decimal of
/// the definitions has three places, so this is exact for every shipped value).
pub fn sight_milli(sight: sf_math::Fx) -> u32 {
    let milli =
        (sight.raw() * 1000 + (1 << (sf_math::fx::FRAC_BITS - 1))) >> sf_math::fx::FRAC_BITS;
    milli.clamp(0, i64::from(sf_sim::MAX_SIGHT_MILLI)) as u32
}

/// The vision rules of the world (WP8.1): the `sight` of every role of `defs` and the sight of an
/// entity without a table entry and the targeting gate from `vision.ron` (sharing is not in the file:
/// no team exists yet). To hand to
/// [`World::with_vision`](sf_sim::World::with_vision), after the unit table. The sight lives here
/// and not in [`UnitStats`], so that the stats (written out by hand in many tests) stay as they are.
pub fn vision_rules(settings: &VisionSettings, defs: &UnitDefs) -> sf_sim::VisionRules {
    sf_sim::VisionRules::new(
        settings.legacy_sight_cells * 1000,
        defs.sim_units()
            .iter()
            .map(|role| (Kind(role.kind), sight_milli(role.sight)))
            .collect(),
    )
    .with_acquire_needs_sight(settings.acquire_needs_sight)
}

/// The repair and sale rules of the world (WP6.6) from the settings of `repair.ron`. To hand to
/// [`World::with_repair`](sf_sim::World::with_repair), after the unit and building tables.
pub fn repair_rules(settings: &RepairSettings) -> sf_sim::RepairRules {
    sf_sim::RepairRules {
        hp_per_tick: settings.hp_per_tick,
        full_cost_permille: settings.full_cost_permille,
        sell_ticks: settings.sell_ticks,
        refund_permille: settings.refund_permille,
    }
}

/// The production rules of the world (WP6.5) from the settings of `production.ron`. To hand to
/// [`World::with_production`](sf_sim::World::with_production) with [`production_table`].
pub fn production_rules(settings: &ProductionSettings) -> sf_sim::ProductionRules {
    sf_sim::ProductionRules {
        queue_limit: settings.queue_limit,
        exit_radius: settings.exit_radius,
        build_speed: build_speed(settings),
    }
}

/// The build speed of `production.ron` as the simulation has it: the one number that
/// [`production_rules`] hands to the world, that the plain sandbox applies to its building table
/// ([`building_table_at`]) and that the sidebar scales its build times by.
pub fn build_speed(settings: &ProductionSettings) -> sf_sim::BuildSpeed {
    sf_sim::BuildSpeed {
        num: settings.build_speed.num,
        den: settings.build_speed.den,
    }
}

/// What the factories can build (WP6.5): every role of `defs` with a price and a factory
/// function (`produced_by`, derived from its category), with its cost, build ticks, factions and
/// the structures it needs; and which structure comes with a free unit (the `comes_with` flag),
/// ascending. To hand to [`World::with_production`](sf_sim::World::with_production) after the
/// unit and building tables. Fails with the simulation's reason if the table is refused (the
/// definitions' own checks rule that out for any definitions that loaded).
pub fn production_table(defs: &UnitDefs) -> Result<sf_sim::ProductionTable, String> {
    let builds = defs
        .sim_units()
        .iter()
        .filter_map(|role| {
            let factory = role.produced_by?;
            let cost = role.cost?;
            Some(sf_sim::UnitBuild {
                kind: Kind(role.kind),
                factory: building_function(factory),
                cost,
                build_ticks: role.build_ticks,
                factions: role.factions,
                requires: role.requires.iter().map(|&k| Kind(k)).collect(),
            })
        })
        .collect();
    let comes_with = defs
        .sim_units()
        .iter()
        .filter_map(|role| Some((Kind(role.kind), Kind(role.flags.comes_with?))))
        .collect();
    sf_sim::ProductionTable::new(builds, comes_with).map_err(|e| e.to_string())
}

/// The collision settings from the settings of `sim.ron`, to hand to
/// [`World::with_collision`](sf_sim::World::with_collision) (which refuses a
/// combination that does not fit; `sf_data` has checked the same rules).
pub fn collision_config(settings: &SimSettings) -> sf_sim::CollisionConfig {
    sf_sim::CollisionConfig {
        enabled: settings.collision,
        wait_ticks: settings.wait_ticks,
        stuck_ticks: settings.stuck_ticks,
        stuck_attempts: settings.stuck_attempts,
    }
}

/// The replan settings from the settings of `sim.ron` (WP4.7), to hand to
/// [`World::with_replan`](sf_sim::World::with_replan) (which refuses a combination
/// that does not fit; `sf_data` has checked the same rules).
pub fn replan_config(settings: &SimSettings) -> sf_sim::ReplanConfig {
    sf_sim::ReplanConfig {
        cooldown: settings.replan_cooldown,
        max: settings.replan_max,
        retarget_cooldown: settings.retarget_cooldown,
    }
}

/// The formation settings from the settings of `sim.ron` (WP4.6), to hand to
/// [`World::with_formation`](sf_sim::World::with_formation) (which refuses a combination
/// that does not fit; `sf_data` has checked the same rules).
pub fn formation_config(settings: &SimSettings) -> sf_sim::FormationConfig {
    sf_sim::FormationConfig {
        enabled: settings.formation,
        min_units: settings.formation_min_units,
        max_units: settings.formation_max_units,
        spacing_permille: settings.formation_spacing_permille,
        spread_permille: settings.formation_spread_permille,
        pace_permille: settings.formation_pace_permille,
        catchup_permille: settings.formation_catchup_permille,
        reform_tenths: settings.formation_reform_tenths,
        patience_ticks: settings.formation_patience_ticks,
        ahead_tenths: settings.formation_ahead_tenths,
    }
}

/// The targeting settings from the settings of `sim.ron` (WP5.4), to hand to
/// [`World::with_targeting`](sf_sim::World::with_targeting) (which refuses numbers out of their
/// ranges; `sf_data` has checked the same rules).
pub fn targeting_config(settings: &SimSettings) -> sf_sim::TargetingConfig {
    sf_sim::TargetingConfig::from_cells(settings.scan_cooldown, settings.pursuit_cells)
        .with_pursuit_reset(settings.pursuit_reset_ticks)
}

/// The destruction settings from the settings of `sim.ron` (WP5.5), to hand to
/// [`World::with_destruction`](sf_sim::World::with_destruction) (which refuses numbers out of their
/// ranges; `sf_data` has checked the same rules).
pub fn destruction_config(settings: &SimSettings) -> sf_sim::DestructionConfig {
    sf_sim::DestructionConfig::from_tenths(
        settings.wreck_ticks,
        settings.rubble_ticks,
        settings.wreck_min_size_tenths,
    )
}

/// The simulation's table of terrain types: ids and flags, no names. The
/// `ground` flag (open ground for foot, wheeled and tracked units) is derived
/// from the movement costs; it is part of the terrain digest, see
/// [`TerrainFlags::ground`].
pub fn terrain_defs(types: &TerrainTypes, costs: &MovementCosts) -> Vec<TerrainDef> {
    types
        .iter()
        .map(|t| TerrainDef {
            id: TerrainId(t.id),
            flags: TerrainFlags {
                buildable: t.buildable,
                harvestable: t.harvestable,
                ground: costs.ground_passable(t.id),
            },
        })
        .collect()
}

// ---- the match (WP7.6) ------------------------------------------------------------------------

/// The players of a mission as the simulation's match rules (`sf_sim::outcome`): every player
/// listed takes part, with the default goals. [`mission_rules`] adds the goals of the file. The error is the
/// simulation's refusal in words.
pub fn match_rules(def: &MissionDef) -> Result<sf_sim::MatchRules, String> {
    // A neutral player takes no part in victory or defeat.
    let players: Vec<sf_sim::PlayerId> = def
        .players
        .iter()
        .filter(|p| !p.neutral)
        .map(|p| sf_sim::PlayerId(p.id))
        .collect();
    sf_sim::MatchRules::new(&players).map_err(|e| format!("match rules refused: {e:?}"))
}

// ---- the mission (WP10.1b, docs/rules/mission.md) ----------------------------------------------

/// The goals of a mission player as the simulation's goals: a role becomes its kind, a building
/// function the simulation's. The error is a role `defs` does not have (a checked mission has none).
pub fn mission_goals(
    goals: &sf_data::mission::Goals,
    defs: &UnitDefs,
) -> Result<sf_sim::Goals, String> {
    use sf_data::mission::Goal as G;
    let one = |g: &G| -> Result<sf_sim::Goal, String> {
        Ok(match g {
            G::NoStanding { function } => sf_sim::Goal::NoStanding(building_function(*function)),
            G::NoStandingRoles { roles } => sf_sim::Goal::NoStandingKinds(
                roles
                    .iter()
                    .map(|r| {
                        defs.unit(r)
                            .map(|u| Kind(u.kind))
                            .ok_or_else(|| format!("goal: no role \"{r}\""))
                    })
                    .collect::<Result<Vec<_>, String>>()?,
            ),
            G::NothingLeft => sf_sim::Goal::NothingLeft,
            G::LastInMatch => sf_sim::Goal::LastInMatch,
        })
    };
    let defeat = goals
        .defeat
        .iter()
        .map(one)
        .collect::<Result<Vec<_>, String>>()?;
    let victory = goals
        .victory
        .iter()
        .map(one)
        .collect::<Result<Vec<_>, String>>()?;
    sf_sim::Goals::new(&defeat, &victory).map_err(|e| format!("goals refused: {e:?}"))
}

/// The neutral players of a mission, for [`sf_sim::World::with_neutrals`]: what the game and the
/// headless runner tell the world before it starts.
pub fn neutral_players(def: &MissionDef) -> Vec<sf_sim::PlayerId> {
    def.players
        .iter()
        .filter(|p| p.neutral)
        .map(|p| sf_sim::PlayerId(p.id))
        .collect()
}

/// The ally alerts of a mission, for [`sf_sim::World::with_ally_alert`], as [`neutral_players`].
pub fn ally_alerts(def: &MissionDef) -> Vec<(sf_sim::PlayerId, u8)> {
    def.players
        .iter()
        .map(|p| (sf_sim::PlayerId(p.id), p.alert_allies))
        .collect()
}

/// The cover rules of a mission (WP12.9-7), for [`sf_sim::World::with_cover`]: the rectangles of the zones the
/// mission names as cover and the kinds of `defs` with the flag `stealth_in_cover`, ascending. `None` when the
/// mission names no cover or no kind has the flag: such a world is what it was, rules digest included.
///
/// A name that is not a zone of the mission is refused (a checked mission has none).
pub fn mission_cover(
    def: &MissionDef,
    defs: &UnitDefs,
) -> Result<Option<sf_sim::CoverRules>, String> {
    let mut zones = Vec::new();
    for name in &def.cover {
        let z = def
            .zones
            .iter()
            .find(|z| &z.name == name)
            .ok_or_else(|| format!("mission \"{}\": cover: no zone \"{name}\"", def.name))?;
        zones.push(sf_sim::triggers::Zone {
            min: sf_sim::Cell::new(z.min.0, z.min.1),
            max: sf_sim::Cell::new(z.max.0, z.max.1),
        });
    }
    let kinds: Vec<Kind> = defs
        .sim_units()
        .iter()
        .filter(|role| role.flags.stealth_in_cover)
        .map(|role| Kind(role.kind))
        .collect();
    Ok((!zones.is_empty() && !kinds.is_empty()).then_some(sf_sim::CoverRules { zones, kinds }))
}

/// The match rules of a mission: every player that is not neutral takes part, with its goals. What a mission has on top of
/// that (zones, variables, named objects, triggers, teams) is [`mission_triggers`].
pub fn mission_rules(
    def: &sf_data::mission::MissionDef,
    defs: &UnitDefs,
) -> Result<sf_sim::MatchRules, String> {
    let mut rules = match_rules(def)?;
    for p in def.players.iter().filter(|p| !p.neutral) {
        let goals = mission_goals(&p.goals, defs).map_err(|e| format!("player {}: {e}", p.id))?;
        rules = rules
            .with_goals(sf_sim::PlayerId(p.id), goals)
            .map_err(|e| format!("match rules refused: {e:?}"))?;
    }
    Ok(rules)
}

pub use sf_data::mission::DIFFICULTY_VARIABLE;

/// The level of a campaign mission. Its number is the start value of [`DIFFICULTY_VARIABLE`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    #[default]
    Normal,
    Hard,
}

impl Difficulty {
    pub fn value(self) -> i32 {
        match self {
            Difficulty::Easy => 0,
            Difficulty::Normal => 1,
            Difficulty::Hard => 2,
        }
    }

    pub fn next(self) -> Difficulty {
        match self {
            Difficulty::Easy => Difficulty::Normal,
            Difficulty::Normal => Difficulty::Hard,
            Difficulty::Hard => Difficulty::Easy,
        }
    }

    /// The name a game at this level carries where a match carries its AI level (the save's identity, a record's
    /// `ai_level`). `None` for Normal, so a game at Normal is written as before levels existed.
    pub fn tag(self) -> Option<&'static str> {
        match self {
            Difficulty::Easy => Some("difficulty_easy"),
            Difficulty::Normal => None,
            Difficulty::Hard => Some("difficulty_hard"),
        }
    }

    pub fn from_tag(tag: &str) -> Option<Difficulty> {
        [Difficulty::Easy, Difficulty::Hard]
            .into_iter()
            .find(|d| d.tag() == Some(tag))
    }
}

/// `def` at `level`: the start value of [`DIFFICULTY_VARIABLE`] and the credits of `level_credits`. A mission
/// without the variable plays the same at every level but for those credits.
pub fn with_difficulty(
    def: &sf_data::mission::MissionDef,
    level: Difficulty,
) -> sf_data::mission::MissionDef {
    let mut def = def.clone();
    for v in &mut def.variables {
        if v.name == DIFFICULTY_VARIABLE {
            v.start = level.value();
        }
    }
    for c in &def.level_credits {
        if i32::from(c.level) == level.value() {
            for p in def.players.iter_mut().filter(|p| p.id == c.player) {
                p.credits = c.credits;
            }
        }
    }
    def
}

/// The triggers of `def` as the level it is at leaves them. Nothing writes the level, so it is settled before the
/// world is made: a trigger whose level condition fails is left out, the conditions that hold are dropped, and so are
/// the variable and the teams nothing names any more. A mission at Normal is then the same world, checksum for
/// checksum, as the one without levels. A file whose variable is not last, or is written, is left as it is.
fn settled(
    def: &sf_data::mission::MissionDef,
) -> std::borrow::Cow<'_, sf_data::mission::MissionDef> {
    use sf_data::mission as m;
    use std::borrow::Cow;
    let Some(level) = def
        .variables
        .last()
        .filter(|v| v.name == DIFFICULTY_VARIABLE)
        .map(|v| v.start)
    else {
        return Cow::Borrowed(def);
    };
    let written = def.triggers.iter().flat_map(|t| &t.actions).any(|a| {
        matches!(a, m::Action::SetVariable { variable, .. } | m::Action::AddVariable { variable, .. }
            if variable == DIFFICULTY_VARIABLE)
    });
    if written {
        return Cow::Borrowed(def);
    }
    let holds = |c: &m::Condition| match c {
        m::Condition::VariableIs { variable, value } if variable == DIFFICULTY_VARIABLE => {
            Some(level == *value)
        }
        m::Condition::VariableAtLeast { variable, value } if variable == DIFFICULTY_VARIABLE => {
            Some(level >= *value)
        }
        m::Condition::VariableAtMost { variable, value } if variable == DIFFICULTY_VARIABLE => {
            Some(level <= *value)
        }
        _ => None,
    };
    let mut out = def.clone();
    out.variables.pop();
    out.triggers
        .retain(|t| t.conditions.iter().all(|c| holds(c) != Some(false)));
    for t in &mut out.triggers {
        t.conditions.retain(|c| holds(c).is_none());
    }
    let triggers = &out.triggers;
    out.teams.retain(|team| {
        let name = &team.name;
        triggers.iter().any(|t| {
            t.actions.iter().any(|a| {
                matches!(a, m::Action::SpawnTeam { team, .. } | m::Action::DisbandTeam { team }
                    if team == name)
            }) || t
                .events
                .iter()
                .any(|e| matches!(e, m::Event::TeamDestroyed { team } if team == name))
                || t.conditions
                    .iter()
                    .any(|c| matches!(c, m::Condition::TeamAlive { team } if team == name))
        })
    });
    Cow::Owned(out)
}

/// The names of the named objects of a mission, in the order [`mission_triggers`] numbers them: player
/// after player, object after object, as in the file. The index of a name here is the object index of
/// the trigger rules.
pub fn mission_object_names(def: &sf_data::mission::MissionDef) -> Vec<String> {
    def.players
        .iter()
        .flat_map(|p| p.objects.iter())
        .filter_map(|o| o.name.clone())
        .collect()
}

/// The trigger rules of a mission (WP10.2e, `docs/rules/triggers.md`): zones, variables, named objects,
/// teams (WP12.8-4) and triggers as the simulation's [`sf_sim::triggers::TriggerRules`], to be given to the world after
/// its match rules ([`sf_sim::World::with_triggers`]). Names become indices in file order, a role becomes
/// its kind, a named object records whether it is a structure as [`match_commands`] decides it.
///
/// `Ok(None)` for a mission without zones, variables, triggers, teams and named objects: such a world has no
/// trigger section and every pin stays as it was.
///
/// `Message` texts become indices as [`mission_messages`] numbers them; `ForceTrigger` names a trigger
/// by its index in the file (WP10.3a).
///
/// **Refused**, naming the trigger or the team, the part and the name: a player the mission does not list
/// (the owner of a team too), a role, zone, variable, object, team or trigger the mission does not have, a
/// team member that is not infantry or a vehicle (a checked mission has none of these), and rules the
/// simulation refuses.
pub fn mission_triggers(
    def: &sf_data::mission::MissionDef,
    defs: &UnitDefs,
) -> Result<Option<sf_sim::triggers::TriggerRules>, String> {
    use sf_data::mission as m;
    use sf_sim::triggers as t;

    let def = &*settled(def);
    let object_names = mission_object_names(def);
    if def.zones.is_empty()
        && def.variables.is_empty()
        && def.triggers.is_empty()
        && def.teams.is_empty()
        && object_names.is_empty()
    {
        return Ok(None);
    }

    let player = |id: u8, at: &str| -> Result<sf_sim::PlayerId, String> {
        if def.players.iter().any(|p| p.id == id) {
            Ok(sf_sim::PlayerId(id))
        } else {
            Err(format!("{at}: player {id} is not in the mission"))
        }
    };
    let kind_of = |role: &str, at: &str| -> Result<Kind, String> {
        defs.unit(role)
            .map(|u| Kind(u.kind))
            .ok_or_else(|| format!("{at}: no role \"{role}\""))
    };

    let zone = |name: &str, at: &str| {
        index_of(def.zones.iter().map(|z| z.name.as_str()), "zone", name, at)
    };
    let variable = |name: &str, at: &str| {
        index_of(
            def.variables.iter().map(|v| v.name.as_str()),
            "variable",
            name,
            at,
        )
    };
    let team = |name: &str, at: &str| {
        index_of(def.teams.iter().map(|t| t.name.as_str()), "team", name, at)
    };

    let zones: Vec<t::Zone> = def
        .zones
        .iter()
        .map(|z| t::Zone {
            min: sf_sim::Cell::new(z.min.0, z.min.1),
            max: sf_sim::Cell::new(z.max.0, z.max.1),
        })
        .collect();
    let mut objects = Vec::new();
    for p in &def.players {
        for o in &p.objects {
            if o.name.is_none() {
                continue;
            }
            let at = format!("player {} object ({})", p.id, o.role);
            let role = defs
                .unit(&o.role)
                .ok_or_else(|| format!("{at}: no role \"{}\"", o.role))?;
            objects.push(t::NamedObject {
                owner: sf_sim::PlayerId(p.id),
                kind: Kind(role.kind),
                cell: sf_sim::Cell::new(o.cell.0, o.cell.1),
                is_structure: role.category == sf_data::units::Category::Structure,
            });
        }
    }
    let variables: Vec<i32> = def.variables.iter().map(|v| v.start).collect();

    let mut teams = Vec::new();
    for (i, tm) in def.teams.iter().enumerate() {
        let here = format!("teams[{i}] \"{}\"", tm.name);
        let owner = player(tm.owner, &format!("{here} owner"))?;
        let mut members = Vec::new();
        for (k, (role, count)) in tm.members.iter().enumerate() {
            let at = format!("{here} members[{k}]");
            let kind = kind_of(role, &at)?;
            if !defs.unit(role).is_some_and(|u| {
                matches!(
                    u.category,
                    sf_data::units::Category::Infantry | sf_data::units::Category::Vehicle
                )
            }) {
                return Err(format!(
                    "{at}: role \"{role}\" is not infantry or a vehicle"
                ));
            }
            members.push((kind, *count));
        }
        let mut orders = Vec::new();
        for (k, o) in tm.orders.iter().enumerate() {
            let at = format!("{here} orders[{k}]");
            orders.push(match o {
                m::TeamOrder::MoveTo { zone: z } => t::TeamOrder::MoveTo(zone(z, &at)?),
                m::TeamOrder::AttackMove { zone: z } => t::TeamOrder::AttackMove(zone(z, &at)?),
                m::TeamOrder::Guard { ticks } => t::TeamOrder::Guard(*ticks),
                m::TeamOrder::Wait { ticks } => t::TeamOrder::Wait(*ticks),
                m::TeamOrder::Loop { to } => t::TeamOrder::Loop(
                    u16::try_from(*to).map_err(|_| format!("{at}: no step {to} to go back to"))?,
                ),
                m::TeamOrder::SetVariable { variable: v, value } => t::TeamOrder::SetVariable {
                    variable: variable(v, &at)?,
                    value: *value,
                },
            });
        }
        teams.push(t::Team {
            owner,
            members,
            orders,
        });
    }

    let mut triggers = Vec::new();
    // The index of the next `Message` text, as `mission_messages` numbers them.
    let mut messages = 0usize;
    for (i, tr) in def.triggers.iter().enumerate() {
        let here = format!("triggers[{i}] \"{}\"", tr.name);
        let object = |name: &str, at: &str| {
            index_of(
                object_names.iter().map(String::as_str),
                "named object",
                name,
                at,
            )
        };
        let mut events = Vec::new();
        for (k, e) in tr.events.iter().enumerate() {
            let at = format!("{here} events[{k}]");
            events.push(match e {
                m::Event::Always => t::Event::Always,
                m::Event::Time { ticks } => t::Event::Time(*ticks),
                m::Event::MoneyAtLeast { player: p, credits } => t::Event::MoneyAtLeast {
                    player: player(*p, &at)?,
                    credits: *credits,
                },
                m::Event::PowerShortage { player: p } => t::Event::PowerShortage(player(*p, &at)?),
                m::Event::EnterZone { zone: z, player: p } => t::Event::EnterZone {
                    zone: zone(z, &at)?,
                    player: player(*p, &at)?,
                },
                m::Event::Destroyed { object: o } => t::Event::Destroyed(object(o, &at)?),
                m::Event::TeamDestroyed { team: g } => t::Event::TeamDestroyed(team(g, &at)?),
                m::Event::Detected {
                    player: p,
                    by,
                    seen_for,
                    pause,
                } => t::Event::Detected {
                    player: player(*p, &at)?,
                    by: player(*by, &at)?,
                    seen_for: *seen_for,
                    pause: *pause,
                },
                m::Event::AllDestroyed { player: p } => t::Event::AllDestroyed(player(*p, &at)?),
                m::Event::Built { player: p, role } => t::Event::Built {
                    player: player(*p, &at)?,
                    kind: kind_of(role, &at)?,
                },
            });
        }
        let mut conditions = Vec::new();
        for (k, c) in tr.conditions.iter().enumerate() {
            let at = format!("{here} conditions[{k}]");
            conditions.push(match c {
                m::Condition::VariableIs { variable: v, value } => t::Condition::VariableIs {
                    variable: variable(v, &at)?,
                    value: *value,
                },
                m::Condition::VariableAtLeast { variable: v, value } => {
                    t::Condition::VariableAtLeast {
                        variable: variable(v, &at)?,
                        value: *value,
                    }
                }
                m::Condition::VariableAtMost { variable: v, value } => {
                    t::Condition::VariableAtMost {
                        variable: variable(v, &at)?,
                        value: *value,
                    }
                }
                m::Condition::MoneyAtLeast { player: p, credits } => t::Condition::MoneyAtLeast {
                    player: player(*p, &at)?,
                    credits: *credits,
                },
                m::Condition::ObjectStanding { object: o } => {
                    t::Condition::ObjectStanding(object(o, &at)?)
                }
                m::Condition::TeamAlive { team: g } => t::Condition::TeamAlive(team(g, &at)?),
            });
        }
        let mut actions = Vec::new();
        for (k, a) in tr.actions.iter().enumerate() {
            let at = format!("{here} actions[{k}]");
            actions.push(match a {
                m::Action::Win { player: p } => t::Action::Win(player(*p, &at)?),
                m::Action::Lose { player: p } => t::Action::Lose(player(*p, &at)?),
                m::Action::SetVariable { variable: v, value } => t::Action::SetVariable {
                    variable: variable(v, &at)?,
                    value: *value,
                },
                m::Action::AddVariable {
                    variable: v,
                    amount,
                } => t::Action::AddVariable {
                    variable: variable(v, &at)?,
                    amount: *amount,
                },
                m::Action::Message { .. } => {
                    let text = u16::try_from(messages)
                        .map_err(|_| format!("{at}: more than 65536 messages"))?;
                    messages += 1;
                    t::Action::Message(text)
                }
                m::Action::SpawnTeam { team: g, zone: z } => t::Action::SpawnTeam {
                    team: team(g, &at)?,
                    zone: zone(z, &at)?,
                },
                m::Action::DisbandTeam { team: g } => t::Action::DisbandTeam(team(g, &at)?),
                m::Action::RevealZone { zone: z, player: p } => t::Action::RevealZone {
                    zone: zone(z, &at)?,
                    player: player(*p, &at)?,
                },
                m::Action::CameraTo { zone: z, player: p } => t::Action::CameraTo {
                    zone: zone(z, &at)?,
                    player: player(*p, &at)?,
                },
                m::Action::Destroy { object: o } => t::Action::Destroy(object(o, &at)?),
                m::Action::ForceTrigger { trigger: name } => t::Action::ForceTrigger(index_of(
                    def.triggers.iter().map(|t| t.name.as_str()),
                    "trigger",
                    name,
                    &at,
                )?),
            });
        }
        triggers.push(t::Trigger {
            lifetime: match tr.lifetime {
                m::Lifetime::Once => t::Lifetime::Once,
                m::Lifetime::Persistent => t::Lifetime::Persistent,
            },
            events,
            conditions,
            actions,
        });
    }
    t::TriggerRules::with_teams(zones, objects, variables, triggers, teams)
        .map(Some)
        .map_err(|e| format!("mission \"{}\": trigger rules refused: {e:?}", def.name))
}

/// The index of `name` in `names`, or the refusal.
fn index_of<'a>(
    mut names: impl Iterator<Item = &'a str>,
    what: &str,
    name: &str,
    at: &str,
) -> Result<u16, String> {
    names
        .position(|n| n == name)
        .and_then(|i| u16::try_from(i).ok())
        .ok_or_else(|| format!("{at}: no {what} \"{name}\""))
}

/// The check every path that builds a world with the trigger rules of a mission makes **after its first
/// step** (WP10.1c): the first step has bound the named objects of the mission to the entities the start
/// commands made, and one that is still unbound ([`sf_sim::World::unbound_objects`]) would count as
/// destroyed from the first tick on. A mission whose named object the start commands did not make is
/// refused: the game, `Scenario` runs, replays, `game` scenarios and the tournament all call this, with the
/// names of the mission ([`mission_object_names`]). `Ok` when nothing is unbound (also in a world without
/// trigger rules).
pub fn refuse_unbound_objects(world: &sf_sim::World, names: &[String]) -> Result<(), String> {
    let unbound = world.unbound_objects();
    if unbound.is_empty() {
        return Ok(());
    }
    let list: Vec<String> = unbound
        .iter()
        .map(|&i| {
            names
                .get(i)
                .map_or_else(|| format!("#{i}"), |n| format!("\"{n}\""))
        })
        .collect();
    Err(format!(
        "named object(s) {} of the mission were not made by the start commands, so a trigger \
         would see them as destroyed from the first tick",
        list.join(", ")
    ))
}

/// The texts of a mission's `Message` actions (WP10.3a), in the order [`mission_triggers`] numbers
/// them: trigger after trigger, action after action, as in the file, one entry per action (the same
/// text twice is two entries). The index of a text here is the `text` of
/// [`sf_sim::triggers::Action::Message`] and of [`sf_sim::triggers::TriggerNote::Message`]. The texts
/// are not in the simulation: only the index is hashed.
pub fn mission_messages(def: &sf_data::mission::MissionDef) -> Vec<String> {
    let settled = settled(def);
    let def = &*settled;
    def.triggers
        .iter()
        .flat_map(|t| t.actions.iter())
        .filter_map(|a| match a {
            sf_data::mission::Action::Message { text } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// The faction bit of every player of a match file (`World::with_player_factions`), in the order of
/// the file.
pub fn match_factions(def: &MissionDef) -> Vec<(sf_sim::PlayerId, u8)> {
    def.players
        .iter()
        .map(|p| (sf_sim::PlayerId(p.id), p.faction.bit()))
        .collect()
}

/// The credits every player of a match file starts with (`World::with_money`), in the order of the
/// file. A player who starts with nothing is listed with zero.
pub fn match_credits(def: &MissionDef) -> Vec<(sf_sim::PlayerId, u64)> {
    def.players
        .iter()
        .map(|p| (sf_sim::PlayerId(p.id), p.credits))
        .collect()
}

/// The income bonus of every computer player of a match file (`World::with_income_bonus`, WP9.4b-2): the
/// permille `bonus` lists for the profile the player's controller names, in the order of the file. A player
/// without a computer controller, or whose profile is not listed or has 0, is left out, so a match with no bonus
/// gives an empty list and the world hashes as before. Both hosts (`sf_game` and `sf_headless`) call this with the
/// match as it will be played (the level's profile already put on the seats).
pub fn income_bonus(def: &MissionDef, bonus: &AiBonus) -> Vec<(sf_sim::PlayerId, u32)> {
    def.players
        .iter()
        .filter_map(|p| match &p.controller {
            sf_data::mission::Controller::Ai { profile } => {
                let permille = bonus.permille_of(profile);
                (permille > 0).then_some((sf_sim::PlayerId(p.id), permille))
            }
            _ => None,
        })
        .collect()
}

/// The commands that put the starting objects of a match file in the world, for tick 0: a
/// `PlaceStructure` for every structure (its footprint anchored on the cell) and a `SpawnUnit` for every
/// unit (in the middle of the cell), player after player, object after object, in the order of the file.
/// Each is sent by the player who owns the object. The roles are looked up in `defs`; the file is
/// checked against them first ([`MissionDef::check`]), so an error here is a role that is not there.
pub fn match_commands(
    def: &MissionDef,
    defs: &UnitDefs,
) -> Result<Vec<(sf_sim::PlayerId, sf_sim::Command)>, String> {
    let mut out = Vec::new();
    for p in &def.players {
        let owner = sf_sim::PlayerId(p.id);
        for o in &p.objects {
            let role = defs
                .unit(&o.role)
                .ok_or_else(|| format!("player {}: no role \"{}\"", p.id, o.role))?;
            let kind = Kind(role.kind);
            let command = if role.category == sf_data::units::Category::Structure {
                sf_sim::Command::PlaceStructure {
                    kind,
                    cell: sf_sim::Cell::new(o.cell.0, o.cell.1),
                    owner,
                }
            } else {
                sf_sim::Command::SpawnUnit {
                    kind,
                    pos: sf_math::Vec2::new(
                        sf_math::Fx::from_int(o.cell.0 as i32) + sf_math::Fx::HALF,
                        sf_math::Fx::from_int(o.cell.1 as i32) + sf_math::Fx::HALF,
                    ),
                    owner,
                }
            };
            out.push((owner, command));
        }
    }
    Ok(out)
}

/// The props of a mission as the simulation's rules (WP11.14b, `docs/rules/props.md`): every kind of
/// `defs` with its hit points (zero for an indestructible one), footprint, blocking, damage percentages by
/// damage-type number and what it leaves; the infantry classes by movement-class number; every prop of
/// `file` in file order. Checks `defs` against the class tables of `units` and `file` against `defs` and the
/// map size first. Give the result to [`sf_sim::World::with_props`].
///
/// # Errors
///
/// A name the class tables or the definitions lack, a prop off the map or on another, or a refusal of the
/// simulation's own checks; the text names the field.
pub fn prop_rules(
    defs: &sf_data::props::PropDefs,
    file: &sf_data::props::PropsFile,
    units: &UnitDefs,
    map_cells: (u32, u32),
) -> Result<sf_sim::props::PropRules, String> {
    use sf_data::props::{Blocks, Durability, Leaves};
    use sf_sim::props as p;
    let classes = units.classes();
    defs.check(classes).map_err(|e| e.to_string())?;
    file.check(defs, map_cells).map_err(|e| e.to_string())?;
    let mut kinds = Vec::with_capacity(defs.props.len());
    for d in &defs.props {
        let mut damage_percent = Vec::with_capacity(d.damage_percent.len());
        for (name, percent) in &d.damage_percent {
            let kind = classes
                .damage_kind(name)
                .ok_or_else(|| format!("prop \"{}\": \"{name}\" is not a damage type", d.id))?;
            damage_percent.push((kind, *percent));
        }
        let mut crushable_by = Vec::with_capacity(d.crushable_by.len());
        for name in &d.crushable_by {
            crushable_by.push(
                classes.movement_kind(name).ok_or_else(|| {
                    format!("prop \"{}\": \"{name}\" is not a movement class", d.id)
                })?,
            );
        }
        let crushable = !crushable_by.is_empty();
        kinds.push(p::PropKind {
            crushable_by,
            crush_speed_permille: if crushable {
                d.crush_speed()
            } else {
                p::FULL_PERMILLE
            },
            crush_damage: if crushable {
                d.crush_damage_per_tick()
            } else {
                0
            },
            kind: d.kind,
            hp: match d.durability {
                Durability::Indestructible => 0,
                Durability::Hp(hp) => hp,
            },
            footprint: d.footprint,
            blocks: match d.blocks {
                Blocks::None => p::PropBlocks::None,
                Blocks::Vehicles => p::PropBlocks::Vehicles,
                Blocks::All => p::PropBlocks::All,
            },
            damage_percent,
            leaves: match d.leaves {
                Leaves::Nothing => p::PropLeaves::Nothing,
                Leaves::Stump => p::PropLeaves::Stump,
                Leaves::Broken => p::PropLeaves::Broken,
                Leaves::Rubble => p::PropLeaves::Rubble,
            },
        });
    }
    let mut infantry = Vec::with_capacity(defs.infantry_classes.len());
    for name in &defs.infantry_classes {
        infantry.push(
            classes
                .movement_kind(name)
                .ok_or_else(|| format!("infantry_classes: \"{name}\" is not a movement class"))?,
        );
    }
    let mut placed = Vec::with_capacity(file.props.len());
    for (i, pp) in file.props.iter().enumerate() {
        let def = defs
            .get(&pp.def)
            .ok_or_else(|| format!("props[{i}]: def \"{}\" is not a prop kind", pp.def))?;
        placed.push(p::PropPlacement {
            kind: def.kind,
            cell: sf_sim::Cell::new(pp.cell.0, pp.cell.1),
            facing: sf_math::Facing::new(pp.facing),
        });
    }
    p::PropRules::new(kinds, infantry, placed).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_sim::{UnitClass, World, WorldConfig};

    #[test]
    fn every_role_arrives_with_its_numbers() {
        let defs = UnitDefs::embedded();
        let table = unit_table(&defs).unwrap();
        assert_eq!(table.len(), defs.units().len());
        for role in defs.sim_units() {
            let stats = table
                .get(Kind(role.kind))
                .expect("every role is in the table");
            assert_eq!(stats.hp, role.hp, "kind {}", role.kind);
            assert_eq!(stats.movement_class, role.movement_class);
            assert_eq!(stats.speed_per_tick, role.speed_per_tick);
            assert_eq!(stats.turn_per_tick, role.turn_per_tick);
            assert_eq!(stats.turret_per_tick, role.turret_per_tick);
            assert_eq!(stats.size, role.size);
            assert_eq!(stats.footprint.map(|f| (f.width, f.height)), role.footprint);
        }
    }

    #[test]
    fn the_reach_is_the_first_weapons_range() {
        let defs = UnitDefs::embedded();
        let table = unit_table(&defs).unwrap();
        let reach = |id: &str| {
            table
                .get(Kind(defs.kind_of(id).unwrap()))
                .unwrap()
                .weapon_range
        };
        // The rifleman's rifle and the siege artillery's howitzer.
        let weapon = |id: &str| {
            defs.sim_weapon(defs.weapon(id).unwrap().kind)
                .unwrap()
                .range
        };
        assert_eq!(reach("rifleman"), weapon("rifle"));
        assert_eq!(reach("siege_artillery"), weapon("howitzer"));
        assert!(reach("rifleman") > reach("harvester"));
        // No weapon, no reach.
        assert_eq!(reach("harvester"), Default::default());
        assert_eq!(reach("refinery"), Default::default());
        for role in defs.sim_units() {
            let first = role
                .weapons
                .first()
                .map(|&k| defs.sim_weapon(k).unwrap().range)
                .unwrap_or_default();
            assert_eq!(table.get(Kind(role.kind)).unwrap().weapon_range, first);
        }
    }

    #[test]
    fn structures_units_and_objects_keep_their_class() {
        let defs = UnitDefs::embedded();
        let table = unit_table(&defs).unwrap();
        let class = |id: &str| table.get(Kind(defs.kind_of(id).unwrap())).unwrap().class();
        assert_eq!(class("rifleman"), UnitClass::Mobile);
        assert_eq!(class("gunboat"), UnitClass::Mobile);
        assert_eq!(class("refinery"), UnitClass::Structure);
        assert_eq!(class("evidence_crate"), UnitClass::Object);
        assert_eq!(class("ore_field"), UnitClass::Object);
    }

    #[test]
    fn every_class_arrives_with_its_costs() {
        let defs = UnitDefs::embedded();
        let types = TerrainTypes::embedded();
        let costs = MovementCosts::from_defs(&defs, &types).unwrap();
        let table = movement_table(&costs).unwrap();
        assert_eq!(table.len(), defs.classes().movement_classes.len());
        for class in &defs.classes().movement_classes {
            for t in types.iter() {
                let want = sim_cost(class.cost_on(&t.name).unwrap());
                assert_eq!(
                    table.get(class.kind, TerrainId(t.id)),
                    Some(Some(want)),
                    "{} on {}",
                    class.name,
                    t.name
                );
            }
        }
        // Built from the same data, in any order, it is the same table.
        assert_eq!(table, movement_table(&MovementCosts::embedded()).unwrap());
    }

    #[test]
    fn every_class_arrives_with_the_way_it_turns() {
        let defs = UnitDefs::embedded();
        let costs = MovementCosts::from_defs(&defs, &TerrainTypes::embedded()).unwrap();
        let table = movement_table(&costs).unwrap();
        let by_name = |name: &str| table.turning(defs.classes().movement_kind(name).unwrap());
        // Infantry turn at once, tanks pivot, wheeled vehicles must move to turn.
        assert_eq!(by_name("foot").mode, SimTurnMode::Instant);
        assert_eq!(by_name("tracked").mode, SimTurnMode::Pivot);
        let wheeled = by_name("wheeled");
        assert_eq!(wheeled.mode, SimTurnMode::Arc);
        // The radius is the data's, in cells, as fixed point.
        let data = defs.classes().movement_class(1).unwrap().turning;
        assert_eq!(wheeled.min_radius, data.min_radius.to_fx());
        assert_eq!(wheeled.pivot_permille, data.pivot_permille);
        assert_eq!(wheeled.drive_tolerance, data.drive_tolerance);
        // Every class of the data has its profile, and it is a valid one.
        for class in &defs.classes().movement_classes {
            assert_eq!(table.turning(class.kind), sim_turning(&class.turning));
            assert_eq!(table.turning(class.kind).check(), Ok(()));
        }
    }

    #[test]
    fn every_unit_has_a_class_the_table_knows_and_the_unit_table_carries_it() {
        let defs = UnitDefs::embedded();
        let units = unit_table(&defs).unwrap();
        let movement = movement_table(&MovementCosts::embedded()).unwrap();
        let mut mobile = 0;
        for role in defs.units() {
            let stats = units.get(Kind(role.kind)).unwrap();
            // The class of the stats is the class the definition names.
            let named = role
                .movement
                .as_deref()
                .map(|name| defs.classes().movement_kind(name).unwrap());
            assert_eq!(stats.movement_class, named, "{}", role.id);
            if let Some(class) = stats.movement_class {
                mobile += 1;
                assert!(movement.has_class(class), "{}: class {class}", role.id);
            }
        }
        assert!(mobile > 10);
    }

    #[test]
    fn the_terrain_flags_come_from_the_types_and_the_ground_flag_from_the_costs() {
        let types = TerrainTypes::embedded();
        let costs = MovementCosts::embedded();
        let defs = terrain_defs(&types, &costs);
        assert_eq!(defs.len(), types.len());
        let flags = |name: &str| {
            let id = types.id_of(name).unwrap();
            defs.iter().find(|d| d.id.0 == id).unwrap().flags
        };
        for name in ["grass", "road", "ore", "bridge"] {
            assert!(flags(name).ground, "{name}");
        }
        for name in ["water", "rock"] {
            assert!(!flags(name).ground, "{name}");
        }
        assert!(flags("grass").buildable && !flags("road").buildable);
        assert!(flags("ore").harvestable && !flags("grass").harvestable);
    }

    #[test]
    fn the_shipped_path_budget_is_one_a_world_takes_and_the_simulations_default() {
        let budget = path_budget(&SimSettings::embedded());
        assert_eq!(budget, sf_sim::DEFAULT_NODE_BUDGET);
        assert!(budget >= sf_sim::MIN_NODE_BUDGET);
        assert!(
            World::new(WorldConfig::new(1))
                .unwrap()
                .with_path_budget(budget)
                .is_ok()
        );
        // And a budget the world refuses comes back as its error, not a panic here.
        let too_small = SimSettings {
            path_node_budget: sf_sim::MIN_NODE_BUDGET - 1,
            ..SimSettings::embedded()
        };
        assert!(
            World::new(WorldConfig::new(1))
                .unwrap()
                .with_path_budget(path_budget(&too_small))
                .is_err()
        );
    }

    #[test]
    fn the_shipped_flowfield_threshold_is_one_a_world_takes_and_the_simulations_default() {
        let threshold = flowfield_threshold(&SimSettings::embedded());
        assert_eq!(threshold, sf_sim::DEFAULT_FLOWFIELD_THRESHOLD);
        let world = World::new(WorldConfig::new(1))
            .unwrap()
            .with_flowfield_threshold(threshold)
            .unwrap();
        assert_eq!(world.flowfield_threshold(), threshold);
        // One is no group; the world says so instead of the bridge deciding.
        assert!(
            World::new(WorldConfig::new(1))
                .unwrap()
                .with_flowfield_threshold(1)
                .is_err()
        );
    }

    #[test]
    fn the_shipped_collision_settings_are_the_simulations_defaults_and_a_world_takes_them() {
        let config = collision_config(&SimSettings::embedded());
        assert_eq!(config, sf_sim::CollisionConfig::DEFAULT);
        let world = World::new(WorldConfig::new(1))
            .unwrap()
            .with_collision(config)
            .unwrap();
        assert_eq!(world.collision_config(), config);
        // A combination that does not fit comes back as the world's error.
        let bad = sf_sim::CollisionConfig {
            wait_ticks: 0,
            ..config
        };
        assert!(
            World::new(WorldConfig::new(1))
                .unwrap()
                .with_collision(bad)
                .is_err()
        );
    }

    #[test]
    fn the_shipped_replan_settings_are_the_simulations_defaults_and_a_world_takes_them() {
        let config = replan_config(&SimSettings::embedded());
        assert_eq!(config, sf_sim::ReplanConfig::DEFAULT);
        let world = World::new(WorldConfig::new(1))
            .unwrap()
            .with_replan(config)
            .unwrap();
        assert_eq!(world.replan_config(), config);
        let bad = sf_sim::ReplanConfig { max: 0, ..config };
        assert!(
            World::new(WorldConfig::new(1))
                .unwrap()
                .with_replan(bad)
                .is_err()
        );
    }

    #[test]
    fn the_shipped_targeting_settings_are_the_simulations_defaults_and_a_world_takes_them() {
        let config = targeting_config(&SimSettings::embedded());
        assert_eq!(config, sf_sim::TargetingConfig::DEFAULT);
        let world = World::new(WorldConfig::new(1))
            .unwrap()
            .with_targeting(config)
            .unwrap();
        assert_eq!(world.targeting_config(), Some(config));
        // A world that is given none does not choose targets.
        let plain = World::new(WorldConfig::new(1)).unwrap();
        assert_eq!(plain.targeting_config(), None);
        // Numbers out of their ranges come back as the world's error.
        let bad = sf_sim::TargetingConfig {
            scan_cooldown: 0,
            ..config
        };
        assert!(
            World::new(WorldConfig::new(1))
                .unwrap()
                .with_targeting(bad)
                .is_err()
        );
        // The settings of the file arrive one by one.
        let settings = SimSettings {
            scan_cooldown: 25,
            pursuit_cells: 9,
            pursuit_reset_ticks: 40,
            ..SimSettings::embedded()
        };
        let changed = targeting_config(&settings);
        assert_eq!(
            changed,
            sf_sim::TargetingConfig::from_cells(25, 9).with_pursuit_reset(40)
        );
        assert_eq!(changed.scan_cooldown, 25);
    }

    #[test]
    fn the_shipped_destruction_settings_are_the_simulations_defaults_and_a_world_takes_them() {
        let config = destruction_config(&SimSettings::embedded());
        assert_eq!(config, sf_sim::DestructionConfig::DEFAULT);
        let world = World::new(WorldConfig::new(1))
            .unwrap()
            .with_destruction(config)
            .unwrap();
        assert_eq!(world.destruction_config(), Some(config));
        // A world that is given none destroys nothing.
        assert_eq!(
            World::new(WorldConfig::new(1))
                .unwrap()
                .destruction_config(),
            None
        );
        // The settings of the file arrive one by one.
        let settings = SimSettings {
            wreck_ticks: 30,
            rubble_ticks: 40,
            wreck_min_size_tenths: 5,
            ..SimSettings::embedded()
        };
        assert_eq!(
            destruction_config(&settings),
            sf_sim::DestructionConfig::from_tenths(30, 40, 5)
        );
    }

    #[test]
    fn the_shipped_formation_settings_are_the_simulations_defaults_and_a_world_takes_them() {
        let config = formation_config(&SimSettings::embedded());
        assert_eq!(config, sf_sim::FormationConfig::DEFAULT);
        let world = World::new(WorldConfig::new(1))
            .unwrap()
            .with_formation(config)
            .unwrap();
        assert_eq!(world.formation_config(), config);
        // A combination that does not fit comes back as the world's error.
        let bad = sf_sim::FormationConfig {
            pace_permille: 1200,
            ..config
        };
        assert!(
            World::new(WorldConfig::new(1))
                .unwrap()
                .with_formation(bad)
                .is_err()
        );
        // The settings of the file arrive one by one.
        let settings = SimSettings {
            formation: false,
            formation_max_units: 20,
            formation_reform_tenths: 45,
            ..SimSettings::embedded()
        };
        let changed = formation_config(&settings);
        assert!(!changed.enabled);
        assert_eq!((changed.max_units, changed.reform_tenths), (20, 45));
    }

    #[test]
    fn every_weapon_arrives_with_its_numbers() {
        let defs = UnitDefs::embedded();
        let table = weapon_table(&defs).unwrap();
        assert_eq!(table.weapons().len(), defs.weapons().len());
        for weapon in defs.sim_weapons() {
            let stats = table
                .weapon(weapon.kind)
                .expect("every weapon is in the table");
            assert_eq!(stats.range, weapon.range, "weapon {}", weapon.kind);
            assert_eq!(stats.min_range, weapon.min_range);
            assert_eq!(stats.reload_ticks, weapon.reload_ticks);
            assert_eq!(
                (stats.burst, stats.burst_delay_ticks),
                (weapon.burst, weapon.burst_delay_ticks)
            );
            assert_eq!(stats.damage, weapon.damage);
            assert_eq!(stats.damage_type, weapon.damage_type);
            assert_eq!(
                stats.projectile_speed_per_tick,
                weapon.projectile_speed_per_tick
            );
            assert_eq!(stats.flight_height, weapon.flight_height);
            assert_eq!(stats.guide_turn_per_tick, weapon.guide_turn_per_tick);
            assert_eq!(stats.splash_radius, weapon.splash_radius);
            assert_eq!(stats.splash_inner, weapon.splash_inner);
            assert_eq!(stats.friendly_fire, weapon.friendly_fire);
            assert_eq!(stats.fire_arc, weapon.fire_arc);
            assert_eq!(weapon_stats_of(weapon), *stats);
        }
        // The kinds of projectile and of mount keep their meaning.
        let kind = |id: &str| table.weapon(defs.weapon(id).unwrap().kind).unwrap();
        assert_eq!(kind("rifle").projectile, ProjectileKind::Instant);
        assert_eq!(kind("cannon").projectile, ProjectileKind::Straight);
        assert_eq!(kind("howitzer").projectile, ProjectileKind::Arc);
        assert_eq!(kind("rocket").projectile, ProjectileKind::Guided);
        assert_eq!(kind("cannon").mount, Mount::Turret);
        assert_eq!(kind("rifle").mount, Mount::Hull);
        let plasma = SimWeaponDef {
            projectile: Projectile::Falling,
            ..*defs.sim_weapon(defs.weapon("rifle").unwrap().kind).unwrap()
        };
        assert_eq!(weapon_stats_of(&plasma).projectile, ProjectileKind::Falling);
    }

    #[test]
    fn every_armed_role_carries_its_weapons_in_slot_order() {
        let defs = UnitDefs::embedded();
        let table = weapon_table(&defs).unwrap();
        for role in defs.sim_units() {
            assert_eq!(table.loadout(Kind(role.kind)), role.weapons.as_slice());
        }
        let armed = defs
            .sim_units()
            .iter()
            .filter(|r| !r.weapons.is_empty())
            .count();
        assert!(armed >= 14, "{armed}");
        // The twin cannon is the heavy tank's; the harvester carries nothing.
        let heavy = defs.kind_of("heavy_tank").unwrap();
        assert_eq!(
            table.loadout(Kind(heavy)),
            [defs.weapon("twin_cannon").unwrap().kind]
        );
        assert!(
            table
                .loadout(Kind(defs.kind_of("harvester").unwrap()))
                .is_empty()
        );
    }

    #[test]
    fn the_shipped_weapons_fit_the_shipped_units_in_a_world() {
        // The reach of an attack order is the first weapon's range, a turret mount is only on
        // a unit with a turret: the world checks both, and the shipped data passes.
        let defs = UnitDefs::embedded();
        let world = World::new(WorldConfig::new(1))
            .unwrap()
            .with_units(unit_table(&defs).unwrap())
            .unwrap()
            .with_weapons(weapon_table(&defs).unwrap())
            .unwrap();
        assert_eq!(world.weapon_table(), &weapon_table(&defs).unwrap());
        assert_ne!(world.weapon_table().digest(), 0);
        // The table does not fit a world without the units.
        assert!(
            World::new(WorldConfig::new(1))
                .unwrap()
                .with_weapons(weapon_table(&defs).unwrap())
                .is_err()
        );
    }

    #[test]
    fn the_armor_table_arrives_with_every_percentage_and_every_roles_armor() {
        let defs = UnitDefs::embedded();
        let armor = armor_table(&defs)
            .unwrap()
            .expect("the shipped file has a table");
        let classes = defs.classes();
        assert_eq!(armor.damage_types().len(), classes.damage_types.len());
        assert_eq!(armor.armor_types().len(), classes.armor_types.len());
        for d in &classes.damage_types {
            for a in &classes.armor_types {
                assert_eq!(
                    armor.percent(d.kind, a.kind),
                    classes.armor_percent(d.kind, a.kind),
                    "{} against {}",
                    d.name,
                    a.name
                );
            }
        }
        for role in defs.sim_units() {
            assert_eq!(armor.armor_of(Kind(role.kind)), Some(role.armor_type));
        }
        assert_eq!(
            armor.armor_of(Kind(defs.kind_of("heavy_tank").unwrap())),
            classes.armor_kind("heavy")
        );
        // The weapon table carries it, and the world accepts the pair.
        let table = weapon_table(&defs).unwrap();
        assert_eq!(table.armor(), Some(&armor));
        assert_eq!(sf_data::units::MAX_ARMOR_PERCENT, sf_sim::MAX_ARMOR_PERCENT);
    }

    #[test]
    fn definitions_without_an_armor_table_give_a_weapon_table_without_one() {
        // A file written before WP5.3: the classes have no armor_table.
        let classes = sf_data::units::EMBEDDED_CLASSES;
        let start = classes
            .find("    armor_table: [")
            .expect("the shipped table");
        let end = classes[start..].find("\n    ],").unwrap() + start + "\n    ],".len();
        let old = format!("{}{}", &classes[..start], &classes[end..]);
        let sources = sf_data::units::DefSources {
            classes: sf_data::units::DefFile {
                name: "old unit_classes.ron",
                text: &old,
            },
            ..sf_data::units::DefSources::embedded()
        };
        let defs = UnitDefs::from_sources(&sources, None).unwrap();
        assert!(!defs.classes().has_armor_table());
        assert_eq!(armor_table(&defs).unwrap(), None);
        assert!(weapon_table(&defs).unwrap().armor().is_none());
    }

    #[test]
    fn the_stats_come_in_kind_order() {
        let stats = unit_stats(&UnitDefs::embedded());
        assert!(stats.windows(2).all(|w| w[0].kind < w[1].kind));
    }

    // ---- the mission (WP10.1b) ----

    const EXAMPLE: &str = include_str!("../../sf_data/tests/fixtures/mission_example.ron");
    const M1: &str = include_str!("../../../assets/matches/m1.ron");

    /// A two-player mission with a zone, a variable, three named objects (a structure, a unit, a structure
    /// of the other player) and `extra` (more top-level fields).
    fn small(extra: &str) -> sf_data::mission::MissionDef {
        let text = format!(
            "(name: \"small\", map: \"m1\", seed: 1, players: [\
             (id: 0, faction: Meridian, credits: 10, objects: [\
                (role: \"construction_center\", cell: (4, 4), name: Some(\"hq\")), \
                (role: \"rifleman\", cell: (9, 9), name: Some(\"scout\")), \
                (role: \"rifleman\", cell: (9, 10))]),\
             (id: 1, faction: Veyran, credits: 0, objects: [\
                (role: \"construction_center\", cell: (60, 60), name: Some(\"base\")), \
                (role: \"power_plant\", cell: (70, 60))])], \
             zones: [(name: \"a\", min: (1, 2), max: (3, 5)), (name: \"b\", min: (10, 11), max: (12, 14))], \
             variables: [(name: \"v\", start: 3), (name: \"w\", start: -4)], {extra})"
        );
        sf_data::mission::MissionDef::from_ron(&text).unwrap()
    }

    #[test]
    fn a_mission_without_a_trigger_part_gives_no_rules() {
        let defs = UnitDefs::embedded();
        let m = sf_data::mission::MissionDef::from_ron(M1).unwrap();
        assert_eq!(mission_triggers(&m, &defs), Ok(None));
    }

    /// The example mission has every part of the format once (`mission_example.ron`), so every part has a
    /// runtime: it compiles, and a world takes the rules.
    #[test]
    fn the_example_mission_compiles_with_its_team() {
        use sf_sim::triggers::{Action as A, Condition as C, Event as E, Team, TeamOrder as O};
        let defs = UnitDefs::embedded();
        let m = sf_data::mission::MissionDef::from_ron(EXAMPLE).unwrap();
        let r = mission_triggers(&m, &defs).unwrap().unwrap();
        // Zones 0 "ford" and 1 "hill", variables 0 "alarm" and 1 "wave", in file order.
        assert_eq!(
            r.teams(),
            [Team {
                owner: sf_sim::PlayerId(1),
                members: vec![
                    (Kind(defs.kind_of("light_tank").unwrap()), 2),
                    (Kind(defs.kind_of("rifleman").unwrap()), 4),
                ],
                orders: vec![
                    O::MoveTo(0),
                    O::Guard(300),
                    O::AttackMove(1),
                    O::SetVariable {
                        variable: 0,
                        value: 1
                    },
                    O::Wait(40),
                    O::Loop(0),
                ],
            }]
        );
        assert_eq!(
            r.triggers()[0].actions[1],
            A::SpawnTeam { team: 0, zone: 1 }
        );
        assert_eq!(r.triggers()[1].conditions[1], C::TeamAlive(0));
        assert_eq!(r.triggers()[1].actions[1], A::DisbandTeam(0));
        assert_eq!(r.triggers()[2].events[3], E::TeamDestroyed(0));
        let world = World::new(WorldConfig::new(1))
            .unwrap()
            .with_units(unit_table(&defs).unwrap())
            .unwrap();
        // A world without match rules takes no Win and Lose, so only the teams are given to it here.
        let teams = sf_sim::triggers::TriggerRules::with_teams(
            r.zones().to_vec(),
            Vec::new(),
            r.variables().to_vec(),
            Vec::new(),
            r.teams().to_vec(),
        )
        .unwrap();
        assert!(world.with_triggers(teams).is_ok());
    }

    /// The second team is index 1, and a team name means that team wherever it stands. A mission with a
    /// team and nothing else has rules.
    #[test]
    fn team_names_become_their_index_in_the_file() {
        use sf_sim::triggers::{Action as A, Condition as C, Event as E, TeamOrder as O};
        let defs = UnitDefs::embedded();
        let m = small(
            "teams: [\
             (name: \"first\", owner: 1, members: [(\"rifleman\", 1)]), \
             (name: \"second\", owner: 0, members: [(\"rifleman\", 2)], orders: [\
                AttackMove(zone: \"b\"), SetVariable(variable: \"w\", value: 7), Loop(to: 1)])], \
             triggers: [(name: \"t\", lifetime: Once, events: [TeamDestroyed(team: \"second\")], \
                conditions: [TeamAlive(team: \"second\")], actions: [\
                SpawnTeam(team: \"second\", zone: \"b\"), DisbandTeam(team: \"second\"), \
                SpawnTeam(team: \"first\", zone: \"a\")])],",
        );
        let r = mission_triggers(&m, &defs).unwrap().unwrap();
        assert!(r.teams()[0].orders.is_empty());
        assert_eq!(r.teams()[1].owner, sf_sim::PlayerId(0));
        assert_eq!(
            r.teams()[1].orders,
            [
                O::AttackMove(1),
                O::SetVariable {
                    variable: 1,
                    value: 7
                },
                O::Loop(1)
            ]
        );
        let tr = &r.triggers()[0];
        assert_eq!(tr.events, [E::TeamDestroyed(1)]);
        assert_eq!(tr.conditions, [C::TeamAlive(1)]);
        assert_eq!(
            tr.actions,
            [
                A::SpawnTeam { team: 1, zone: 1 },
                A::DisbandTeam(1),
                A::SpawnTeam { team: 0, zone: 0 },
            ]
        );
        // Only teams: not `None`, or a team would be silently lost.
        let mut m = sf_data::mission::MissionDef::from_ron(M1).unwrap();
        m.teams = vec![sf_data::mission::Team {
            name: "alone".into(),
            owner: 1,
            members: vec![("rifleman".into(), 1)],
            orders: Vec::new(),
        }];
        let r = mission_triggers(&m, &defs).unwrap().unwrap();
        assert_eq!(r.teams().len(), 1);
    }

    /// Every name a team or a trigger can get wrong is refused with the name and the place in the file. The
    /// file check (`MissionDef::from_ron`, `check`) refuses these first; this is the bridge on its own.
    #[test]
    fn a_wrong_name_in_a_team_is_refused_with_the_name() {
        use sf_data::mission::{Action as A, Condition as C, Event as E, TeamOrder as O};
        type Mission = sf_data::mission::MissionDef;
        // What the refusal says, and what is wrong in the mission.
        type Case = (&'static [&'static str], fn(&mut Mission));
        let defs = UnitDefs::embedded();
        let cases: [Case; 12] = [
            (&["teams[0] \"raid\" owner", "player 6"], |m| {
                m.teams[0].owner = 6;
            }),
            (
                &["teams[0] \"raid\" members[1]", "no role \"ghost_tank\""],
                |m| m.teams[0].members[1].0 = "ghost_tank".into(),
            ),
            (
                &["members[0]", "\"power_plant\" is not infantry or a vehicle"],
                |m| m.teams[0].members[0].0 = "power_plant".into(),
            ),
            (
                &["teams[0] \"raid\" orders[0]", "no zone \"nowhere\""],
                |m| {
                    m.teams[0].orders[0] = O::MoveTo {
                        zone: "nowhere".into(),
                    }
                },
            ),
            (&["orders[2]", "no zone \"nowhere\""], |m| {
                m.teams[0].orders[2] = O::AttackMove {
                    zone: "nowhere".into(),
                }
            }),
            (&["orders[3]", "no variable \"nope\""], |m| {
                m.teams[0].orders[3] = O::SetVariable {
                    variable: "nope".into(),
                    value: 0,
                }
            }),
            (&["orders[5]", "no step 70000"], |m| {
                m.teams[0].orders[5] = O::Loop { to: 70_000 }
            }),
            (
                &["triggers[2] \"give_up\" events[0]", "no team \"ghost\""],
                |m| {
                    m.triggers[2].events[0] = E::TeamDestroyed {
                        team: "ghost".into(),
                    }
                },
            ),
            (&["conditions[0]", "no team \"ghost\""], |m| {
                m.triggers[1].conditions[0] = C::TeamAlive {
                    team: "ghost".into(),
                }
            }),
            (&["actions[0]", "no team \"ghost\""], |m| {
                m.triggers[0].actions[0] = A::SpawnTeam {
                    team: "ghost".into(),
                    zone: "ford".into(),
                }
            }),
            (&["actions[0]", "no zone \"nowhere\""], |m| {
                m.triggers[0].actions[0] = A::SpawnTeam {
                    team: "raid".into(),
                    zone: "nowhere".into(),
                }
            }),
            (&["actions[0]", "no team \"ghost\""], |m| {
                m.triggers[0].actions[0] = A::DisbandTeam {
                    team: "ghost".into(),
                }
            }),
        ];
        for (words, change) in cases {
            let mut m = Mission::from_ron(EXAMPLE).unwrap();
            change(&mut m);
            let e = mission_triggers(&m, &defs).unwrap_err();
            for w in words {
                assert!(e.contains(w), "{w}: {e}");
            }
        }
    }

    /// WP12.9-3: `Detected` keeps its four numbers, intruder and watcher not swapped.
    #[test]
    fn detected_compiles_with_its_four_numbers() {
        use sf_data::mission::Event as E;
        let defs = UnitDefs::embedded();
        let mut m = sf_data::mission::MissionDef::from_ron(EXAMPLE).unwrap();
        m.triggers[2].events[0] = E::Detected {
            player: 0,
            by: 1,
            seen_for: 40,
            pause: 400,
        };
        let r = mission_triggers(&m, &defs).unwrap().unwrap();
        assert_eq!(
            r.triggers()[2].events[0],
            sf_sim::triggers::Event::Detected {
                player: sf_sim::PlayerId(0),
                by: sf_sim::PlayerId(1),
                seen_for: 40,
                pause: 400,
            }
        );
    }

    /// The limits of the file are those of the simulation, so what the file check lets through the rules
    /// take.
    #[test]
    fn the_team_limits_of_the_file_are_the_simulations() {
        use sf_data::mission as d;
        use sf_sim::triggers::teams as s;
        assert_eq!(d::MAX_TEAMS, s::MAX_TEAMS);
        assert_eq!(d::MAX_TEAM_MEMBER_LINES, s::MAX_TEAM_LINES);
        assert_eq!(d::MAX_TEAM_SIZE, s::MAX_TEAM_SIZE);
        assert_eq!(d::MAX_TEAM_ORDERS, s::MAX_TEAM_ORDERS);
        assert_eq!(d::MAX_TICKS, s::MAX_TEAM_TICKS);
    }

    /// WP10.3a: the messages are numbered trigger after trigger, action after action (the same text
    /// twice is two numbers), `ForceTrigger` names the trigger's index, `Destroy` the object's, and
    /// `RevealZone`/`CameraTo` carry zone and player.
    #[test]
    fn the_actions_of_wp10_3a_compile_to_indices() {
        use sf_sim::triggers::Action as T;
        let defs = UnitDefs::embedded();
        let m = small(
            "triggers: [\
             (name: \"first\", lifetime: Once, events: [Always], actions: [\
                Message(text: \"one\"), ForceTrigger(trigger: \"second\"), Message(text: \"two\")]), \
             (name: \"second\", lifetime: Once, events: [Time(ticks: 5)], actions: [\
                Message(text: \"one\"), Destroy(object: \"base\"), Destroy(object: \"scout\"), \
                RevealZone(zone: \"b\", player: 1), CameraTo(zone: \"a\", player: 0), \
                ForceTrigger(trigger: \"first\")])],",
        );
        assert_eq!(mission_messages(&m), vec!["one", "two", "one"]);
        let r = mission_triggers(&m, &defs).unwrap().unwrap();
        assert_eq!(
            r.triggers()[0].actions,
            vec![T::Message(0), T::ForceTrigger(1), T::Message(1)]
        );
        assert_eq!(
            r.triggers()[1].actions,
            vec![
                T::Message(2),
                T::Destroy(2),
                T::Destroy(1),
                T::RevealZone {
                    zone: 1,
                    player: sf_sim::PlayerId(1)
                },
                T::CameraTo {
                    zone: 0,
                    player: sf_sim::PlayerId(0)
                },
                T::ForceTrigger(0),
            ]
        );
    }

    #[test]
    fn a_player_the_mission_does_not_list_is_refused_with_its_number() {
        let defs = UnitDefs::embedded();
        let mut m = small(
            "triggers: [(name: \"t\", lifetime: Once, events: [Always], actions: [Win(player: 1)])],",
        );
        m.triggers[0].actions[0] = sf_data::mission::Action::Win { player: 7 };
        let e = mission_triggers(&m, &defs).unwrap_err();
        assert!(e.contains("player 7") && e.contains("\"t\""), "{e}");
        // The same in an event and a condition.
        let mut m = small(
            "triggers: [(name: \"t\", lifetime: Once, events: [AllDestroyed(player: 1)], \
             conditions: [MoneyAtLeast(player: 1, credits: 5)], actions: [Win(player: 0)])],",
        );
        m.triggers[0].conditions[0] = sf_data::mission::Condition::MoneyAtLeast {
            player: 9,
            credits: 5,
        };
        let e = mission_triggers(&m, &defs).unwrap_err();
        assert!(e.contains("conditions[0]") && e.contains("player 9"), "{e}");
        m.triggers[0].events[0] = sf_data::mission::Event::EnterZone {
            zone: "a".into(),
            player: 8,
        };
        m.triggers[0].conditions.clear();
        let e = mission_triggers(&m, &defs).unwrap_err();
        assert!(e.contains("events[0]") && e.contains("player 8"), "{e}");
    }

    #[test]
    fn the_parts_that_run_build_with_indices_in_file_order() {
        use sf_sim::triggers as t;
        let defs = UnitDefs::embedded();
        let kind = |id: &str| Kind(defs.kind_of(id).unwrap());
        let m = small(
            "triggers: [\
             (name: \"first\", lifetime: Persistent, events: [EnterZone(zone: \"b\", player: 1), Time(ticks: 600)], \
              conditions: [VariableAtLeast(variable: \"w\", value: 2), VariableAtMost(variable: \"v\", value: 9), \
                           ObjectStanding(object: \"base\")], \
              actions: [AddVariable(variable: \"w\", amount: -2), SetVariable(variable: \"v\", value: 5)]), \
             (name: \"second\", lifetime: Once, events: [Built(player: 1, role: \"power_plant\"), Destroyed(object: \"scout\"), \
                          MoneyAtLeast(player: 0, credits: 70), AllDestroyed(player: 1), PowerShortage(player: 0)], \
              actions: [Win(player: 0), Lose(player: 1)])],",
        );
        let rules = mission_triggers(&m, &defs).unwrap().unwrap();
        let expected = t::TriggerRules::new(
            vec![
                t::Zone {
                    min: sf_sim::Cell::new(1, 2),
                    max: sf_sim::Cell::new(3, 5),
                },
                t::Zone {
                    min: sf_sim::Cell::new(10, 11),
                    max: sf_sim::Cell::new(12, 14),
                },
            ],
            vec![
                t::NamedObject {
                    owner: sf_sim::PlayerId(0),
                    kind: kind("construction_center"),
                    cell: sf_sim::Cell::new(4, 4),
                    is_structure: true,
                },
                t::NamedObject {
                    owner: sf_sim::PlayerId(0),
                    kind: kind("rifleman"),
                    cell: sf_sim::Cell::new(9, 9),
                    is_structure: false,
                },
                t::NamedObject {
                    owner: sf_sim::PlayerId(1),
                    kind: kind("construction_center"),
                    cell: sf_sim::Cell::new(60, 60),
                    is_structure: true,
                },
            ],
            vec![3, -4],
            vec![
                t::Trigger {
                    lifetime: t::Lifetime::Persistent,
                    events: vec![
                        t::Event::EnterZone {
                            zone: 1,
                            player: sf_sim::PlayerId(1),
                        },
                        t::Event::Time(600),
                    ],
                    conditions: vec![
                        t::Condition::VariableAtLeast {
                            variable: 1,
                            value: 2,
                        },
                        t::Condition::VariableAtMost {
                            variable: 0,
                            value: 9,
                        },
                        t::Condition::ObjectStanding(2),
                    ],
                    actions: vec![
                        t::Action::AddVariable {
                            variable: 1,
                            amount: -2,
                        },
                        t::Action::SetVariable {
                            variable: 0,
                            value: 5,
                        },
                    ],
                },
                t::Trigger {
                    lifetime: t::Lifetime::Once,
                    events: vec![
                        t::Event::Built {
                            player: sf_sim::PlayerId(1),
                            kind: kind("power_plant"),
                        },
                        t::Event::Destroyed(1),
                        t::Event::MoneyAtLeast {
                            player: sf_sim::PlayerId(0),
                            credits: 70,
                        },
                        t::Event::AllDestroyed(sf_sim::PlayerId(1)),
                        t::Event::PowerShortage(sf_sim::PlayerId(0)),
                    ],
                    conditions: vec![],
                    actions: vec![
                        t::Action::Win(sf_sim::PlayerId(0)),
                        t::Action::Lose(sf_sim::PlayerId(1)),
                    ],
                },
            ],
        )
        .unwrap();
        assert_eq!(rules, expected);
        assert_eq!(mission_object_names(&m), ["hq", "scout", "base"]);
        // A mission with only zones, variables or a name builds too (and so changes its world).
        assert!(mission_triggers(&small(""), &defs).unwrap().is_some());
    }

    #[test]
    fn every_event_and_condition_checks_its_player() {
        use sf_data::mission::{Condition as C, Event as E};
        let defs = UnitDefs::embedded();
        let build = |event: E, condition: Option<C>| {
            let mut m = small(
                "triggers: [(name: \"t\", lifetime: Once, events: [Always], actions: [Win(player: 0)])],",
            );
            m.triggers[0].events = vec![event];
            m.triggers[0].conditions = condition.into_iter().collect();
            mission_triggers(&m, &defs)
        };
        let events = [
            ("PowerShortage", E::PowerShortage { player: 9 }),
            ("AllDestroyed", E::AllDestroyed { player: 9 }),
            (
                "Built",
                E::Built {
                    player: 9,
                    role: "rifleman".into(),
                },
            ),
            (
                "MoneyAtLeast event",
                E::MoneyAtLeast {
                    player: 9,
                    credits: 1,
                },
            ),
        ];
        for (part, event) in events {
            let e = build(event, None).unwrap_err();
            assert!(
                e.contains("events[0]") && e.contains("player 9"),
                "{part}: {e}"
            );
        }
        // The same parts with a listed player build.
        assert!(
            build(E::PowerShortage { player: 1 }, None)
                .unwrap()
                .is_some()
        );
        // A condition of a listed player builds, of another is refused.
        let c = |p| {
            Some(C::MoneyAtLeast {
                player: p,
                credits: 1,
            })
        };
        assert!(build(E::Always, c(1)).unwrap().is_some());
        assert!(build(E::Always, c(9)).is_err());
    }

    #[test]
    fn variable_is_maps_to_variable_is_and_the_others_to_their_own() {
        use sf_sim::triggers::Condition as S;
        let defs = UnitDefs::embedded();
        let m = small(
            "triggers: [(name: \"t\", lifetime: Once, events: [Always], \
             conditions: [VariableIs(variable: \"w\", value: -4), VariableAtLeast(variable: \"w\", value: 1), \
                          VariableAtMost(variable: \"v\", value: 2)], actions: [Win(player: 0)])],",
        );
        let rules = mission_triggers(&m, &defs).unwrap().unwrap();
        let want = [
            S::VariableIs {
                variable: 1,
                value: -4,
            },
            S::VariableAtLeast {
                variable: 1,
                value: 1,
            },
            S::VariableAtMost {
                variable: 0,
                value: 2,
            },
        ];
        // The rules compared whole with rules built from the literal conditions.
        let built = sf_sim::triggers::TriggerRules::new(
            vec![
                sf_sim::triggers::Zone {
                    min: sf_sim::Cell::new(1, 2),
                    max: sf_sim::Cell::new(3, 5),
                },
                sf_sim::triggers::Zone {
                    min: sf_sim::Cell::new(10, 11),
                    max: sf_sim::Cell::new(12, 14),
                },
            ],
            small_objects(&defs),
            vec![3, -4],
            vec![sf_sim::triggers::Trigger {
                lifetime: sf_sim::triggers::Lifetime::Once,
                events: vec![sf_sim::triggers::Event::Always],
                conditions: want.to_vec(),
                actions: vec![sf_sim::triggers::Action::Win(sf_sim::PlayerId(0))],
            }],
        )
        .unwrap();
        assert_eq!(rules, built);
    }

    /// The named objects of [`small`]: the headquarters and the scout of player 0, the base of player 1.
    fn small_objects(defs: &UnitDefs) -> Vec<sf_sim::triggers::NamedObject> {
        let kind = |id: &str| Kind(defs.kind_of(id).unwrap());
        let obj = |owner, id: &str, cell: (u32, u32), is_structure| sf_sim::triggers::NamedObject {
            owner: sf_sim::PlayerId(owner),
            kind: kind(id),
            cell: sf_sim::Cell::new(cell.0, cell.1),
            is_structure,
        };
        vec![
            obj(0, "construction_center", (4, 4), true),
            obj(0, "rifleman", (9, 9), false),
            obj(1, "construction_center", (60, 60), true),
        ]
    }

    #[test]
    fn an_unknown_name_or_role_is_refused() {
        use sf_data::mission::{Action as A, Condition as C, Event as E};
        let defs = UnitDefs::embedded();
        let base = || {
            small(
                "triggers: [(name: \"t\", lifetime: Once, events: [Always], actions: [Win(player: 0)])],",
            )
        };
        let mut m = base();
        m.triggers[0].events = vec![E::EnterZone {
            zone: "nowhere".into(),
            player: 0,
        }];
        let e = mission_triggers(&m, &defs).unwrap_err();
        assert!(
            e.contains("events[0]") && e.contains("zone \"nowhere\""),
            "{e}"
        );
        let mut m = base();
        m.triggers[0].events = vec![E::Destroyed {
            object: "ghost".into(),
        }];
        let e = mission_triggers(&m, &defs).unwrap_err();
        assert!(e.contains("named object \"ghost\""), "{e}");
        let mut m = base();
        m.triggers[0].conditions = vec![C::VariableIs {
            variable: "nope".into(),
            value: 0,
        }];
        let e = mission_triggers(&m, &defs).unwrap_err();
        assert!(
            e.contains("conditions[0]") && e.contains("variable \"nope\""),
            "{e}"
        );
        let mut m = base();
        m.triggers[0].actions = vec![A::SetVariable {
            variable: "nope".into(),
            value: 0,
        }];
        let e = mission_triggers(&m, &defs).unwrap_err();
        assert!(
            e.contains("actions[0]") && e.contains("variable \"nope\""),
            "{e}"
        );
        let mut m = base();
        m.triggers[0].events = vec![E::Built {
            player: 0,
            role: "no_such_role".into(),
        }];
        let e = mission_triggers(&m, &defs).unwrap_err();
        assert!(e.contains("no role \"no_such_role\""), "{e}");
    }

    #[test]
    fn the_example_mission_builds_its_goal_rules() {
        let defs = UnitDefs::embedded();
        let m = sf_data::mission::MissionDef::from_ron(EXAMPLE).unwrap();
        assert!(mission_rules(&m, &defs).is_ok());
    }

    #[test]
    fn a_match_file_read_as_a_mission_gives_the_default_rules() {
        let defs = UnitDefs::embedded();
        let m = sf_data::mission::MissionDef::from_ron(M1).unwrap();
        let rules = mission_rules(&m, &defs).unwrap();
        assert!(rules.default_goals());
        assert_eq!(rules, match_rules(&m).unwrap());
    }

    #[test]
    fn mission_goals_map_roles_to_kinds_and_functions() {
        use sf_data::mission::{Goal as G, Goals};
        let defs = UnitDefs::embedded();
        let goals = Goals {
            defeat: vec![
                G::NoStandingRoles {
                    roles: vec!["power_plant".into(), "barracks".into()],
                },
                G::NothingLeft,
            ],
            victory: vec![
                G::LastInMatch,
                G::NoStanding {
                    function: DataFunction::PowerPlant,
                },
            ],
        };
        let g = mission_goals(&goals, &defs).unwrap();
        let mut kinds = vec![
            Kind(defs.kind_of("power_plant").unwrap()),
            Kind(defs.kind_of("barracks").unwrap()),
        ];
        kinds.sort_unstable();
        assert_eq!(
            g.defeat(),
            &[
                sf_sim::Goal::NoStandingKinds(kinds),
                sf_sim::Goal::NothingLeft
            ]
        );
        assert_eq!(
            g.victory(),
            &[
                sf_sim::Goal::NoStanding(BuildingFunction::PowerPlant),
                sf_sim::Goal::LastInMatch
            ]
        );
        assert_eq!(
            mission_goals(&sf_data::mission::Goals::default(), &defs).unwrap(),
            sf_sim::Goals::default()
        );
    }
}
