//! WP13.3b-2: a save file of world format 6 is migrated to format 7 when it is loaded (`sf_sim::save::migrate`,
//! `docs/rules/save.md`, "Migration"). The input is the committed v6 file `tests/fixtures/ai_raid_970_v6.sfsave`
//! (self-made, see `tests/fixtures/README.md`); never rewritten.

mod common;

use std::borrow::Cow;

use common::saves::expected;
use common::scenario_path;
use sf_headless::run::{RunOptions, resume, run_saving};
use sf_headless::savefile::{self, Identity, SaveFileError, read_header};
use sf_headless::scenario::Scenario;
use sf_math::hash::Fnv1a64;
use sf_sim::save::{FORMAT_VERSION, OLDEST_FORMAT, SaveError, migrate};

fn scenario() -> Scenario {
    Scenario::load(&scenario_path("ai_raid.ron")).unwrap()
}

fn v6_file() -> Vec<u8> {
    std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/ai_raid_970_v6.sfsave"),
    )
    .unwrap()
}

/// The sections of a save file: tag and body, between the 8 head bytes and the 8 hash bytes.
fn sections(bytes: &[u8]) -> Vec<(u8, Vec<u8>)> {
    let mut out = Vec::new();
    let mut at = 8;
    while at < bytes.len() - 8 {
        let len = u32::from_le_bytes(bytes[at + 1..at + 5].try_into().unwrap()) as usize;
        out.push((bytes[at], bytes[at + 5..at + 5 + len].to_vec()));
        at += 5 + len;
    }
    out
}

fn body_of(bytes: &[u8], tag: u8) -> Vec<u8> {
    sections(bytes).into_iter().find(|s| s.0 == tag).unwrap().1
}

/// `bytes` with `change` applied to section `tag`, the trailer hash written again.
fn edited(bytes: &[u8], tag: u8, change: impl Fn(&mut Vec<u8>)) -> Vec<u8> {
    let mut out = bytes[..8].to_vec();
    for (t, mut body) in sections(bytes) {
        if t == tag {
            change(&mut body);
        }
        out.push(t);
        out.extend_from_slice(&u32::try_from(body.len()).unwrap().to_le_bytes());
        out.extend_from_slice(&body);
    }
    let mut h = Fnv1a64::new();
    h.write_bytes(&out);
    out.extend_from_slice(&h.finish().to_le_bytes());
    out
}

/// The save file of `ai_raid` at tick 970 written by this build (format 7), and the world's own save in it.
fn v7_file() -> Vec<u8> {
    let scenario = scenario();
    let fresh = scenario.build_fresh_world().unwrap();
    let identity = Identity::of_scenario(&scenario, &fresh);
    let mut bytes = None;
    let options = RunOptions {
        ticks: 971,
        every: 1000,
    };
    run_saving(
        &scenario,
        &options,
        |p| {
            if p.world.tick().0 == 970 {
                bytes = Some(savefile::write(&identity, p.world, p.ais, p.log).unwrap());
            }
        },
        |_, _| {},
    )
    .unwrap();
    bytes.unwrap()
}

fn load(bytes: &[u8]) -> Result<savefile::Loaded, SaveFileError> {
    let scenario = scenario();
    let fresh = scenario.build_fresh_world().unwrap();
    let identity = Identity::of_scenario(&scenario, &fresh);
    savefile::load(bytes, &identity, fresh, scenario.ais.clone())
}

/// (a) The world of the v6 file, migrated, is byte for byte the world `World::save` of this build writes for
/// `ai_raid` at tick 970; a v7 world passes through borrowed.
#[test]
fn the_migrated_v6_world_is_the_v7_world_of_the_same_tick() {
    let v6_world = body_of(&v6_file(), b'W');
    assert_eq!(&v6_world[4..8], &6u32.to_le_bytes());
    let v7_world = body_of(&v7_file(), b'W');
    let migrated = migrate(&v6_world).unwrap();
    assert!(matches!(migrated, Cow::Owned(_)));
    assert!(migrated[..] == v7_world[..], "the migrated world");
    assert!(matches!(migrate(&v7_world), Ok(Cow::Borrowed(_))));
    assert_eq!((OLDEST_FORMAT, FORMAT_VERSION), (6, 7));
}

