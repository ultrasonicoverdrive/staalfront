//! WP13.1h: a deterministic fuzz-style sweep over hand-made save files (`docs/rules/save.md`, "WP13.1h:
//! hand-made files").
//!
//! Real save files of several CI scenarios at several ticks are mutated in three places:
//!
//! * **world**: inside each section of the world's own save (section `W` of the file), handed straight to
//!   `World::restore` (a hand-made file also fixes the tick and checksum copies in section `I`, so the copy
//!   check of `savefile::load` is no defence here);
//! * **AI**: inside each AI's bytes, restored with `Ai::restore` next to the unmutated world;
//! * **file**: inside the container sections `I`, `A`, `L` and `H`, the trailer hash written again, through
//!   `savefile::load`.
//!
//! The mutations: the body of a section cut at a byte (the section length written to match), a fixed number of
//! seeded bit flips per section (a splitmix64 stream, no clock, no OS randomness), and two sections' bodies
//! swapped. Every mutated save must be refused with an error, or load and go on for [`STEPS`] ticks with its AIs
//! (`run::resume`, the production path) without a panic. The counts are printed; `panicked` must be 0.
//!
//! In every build a sample runs ([`sweep_in_every_build`]: three scenarios at tick 61, six cut points and six flips
//! per section); the full sweep (six scenarios at ticks 61, 197 and 401, every cut point, 64 flips per section) is
//! `full_sweep_release` (ignored: `cargo test --release -p sf_headless --test save_fuzz -- --ignored`).

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};

use common::scenario_path;
use sf_headless::run::{RunOptions, resume, run_saving};
use sf_headless::savefile::{self, Header, Identity, Loaded, read_header};
use sf_headless::scenario::Scenario;
use sf_math::hash::Fnv1a64;
use sf_sim::World;

/// Ticks a loaded mutated save goes on for.
const STEPS: u64 = 12;

/// The bytes before the first section of a world save: magic, version, rules digest, tick, section count.
const WORLD_HEAD: usize = 4 + 4 + 8 + 8 + 4;
/// The bytes before the first section of a save file: magic and version.
const FILE_HEAD: usize = 4 + 4;

/// splitmix64: a seeded stream, the same on every machine.
struct Stream(u64);

