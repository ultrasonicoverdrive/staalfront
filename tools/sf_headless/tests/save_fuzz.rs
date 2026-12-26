//! WP13.1h: a deterministic fuzz-style sweep over hand-made save files (`docs/rules/save.md`, "WP13.1h:
//! hand-made files").
//!
//! Real save files of CI scenarios are mutated in three places:
//!
//! * **world**: inside each section of the world's own save (section `W` of the file), handed straight to
//!   `World::restore` (a hand-made file also fixes the tick and checksum copies in section `I`, so the copy
//!   check of `savefile::load` is no defence here);
//! * **AI**: inside each AI's bytes, restored with `Ai::restore` next to the unmutated world;
//! * **file**: inside the container sections `I`, `A`, `L` and `H`, the trailer hash written again, through
//!   `savefile::load`. A scenario's section `H` is empty; the game's host state is swept on its own in
//!   `sf_game` (`every_cut_and_flip_of_the_host_state_is_refused_or_reads_back`).
//!
//! The mutations: the body of a section cut at a byte (the section length written to match), seeded bit flips per
//! section (a splitmix64 stream, no clock, no OS randomness), and two neighbouring sections' bodies swapped.
//!
//! Each mutant is judged on a thread of its own with a time limit ([`LIMIT`], the hang guard):
//!
//! * **refused**: the restore or load gave an error;
//! * **stopped**: it loaded, and `run::resume` refused to go on (an error, not a panic);
//! * **ran**: it loaded and went on [`STEPS`] ticks with its AIs. It was then saved again, that file loaded,
//!   and the reloaded game also went on [`STEPS`] ticks: the two runs must end on the same checksum and AI
//!   digests (a restored state round-trips like any other);
//! * a panic, a divergence, a state that cannot be saved or loaded again, or a mutant past [`LIMIT`] fails.
//!
//! In every build a small sample runs ([`sweep_in_every_build`]); the full sweep is `full_sweep_release`
//! (ignored: `cargo test --release -p sf_headless --test save_fuzz -- --ignored`).

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use common::scenario_path;
use sf_headless::run::{RunOptions, resume, run_saving};
use sf_headless::savefile::{self, Header, Identity, Loaded, LoggedCommand};
use sf_headless::scenario::Scenario;
use sf_math::hash::Fnv1a64;
use sf_sim::World;
use sf_sim::save::migrate;

/// Ticks a loaded mutated save goes on for.
const STEPS: u64 = 12;
/// The hang guard: the most one mutant may take, restore, both runs and the second load together.
const LIMIT: Duration = Duration::from_secs(120);

/// The bytes before the first section of a world save: magic, version, rules digest, tick, section count.
const WORLD_HEAD: usize = 4 + 4 + 8 + 8 + 4;
/// The bytes before the first section of a save file: magic and version.
const FILE_HEAD: usize = 4 + 4;

/// The panic hook is global: one sweep at a time swaps it.
static SWEEP: Mutex<()> = Mutex::new(());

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

/// The kinds of mutation, for the counts.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Cut,
    Flip,
    Swap,
}

/// Every mutation of `sections` (all bodies), each handed to `try_one`. `cut_points` bounds the cut points per
/// section (`usize::MAX`: every one).
fn mutations(
    sections: &[Section],
    seed: u64,
    flips: usize,
    cut_points: usize,
    mut try_one: impl FnMut(Kind, Vec<Section>),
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
            try_one(Kind::Cut, m);
            k += step;
        }
        if n > 0 {
            for _ in 0..flips {
                let mut m = sections.to_vec();
                let at = rng.below(n);
                m[i].body[at] ^= 1 << rng.below(8);
                try_one(Kind::Flip, m);
            }
        }
        if i + 1 < sections.len() {
            let mut m = sections.to_vec();
            let b = m[i + 1].body.clone();
            m[i + 1].body = std::mem::replace(&mut m[i].body, b);
            try_one(Kind::Swap, m);
        }
    }
}

/// What became of one mutant.
#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Refused,
    Stopped,
    Ran,
    /// A defect: a panic, a divergence, a state that cannot be saved or loaded again.
    Failed(String),
}

#[derive(Default, Debug)]
struct Counts {
    saves: u64,
    refused: u64,
    stopped: u64,
    ran: u64,
    /// Mutants per kind (cut, flip, swap).
    per_kind: [u64; 3],
    failed: Vec<String>,
}