/// (b) The v6 file loads (its header keeps world format 6), resumes to the scenario's `.expected` pin, and saved
/// again at its tick it is byte for byte the v7 file of the same game.
#[test]
fn the_v6_file_loads_resumes_to_its_pin_and_resaves_as_v7() {
    let v6 = v6_file();
    let header = read_header(&v6).unwrap();
    assert_eq!(header.world_format, 6);
    let loaded = load(&v6).unwrap();
    assert_eq!(loaded.header.world_format, 6, "the file's own format");
    let scenario = scenario();
    let fresh = scenario.build_fresh_world().unwrap();
    let identity = Identity::of_scenario(&scenario, &fresh);
    let again = savefile::write(&identity, &loaded.world, &loaded.ais, &loaded.log).unwrap();
    assert!(again == v7_file(), "the resave is the v7 file");
    // `read_log` (the path of `--replay`) reads the v6 file to the header and log `load` gives; it never reads `W`.
    let (log_header, log) = savefile::read_log(&v6, &identity, fresh.rules_digest()).unwrap();
    assert_eq!(log_header, loaded.header);
    assert!(log == loaded.log, "the log");
    let options = RunOptions::for_scenario(&scenario);
    let resumed = resume(&scenario, &options, loaded, |_| {}, |_, _| {}).unwrap();
    assert_eq!(resumed.outcome.final_checksum, expected("ai_raid"));
}

/// (c) A world format older than 6 or newer than 7 is refused with its number: by `migrate` and `World::restore`
/// (the world layer) and by `read_header` and `load` (the file layer).
#[test]
fn world_formats_5_and_8_are_refused_with_their_messages() {
    let v6 = v6_file();
    let world = body_of(&v6, b'W');
    let scenario = scenario();
    for (v, word) in [(5u32, "5"), (8, "8")] {
        let mut w = world.clone();
        w[4..8].copy_from_slice(&v.to_le_bytes());
        assert_eq!(migrate(&w), Err(SaveError::Version(v)));
        assert_eq!(
            sf_sim::World::restore(scenario.build_fresh_world().unwrap(), &w).err(),
            Some(SaveError::Version(v))
        );
        assert_eq!(
            SaveError::Version(v).to_string(),
            format!("save format {word}, this build reads 7")
        );
        let file = edited(&v6, b'I', |i| {
            let n = i.len();
            i[n - 32..n - 28].copy_from_slice(&v.to_le_bytes());
        });
        let want = SaveFileError::Version {
            what: "world",
            found: v,
            reads: 7,
        };
        assert_eq!(read_header(&file), Err(want.clone()));
        assert_eq!(load(&file).err(), Some(want.clone()));
        assert_eq!(
            want.to_string(),
            format!("world format {word}, this build reads 6 to 7")
        );
        // Both copies changed: still refused by the copy in `I`, before the world is read.
        let both = edited(&file, b'W', |w| w[4..8].copy_from_slice(&v.to_le_bytes()));
        assert_eq!(load(&both).err(), Some(want));
    }
    // `World::restore` alone still reads format 7 only: the v6 world is refused there, `load` migrates first.
    assert_eq!(
        sf_sim::World::restore(scenario.build_fresh_world().unwrap(), &world).err(),
        Some(SaveError::Version(6))
    );
}

/// The copy of the world format in `I` must name the format of the world section: a v6 world under a v7 copy, or
/// a v7 world under a v6 copy, is refused.
#[test]
fn a_world_format_that_contradicts_its_copy_is_refused() {
    let v6 = v6_file();
    let file = edited(&v6, b'I', |i| {
        let n = i.len();
        i[n - 32..n - 28].copy_from_slice(&7u32.to_le_bytes());
    });
    assert_eq!(
        load(&file).err(),
        Some(SaveFileError::Inconsistent("the world format"))
    );
    let v7 = v7_file();
    let file = edited(&v7, b'I', |i| {
        let n = i.len();
        i[n - 32..n - 28].copy_from_slice(&6u32.to_le_bytes());
    });
    assert_eq!(
        load(&file).err(),
        Some(SaveFileError::Inconsistent("the world format"))
    );
}
