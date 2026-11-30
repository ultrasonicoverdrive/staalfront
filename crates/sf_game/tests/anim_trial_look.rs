//! The dev look entry of WP11.7e-2 (`--anim-trial`): with it one infantry role is drawn with the
//! skinned trial rig, without it no role of the shipped look is skinned, and the definitions the
//! simulation is built from are the same either way. CPU only.

use std::path::PathBuf;

use sf_data::anim_look::AnimLook;
use sf_data::units::{Faction, UnitDefs};
use sf_game::anim_book::with_trial;
use sf_game::roster::{MODELS_FILE, Roster};
use sf_render::{Instancer, ModelSet, Style};
use sf_sim::Kind;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// The roster of `defs` and an instancer with its models, built as the game builds them.
fn scene(defs: &UnitDefs) -> (Roster, Instancer) {
    let atlas = sf_render::IconAtlas::load(&assets().join("icons"));
    let models_ron = std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap();
    let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
    let roster = Roster::build(defs, &base, &atlas, &assets(), &models_ron, true).expect("builds");
    assert!(roster.warnings.is_empty(), "{:?}", roster.warnings);
    let placeholders = roster.style(&base);
    let pack = roster.pack().expect("the roles use glTF models");
    let style = pack.style_after(&placeholders).unwrap();
    let set = ModelSet::from_style(&placeholders)
        .concat(&pack.set)
        .unwrap();
    let mut instancer = Instancer::new(placeholders, (256.0, 256.0));
    instancer.set_style_and_models(style, set);
    (roster, instancer)
}

#[test]
fn without_the_flag_no_role_is_skinned() {
    let defs = UnitDefs::embedded();
    let (roster, instancer) = scene(&defs);
    for def in defs.units() {
        for faction in [None, Some(Faction::Meridian), Some(Faction::Veyran)] {
            let shape = roster
                .shape_for(Kind(def.kind), faction)
                .unwrap_or_else(|| panic!("{} has a look", def.id));
            assert!(
                instancer.skin_clips_of_shape(shape).is_none(),
                "{} ({faction:?}) is skinned",
                def.id
            );
        }
    }
}

#[test]
fn with_the_flag_the_named_role_is_skinned_for_every_faction_and_no_other() {
    let look = AnimLook::embedded();
    let defs = UnitDefs::embedded();
    let trial = with_trial(&defs);
    let (roster, instancer) = scene(&trial);
    let kind = Kind(
        defs.kind_of(&look.trial.role)
            .expect("the trial role exists"),
    );
    for faction in [None, Some(Faction::Meridian), Some(Faction::Veyran)] {
        let shape = roster.shape_for(kind, faction).unwrap();
        let clips = instancer
            .skin_clips_of_shape(shape)
            .unwrap_or_else(|| panic!("the trial role is rigid for {faction:?}"));
        for s in sf_render::AnimState::ALL {
            assert!(clips.table.has(s), "{s:?}");
        }
    }
    for def in defs.units().iter().filter(|d| d.id != look.trial.role) {
        let shape = roster.shape_of(Kind(def.kind)).unwrap();
        assert!(
            instancer.skin_clips_of_shape(shape).is_none(),
            "{} is skinned",
            def.id
        );
    }
}

#[test]
fn the_flag_changes_only_the_look_not_what_the_simulation_is_built_from() {
    let defs = UnitDefs::embedded();
    let trial = with_trial(&defs);
    assert_eq!(
        format!("{:?}", defs.sim_units()),
        format!("{:?}", trial.sim_units())
    );
    assert_eq!(
        format!("{:?}", defs.sim_weapons()),
        format!("{:?}", trial.sim_weapons())
    );
    let ids = |d: &UnitDefs| -> Vec<(String, u16)> {
        d.units().iter().map(|u| (u.id.clone(), u.kind)).collect()
    };
    assert_eq!(ids(&defs), ids(&trial));
    // And the original is untouched by making the copy.
    assert_ne!(
        format!("{:?}", defs.unit("rifleman").unwrap().model),
        format!("{:?}", trial.unit("rifleman").unwrap().model)
    );
}
