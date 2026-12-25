use super::*;

fn roles(list: &[(&str, u16)]) -> Vec<(String, u16)> {
    list.iter().map(|&(r, n)| (r.to_string(), n)).collect()
}

/// The shipped file with one text replaced (the replacement must be there).
fn edited(from: &str, to: &str) -> String {
    assert!(
        EMBEDDED_NORMAL.contains(from),
        "{from:?} is not in the file"
    );
    EMBEDDED_NORMAL.replacen(from, to, 1)
}

fn refused(text: &str, what: &str) {
    let e = AiProfile::from_ron(text).unwrap_err().to_string();
    assert!(e.contains(what), "{e:?} should mention {what:?}");
}

#[test]
fn the_shipped_profile_is_pinned() {
    // The literal values of assets/ai/normal.ron: a change to the file fails here, on purpose.
    let p = AiProfile::embedded();
    assert_eq!(p.name, "normal");
    assert_eq!((p.think_interval, p.stagger), (10, 3));
    let e = p.economy;
    assert_eq!(
        (
            e.power_margin,
            e.harvesters_per_refinery,
            e.reserve,
            e.max_parallel_builds,
            e.silo_percent,
            e.repair_below_percent,
            e.blocked_ticks,
            e.placement_cap
        ),
        (20, 2, 300, 1, 90, 70, 600, 32)
    );
    // WP9.1b-1: the lane and the aprons, written out in the file and equal to the defaults of a profile that
    // leaves them out.
    assert_eq!(
        (e.lane, e.refinery_apron, e.factory_apron),
        (1, (3, 5), (1, 3))
    );
    assert_eq!(
        (DEFAULT_LANE, DEFAULT_REFINERY_APRON, DEFAULT_FACTORY_APRON),
        (1, (3, 5), (1, 3))
    );
    let a = p.army;
    assert_eq!(
        (
            a.attack_value,
            a.max_wait,
            a.min_units,
            a.first_attack_tick,
            a.defend_ticks,
            a.gather_distance
        ),
        (2000, 12_000, 4, 2400, 400, 10)
    );
    // WP9.1c-1: the numbers of production and the scout, written out in the file; the ones that equal the
    // default of a profile that leaves them out are checked against it in
    // `a_profile_without_the_numbers_of_wp9_1c_1_reads_with_the_defaults`.
    assert_eq!(e.max_queue, 2);
    assert_eq!(
        (
            a.gather_radius,
            a.gather_group,
            a.gather_tries,
            a.resend_ticks,
            a.scouts_max,
            a.scout_tick,
            a.scout_patience,
            a.scout_retry
        ),
        (8, 19, 3, 120, 2, 600, 1200, 3000)
    );
    // WP9.1c-2: the attack numbers and the army floor.
    assert_eq!(
        (a.arrive_radius, a.attack_patience, a.army_floor_value),
        (6, 2400, 2000)
    );
    // WP9.2a: the groups (docs/rules/ai.md "Groups"); the reinforcement is half an attack.
    assert_eq!(
        (
            a.home_guard_permille,
            a.stage_distance,
            a.stage_permille,
            a.stage_patience
        ),
        (0, 14, 700, 1800)
    );
    assert_eq!(
        (
            a.reinforce_value,
            a.defend_ratio_permille,
            a.timing_jitter_permille
        ),
        (1000, 1500, JITTER)
    );
    assert_eq!(a.reinforce_value, a.attack_value / 2);
    assert!(a.groups_on());
    // WP9.2a-2: the gather cell keeps two cells from the refinery and off the ore, and every unit is gathered
    // (measured, docs/rules/ai.md "The start-site advantage").
    assert_eq!((a.gather_refinery_gap, a.gather_everyone), (2, true));
    assert!(a.gather_rules_on());
    // WP9.2b-1: the counter mix (docs/rules/ai.md, "Counter mix (WP9.2b-1)"): the shipped value from the 96-game duels.
    assert_eq!((a.counter_permille, a.intel_ticks), (0, 3000));
    assert_eq!(a.counter_on(), a.counter_permille != 0);
    // WP9.3a-1: escalation and the harvester threat (docs/rules/ai.md, "Escalation and the harvester threat (WP9.3a-1)").
    assert_eq!(
        (a.escalate_permille, a.attack_value_max, a.harvester_threat),
        (0, 0, false)
    );
    assert_eq!(a.escalate_on(), a.escalate_permille != 0);
    assert_eq!(p.factions.len(), 2);
    let mix = roles(&[("rifleman", 4), ("rocket_trooper", 2), ("light_tank", 3)]);
    let meridian = &p.factions[0];
    assert_eq!(meridian.faction, Faction::Meridian);
    assert_eq!(
        meridian.build_order,
        roles(&[
            ("power_plant", 1),
            ("refinery", 1),
            ("vehicle_factory", 1),
            ("barracks", 1),
            ("power_plant", 2),
            ("refinery", 2),
        ])
    );
    assert_eq!(meridian.unit_mix, mix);
    assert_eq!(meridian.scout.as_deref(), Some("scout"));
    let veyran = &p.factions[1];
    assert_eq!(veyran.faction, Faction::Veyran);
    assert_eq!(
        veyran.build_order,
        roles(&[
            ("power_plant", 1),
            ("refinery", 1),
            ("vehicle_factory", 1),
            ("barracks", 1),
            ("power_plant", 2),
            ("refinery", 2),
        ])
    );
    assert_eq!(veyran.unit_mix, mix);
    assert_eq!(veyran.scout.as_deref(), Some("scout"));
}