/// One saved game to mutate, with what it loads to.
struct Saved {
    name: String,
    scenario: Scenario,
    fresh: World,
    identity: Identity,
    file: Vec<u8>,
    header: Header,
    world: World,
    ais: Vec<sf_ai::Ai>,
    log: Vec<LoggedCommand>,
}

fn saves(names: &[&str], ticks: &[u64]) -> Vec<Arc<Saved>> {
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
            let loaded =
                savefile::load(&file, &identity, fresh.clone(), scenario.ais.clone()).unwrap();
            out.push(Arc::new(Saved {
                name: name.to_string(),
                scenario: scenario.clone(),
                fresh: fresh.clone(),
                identity: identity.clone(),
                header: loaded.header,
                world: loaded.world,
                ais: loaded.ais,
                log: loaded.log,
                file,
            }));
        }
    }
    out
}

/// A mutant: what was mutated, as the bytes the loader reads.
enum Mutant {
    World(Vec<u8>),
    Ai(usize, Vec<u8>),
    File(Vec<u8>),
}

/// The mutant restored as the loader would, or `None` when refused.
fn restore(s: &Saved, m: &Mutant) -> Option<Loaded> {
    let loaded = |world: World, ais: Vec<sf_ai::Ai>| Loaded {
        header: s.header.clone(),
        world,
        ais,
        log: s.log.clone(),
        host: Vec::new(),
    };
    match m {
        Mutant::World(bytes) => {
            // As `savefile::load`: an older world format is migrated first (WP13.3b-2).
            let bytes = migrate(bytes).ok()?;
            let world = World::restore(s.fresh.clone(), &bytes).ok()?;
            let mut ais = Vec::new();
            for (i, ai) in s.ais.iter().enumerate() {
                let fresh = s.scenario.ais[i].clone();
                ais.push(sf_ai::Ai::restore(fresh, &ai.save().ok()?, &world).ok()?);
            }
            Some(loaded(world, ais))
        }
        Mutant::Ai(i, bytes) => {
            let world = s.world.clone();
            let mut ais = s.ais.clone();
            ais[*i] = sf_ai::Ai::restore(s.scenario.ais[*i].clone(), bytes, &world).ok()?;
            Some(loaded(world, ais))
        }
        Mutant::File(bytes) => {
            savefile::load(bytes, &s.identity, s.fresh.clone(), s.scenario.ais.clone()).ok()
        }
    }
}

/// Goes on [`STEPS`] ticks: the final checksum and AI digests, or `None` when `resume` refuses.
fn go_on(s: &Saved, l: Loaded) -> Option<(u64, Vec<(u8, u64)>)> {
    let options = RunOptions {
        ticks: l.world.tick().0 + STEPS,
        every: STEPS,
    };
    let f = resume(&s.scenario, &options, l, |_| {}, |_, _| {}).ok()?;
    Some((f.outcome.final_checksum, f.outcome.ai_digests))
}

fn judge(s: &Saved, m: &Mutant) -> Verdict {
    let Some(l) = restore(s, m) else {
        return Verdict::Refused;
    };
    let again = match savefile::write(&s.identity, &l.world, &l.ais, &l.log) {
        Ok(b) => b,
        Err(e) => return Verdict::Failed(format!("cannot be saved again: {e}")),
    };
    let Some(first) = go_on(s, l) else {
        return Verdict::Stopped;
    };
    let reloaded =
        match savefile::load(&again, &s.identity, s.fresh.clone(), s.scenario.ais.clone()) {
            Ok(r) => r,
            Err(e) => return Verdict::Failed(format!("its own save is refused: {e}")),
        };
    match go_on(s, reloaded) {
        Some(second) if second == first => Verdict::Ran,
        other => Verdict::Failed(format!("diverged after a reload: {first:?} {other:?}")),
    }
}

/// Judges `m` on a thread of its own: a panic is caught, a mutant past [`LIMIT`] is a hang.
fn judged(s: &Arc<Saved>, m: Mutant) -> Verdict {
    let (tx, rx) = mpsc::channel();
    let s = Arc::clone(s);
    std::thread::spawn(move || {
        let v = catch_unwind(AssertUnwindSafe(|| judge(&s, &m))).unwrap_or_else(|e| {
            let msg = e
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            Verdict::Failed(format!("panic: {msg}"))
        });
        let _ = tx.send(v);
    });
    rx.recv_timeout(LIMIT)
        .unwrap_or_else(|_| Verdict::Failed(format!("no verdict within {LIMIT:?}")))
}