impl Stream {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// One section: its tag and its body.
#[derive(Clone)]
struct Section {
    tag: u8,
    body: Vec<u8>,
}

/// Splits `bytes[head..end]` into sections.
fn split(bytes: &[u8], head: usize, end: usize) -> Vec<Section> {
    let mut out = Vec::new();
    let mut at = head;
    while at < end {
        let tag = bytes[at];
        let mut len = [0u8; 4];
        len.copy_from_slice(&bytes[at + 1..at + 5]);
        let len = u32::from_le_bytes(len) as usize;
        out.push(Section {
            tag,
            body: bytes[at + 5..at + 5 + len].to_vec(),
        });
        at += 5 + len;
    }
    assert_eq!(at, end, "the sections fill the part");
    out
}

fn join(head: &[u8], sections: &[Section]) -> Vec<u8> {
    let mut out = head.to_vec();
    for s in sections {
        out.push(s.tag);
        out.extend_from_slice(&(s.body.len() as u32).to_le_bytes());
        out.extend_from_slice(&s.body);
    }
    out
}

fn file_hash(bytes: &[u8]) -> u64 {
    let mut h = Fnv1a64::new();
    h.write_bytes(bytes);
    h.finish()
}

/// A save file whose container sections are `sections`, with a new trailer.
fn seal(head: &[u8], sections: &[Section]) -> Vec<u8> {
    let mut out = join(head, sections);
    let h = file_hash(&out);
    out.extend_from_slice(&h.to_le_bytes());
    out
}

/// Every mutation of `sections` (all bodies), each handed to `try_one`. `cut_points` bounds the cut points per
/// section (`usize::MAX`: every one).
fn mutations(
    sections: &[Section],
    seed: u64,
    flips: usize,
    cut_points: usize,
    mut try_one: impl FnMut(&str, Vec<Section>),
) {
    let mut rng = Stream(seed);
    for (i, s) in sections.iter().enumerate() {
        let n = s.body.len();
        let step = if cut_points == usize::MAX || n <= cut_points {
            1
        } else {
            n.div_ceil(cut_points)
        };
        let mut k = 0;
        while k < n {
            let mut m = sections.to_vec();
            m[i].body.truncate(k);
            try_one("cut", m);
            k += step;
        }
        if n > 0 {
            for _ in 0..flips {
                let mut m = sections.to_vec();
                let at = rng.below(n);
                m[i].body[at] ^= 1 << rng.below(8);
                try_one("flip", m);
            }
        }
        if i + 1 < sections.len() {
            let mut m = sections.to_vec();
            let b = m[i + 1].body.clone();
            m[i + 1].body = std::mem::replace(&mut m[i].body, b);
            try_one("swap", m);
        }
    }
}

#[derive(Default, Debug)]
struct Counts {
    refused: u64,
    loaded: u64,
    panicked: Vec<String>,
}

/// One saved game to mutate.
struct Saved {
    name: String,
    scenario: Scenario,
    fresh: World,
    identity: Identity,
    file: Vec<u8>,
}

fn saves(names: &[&str], ticks: &[u64]) -> Vec<Saved> {
    let mut out = Vec::new();
    for &name in names {
        let scenario =
            Scenario::load(&scenario_path(&format!("{name}.ron"))).expect("the scenario loads");
        let fresh = scenario.build_fresh_world().unwrap();
        let identity = Identity::of_scenario(&scenario, &fresh);
        let mut files = Vec::new();
        let last = *ticks.iter().max().unwrap();
        let options = RunOptions {
            ticks: (last + 1).min(scenario.ticks),
            ..RunOptions::for_scenario(&scenario)
        };
        run_saving(
            &scenario,
            &options,
            |p| {
                if ticks.contains(&p.world.tick().0) {
                    files.push(savefile::write(&identity, p.world, p.ais, p.log).unwrap());
                }
            },
            |_, _| {},
        )
        .unwrap();
        for file in files {
            out.push(Saved {
                name: name.to_string(),
                scenario: scenario.clone(),
                fresh: fresh.clone(),
                identity: identity.clone(),
                file,
            });
        }
    }
    out
}

/// Goes on from `loaded` for [`STEPS`] ticks.
fn go_on(saved: &Saved, loaded: Loaded) {
    let options = RunOptions {
        ticks: loaded.world.tick().0 + STEPS,
        every: 1,
    };
    let _ = resume(&saved.scenario, &options, loaded, |_| {}, |_, _| {});
}

fn record(counts: &mut Counts, what: String, run: impl FnOnce() -> bool) {
    match catch_unwind(AssertUnwindSafe(run)) {
        Ok(true) => counts.loaded += 1,
        Ok(false) => counts.refused += 1,
        Err(e) => {
            let msg = e
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            eprintln!("PANIC {what}: {msg}");
            counts.panicked.push(format!("{what}: {msg}"));
        }
    }
}

fn sweep(names: &[&str], ticks: &[u64], flips: usize, cut_points: usize) -> Counts {
    let mut counts = Counts::default();
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    for (n, saved) in saves(names, ticks).iter().enumerate() {
        let header: Header = read_header(&saved.file).unwrap();
        let body_end = saved.file.len() - 8;
        let file_sections = split(&saved.file, FILE_HEAD, body_end);
        let head = &saved.file[..FILE_HEAD];
        let loaded = savefile::load(
            &saved.file,
            &saved.identity,
            saved.fresh.clone(),
            saved.scenario.ais.clone(),
        )
        .unwrap();
        let tag = format!("{}@{}", saved.name, header.tick.0);

        // The world.
        let world_bytes = &file_sections[1].body;
        let world_sections = split(world_bytes, WORLD_HEAD, world_bytes.len());
        let world_head = &world_bytes[..WORLD_HEAD];
        mutations(
            &world_sections,
            0x5eed_0000 + n as u64,
            flips,
            cut_points,
            |kind, m| {
                let bytes = join(world_head, &m);
                let what = format!("{tag} world {kind}");
                record(&mut counts, what, || {
                    let Ok(world) = World::restore(saved.fresh.clone(), &bytes) else {
                        return false;
                    };
                    let mut ais = Vec::new();
                    for ai in &loaded.ais {
                        let Ok(bytes) = ai.save() else { return false };
                        let fresh = saved
                            .scenario
                            .ais
                            .iter()
                            .find(|f| f.player() == ai.player())
                            .unwrap()
                            .clone();
                        match sf_ai::Ai::restore(fresh, &bytes, &world) {
                            Ok(a) => ais.push(a),
                            Err(_) => return false,
                        }
                    }
                    let l = Loaded {
                        header: header.clone(),
                        world,
                        ais,
                        log: loaded.log.clone(),
                        host: Vec::new(),
                    };
                    go_on(saved, l);
                    true
                });
            },
        );

        // Each AI's bytes, next to the unmutated world.
        for (i, ai) in loaded.ais.iter().enumerate() {
            let bytes = ai.save().unwrap();
            let one = [Section {
                tag: 0,
                body: bytes,
            }];
            mutations(
                &one,
                0xa1_0000 + (n * 16 + i) as u64,
                flips * 4,
                cut_points,
                |kind, m| {
                    let what = format!("{tag} ai {} {kind}", ai.player().0);
                    record(&mut counts, what, || {
                        let world = loaded.world.clone();
                        let fresh = saved.scenario.ais[i].clone();
                        let Ok(a) = sf_ai::Ai::restore(fresh, &m[0].body, &world) else {
                            return false;
                        };
                        let mut ais = loaded.ais.clone();
                        ais[i] = a;
                        let l = Loaded {
                            header: header.clone(),
                            world,
                            ais,
                            log: loaded.log.clone(),
                            host: Vec::new(),
                        };
                        go_on(saved, l);
                        true
                    });
                },
            );
        }

        eprintln!(
            "{tag}: refused {} loaded {} panicked {}",
            counts.refused,
            counts.loaded,
            counts.panicked.len()
        );
        // The container sections other than the world, the trailer written again.
        let not_world: Vec<usize> = (0..file_sections.len()).filter(|&i| i != 1).collect();
        let subset: Vec<Section> = not_world
            .iter()
            .map(|&i| file_sections[i].clone())
            .collect();
        mutations(
            &subset,
            0xf1_1e00 + n as u64,
            flips,
            cut_points,
            |kind, m| {
                let mut all = file_sections.clone();
                for (j, &i) in not_world.iter().enumerate() {
                    all[i] = m[j].clone();
                }
                let bytes = seal(head, &all);
                let what = format!("{tag} file {kind}");
                record(&mut counts, what, || {
                    match savefile::load(
                        &bytes,
                        &saved.identity,
                        saved.fresh.clone(),
                        saved.scenario.ais.clone(),
                    ) {
                        Ok(l) => {
                            go_on(saved, l);
                            true
                        }
                        Err(_) => false,
                    }
                });
            },
        );
    }
    std::panic::set_hook(quiet);
    counts
}

/// The scenarios of the sweep: no rules, combat, economy and vision, and AIs.
const SCENARIOS: [&str; 6] = [
    "orders",
    "destruction",
    "repair_sell",
    "silo",
    "vision",
    "ai_raid",
];

#[test]
fn sweep_in_every_build() {
    let counts = sweep(&["destruction", "silo", "ai_raid"], &[61], 6, 6);
    println!(
        "save fuzz (sample): refused {} loaded {} panicked {}",
        counts.refused,
        counts.loaded,
        counts.panicked.len()
    );
    assert!(counts.panicked.is_empty(), "panics: {:#?}", counts.panicked);
    assert!(counts.refused > 0 && counts.loaded > 0);
}

#[test]
#[ignore = "the full sweep, every cut point: run in release"]
fn full_sweep_release() {
    let counts = sweep(&SCENARIOS, &[61, 197, 401], 64, usize::MAX);
    println!(
        "save fuzz (full): refused {} loaded {} panicked {}",
        counts.refused,
        counts.loaded,
        counts.panicked.len()
    );
    assert!(counts.panicked.is_empty(), "panics: {:#?}", counts.panicked);
}