#[test]
fn the_shipped_profile_fits_the_shipped_definitions() {
    AiProfile::embedded().check(&UnitDefs::embedded()).unwrap();
}

#[test]
fn every_number_is_checked_at_both_ends_when_the_file_is_read() {
    // (the text in the shipped file, the name the error mentions, the values just outside the range).
    let table: [(&str, &str, [&str; 2]); 45] = [
        ("lane: 1", "economy.lane", ["5", "5"]),
        (
            "refinery_apron: (3, 5)",
            "refinery_apron",
            ["(3, 0)", "(11, 5)"],
        ),
        (
            "factory_apron: (1, 3)",
            "factory_apron",
            ["(2, 3)", "(1, 10)"],
        ),
        ("think_interval: 10", "think_interval", ["0", "601"]),
        ("power_margin: 20", "power_margin", ["1001", "1001"]),
        (
            "harvesters_per_refinery: 2",
            "harvesters_per_refinery",
            ["0", "9"],
        ),
        ("reserve: 300", "economy.reserve", ["1000001", "1000001"]),
        ("max_parallel_builds: 1", "max_parallel_builds", ["0", "5"]),
        ("silo_percent: 90", "silo_percent", ["0", "101"]),
        (
            "repair_below_percent: 70",
            "repair_below_percent",
            ["0", "101"],
        ),
        ("blocked_ticks: 600", "blocked_ticks", ["0", "72001"]),
        ("placement_cap: 32", "placement_cap", ["0", "65537"]),
        ("attack_value: 2000", "attack_value", ["0", "1000001"]),
        ("max_wait: 12000", "max_wait", ["0", "72001"]),
        ("min_units: 4", "min_units", ["0", "1001"]),
        (
            "first_attack_tick: 2400",
            "first_attack_tick",
            ["72001", "72001"],
        ),
        ("defend_ticks: 400", "defend_ticks", ["0", "72001"]),
        ("arrive_radius: 6", "arrive_radius", ["0", "33"]),
        ("attack_patience: 2400", "attack_patience", ["0", "72001"]),
        (
            "army_floor_value: 2000",
            "army_floor_value",
            ["1000001", "1000001"],
        ),
        ("gather_distance: 10", "gather_distance", ["0", "65"]),
        ("max_queue: 2", "economy.max_queue", ["0", "6"]),
        ("gather_radius: 8", "gather_radius", ["0", "33"]),
        ("gather_group: 19", "gather_group", ["0", "65"]),
        ("gather_tries: 3", "gather_tries", ["0", "11"]),
        ("resend_ticks: 120", "resend_ticks", ["0", "72001"]),
        ("scouts_max: 2", "scouts_max", ["5", "5"]),
        ("scout_tick: 600", "scout_tick", ["72001", "72001"]),
        ("scout_patience: 1200", "scout_patience", ["0", "72001"]),
        ("scout_retry: 3000", "scout_retry", ["0", "72001"]),
        (
            "(\"barracks\", 1)",
            "count",
            ["(\"barracks\", 0)", "(\"barracks\", 33)"],
        ),
        (
            "(\"rifleman\", 4)",
            "weight",
            ["(\"rifleman\", 0)", "(\"rifleman\", 1001)"],
        ),
        ("stagger: 3,", "stagger", ["stagger: 0,", "stagger: 5,"]),
        (
            "home_guard_permille: 0",
            "home_guard_permille",
            ["901", "901"],
        ),
        ("stage_distance: 14", "stage_distance", ["65", "65"]),
        ("stage_permille: 700", "stage_permille", ["0", "1001"]),
        ("stage_patience: 1800", "stage_patience", ["0", "72001"]),
        (
            "reinforce_value: 1000",
            "reinforce_value",
            ["1000001", "1000001"],
        ),
        (
            "defend_ratio_permille: 1500",
            "defend_ratio_permille",
            ["100001", "100001"],
        ),
        (
            "timing_jitter_permille: 0",
            "timing_jitter_permille",
            ["901", "901"],
        ),
        (
            "gather_refinery_gap: 2",
            "gather_refinery_gap",
            ["17", "255"],
        ),
        ("counter_permille: 0", "counter_permille", ["2001", "65535"]),
        ("intel_ticks: 3000", "intel_ticks", ["99", "60001"]),
        (
            "escalate_permille: 0",
            "escalate_permille",
            ["2001", "65535"],
        ),
        (
            "attack_value_max: 0",
            "attack_value_max",
            ["1000001", "4294967295"],
        ),
    ];
    for (from, name, bad) in table {
        let key = from.split(':').next().unwrap();
        for value in bad {
            let to = if from.starts_with('(') || from.ends_with(',') {
                value.to_string()
            } else {
                format!("{key}: {value}")
            };
            refused(&edited(from, &to), name);
        }
    }
    // The limits themselves are fine.
    AiProfile::from_ron(&edited("think_interval: 10", "think_interval: 600")).unwrap();
    AiProfile::from_ron(&edited("reserve: 300", "reserve: 1000000")).unwrap();
    // A stagger that lets two of eight players think together: 10 / gcd(10, 5) = 2.
    refused(&edited("stagger: 3", "stagger: 5"), "stagger");
    refused(&edited("name: \"normal\"", "name: \" \""), "name");
    refused(&edited("stagger: 3,", "stagger: 3, extra: 1,"), "extra");
}