fn count(counts: &mut Counts, what: String, kind: Kind, v: Verdict) {
    counts.per_kind[kind as usize] += 1;
    match v {
        Verdict::Refused => counts.refused += 1,
        Verdict::Stopped => counts.stopped += 1,
        Verdict::Ran => counts.ran += 1,
        Verdict::Failed(why) => {
            eprintln!("FAILED {what}: {why}");
            counts.failed.push(format!("{what}: {why}"));
        }
    }
}

/// The silent panic hook of a sweep, the old hook put back when it is dropped: also when a panic outside a
/// mutant (in `saves` or `split`) ends the sweep early.
type Hook = Box<dyn Fn(&std::panic::PanicHookInfo<'_>) + Sync + Send + 'static>;
struct Quiet(Option<Hook>);

impl Quiet {
    fn new() -> Quiet {
        let old = std::panic::take_hook();
        std::panic::set_hook(Box::new(|_| {}));
        Quiet(Some(old))
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        if let Some(old) = self.0.take() {
            std::panic::set_hook(old);
        }
    }
}

fn sweep(names: &[&str], ticks: &[u64], flips: usize, cut_points: usize) -> Counts {
    let _one = SWEEP.lock().unwrap_or_else(|e| e.into_inner());
    sweep_of(&saves(names, ticks), flips, cut_points)
}

/// The committed save file of world format 6 (`tests/fixtures/README.md`), loaded (migrated) as a [`Saved`].
/// Its host version (2, refused since WP13.1g) is put to 3 in memory and the file sealed again, so the file
/// mutants are not all refused at section `H`:
/// its world section is mutated in format 6 and goes through `migrate` and `World::restore` (not through `savefile::load`: the format check against section `I` is not on the path of the world mutants, see `save.md`) (WP13.3b-2).
fn v6_fixture() -> Arc<Saved> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/ai_raid_970_v6.sfsave");
    let raw = std::fs::read(path).unwrap();
    let mut parts = split(&raw, FILE_HEAD, raw.len() - 8);
    let host = parts.last_mut().unwrap();
    assert_eq!((host.tag, &host.body[..4]), (b'H', &2u32.to_le_bytes()[..]));
    host.body[..4].copy_from_slice(&3u32.to_le_bytes());
    let file = seal(&raw[..FILE_HEAD], &parts);
    let scenario = Scenario::load(&scenario_path("ai_raid.ron")).expect("the scenario loads");
    let fresh = scenario.build_fresh_world().unwrap();
    let identity = Identity::of_scenario(&scenario, &fresh);
    let loaded = savefile::load(&file, &identity, fresh.clone(), scenario.ais.clone()).unwrap();
    assert_eq!(loaded.header.world_format, 6);
    Arc::new(Saved {
        name: "ai_raid_v6".to_string(),
        scenario,
        fresh,
        identity,
        header: loaded.header,
        world: loaded.world,
        ais: loaded.ais,
        log: loaded.log,
        file,
    })
}

fn sweep_of(all: &[Arc<Saved>], flips: usize, cut_points: usize) -> Counts {
    let mut counts = Counts::default();
    let _quiet = Quiet::new();
    for (n, saved) in all.iter().enumerate() {
        counts.saves += 1;
        let file_sections = split(&saved.file, FILE_HEAD, saved.file.len() - 8);
        let head = &saved.file[..FILE_HEAD];
        let tag = format!("{}@{}", saved.name, saved.header.tick.0);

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
                let v = judged(saved, Mutant::World(join(world_head, &m)));
                count(&mut counts, format!("{tag} world {kind:?}"), kind, v);
            },
        );

        // Each AI's bytes, next to the unmutated world.
        for (i, ai) in saved.ais.iter().enumerate() {
            let one = [Section {
                tag: 0,
                body: ai.save().unwrap(),
            }];
            mutations(
                &one,
                0xa1_0000 + (n * 16 + i) as u64,
                flips * 4,
                cut_points,
                |kind, m| {
                    let v = judged(saved, Mutant::Ai(i, m[0].body.clone()));
                    count(&mut counts, format!("{tag} ai {i} {kind:?}"), kind, v);
                },
            );
        }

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
                let v = judged(saved, Mutant::File(seal(head, &all)));
                count(&mut counts, format!("{tag} file {kind:?}"), kind, v);
            },
        );
        eprintln!(
            "{tag}: refused {} stopped {} ran {} failed {}",
            counts.refused,
            counts.stopped,
            counts.ran,
            counts.failed.len()
        );
    }
    counts
}

