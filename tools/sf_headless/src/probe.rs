//! The economy probe (WP15.2b, `docs/rules/economy.md` "Economy probe"): plays a match file of two computer
//! players for a fixed tick window and counts what their economy did. It only reads the world: the game is
//! the one [`tournament`](crate::tournament) makes and plays, so the probe changes nothing and no checksum.
//! Whole numbers only; the same arguments give the same numbers on every machine.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use sf_data::units::UnitDefs;
use sf_sim::{BuildingFunction, Cell, PlayerId, World};

use crate::tournament::{load_setup, prepare, seeds_for};

/// The base seed of the probe (the seed the duel match files carry).
pub const BASE_SEED: u64 = 458_758;
/// The tick window when none is given (10 minutes of game time).
pub const DEFAULT_TICKS: u64 = 12_000;
/// The speed, in thousandths, below which a tick counts as `below700`.
pub const LOW_POWER_PERMILLE: u32 = 700;

/// The economy of one seat over the window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Seat {
    /// The player.
    pub player: u8,
    /// Ore on cells strictly nearer to this seat's start building than to the other's, at the start.
    pub near_ore: u64,
    /// Credits at the start.
    pub start_credits: u64,
    /// The least and the most credits held after any step.
    pub min_credits: u64,
    /// See [`Seat::min_credits`].
    pub max_credits: u64,
    /// Ore delivered to refineries at the end.
    pub delivered: u64,
    /// Credits spent at the end.
    pub spent: u64,
    /// Ticks on which the store was at or above a capacity above zero.
    pub ticks_at_cap: u64,
    /// Ticks with less power made than used.
    pub ticks_short: u64,
    /// Ticks with the power speed below [`LOW_POWER_PERMILLE`].
    pub ticks_low: u64,
    /// Ticks on which the defences had no power.
    pub ticks_defences_off: u64,
    /// The most power made after any step.
    pub peak_made: u64,
    /// The most power used after any step.
    pub peak_used: u64,
    /// The tick of the first standing refinery.
    pub first_refinery: Option<u64>,
    /// The tick of the first standing vehicle factory.
    pub first_factory: Option<u64>,
    /// The tick of the first light or heavy tank.
    pub first_tank: Option<u64>,
}

/// One probed match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchProbe {
    /// The match's name.
    pub name: String,
    /// Ticks run (fewer than asked when the match was decided).
    pub ticks: u64,
    /// Cells holding ore at the start.
    pub ore_cells: u64,
    /// Ore on the map at the start.
    pub ore_total: u64,
    /// Storage of one refinery and of one silo, from the world.
    pub refinery_storage: u32,
    /// See [`MatchProbe::refinery_storage`].
    pub silo_storage: u32,
    /// The defence cutoff of the world's power rules, in thousandths.
    pub defence_cutoff: u32,
    /// The two seats, ascending by player.
    pub seats: Vec<Seat>,
}

fn first_building_cell(world: &World, player: PlayerId) -> Option<Cell> {
    sf_ai::Observation::build(world, player, &BTreeMap::new())
        .own
        .iter()
        .find(|o| o.footprint.is_some())
        .map(|o| o.cell)
}

fn distance_squared(a: Cell, b: Cell) -> u64 {
    let dx = u64::from(a.x.abs_diff(b.x));
    let dy = u64::from(a.y.abs_diff(b.y));
    dx * dx + dy * dy
}

/// Looks at the world once after a step and counts it into `seat`.
fn count(world: &World, seat: &mut Seat, tanks: &[u16]) {
    let player = PlayerId(seat.player);
    let tick = world.tick().0;
    let stored = world.ore_stored(player);
    let capacity = world.storage_capacity(player);
    seat.min_credits = seat.min_credits.min(world.credits(player));
    seat.max_credits = seat.max_credits.max(world.credits(player));
    seat.ticks_at_cap += u64::from(capacity > 0 && stored >= capacity);
    if let Some(power) = world.power_of(player) {
        seat.peak_made = seat.peak_made.max(power.made);
        seat.peak_used = seat.peak_used.max(power.used);
        seat.ticks_short += u64::from(power.made < power.used);
    }
    seat.ticks_low += u64::from(world.power_speed_permille(player) < LOW_POWER_PERMILLE);
    seat.ticks_defences_off += u64::from(!world.defences_powered(player));
    for v in world.snapshot().iter().filter(|v| v.owner == player) {
        if seat.first_tank.is_none() && tanks.contains(&v.kind.0) {
            seat.first_tank = Some(tick);
        }
        let Some(stats) = world.building_table().get(v.kind) else {
            continue;
        };
        let slot = match stats.function {
            BuildingFunction::HarvesterDock => &mut seat.first_refinery,
            BuildingFunction::VehicleFactory => &mut seat.first_factory,
            _ => continue,
        };
        if slot.is_none() && world.stands(v.id) {
            *slot = Some(tick);
        }
    }
}