#[test]
fn a_profile_without_the_base_numbers_of_wp9_1b_reads_with_the_defaults() {
    // The frozen copies of earlier scenarios (ai_fog_defs/normal.ron) were written before the lane and the
    // aprons existed and must keep reading.
    let old = EMBEDDED_NORMAL
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !(t.starts_with("lane:")
                || t.starts_with("refinery_apron:")
                || t.starts_with("factory_apron:"))
        })
        .collect::<Vec<_>>()
        .join("\n");
    let p = AiProfile::from_ron(&old).unwrap();
    assert_eq!(
        (
            p.economy.lane,
            p.economy.refinery_apron,
            p.economy.factory_apron
        ),
        (DEFAULT_LANE, DEFAULT_REFINERY_APRON, DEFAULT_FACTORY_APRON)
    );
    let frozen = include_str!("../../../../assets/scenarios/ai_fog_defs/normal.ron");
    assert_eq!(AiProfile::from_ron(frozen).unwrap().economy.lane, 1);
}

#[test]
fn a_profile_without_the_numbers_of_wp9_1c_1_reads_with_the_defaults() {
    // The frozen profile of ai_fog_defs was written before WP9.1c-1: no production or scout number, no scout.
    let frozen = include_str!("../../../../assets/scenarios/ai_fog_defs/normal.ron");
    let p = AiProfile::from_ron(frozen).unwrap();
    assert_eq!(p.economy.max_queue, DEFAULT_MAX_QUEUE);
    let a = p.army;
    assert_eq!(
        (
            a.gather_radius,
            a.gather_group,
            a.gather_tries,
            a.resend_ticks,
            a.scouts_max,
            a.scout_tick,
            a.scout_patience,
            a.scout_retry
        ),
        (
            DEFAULT_GATHER_RADIUS,
            DEFAULT_GATHER_GROUP,
            DEFAULT_GATHER_TRIES,
            DEFAULT_RESEND_TICKS,
            DEFAULT_SCOUTS_MAX,
            DEFAULT_SCOUT_TICK,
            DEFAULT_SCOUT_PATIENCE,
            DEFAULT_SCOUT_RETRY
        )
    );
    // The defaults as literals.
    assert_eq!(
        (
            DEFAULT_MAX_QUEUE,
            DEFAULT_GATHER_RADIUS,
            DEFAULT_GATHER_GROUP,
            DEFAULT_GATHER_TRIES
        ),
        (2, 8, 19, 3)
    );
    assert_eq!(
        (
            DEFAULT_RESEND_TICKS,
            DEFAULT_SCOUTS_MAX,
            DEFAULT_SCOUT_TICK,
            DEFAULT_SCOUT_PATIENCE,
            DEFAULT_SCOUT_RETRY
        ),
        (120, 2, 600, 1200, 3000)
    );
    assert!(p.factions.iter().all(|f| f.scout.is_none()));
    // WP9.1c-2: the attack numbers and the floor read with their defaults too (no floor).
    assert_eq!(
        (a.arrive_radius, a.attack_patience, a.army_floor_value),
        (
            DEFAULT_ARRIVE_RADIUS,
            DEFAULT_ATTACK_PATIENCE,
            DEFAULT_ARMY_FLOOR_VALUE
        )
    );
    assert_eq!(
        (
            DEFAULT_ARRIVE_RADIUS,
            DEFAULT_ATTACK_PATIENCE,
            DEFAULT_ARMY_FLOOR_VALUE
        ),
        (6, 2400, 0)
    );
    // The frozen profiles of the WP9.1b scenarios have no unit mix and no scout.
    for name in [
        "ai_base",
        "ai_economy",
        "ai_rebuild",
        "ai_deadlock",
        "ai_fog",
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../assets/scenarios/{name}_defs/normal.ron"));
        let p = AiProfile::from_ron(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert!(
            p.factions
                .iter()
                .all(|f| f.unit_mix.is_empty() && f.scout.is_none()),
            "{name}"
        );
    }
}

#[test]
fn an_empty_unit_mix_is_a_profile_that_makes_no_units() {
    meridian(&BASE, &[]).check(&UnitDefs::embedded()).unwrap();
    // The shipped text with line endings made `\n` (a Windows checkout has `\r\n`), the Meridian mix and scout
    // cut out.
    let shipped = EMBEDDED_NORMAL.replace("\r\n", "\n");
    let from = "unit_mix: [(\"rifleman\", 4), (\"rocket_trooper\", 2), (\"light_tank\", 3)],\n            scout: Some(\"scout\"),\n        ),\n        (\n            faction: Veyran";
    assert!(shipped.contains(from));
    let text = shipped.replacen(
        from,
        "unit_mix: [],\n        ),\n        (\n            faction: Veyran",
        1,
    );
    let p = AiProfile::from_ron(&text).unwrap();
    assert!(p.factions[0].unit_mix.is_empty() && p.factions[0].scout.is_none());
    p.check(&UnitDefs::embedded()).unwrap();
}

#[test]
fn the_scout_is_checked_like_a_unit_of_the_mix() {
    let with = |role: &str| {
        let mut p = meridian(&BASE, &[("rifleman", 1)]);
        p.factions[0].scout = Some(role.to_string());
        p
    };
    with("scout").check(&UnitDefs::embedded()).unwrap();
    refused_check(&with("no_such_role"), "scout (no_such_role): no such role");
    // WP9.2b-1: the scout kind is never tallied by the counter mix, so it may not be a role of the mix too.
    refused_check(
        &with("rifleman"),
        "scout (rifleman): the scout is also a role of the unit mix",
    );
    refused_check(&with("power_plant"), "only infantry and vehicles");
    refused_check(&with("harvester"), "harvesters");
    // The scout comes out of a barracks, which the list must have.
    let mut p = meridian(&[("power_plant", 1)], &[]);
    p.factions[0].scout = Some("scout".to_string());
    refused_check(&p, "InfantryFactory missing");
    // It may not also be a role of the mix (WP9.2b-1; it was allowed before).
    let mut p = meridian(&BASE, &[("scout", 1)]);
    p.factions[0].scout = Some("scout".to_string());
    refused_check(
        &p,
        "scout (scout): the scout is also a role of the unit mix",
    );
}

#[test]
fn the_faction_sections_are_checked() {
    refused(
        &edited("faction: Veyran", "faction: Meridian"),
        "two sections",
    );
    refused(&edited("faction: Veyran", "faction: Neutral"), "Neutral");
}

/// The shipped profile with the Meridian build order and mix replaced.
fn meridian(build: &[(&str, u16)], mix: &[(&str, u16)]) -> AiProfile {
    let mut p = AiProfile::embedded();
    p.factions[0].build_order = roles(build);
    p.factions[0].unit_mix = roles(mix);
    p
}

fn refused_check(p: &AiProfile, what: &str) {
    let e = p.check(&UnitDefs::embedded()).unwrap_err().to_string();
    assert!(e.contains(what), "{e:?} should mention {what:?}");
}

const BASE: [(&str, u16); 3] = [("power_plant", 1), ("refinery", 1), ("barracks", 1)];

#[test]
fn a_small_profile_checks() {
    meridian(&BASE, &[("rifleman", 1)])
        .check(&UnitDefs::embedded())
        .unwrap();
}

#[test]
fn the_roles_are_checked_against_the_definitions() {
    let mix = [("rifleman", 1)];
    let with = |extra: (&str, u16)| {
        let mut b = BASE.to_vec();
        b.push(extra);
        meridian(&b, &mix)
    };
    refused_check(&with(("no_such_role", 1)), "no such role");
    // Open to Veyran only.
    refused_check(&with(("fortified_bunker", 1)), "not open to Meridian");
    refused_check(&with(("rifleman", 1)), "not a structure");
    // The base anchor cannot be built.
    refused_check(&with(("construction_center", 1)), "cannot be built");
    refused_check(&meridian(&BASE, &[("no_such_role", 1)]), "no such role");
    refused_check(
        &meridian(&BASE, &[("sniper", 1), ("sniper", 2)]),
        "listed twice",
    );
    refused_check(&meridian(&BASE, &[("medic", 1)]), "not open to Meridian");
    refused_check(
        &meridian(&BASE, &[("power_plant", 1)]),
        "only infantry and vehicles",
    );
    refused_check(&meridian(&BASE, &[("harvester", 1)]), "harvesters");
}

#[test]
fn a_prerequisite_must_be_earlier_in_the_list() {
    let mix = [("rifleman", 1)];
    // The tower needs the barracks, which stands first in BASE; before it, it is refused.
    refused_check(
        &meridian(
            &[("power_plant", 1), ("defence_tower", 1), ("barracks", 1)],
            &mix,
        ),
        "prerequisite \"barracks\"",
    );
    // The advanced defences need the tower and the radar.
    let mut b = BASE.to_vec();
    b.extend([("defence_tower", 1), ("advanced_defences", 1)]);
    refused_check(&meridian(&b, &mix), "prerequisite \"radar\"");
}

#[test]
fn a_repeated_role_asks_for_more_each_time() {
    let mut b = BASE.to_vec();
    b.push(("power_plant", 1));
    refused_check(
        &meridian(&b, &[("rifleman", 1)]),
        "which must be above the 1 before",
    );
}

#[test]
fn a_unit_needs_its_factory_and_what_it_requires_in_the_list() {
    // The light tank is built by a vehicle factory, which BASE does not have.
    refused_check(
        &meridian(&BASE, &[("light_tank", 1)]),
        "VehicleFactory missing",
    );
    let mut b = BASE.to_vec();
    b.push(("vehicle_factory", 1));
    meridian(&b, &[("light_tank", 1)])
        .check(&UnitDefs::embedded())
        .unwrap();
}

/// The timing jitter of the shipped profile (permille), chosen by measurement (docs/rules/ai.md "Groups").
const JITTER: u16 = 0;

#[test]
fn a_profile_without_the_numbers_of_wp9_2a_reads_with_them_off() {
    // The frozen profiles of the earlier scenarios were written before the groups: every number of WP9.2a is
    // absent, and reads as the value that switches its rule off (the staging threshold and patience have
    // defaults but act only with a staging distance).
    for frozen in [
        include_str!("../../../../assets/scenarios/ai_fog_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_vs_passive_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_raid_defs/normal.ron"),
    ] {
        let a = AiProfile::from_ron(frozen).unwrap().army;
        assert_eq!(
            (
                a.home_guard_permille,
                a.stage_distance,
                a.reinforce_value,
                a.defend_ratio_permille,
                a.timing_jitter_permille
            ),
            (0, 0, 0, 0, 0)
        );
        assert_eq!(
            (a.stage_permille, a.stage_patience),
            (DEFAULT_STAGE_PERMILLE, DEFAULT_STAGE_PATIENCE)
        );
        assert_eq!((DEFAULT_STAGE_PERMILLE, DEFAULT_STAGE_PATIENCE), (700, 600));
        assert!(!a.groups_on());
    }
    // Any one of them makes `groups_on` true.
    let mut a = AiProfile::from_ron(include_str!(
        "../../../../assets/scenarios/ai_fog_defs/normal.ron"
    ))
    .unwrap()
    .army;
    for set in [
        |a: &mut ArmyRules| a.home_guard_permille = 1,
        |a: &mut ArmyRules| a.stage_distance = 1,
        |a: &mut ArmyRules| a.reinforce_value = 1,
        |a: &mut ArmyRules| a.defend_ratio_permille = 1,
        |a: &mut ArmyRules| a.timing_jitter_permille = 1,
    ] {
        let mut b = a;
        set(&mut b);
        assert!(b.groups_on());
    }
    a.stage_patience = 1;
    assert!(!a.groups_on(), "the patience alone does nothing");
}

#[test]
fn a_profile_without_the_numbers_of_wp9_2a_2_reads_with_them_off() {
    // The frozen profiles were written before the gather rules: the two numbers are absent and read as the value
    // that switches the rule off, and `gather_rules_on` is false (the digest keeps its old layout).
    for frozen in [
        include_str!("../../../../assets/scenarios/ai_fog_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_vs_passive_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_raid_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_raid_guard_defs/normal.ron"),
    ] {
        let a = AiProfile::from_ron(frozen).unwrap().army;
        assert_eq!((a.gather_refinery_gap, a.gather_everyone), (0, false));
        assert!(!a.gather_rules_on());
    }
    // Either one makes it true.
    let mut a = AiProfile::embedded().army;
    a.gather_refinery_gap = 0;
    a.gather_everyone = false;
    assert!(!a.gather_rules_on());
    let mut b = a;
    b.gather_refinery_gap = 1;
    assert!(b.gather_rules_on());
    let mut c = a;
    c.gather_everyone = true;
    assert!(c.gather_rules_on());
}

#[test]
fn with_staging_on_the_stage_patience_must_be_below_the_attack_patience() {
    // The shipped profile: staging on, 1800 below 2400.
    let shipped = AiProfile::embedded().army;
    assert!(shipped.stage_distance > 0 && shipped.stage_patience < shipped.attack_patience);
    // Equal or above: refused, since the attack could end while it stages.
    refused(
        &edited("stage_patience: 1800", "stage_patience: 2400"),
        "stage_patience",
    );
    refused(
        &edited("stage_patience: 1800", "stage_patience: 5000"),
        "stage_patience",
    );
    AiProfile::from_ron(&edited("stage_patience: 1800", "stage_patience: 2399")).unwrap();
    // With staging off the patience is not read, so it is not compared.
    let off = edited("stage_distance: 14", "stage_distance: 0")
        .replace("stage_patience: 1800", "stage_patience: 5000");
    AiProfile::from_ron(&off).unwrap();
}

#[test]
fn a_profile_without_the_numbers_of_wp9_2b_1_reads_with_the_counter_mix_off() {
    // The frozen profiles were written before the counter mix: the numbers are absent and read as off, with the
    // default memory, which is read (and hashed) only with the rule on.
    for frozen in [
        include_str!("../../../../assets/scenarios/ai_fog_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_vs_passive_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_raid_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_raid_guard_defs/normal.ron"),
    ] {
        let a = AiProfile::from_ron(frozen).unwrap().army;
        assert_eq!(
            (a.counter_permille, a.intel_ticks),
            (0, DEFAULT_INTEL_TICKS)
        );
        assert!(!a.counter_on());
    }
    assert_eq!(DEFAULT_INTEL_TICKS, 3000);
    // The limits themselves are fine.
    let mut p = AiProfile::embedded();
    for (permille, ticks) in [(0u16, 100u32), (2000, 60_000), (1, 3000)] {
        p.army.counter_permille = permille;
        p.army.intel_ticks = ticks;
        assert!(p.check(&UnitDefs::embedded()).is_ok(), "{permille} {ticks}");
    }
}

#[test]
fn a_profile_without_the_numbers_of_wp9_3a_1_reads_with_both_rules_off() {
    // The frozen profiles were written before escalation and the harvester threat: the numbers are absent and read as off.
    for frozen in [
        include_str!("../../../../tools/sf_headless/tests/fixtures/normal_old.ron"),
        include_str!("../../../../tools/sf_headless/tests/fixtures/normal_9_2a2.ron"),
    ] {
        let a = AiProfile::from_ron(frozen).unwrap().army;
        assert_eq!(
            (a.escalate_permille, a.attack_value_max, a.harvester_threat),
            (0, 0, false)
        );
        assert!(!a.escalate_on());
    }
}

#[test]
fn the_cap_may_not_sit_below_the_first_wave() {
    // The shipped attack value is 2,000. Set, the cap is at least that: equal is fine, one below is refused, 0 is no cap.
    assert_eq!(AiProfile::embedded().army.attack_value, 2000);
    let with = |cap: u32| edited("attack_value_max: 0", &format!("attack_value_max: {cap}"));
    AiProfile::from_ron(&with(2000)).unwrap();
    AiProfile::from_ron(&with(1_000_000)).unwrap();
    refused(&with(1999), "attack_value_max");
    refused(&with(1), "attack_value_max");
    AiProfile::from_ron(&with(0)).unwrap();
}

// ---- WP9.4a: the difficulty levels ---------------------------------------------------------------------------------

const EASY: &str = include_str!("../../../../assets/ai/easy.ron");
const HARD: &str = include_str!("../../../../assets/ai/hard.ron");

fn goals(p: &AiProfile, i: usize) -> Vec<(&str, u32)> {
    p.factions[i]
        .build_order
        .iter()
        .map(|(r, n)| (r.as_str(), u32::from(*n)))
        .collect()
}

#[test]
fn easy_and_hard_load_and_change_only_the_numbers_the_level_names() {
    // A profile file must read and pass every range check, and `deny_unknown_fields` makes a misspelt number an error.
    let normal = AiProfile::embedded();
    let easy = AiProfile::from_ron(EASY).unwrap();
    let hard = AiProfile::from_ron(HARD).unwrap();
    assert_eq!((easy.name.as_str(), hard.name.as_str()), ("easy", "hard"));

    // easy: the literals of the file (start values of WP9.4a) ...
    assert_eq!((easy.think_interval, easy.stagger), (40, 3));
    let (e, a) = (&easy.economy, &easy.army);
    assert_eq!(
        (
            e.max_parallel_builds,
            e.max_queue,
            e.harvesters_per_refinery,
            e.repair_below_percent
        ),
        (1, 1, 2, 40)
    );
    assert_eq!(
        (
            a.first_attack_tick,
            a.max_wait,
            a.attack_value,
            a.scouts_max
        ),
        (6000, 18_000, 2000, 1)
    );
    assert_eq!(
        (a.stage_distance, a.reinforce_value, a.defend_ratio_permille),
        (0, 0, 1000)
    );
    assert_eq!((a.escalate_permille, a.attack_value_max), (0, 0));
    // ... the list of normal without the second refinery, for both factions ...
    for i in 0..2 {
        assert_eq!(
            goals(&easy, i),
            [
                ("power_plant", 1),
                ("refinery", 1),
                ("vehicle_factory", 1),
                ("barracks", 1),
                ("power_plant", 2)
            ]
        );
    }
    // ... and nothing else differs from normal.
    let mut expected = normal.clone();
    expected.name = "easy".to_string();
    expected.think_interval = 40;
    expected.economy.max_queue = 1;
    expected.economy.repair_below_percent = 40;
    expected.army.max_wait = 18_000;
    expected.army.first_attack_tick = 6000;
    expected.army.stage_distance = 0;
    expected.army.reinforce_value = 0;
    expected.army.defend_ratio_permille = 1000;
    expected.army.scouts_max = 1;
    for f in &mut expected.factions {
        f.build_order.pop();
    }
    assert_eq!(easy, expected);

    // hard.
    assert_eq!((hard.think_interval, hard.stagger), (20, 3));
    let (e, a) = (&hard.economy, &hard.army);
    assert_eq!(
        (
            e.max_parallel_builds,
            e.max_queue,
            e.harvesters_per_refinery,
            e.repair_below_percent
        ),
        (1, 3, 3, 85)
    );
    assert_eq!(
        (a.first_attack_tick, a.max_wait, a.attack_value),
        (2400, 10_750, 2000)
    );
    assert_eq!((a.escalate_permille, a.attack_value_max), (250, 8000));
    assert!(!a.harvester_threat);
    assert_eq!(goals(&hard, 0), goals(&normal, 0));
    let mut expected = normal;
    expected.name = "hard".to_string();
    expected.think_interval = 20;
    expected.economy.max_queue = 3;
    expected.economy.harvesters_per_refinery = 3;
    expected.economy.repair_below_percent = 85;
    expected.army.max_wait = 10_750;
    expected.army.escalate_permille = 250;
    expected.army.attack_value_max = 8000;
    assert_eq!(hard, expected);
}

#[test]
fn the_think_interval_of_easy_is_inside_the_limits_and_keeps_the_players_apart() {
    // The value read from the shipped file, not a literal: it is allowed, and interval / gcd(interval, stagger) >= 8
    // players (40 / gcd(40, 3) = 40; an interval of 5 would not do).
    let easy = AiProfile::from_ron(EASY).unwrap();
    assert!(easy.think_interval <= MAX_THINK_INTERVAL);
    assert!(easy.think_interval / gcd(easy.think_interval, easy.stagger) >= MAX_PLAYERS);
    let with = |from: &str, to: &str| AiProfile::from_ron(&EASY.replacen(from, to, 1));
    assert!(with("think_interval: 40", "think_interval: 5").is_err());
    assert!(with("think_interval: 40", "think_interval: 601").is_err());
    assert!(with("stagger: 3,", "stagger: 3, bogus: 1,").is_err());
}

/// WP9.3e-1: the formation march and the staging search read as off when left out, are range-checked, and need staging.
#[test]
fn the_numbers_of_wp9_3e_1_are_off_when_left_out_checked_and_need_staging() {
    // The frozen profiles written before them read as off.
    for frozen in [
        include_str!("../../../../assets/scenarios/ai_fog_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_vs_passive_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_harvest_raid_defs/normal.ron"),
    ] {
        let a = AiProfile::from_ron(frozen).unwrap().army;
        assert_eq!((a.march_break_radius, a.stage_search), (0, false));
        assert!(!a.cohesion_on());
    }
    // Either one makes `cohesion_on` true.
    let mut a = AiProfile::embedded().army;
    a.march_break_radius = 0;
    a.stage_search = false;
    assert!(!a.cohesion_on());
    let mut b = a;
    b.march_break_radius = 1;
    assert!(b.cohesion_on());
    let mut c = a;
    c.stage_search = true;
    assert!(c.cohesion_on());
    // Written in a profile with staging on: read as written, 0 to 32.
    let p = AiProfile::from_ron(&edited(
        "stage_distance: 14,",
        "stage_distance: 14, march_break_radius: 32, stage_search: true,",
    ))
    .unwrap();
    assert_eq!((p.army.march_break_radius, p.army.stage_search), (32, true));
    refused(
        &edited(
            "stage_distance: 14,",
            "stage_distance: 14, march_break_radius: 33,",
        ),
        "march_break_radius",
    );
    // With staging off neither does anything, so a profile that sets one is refused.
    for extra in ["march_break_radius: 8,", "stage_search: true,"] {
        refused(
            &edited(
                "stage_distance: 14,",
                &format!("stage_distance: 0, {extra}"),
            ),
            "stage_distance",
        );
    }
    AiProfile::from_ron(&edited(
        "stage_distance: 14,",
        "stage_distance: 0, march_break_radius: 0, stage_search: false,",
    ))
    .unwrap();
}

/// WP9.4b-2: the unfair level plays hard's numbers under its own name (the cheat is the income bonus of
/// `ai_bonus.ron`, credits only): every number of `unfair.ron` is hard's, so a tuning of the unfair level cannot
/// hide in the profile and a later change of hard has to be made in both files on purpose.
#[test]
fn the_unfair_profile_is_the_hard_profile_under_another_name() {
    let hard = AiProfile::from_ron(HARD).unwrap();
    let unfair = AiProfile::from_ron(include_str!("../../../../assets/ai/unfair.ron")).unwrap();
    assert_eq!(unfair.name, "unfair");
    let mut expected = hard;
    expected.name = "unfair".to_string();
    assert_eq!(unfair, expected);
}

/// WP9.6a: the three direction-free switches read as off when left out (every shipped level and every frozen
/// profile), read as written when set, and `facing_on` is the army half of them.
#[test]
fn the_direction_free_switches_are_off_when_left_out_and_read_as_written() {
    for text in [
        include_str!("../../../../assets/ai/normal.ron"),
        include_str!("../../../../assets/ai/easy.ron"),
        include_str!("../../../../assets/ai/hard.ron"),
        include_str!("../../../../assets/ai/unfair.ron"),
        include_str!("../../../../assets/scenarios/ai_fog_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_vs_passive_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_harvest_raid_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_vs_passive_easy_defs/easy.ron"),
        include_str!("../../../../assets/scenarios/ai_vs_passive_hard_defs/hard.ron"),
    ] {
        let p = AiProfile::from_ron(text).unwrap();
        assert!(!p.economy.placement_facing, "{}", p.name);
        assert!(!p.army.gather_facing, "{}", p.name);
        assert!(!p.army.scout_facing, "{}", p.name);
        assert!(!p.army.facing_on());
    }
    let p = AiProfile::from_ron(&edited(
        "max_queue: 2,",
        "max_queue: 2, placement_facing: true,",
    ))
    .unwrap();
    assert!(p.economy.placement_facing);
    assert!(!p.army.facing_on());
    let p = AiProfile::from_ron(&edited(
        "harvester_threat: false,",
        "harvester_threat: false, gather_facing: true,",
    ))
    .unwrap();
    assert!((p.army.gather_facing, p.army.scout_facing) == (true, false) && p.army.facing_on());
    let p = AiProfile::from_ron(&edited(
        "harvester_threat: false,",
        "harvester_threat: false, scout_facing: true,",
    ))
    .unwrap();
    assert!((p.army.gather_facing, p.army.scout_facing) == (false, true) && p.army.facing_on());
}

/// WP9.7a: `patience_per_cell` is 45 in the four shipped profiles, 0 (off) when a profile leaves it out, and 0 to 1000.
#[test]
fn the_march_patience_of_wp9_7a_is_shipped_at_45_off_when_left_out_and_range_checked() {
    for text in [
        include_str!("../../../../assets/ai/normal.ron"),
        include_str!("../../../../assets/ai/easy.ron"),
        include_str!("../../../../assets/ai/hard.ron"),
        include_str!("../../../../assets/ai/unfair.ron"),
    ] {
        let a = AiProfile::from_ron(text).unwrap().army;
        assert_eq!((a.attack_patience, a.patience_per_cell), (2400, 45));
    }
    let frozen = include_str!("../../../../assets/scenarios/ai_vs_passive_defs/normal.ron");
    assert_eq!(
        AiProfile::from_ron(frozen).unwrap().army.patience_per_cell,
        0
    );
    let with = |n: &str| {
        edited(
            "patience_per_cell: 45,",
            &format!("patience_per_cell: {n},"),
        )
    };
    for n in [0u32, 1000] {
        let p = AiProfile::from_ron(&with(&n.to_string())).unwrap();
        assert_eq!(p.army.patience_per_cell, n);
    }
    refused(&with("1001"), "patience_per_cell");
}

/// WP9.7b: `rescue_wide` is on in the four shipped profiles and off when a profile leaves it out.
#[test]
fn the_wider_rescue_of_wp9_7b_is_on_in_the_shipped_levels_and_off_when_left_out() {
    for text in [
        include_str!("../../../../assets/ai/normal.ron"),
        include_str!("../../../../assets/ai/easy.ron"),
        include_str!("../../../../assets/ai/hard.ron"),
        include_str!("../../../../assets/ai/unfair.ron"),
    ] {
        assert!(AiProfile::from_ron(text).unwrap().economy.rescue_wide);
    }
    for frozen in [
        include_str!("../../../../assets/scenarios/ai_rebuild_defs/normal.ron"),
        include_str!("../../../../assets/scenarios/ai_vs_passive_defs/normal.ron"),
    ] {
        assert!(!AiProfile::from_ron(frozen).unwrap().economy.rescue_wide);
    }
    let p = AiProfile::from_ron(&edited("rescue_wide: true,", "rescue_wide: false,")).unwrap();
    assert!(!p.economy.rescue_wide);
}
