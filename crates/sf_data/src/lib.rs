//! Unit, building and weapon definitions (RON): validation and loading.
//!
//! WP1.7 adds the engine map format ([`map`]): a RON header, a 16-bit
//! heightmap and a per-cell material index map, with a validating loader and
//! a deterministic procedural generator. WP2.1 adds the terrain types
//! ([`terrain`]): a RON table of what a gameplay cell can be (grass, road,
//! water, rock, ore, bridge) and an optional per-cell layer of them in a map.
//! WP3.1 adds the unit, structure and weapon definitions ([`units`]): RON
//! files with validation that names the file and line, and their conversion
//! to fixed-point numbers for the simulation. WP4.1 adds the terrain cost of
//! each movement class ([`movement`]): the classes of `unit_classes.ron` put
//! together with the terrain types and checked against each other. WP4.2 adds
//! the settings of the simulation itself ([`sim_settings`], `sim.ron`): today the
//! node budget of the path service.

pub mod ai_bonus;
pub mod ai_profile;
pub mod anim_look;
pub mod ao_look;
pub mod bloom_look;
pub mod build_stages;
pub mod campaign;
pub mod curve;
pub mod damage;
pub mod debug_look;
pub mod decal_look;
pub mod effects;
pub mod fog_look;
pub mod foliage_look;
pub mod gear_trial;
pub mod grade_look;
pub mod harvest;
pub mod haze_look;
pub mod hud_look;
pub mod light_look;
pub mod map;
pub mod match_look;
pub mod mission;
pub mod mission_look;
pub mod money;
pub mod money_look;
pub mod movement;
pub mod ore;
pub mod pictures;
pub mod power;
pub mod production;
pub mod production_look;
pub mod props;
pub mod repair;
pub mod repair_look;
pub mod selection_look;
pub mod shadow_look;
pub mod sidebar_look;
pub mod sim_settings;
pub mod skirmish;
pub mod smoke_look;
pub mod sprite_table;
pub mod sprites;
pub mod storage_look;
pub mod surface_look;
pub mod terrain;
pub mod terrain_weights;
pub mod units;
pub mod vehicle_look;
pub mod vehicle_trial;
pub mod vision;
pub mod vision_look;

/// Name of this crate, a placeholder until the real API lands.
pub const CRATE: &str = "sf_data";

#[cfg(test)]
mod tests {
    #[test]
    fn crate_name() {
        assert_eq!(super::CRATE, "sf_data");
    }
}