/// Plays `match_file` (two computer players) with the assets under `assets` for at most `ticks` ticks, or
/// until it is decided, with the file's factions and start sites.
pub fn probe(assets: &Path, match_file: &Path, ticks: u64) -> Result<MatchProbe, String> {
    let setup = load_setup(assets, match_file)?;
    let (world_seed, ai_seed) = seeds_for(BASE_SEED, 0);
    let prepared = prepare(&setup, setup.file_factions(), world_seed, ai_seed)?;
    let (mut world, mut ais) = (prepared.world, prepared.ais);

    let defs = UnitDefs::embedded();
    let kind_of = |id: &str| {
        defs.unit(id)
            .map(|u| u.kind)
            .ok_or_else(|| format!("no unit `{id}` in the definitions"))
    };
    let tanks = [kind_of("light_tank")?, kind_of("heavy_tank")?];
    let refinery_storage = world.storage_of_kind(sf_sim::Kind(kind_of("refinery")?));
    let silo_storage = world.storage_of_kind(sf_sim::Kind(kind_of("ore_silo")?));

    let players: Vec<PlayerId> = ais.iter().map(|a| a.player()).collect();
    let sites: Vec<Cell> = players
        .iter()
        .map(|&p| {
            first_building_cell(&world, p).ok_or_else(|| format!("{p:?} starts with no building"))
        })
        .collect::<Result<_, _>>()?;
    let mut seats: Vec<Seat> = players
        .iter()
        .map(|&p| Seat {
            player: p.0,
            start_credits: world.credits(p),
            min_credits: world.credits(p),
            max_credits: world.credits(p),
            ..Seat::default()
        })
        .collect();

    let (width, height) = world.map_size();
    let (mut ore_cells, mut ore_total) = (0u64, 0u64);
    for y in 0..height {
        for x in 0..width {
            let cell = Cell::new(x, y);
            let ore = u64::from(world.ore_at(cell));
            if ore == 0 {
                continue;
            }
            ore_cells += 1;
            ore_total += ore;
            for (i, seat) in seats.iter_mut().enumerate() {
                let mine = distance_squared(cell, sites[i]);
                if sites
                    .iter()
                    .enumerate()
                    .all(|(j, &s)| j == i || mine < distance_squared(cell, s))
                {
                    seat.near_ore += ore;
                }
            }
        }
    }

    let mut wanted = Vec::new();
    while world.tick().0 < ticks && world.match_result().is_none() {
        for ai in &mut ais {
            if ai.due(world.tick()) {
                wanted.clear();
                ai.think(&world, &mut wanted);
                for command in wanted.drain(..) {
                    world
                        .schedule(world.tick(), ai.player(), command)
                        .map_err(|e| e.to_string())?;
                }
            }
        }
        world.step();
        for seat in &mut seats {
            count(&world, seat, &tanks);
        }
    }
    for seat in &mut seats {
        seat.delivered = world.ore_delivered(PlayerId(seat.player));
        seat.spent = world.credits_spent(PlayerId(seat.player));
    }

    Ok(MatchProbe {
        name: setup.name().to_string(),
        ticks: world.tick().0,
        ore_cells,
        ore_total,
        refinery_storage,
        silo_storage,
        defence_cutoff: world.power_rules().map_or(0, |r| r.defence_cutoff_permille),
        seats,
    })
}

fn tick_text(tick: Option<u64>) -> String {
    tick.map_or_else(|| "-".to_string(), |t| t.to_string())
}

/// The two Markdown tables (per map, per seat) of `probes`.
pub fn render(probes: &[MatchProbe]) -> String {
    let mut s = String::new();
    s.push_str(
        "| match | ticks | ore cells | ore total | refinery storage | silo storage | defence cutoff |\n\
         |---|---|---|---|---|---|---|\n",
    );
    for p in probes {
        // Writing to a String cannot fail.
        let _ = writeln!(
            s,
            "| {} | {} | {} | {} | {} | {} | {} |",
            p.name,
            p.ticks,
            p.ore_cells,
            p.ore_total,
            p.refinery_storage,
            p.silo_storage,
            p.defence_cutoff
        );
    }
    s.push_str(
        "\n| match | seat | near ore | start credits | min | max (peak stored) | delivered | spent | at cap | short | below700 | defences off | peak made | peak used | refinery | factory | tank |\n\
         |---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|\n",
    );
    for p in probes {
        for t in &p.seats {
            let _ = writeln!(
                s,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                p.name,
                t.player,
                t.near_ore,
                t.start_credits,
                t.min_credits,
                t.max_credits,
                t.delivered,
                t.spent,
                t.ticks_at_cap,
                t.ticks_short,
                t.ticks_low,
                t.ticks_defences_off,
                t.peak_made,
                t.peak_used,
                tick_text(t.first_refinery),
                tick_text(t.first_factory),
                tick_text(t.first_tank)
            );
        }
    }
    s
}
