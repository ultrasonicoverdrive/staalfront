//! The income bonus of the AI levels through the bridge (WP9.4b-2): the table of `ai_bonus.ron` becomes the list
//! `World::with_income_bonus` takes, per computer player of a match file, and the limit of the data file is the
//! simulation's.

use sf_bridge::income_bonus;
use sf_data::ai_bonus::{self, AiBonus};
use sf_data::mission::{Controller, MissionDef};
use sf_sim::PlayerId;

fn duel() -> MissionDef {
    MissionDef::from_ron(include_str!("../../../assets/matches/m1_duel.ron")).unwrap()
}

fn at(def: &MissionDef, profiles: [&str; 2]) -> MissionDef {
    let mut def = def.clone();
    for (p, name) in def.players.iter_mut().zip(profiles) {
        p.controller = Controller::Ai {
            profile: name.to_owned(),
        };
    }
    def
}

#[test]
fn the_limit_of_the_data_file_is_the_limit_of_the_simulation() {
    assert_eq!(ai_bonus::MAX_INCOME_PERMILLE, sf_sim::MAX_INCOME_PERMILLE);
}

/// All fields distinct, so a swapped player or number shows: the list is by player id as the file lists the
/// players, only profiles with a bonus appear, and a profile that is not listed has none.
#[test]
fn each_computer_player_gets_the_bonus_of_its_profile() {
    let table = AiBonus {
        permille: vec![
            ("alpha".into(), 111),
            ("beta".into(), 0),
            ("gamma".into(), 999),
        ],
    };
    let def = duel();
    let ids: Vec<u8> = def.players.iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), 2);
    let list = |profiles| income_bonus(&at(&def, profiles), &table);
    assert_eq!(
        list(["alpha", "gamma"]),
        vec![(PlayerId(ids[0]), 111), (PlayerId(ids[1]), 999)]
    );
    assert_eq!(
        list(["gamma", "alpha"]),
        vec![(PlayerId(ids[0]), 999), (PlayerId(ids[1]), 111)]
    );
    assert_eq!(list(["beta", "gamma"]), vec![(PlayerId(ids[1]), 999)]);
    assert!(list(["beta", "nolisted"]).is_empty());
    // A player that is not a computer opponent has none, whatever its number.
    let mut mixed = at(&def, ["alpha", "alpha"]);
    mixed.players[0].controller = Controller::Standard;
    assert_eq!(income_bonus(&mixed, &table), vec![(PlayerId(ids[1]), 111)]);
}

/// The shipped table on the shipped files: only the unfair level has a bonus, 250 permille.
#[test]
fn the_shipped_table_gives_the_unfair_level_250_and_the_others_nothing() {
    let table = AiBonus::embedded();
    let def = duel();
    let id = |k: usize| PlayerId(def.players[k].id);
    for other in ["easy", "normal", "hard"] {
        assert!(
            income_bonus(&at(&def, [other, other]), &table).is_empty(),
            "{other}"
        );
    }
    assert_eq!(
        income_bonus(&at(&def, ["unfair", "hard"]), &table),
        vec![(id(0), 250)]
    );
    assert_eq!(
        income_bonus(&at(&def, ["unfair", "unfair"]), &table),
        vec![(id(0), 250), (id(1), 250)]
    );
}