/// The scenarios of the full sweep: no rules, combat, economy and vision, and AIs.
const SCENARIOS: [&str; 6] = [
    "orders",
    "destruction",
    "repair_sell",
    "silo",
    "vision",
    "ai_raid",
];

fn print(what: &str, c: &Counts) {
    println!(
        "save fuzz ({what}): saves {} mutants cut/flip/swap {:?} refused {} stopped {} ran {} failed {}",
        c.saves,
        c.per_kind,
        c.refused,
        c.stopped,
        c.ran,
        c.failed.len()
    );
}

/// The sample of every build: `ai_raid` (world, two AIs) at tick 61, four cut points and four flips per
/// section. The counts are pinned: a section, an AI or a mutation class that drops out fails it.
#[test]
fn sweep_in_every_build() {
    let c = sweep(&["ai_raid"], &[61], 4, 4);
    print("sample", &c);
    assert!(c.failed.is_empty(), "failures: {:#?}", c.failed);
    assert_eq!(c.saves, 1);
    assert_eq!(c.per_kind, [SAMPLE_CUTS, SAMPLE_FLIPS, SAMPLE_SWAPS]);
    assert!(c.refused > 0 && c.ran > 0, "{c:?}");
}

/// The mutant counts of the sample, measured and pinned: up to four cut points of every non-empty section (the
/// non-empty sections of the world, the two AIs, the file's `I`, `A`, `L`, `H`), four flips of each non-empty world and file section
/// and sixteen of each AI, one swap per neighbouring pair (16 world, 3 file; 15 world before WP11.14d added the
/// empty section `p` and 14 before WP10.2c added the empty section `T`, each of which has no cut or flip but makes
/// one more pair with the section before it).
const SAMPLE_CUTS: u64 = 79;
const SAMPLE_FLIPS: u64 = 92;
const SAMPLE_SWAPS: u64 = 16 + 3;

/// A restore check of the world is reached by the sample's own path: a world save whose tick cannot advance
/// is refused (removing `World::restore`'s tick check fails this), and the unmutated save runs.
#[test]
fn a_known_bad_world_mutant_is_refused() {
    let _one = SWEEP.lock().unwrap_or_else(|e| e.into_inner());
    let s = &saves(&["ai_raid"], &[61])[0];
    let world_bytes = split(&s.file, FILE_HEAD, s.file.len() - 8)[1].body.clone();
    assert_eq!(judged(s, Mutant::World(world_bytes.clone())), Verdict::Ran);
    let mut bad = world_bytes;
    bad[16..24].copy_from_slice(&u64::MAX.to_le_bytes());
    assert_eq!(
        World::restore(s.fresh.clone(), &bad).err(),
        Some(sf_sim::save::SaveError::Corrupt("the tick cannot advance")),
        "refused by the tick check itself"
    );
    assert_eq!(judged(s, Mutant::World(bad)), Verdict::Refused);
}

/// WP13.3b-2: the sample over the committed v6 file. Its world has 15 sections (no `T`), so one swap fewer than
/// the v7 sample; every mutant is refused, stops or runs, never a panic.
#[test]
fn sweep_over_the_v6_file() {
    let _one = SWEEP.lock().unwrap_or_else(|e| e.into_inner());
    let c = sweep_of(&[v6_fixture()], 4, 4);
    print("v6 sample", &c);
    assert!(c.failed.is_empty(), "failures: {:#?}", c.failed);
    assert_eq!(c.saves, 1);
    assert_eq!(c.per_kind[2], 14 + 3, "swaps: 14 world pairs, 3 file pairs");
    assert!(c.refused > 0 && c.ran > 0, "{c:?}");
}

/// WP13.3b-2: every cut point of every section of the committed v6 file and 64 flips per section.
#[test]
#[ignore = "the full sweep of the v6 file, every cut point: run in release"]
fn full_sweep_of_the_v6_file_release() {
    let _one = SWEEP.lock().unwrap_or_else(|e| e.into_inner());
    let c = sweep_of(&[v6_fixture()], 64, usize::MAX);
    print("v6 full", &c);
    assert!(c.failed.is_empty(), "failures: {:#?}", c.failed);
}

#[test]
#[ignore = "the full sweep, every cut point: run in release"]
fn full_sweep_release() {
    let c = sweep(&SCENARIOS, &[61, 197, 401], 64, usize::MAX);
    print("full", &c);
    assert!(c.failed.is_empty(), "failures: {:#?}", c.failed);
}
