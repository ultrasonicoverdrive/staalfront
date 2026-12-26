//! Saving to a file and loading from it, through the real runner (WP13.1e-3, `docs/rules/save.md` "Saving and
//! loading in the game"). Every runner is built as `sf_game` builds one (`prepare_load`, `make_map`,
//! `Runner::with_sim`), without a window, its sim stepped by hand; the frame's own steps are called by hand too
//! (`pull_snapshot`, `poll_save`).

use std::path::{Path, PathBuf};

use sf_headless::savefile;
use sf_sim::{Cell, Command, PlayerId, Tick};

use super::*;
use crate::args::Preset;
use crate::fog_view::{FogApplied, FogStep, Ghost, GhostBook, fog_step};
use crate::sim_thread::{SimExit, SimSaveError};

const WAIT: Duration = Duration::from_secs(300);

fn assets() -> PathBuf {
    sf_engine::AssetRoot::resolve().root().to_path_buf()
}

/// A scratch directory of its own for a test, removed when the test ends, also when it fails.
pub(super) struct Scratch(PathBuf);

impl std::ops::Deref for Scratch {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Scratch {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A scratch directory of its own for the test `name`.
pub(super) fn scratch(name: &str) -> Scratch {
    // A counter per process as well: two tests that pick the same name never share a folder (join J2,
    // sweep D4: the replay and save tests both used "refused" and raced).
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("sf_game_save_{name}_{}_{n}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    Scratch(dir)
}

fn options(line: &str) -> Options {
    Options::parse(Preset::Game, line.split_whitespace().map(str::to_owned))
}

/// The runner `sf_game LINE` builds (`sf_game::run`: `prepare_load`, `make_map`), stepped by hand.
pub(super) fn try_runner(line: &str) -> Result<Runner, String> {
    let mut o = options(line);
    if let Some(refused) = &o.load_refused {
        return Err(refused.clone());
    }
    prepare_load(&mut o)?;
    prepare_replay(&mut o)?;
    let map = make_map(&o)?;
    Runner::with_sim(
        o,
        map,
        sf_render::TerrainConfig::embedded().lod,
        None,
        Arc::new(AtomicBool::new(false)),
        SimConfig::manual(),
    )
}

pub(super) fn runner(line: &str) -> Runner {
    try_runner(line).unwrap_or_else(|e| panic!("{line}: {e}"))
}

/// Steps the runner's sim to `tick` (ticks run) and takes the snapshot as a frame does.
pub(super) fn step_to(r: &mut Runner, tick: u64) {
    let now = r.sim.latest().tick().0;
    assert!(now <= tick, "at {now}, asked for {tick}");
    if now < tick {
        r.sim.advance(u32::try_from(tick - now).unwrap());
        r.sim
            .wait_for_tick(Tick(tick), WAIT)
            .expect("the ticks ran");
    }
    r.pull_snapshot(Instant::now());
}

/// Polls the save until it is written (or refused).
pub(super) fn wait_save(r: &mut Runner) -> Result<SaveDone, String> {
    let until = Instant::now() + WAIT;
    loop {
        if let Some(done) = r.poll_save() {
            return done;
        }
        assert!(
            r.pending_save.is_some() || r.writer.in_flight() > 0 || !r.landed.is_empty(),
            "no save was asked for"
        );
        assert!(Instant::now() < until, "the save was not answered");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Asks the runner's sim for a save at the tick it stands at and writes it to `path`, as `--save-at` does.
pub(super) fn save_now(r: &mut Runner, path: &Path) -> Result<SaveDone, String> {
    let tick = r.sim.latest().tick();
    r.pending_save = Some((r.sim.request_save_at(tick), path.to_path_buf()));
    wait_save(r)
}

/// The ticks in `from..to` after which the checksums of `a` and `b` differ or are missing.
pub(super) fn differing(a: &SimExit, b: &SimExit, from: u64, to: u64) -> Vec<u64> {
    (from..to)
        .filter(|&t| {
            let (x, y) = (a.checksum_after(Tick(t)), b.checksum_after(Tick(t)));
            x.is_none() || x != y
        })
        .collect()
}

fn saved_log(exit: &SimExit) -> Vec<savefile::LoggedCommand> {
    exit.commands.iter().map(|c| c.to_saved()).collect()
}

/// The script of the pinned `match` scenario for player 0 (the human's opening: build, produce, rally).
pub(super) fn human_script() -> Vec<(u64, Command)> {
    let s = sf_headless::scenario::Scenario::load(&assets().join("scenarios/match.ron")).unwrap();
    s.build_world()
        .unwrap()
        .pending_commands()
        .iter()
        .filter(|(tick, player, _)| tick.0 >= 1 && *player == PlayerId(0))
        .map(|(tick, _, command)| (tick.0, command.clone()))
        .collect()
}

/// Steps `r` to `to`, sending each command of `script` one tick ahead, as a click is; polls the save each tick.
pub(super) fn play_script(r: &mut Runner, script: &[(u64, Command)], to: u64) {
    let mut now = r.sim.latest().tick().0;
    while now < to {
        for (tick, command) in script.iter().filter(|(t, _)| *t == now + 1) {
            r.sim.send_at(Tick(*tick), PlayerId(0), command.clone());
        }
        step_to(r, now + 1);
        if let Some(done) = r.poll_save() {
            done.unwrap();
        }
        now += 1;
    }
    finish_save_at(r);
}

/// Waits for a `--save-at` write that is on its way (the writer thread, WP13.3b-3), so that the file is there
/// when the caller looks for it; the result of the write is checked. Only `--save-at` results are waited for: a
/// quick save or autosave result left in `landed` belongs to `poll_files` and is not a reason to wait.
pub(super) fn finish_save_at(r: &mut Runner) {
    let until = Instant::now() + WAIT;
    while r.writer.in_flight() > 0
        || r.landed
            .iter()
            .any(|w| w.meta.tag == super::writer::Tag::SaveAt)
    {
        if let Some(done) = r.poll_save() {
            done.unwrap();
        }
        assert!(Instant::now() < until, "the save was not written");
        std::thread::yield_now();
    }
}

// --- Save at a tick, load, play on ---------------------------------------------------------------------------

/// `sf_game --match m1_ai --save-at 1500 FILE` (the computer opponent, nobody at the keyboard: `m1_duel`, the
/// computer against the computer, cannot be played in the game, its player 0 is an AI) plays on to 3000; a second
/// runner `sf_game --load FILE` plays the save on to 3000. The save is of tick 1500 exactly, and the loaded game
/// has the first one's checksum after every tick from 1500 to 3000 and the same log.
#[test]
fn a_match_saved_at_a_tick_and_loaded_plays_on_tick_for_tick() {
    let dir = scratch("ai");
    let file = dir.join("ai.sfsave");
    let (at, end) = (1_500, 3_000);
    let mut first = runner(&format!("--match m1_ai --save-at {at} {}", file.display()));
    step_to(&mut first, at - 1);
    assert!(first.poll_save().is_none(), "nothing before the tick");
    step_to(&mut first, end);
    let done = wait_save(&mut first).expect("the save is written");
    assert_eq!(done.tick, Tick(at), "the save is of the tick asked for");
    assert_eq!(done.bytes as u64, std::fs::metadata(&file).unwrap().len());
    assert_eq!(first.hitch.saves().len(), 1, "the save is in the hitch log");
    assert_eq!(first.hitch.saves()[0].tick, at);
    println!(
        "m1_ai save at {at}: {} bytes, sim thread {:.2} ms, file {:.2} ms",
        done.bytes,
        done.sim.as_secs_f64() * 1e3,
        done.file.as_secs_f64() * 1e3
    );
    let straight = first.sim.stop().clone();

    let mut loaded = runner(&format!("--load {}", file.display()));
    assert_eq!(loaded.options.scene, Scene::Match);
    assert_eq!(loaded.sim.latest().tick(), Tick(at));
    step_to(&mut loaded, end);
    let back = loaded.sim.stop().clone();
    assert_eq!(back.checksums_start, Tick(at));
    let wrong = differing(&back, &straight, at, end);
    assert!(
        wrong.is_empty(),
        "{} ticks differ: {:?}",
        wrong.len(),
        wrong.first()
    );
    assert_eq!(saved_log(&back), saved_log(&straight), "the same log");
    std::fs::remove_dir_all(&dir).ok();
}

/// The same with a human at the keyboard (`m1_ai`, the opening of the pinned `match` scenario): commands before,
/// at and after the save tick. The commands sent after the save are sent to the loaded game as they were to the
/// first.
#[test]
fn a_match_with_a_human_saved_and_loaded_plays_on_tick_for_tick() {
    let dir = scratch("human");
    let file = dir.join("human.sfsave");
    let (at, end) = (970, 1_600);
    let script = human_script();
    assert!(script.iter().any(|(t, _)| *t < at) && script.iter().any(|(t, _)| *t > at + 1));
    let mut first = runner(&format!("--match m1_ai --save-at {at} {}", file.display()));
    play_script(&mut first, &script, end);
    assert!(first.pending_save.is_none(), "the save was written");
    assert!(file.exists());
    let straight = first.sim.stop().clone();
    assert!(
        straight
            .commands
            .iter()
            .any(|c| c.player == PlayerId(0) && c.arrived.0 < at)
    );
    assert!(
        straight
            .commands
            .iter()
            .any(|c| c.player == PlayerId(0) && c.arrived.0 > at)
    );

    let mut loaded = runner(&format!("--load {}", file.display()));
    assert_eq!(loaded.save_identity, first.save_identity, "the same game");
    play_script(&mut loaded, &script, end);
    let back = loaded.sim.stop().clone();
    let wrong = differing(&back, &straight, at, end);
    assert!(
        wrong.is_empty(),
        "{} ticks differ: {:?}",
        wrong.len(),
        wrong.first()
    );
    assert_eq!(saved_log(&back), saved_log(&straight));
    std::fs::remove_dir_all(&dir).ok();
}

/// A `--save-at` tick the game has already passed (a loaded game asked to save at an earlier tick) is refused with
/// its reason and writes nothing; the game plays on.
#[test]
fn a_save_at_a_tick_that_has_passed_is_refused() {
    let dir = scratch("passed");
    let file = dir.join("a.sfsave");
    let mut r = runner(&format!("--match m1_ai --save-at 40 {}", file.display()));
    step_to(&mut r, 40);
    wait_save(&mut r).unwrap();
    let later = dir.join("b.sfsave");
    let mut loaded = runner(&format!(
        "--load {} --save-at 20 {}",
        file.display(),
        later.display()
    ));
    let e = wait_save(&mut loaded).unwrap_err();
    assert_eq!(
        e,
        SimSaveError::Passed {
            asked: Tick(20),
            now: Tick(40)
        }
        .to_string()
    );
    assert!(!later.exists());
    step_to(&mut loaded, 45);
    std::fs::remove_dir_all(&dir).ok();
}

// --- Section H: ghosts, camera, selection --------------------------------------------------------------------

/// A ghost of a structure of the other side, on a cell the local player does not see in `snap`.
fn ghost_in_fog(snap: &SimSnapshot) -> Ghost {
    let (w, h) = snap.map_size();
    let cell = (0..h)
        .flat_map(|y| (0..w).map(move |x| Cell::new(x, y)))
        .find(|&c| {
            c.x + 2 < w
                && c.y + 2 < h
                && (0..2).all(|d| (0..2).all(|e| !snap.is_visible(Cell::new(c.x + d, c.y + e))))
        })
        .expect("a fogged cell");
    Ghost {
        id: sf_sim::EntityId::new(9_999, 3),
        kind: snap.views()[0].kind,
        owner: PlayerId(1),
        anchor: cell,
        width: 2,
        height: 2,
        pos: sf_math::Vec2::from_ints(cell.x as i32 + 1, cell.y as i32 + 1),
        facing: sf_math::Facing::new(64),
        stage: sf_data::damage::Stage::Damaged,
        shape: 7,
    }
}

/// The ghosts the player remembered at the save, the camera and an empty selection come back with a load: the
/// book after the load is the book at the save, and the remembered ghost under fog is still drawn a tick later.
#[test]
fn ghosts_and_camera_come_back_and_the_selection_is_empty() {
    let dir = scratch("host");
    let file = dir.join("host.sfsave");
    let mut first = runner("--match m1_ai");
    step_to(&mut first, 600);
    // The book as the game made it, and one remembered structure under fog.
    let mut records: Vec<Ghost> = first.ghosts.records().cloned().collect();
    println!("m1_ai at 600: {} ghosts in the book", records.len());
    records.push(ghost_in_fog(&first.snap));
    records.sort_by_key(|g| g.id);
    first.ghosts = GhostBook::restored(records.clone());
    first.camera.set_focus(DVec2::new(300.25, 410.5));
    first.camera.set_zoom(0.375);
    let (focus, zoom) = (first.camera.focus(), first.camera.zoom());
    let own = first
        .snap
        .views()
        .iter()
        .find(|v| v.owner == commands::LOCAL_PLAYER)
        .map(|v| v.id)
        .unwrap();
    let snap = first.snap.clone();
    first.selection.click(&snap, Some(own), false);
    assert!(!first.selection.is_empty());
    save_now(&mut first, &file).unwrap();

    let mut loaded = runner(&format!("--load {}", file.display()));
    let back: Vec<Ghost> = loaded.ghosts.records().cloned().collect();
    assert_eq!(back, records, "the ghost book of the save");
    assert_eq!(loaded.camera.focus(), focus, "the camera focus");
    assert_eq!(loaded.camera.zoom(), zoom, "the camera zoom");
    assert!(loaded.selection.is_empty(), "nothing selected after a load");
    step_to(&mut loaded, 601);
    let ghost = records.iter().find(|g| g.id.index() == 9_999).unwrap();
    assert_eq!(loaded.ghosts.get(ghost.id), Some(ghost), "still remembered");
    std::fs::remove_dir_all(&dir).ok();
}

/// Where the body of section `H` begins in a save file: after the magic and the version (8 bytes), each section
/// is a tag, a `u32` length and the body; `H` is the last.
fn host_body(bytes: &[u8]) -> usize {
    let mut at = 8;
    loop {
        let tag = bytes[at];
        let len = u32::from_le_bytes(bytes[at + 1..at + 5].try_into().unwrap()) as usize;
        if tag == b'H' {
            return at + 5;
        }
        at += 5 + len;
    }
}

/// Rewrites the host version of a save file (the first `u32` of section `H`) and hashes the file again.
fn with_host_version(bytes: &[u8], version: u32) -> Vec<u8> {
    let at = host_body(bytes);
    let mut out = bytes[..bytes.len() - 8].to_vec();
    out[at..at + 4].copy_from_slice(&version.to_le_bytes());
    rehash(out)
}

pub(super) fn rehash(mut body: Vec<u8>) -> Vec<u8> {
    let mut h = sf_math::hash::Fnv1a64::new();
    h.write_bytes(&body);
    body.extend_from_slice(&h.finish().to_le_bytes());
    body
}

/// What a running game looks like from outside, to see that a refused load left it alone.
fn state(r: &Runner) -> String {
    format!(
        "tick {:?} checksum {:?} snapshot {:p} load {:?} restarts {} announcer {:?} new tick {} ore {:?} \
         fog {:?} camera {:?} {} selection {:?} pack {} ghosts {} save identity {:?} pending save {}",
        r.sim.latest().tick(),
        r.sim.latest().checksum(),
        Arc::as_ptr(&r.snap),
        r.options.load,
        r.record_restarts,
        r.announcer.stats(),
        r.announcer.is_new_tick(r.snap.tick().0),
        r.ore_view.version(),
        r.fog_applied,
        r.camera.focus(),
        r.camera.zoom(),
        r.selection.ids(),
        r.pack.is_some(),
        r.ghosts.len(),
        r.save_identity,
        r.pending_save.is_some(),
    )
}

/// Gives a running game something in every cache a load replaces: the announcer's baseline, the ore and fog shown,
/// a camera, a selection and a ghost.
fn dirty(r: &mut Runner) {
    observe_base(&mut r.announcer, &r.snap, r.catalog.as_ref(), 1_000);
    let _ = r.ore_view.changes(&r.snap);
    r.fog_applied = FogApplied {
        terrain: r.snap.fog_version(),
        minimap: r.snap.fog_version(),
    };
    r.camera.set_focus(DVec2::new(123.5, 234.25));
    r.camera.set_zoom(0.625);
    let own = r
        .snap
        .views()
        .iter()
        .find(|v| v.owner == commands::LOCAL_PLAYER)
        .map(|v| v.id);
    let snap = r.snap.clone();
    r.selection.click(&snap, own, false);
    r.ghosts = GhostBook::restored(vec![ghost_in_fog(&r.snap)]);
    assert!(r.ore_view.version().is_some() && !r.selection.is_empty());
}

/// An unknown host version, a cut or a changed byte in section `H` is refused with its reason, never a panic,
/// and the running game stays as it was.
#[test]
fn a_damaged_or_unknown_host_section_is_refused() {
    let dir = scratch("hostbad");
    let file = dir.join("good.sfsave");
    let mut r = runner("--match m1_ai");
    step_to(&mut r, 120);
    r.ghosts = GhostBook::restored(vec![ghost_in_fog(&r.snap)]);
    save_now(&mut r, &file).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    let before = state(&r);
    let try_bytes = |r: &mut Runner, name: &str, b: &[u8]| -> String {
        let p = dir.join(name);
        std::fs::write(&p, b).unwrap();
        r.load(&p).unwrap_err()
    };
    let e = try_bytes(&mut r, "v1.sfsave", &with_host_version(&bytes, 1));
    assert!(e.ends_with("host format 1, this build reads 3"), "{e}");
    let e = try_bytes(&mut r, "v9.sfsave", &with_host_version(&bytes, 9));
    assert!(e.ends_with("host format 9, this build reads 3"), "{e}");
    // A flipped byte in H: the hash says so.
    let h = host_body(&bytes);
    let mut flipped = bytes.clone();
    flipped[h + 11] ^= 0x10;
    let e = try_bytes(&mut r, "flip.sfsave", &flipped);
    assert!(e.contains("damaged"), "{e}");
    // Changed bytes with a right hash (a hand-made file): every cut of the host bytes and a bad stage are
    // refused by the host reader; never a panic.
    let host = crate::save_host::encode(&crate::save_host::HostState::of(
        &r.ghosts,
        (r.camera.focus().x, r.camera.focus().y),
        r.camera.zoom(),
    ));
    assert_eq!(
        &bytes[h + 8..bytes.len() - 8],
        host.as_slice(),
        "H holds the host state"
    );
    for n in 0..host.len() {
        assert!(crate::save_host::decode(&host[..n]).is_err(), "cut at {n}");
    }
    let mut body = bytes[..bytes.len() - 8].to_vec();
    // The stage byte of the only ghost: after the version and the length (8), the count (4) and
    // 4+4+2+1+4+4+1+1+8+8+1 = 38 bytes of the ghost.
    let stage_at = h + 8 + 4 + 38;
    body[stage_at] = 7;
    let e = try_bytes(&mut r, "stage.sfsave", &rehash(body));
    assert!(e.contains("an unknown ghost stage"), "{e}");
    assert_eq!(state(&r), before, "the running game is untouched");
    step_to(&mut r, 121);
    std::fs::remove_dir_all(&dir).ok();
}

// --- The view caches and the announcer -----------------------------------------------------------------------

type OreAndFog = (Option<u64>, Vec<(u32, u32, u16)>, Option<u64>, Vec<u64>);

fn ore_and_fog(snap: &SimSnapshot) -> OreAndFog {
    let (visible, explored) = snap.fog_words();
    let mut fog = visible.to_vec();
    fog.extend_from_slice(explored);
    (
        snap.ore_version(),
        snap.ore_cells().to_vec(),
        snap.fog_version(),
        fog,
    )
}

/// Two branches of one game reach the same ore and fog versions with other contents (each takes ore from another
/// cell and places its first structure on another cell). The runner of branch A has shown its ore and fog; B's
/// save is loaded over it. The runner's ore view then hands the renderer B's cells and the fog is uploaded again,
/// although the versions are A's: the load starts the runner's view caches blank.
#[test]
fn a_load_over_a_game_at_the_same_versions_shows_the_loaded_ore_and_fog() {
    let dir = scratch("caches");
    let fork_file = dir.join("fork.sfsave");
    let fork = 300;
    let mut base = runner(&format!(
        "--match m1 --save-at {fork} {}",
        fork_file.display()
    ));
    step_to(&mut base, fork);
    wait_save(&mut base).unwrap();
    drop(base);
    let build = human_script()
        .into_iter()
        .find(|(_, c)| matches!(c, Command::BuildStructure { .. }))
        .expect("the script builds")
        .1;
    let load_fork = || runner(&format!("--load {}", fork_file.display()));
    let ore: Vec<Cell> = {
        let r = load_fork();
        let cells: Vec<_> = r
            .snap
            .ore_cells()
            .iter()
            .filter(|c| c.2 > 10)
            .map(|c| Cell::new(c.0, c.1))
            .collect();
        vec![cells[0], cells[cells.len() - 1]]
    };
    let branch = |cell: Cell, shift: u32| {
        let r = load_fork();
        r.sim.send_at(
            Tick(fork + 1),
            PlayerId(0),
            Command::TakeOre { cell, amount: 5 },
        );
        let mut moved = build.clone();
        if let Command::BuildStructure { cell: c, .. } = &mut moved {
            *c = Cell::new(c.x + shift, c.y);
        }
        r.sim.send_at(Tick(fork + 1), PlayerId(0), moved);
        r
    };
    let mut a = branch(ore[0], 0);
    let mut b = branch(ore[1], 4);
    let mut found = None;
    for t in fork + 1..fork + 800 {
        step_to(&mut a, t);
        step_to(&mut b, t);
        let (sa, sb) = (ore_and_fog(&a.snap), ore_and_fog(&b.snap));
        if sa.0 == sb.0 && sa.1 != sb.1 && sa.2 == sb.2 && sa.3 != sb.3 {
            found = Some((t, sb));
            break;
        }
    }
    let (t, sb) = found.expect("a tick with equal versions and other contents");
    println!("branches at tick {t}: ore {:?}, fog {:?}", sb.0, sb.2);
    // A's picture shows A's ore and fog: what the renderer was given.
    assert!(!a.ore_view.changes(&a.snap).is_empty());
    assert!(a.ore_view.changes(&a.snap).is_empty(), "A's ore is shown");
    a.fog_applied = FogApplied {
        terrain: a.snap.fog_version(),
        minimap: a.snap.fog_version(),
    };
    let b_file = dir.join("b.sfsave");
    save_now(&mut b, &b_file).unwrap();
    let mut b_view =
        crate::ore_view::OreView::new(&sf_render::terrain_look::TerrainLooks::embedded());
    let b_cells = b_view.changes(&b.snap);
    drop(b);
    a.load(&b_file).unwrap();
    assert_eq!(ore_and_fog(&a.snap), sb, "the snapshot is B's");
    assert_eq!(
        a.ore_view.changes(&a.snap),
        b_cells,
        "the ore view hands over every cell of B"
    );
    assert_eq!(
        fog_step(a.fog_applied.terrain, a.snap.fog_version()),
        FogStep::Upload(sb.2.unwrap()),
        "the terrain fog is uploaded again"
    );
    assert_eq!(
        fog_step(a.fog_applied.minimap, a.snap.fog_version()),
        FogStep::Upload(sb.2.unwrap()),
        "the minimap fog is uploaded again"
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// After a load the announcer starts again: the loaded game's first snapshot is its baseline, so nothing that was
/// already so at the save (the structures the human built, the units their factories made) is announced again,
/// and nothing is raised while the loaded game settles. The game it is loaded over is settled and had a base of
/// one structure: compared with that, the loaded base would be news.
#[test]
fn a_load_announces_nothing_that_was_already_so() {
    let dir = scratch("announce");
    let file = dir.join("built.sfsave");
    let at = 1_500;
    let mut built = runner(&format!("--match m1 --save-at {at} {}", file.display()));
    // The human's first structure, placed at once.
    let build = human_script()
        .into_iter()
        .find(|(_, c)| matches!(c, Command::BuildStructure { .. }))
        .expect("the script builds")
        .1;
    built.sim.send_at(Tick(2), PlayerId(0), build);
    step_to(&mut built, at);
    wait_save(&mut built).unwrap();
    assert!(file.exists());
    let own = |r: &Runner| {
        r.snap
            .views()
            .iter()
            .filter(|v| v.owner == commands::LOCAL_PLAYER)
            .count()
    };
    let saved_own = own(&built);
    drop(built);
    // A running game, settled, with its own baseline.
    let mut r = runner("--match m1");
    for t in [50, 160, 170] {
        step_to(&mut r, t);
        observe_base(&mut r.announcer, &r.snap, r.catalog.as_ref(), t * 50);
    }
    println!("own entities: running {}, saved {saved_own}", own(&r));
    assert_ne!(
        own(&r),
        saved_own,
        "the loaded base is another than the running one"
    );
    r.load(&file).unwrap();
    assert_eq!(r.announcer.stats(), Default::default(), "a new announcer");
    observe_base(&mut r.announcer, &r.snap, r.catalog.as_ref(), 10_000);
    assert_eq!(
        r.announcer.stats().raised,
        0,
        "the first snapshot is the baseline"
    );
    for t in at + 1..at + 10 {
        step_to(&mut r, t);
        observe_base(&mut r.announcer, &r.snap, r.catalog.as_ref(), 10_000 + t);
    }
    assert_eq!(r.announcer.stats().raised, 0, "nothing new happened");
    // Something new a few ticks after the load is said at once: no settling window after a load.
    assert!(
        r.announcer
            .raise_live(announce::Announcement::BaseUnderAttack, 20_000),
        "raise_live is not swallowed"
    );
    let mut second = build_command();
    if let Command::BuildStructure { cell, .. } = &mut second {
        *cell = Cell::new(cell.x + 4, cell.y);
    }
    let now = r.sim.latest().tick().0;
    r.sim.send_at(Tick(now + 1), PlayerId(0), second);
    for t in now + 1..now + 6 {
        step_to(&mut r, t);
        observe_base(&mut r.announcer, &r.snap, r.catalog.as_ref(), 20_000 + t);
    }
    assert!(
        r.announcer
            .pending()
            .contains(&announce::Announcement::Building),
        "a structure placed after the load is announced: {:?}",
        r.announcer.pending()
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// The human's first structure of the pinned `match` scenario.
fn build_command() -> Command {
    human_script()
        .into_iter()
        .find(|(_, c)| matches!(c, Command::BuildStructure { .. }))
        .expect("the script builds")
        .1
}

// --- Refusals ------------------------------------------------------------------------------------------------

/// Every refused load leaves the running game as it was: a damaged file, another match, another AI level, a
/// missing file, `--load` with `--replay`; a save in the sandbox writes nothing. The game plays on afterwards.
#[test]
fn a_refused_load_or_save_leaves_the_running_game_untouched() {
    let dir = scratch("refused");
    let file = dir.join("duel.sfsave");
    let mut r = runner(&format!("--match m1_ai --save-at 30 {}", file.display()));
    step_to(&mut r, 30);
    wait_save(&mut r).unwrap();
    step_to(&mut r, 44);
    dirty(&mut r);
    let before = state(&r);
    let bytes = std::fs::read(&file).unwrap();

    let mut damaged = bytes.clone();
    damaged[bytes.len() / 2] ^= 1;
    std::fs::write(dir.join("damaged.sfsave"), &damaged).unwrap();
    let e = r.load(&dir.join("damaged.sfsave")).unwrap_err();
    assert!(e.contains("damaged"), "{e}");
    let e = r.load(&dir.join("missing.sfsave")).unwrap_err();
    assert!(e.contains("cannot read save file"), "{e}");
    // Another match: `--match m1` with the save of `m1_ai`.
    let mut other = r.options.clone();
    other.match_file = Some(Some(PathBuf::from("m1")));
    other.ai_level = None;
    other.load = Some(file.clone());
    let e = r.load_with(other).unwrap_err();
    assert!(e.contains("other match"), "{e}");
    // Another AI level: `--ai hard` with the save of the file's own profiles.
    let mut level = r.options.clone();
    level.match_file = None;
    level.ai_level = Some(
        crate::ai_level::AiLevels::embedded()
            .or_default(None)
            .to_owned(),
    );
    level.load = Some(file.clone());
    let e = r.load_with(level).unwrap_err();
    assert!(e.contains("other AI level"), "{e}");
    // With `--replay`.
    let mut replay = r.options.clone();
    replay.replay = Some(dir.join("record.ron"));
    replay.load = Some(file.clone());
    assert_eq!(r.load_with(replay).unwrap_err(), save::LOAD_WITH_REPLAY);
    // The save of a scenario (kind 0 in section `I`, hashed again: what `sf_headless` writes).
    let mut scenario = bytes[..bytes.len() - 8].to_vec();
    assert_eq!(scenario[8], b'I');
    assert_eq!(scenario[13], 1, "kind: a match");
    scenario[13] = 0;
    std::fs::write(dir.join("scenario.sfsave"), rehash(scenario)).unwrap();
    let e = r.load(&dir.join("scenario.sfsave")).unwrap_err();
    assert!(e.contains("the save of a scenario"), "{e}");
    // A file that reads, and a scene that cannot be built from it (an AI level without a profile).
    let mut level = r.options.clone();
    level.match_file = None;
    level.ai_level = Some("no_such_level".to_owned());
    level.load = Some(file.clone());
    let e = r.load_with(level).unwrap_err();
    assert!(
        e.contains("no_such_level"),
        "a scene that cannot be built: {e}"
    );
    assert_eq!(state(&r), before, "the running game is untouched");
    step_to(&mut r, 45);

    // On the command line: `--load` with `--replay` does not start.
    let e = try_runner(&format!("--load {} --replay x.ron", file.display()))
        .err()
        .unwrap();
    assert_eq!(e, save::LOAD_WITH_REPLAY);

    // A save in the sandbox: refused, nothing written, the sandbox plays on.
    let mut sandbox = runner("--sandbox");
    run_some(&mut sandbox);
    let path = dir.join("sandbox.sfsave");
    let e = save_now(&mut sandbox, &path).unwrap_err();
    assert_eq!(e, SimSaveError::NotAMatch.to_string());
    assert!(!path.exists());
    run_some(&mut sandbox);
    // And the flag itself is dropped with a warning outside a match.
    let o = options("--sandbox --save-at 10 x.sfsave");
    assert!(o.save_at.is_none());
    assert!(o.warnings.iter().any(|w| w.starts_with("--save-at needs")));
    std::fs::remove_dir_all(&dir).ok();
}

fn run_some(r: &mut Runner) {
    let t = r.sim.latest().tick().0 + 3;
    step_to(r, t);
}

// --- The atomic write ----------------------------------------------------------------------------------------

/// A write that fails halfway (the temporary file cannot be made: a directory stands in its place) leaves the old
/// file as it was and says so; a write that succeeds replaces the file and leaves no temporary file.
#[test]
fn a_failed_write_leaves_the_old_file_intact() {
    let dir = scratch("atomic");
    let path = dir.join("game.sfsave");
    write_atomic(&path, b"old save").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"old save");
    assert!(!save::temp_path(&path).exists(), "no temporary file left");
    std::fs::create_dir(save::temp_path(&path)).unwrap();
    let e = write_atomic(&path, b"new save that fails").unwrap_err();
    println!("the failed write: {e}");
    assert_eq!(std::fs::read(&path).unwrap(), b"old save", "the old file");
    std::fs::remove_dir(save::temp_path(&path)).unwrap();
    write_atomic(&path, b"new save").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"new save");
    // Through the runner: a save that cannot be written is reported, the old file stays.
    let mut r = runner("--match m1_ai");
    step_to(&mut r, 5);
    std::fs::create_dir(save::temp_path(&path)).unwrap();
    let e = save_now(&mut r, &path).unwrap_err();
    assert!(e.starts_with("cannot write"), "{e}");
    assert_eq!(std::fs::read(&path).unwrap(), b"new save");
    std::fs::remove_dir_all(&dir).ok();
}

// --- The record after a load ---------------------------------------------------------------------------------

/// `--load FILE --record R`: the loaded game keeps recording, and its record (the full log since tick 0) replays
/// tick-equal in `sf_headless`: before the save the game that was saved, after it the loaded one. A game that
/// ends at a load gets its own record, `R.restart1`.
#[test]
fn the_record_of_a_loaded_game_replays_in_sf_headless() {
    let dir = scratch("record");
    let file = dir.join("ai.sfsave");
    let (at, end) = (970, 1_400);
    let script = human_script();
    let mut first = runner(&format!("--match m1_ai --save-at {at} {}", file.display()));
    play_script(&mut first, &script, end);
    let straight = first.sim.stop().clone();

    // A game running with `--record`, and the save loaded over it.
    let rec = dir.join("play.ron");
    let mut r = runner(&format!("--match m1_ai --record {}", rec.display()));
    step_to(&mut r, 25);
    r.load(&file).unwrap();
    assert!(
        crate::record::restart_path(&rec, 1).exists(),
        "the game that ended"
    );
    assert_eq!(r.options.record.as_deref(), Some(rec.as_path()));
    play_script(&mut r, &script, end);
    let exit = r.sim.stop().clone();
    assert!(differing(&exit, &straight, at, end).is_empty());

    let named = r.options.match_file.as_ref().and_then(Option::as_deref);
    let match_file = crate::matchplay::file_path(named, &assets());
    let (text, n) = crate::record::render(&exit, r.cells, &assets(), &match_file).unwrap();
    assert_eq!(n, exit.commands.len());
    let path = dir.join("loaded.ron");
    std::fs::write(&path, text).unwrap();
    let scenario = sf_headless::scenario::Scenario::load(&path).unwrap();
    assert_eq!(scenario.ticks, end);
    let outcome = sf_headless::run::run(
        &scenario,
        &sf_headless::run::RunOptions {
            ticks: end,
            every: 1,
        },
    )
    .unwrap();
    let wrong: Vec<u64> = outcome
        .samples
        .iter()
        .filter(|s| {
            let t = Tick(s.ticks - 1);
            exit.checksum_after(t).or(straight.checksum_after(t)) != Some(s.checksum)
        })
        .map(|s| s.ticks)
        .collect();
    assert!(
        wrong.is_empty(),
        "{} ticks differ: {:?}",
        wrong.len(),
        wrong.first()
    );
    std::fs::remove_dir_all(&dir).ok();
}

/// A refused load in a game that records (`--record`): the game is not stopped and no `FILE.restartN` is written,
/// because the record of the game that ends is written only once the loaded scene is built.
#[test]
fn a_refused_load_does_not_end_the_record_of_the_running_game() {
    let dir = scratch("refused_record");
    let file = dir.join("ai.sfsave");
    let mut saved = runner(&format!("--match m1_ai --save-at 20 {}", file.display()));
    step_to(&mut saved, 20);
    wait_save(&mut saved).unwrap();
    drop(saved);
    let rec = dir.join("play.ron");
    let mut r = runner(&format!("--match m1_ai --record {}", rec.display()));
    step_to(&mut r, 30);
    dirty(&mut r);
    let before = state(&r);
    let mut level = r.options.clone();
    level.match_file = None;
    level.ai_level = Some("no_such_level".to_owned());
    level.load = Some(file.clone());
    assert!(r.load_with(level).is_err());
    let mut damaged = std::fs::read(&file).unwrap();
    let n = damaged.len();
    damaged[n / 2] ^= 4;
    std::fs::write(dir.join("damaged.sfsave"), damaged).unwrap();
    assert!(r.load(&dir.join("damaged.sfsave")).is_err());
    assert_eq!(state(&r), before);
    assert!(r.sim.is_running(), "the running game was not stopped");
    assert!(
        !crate::record::restart_path(&rec, 1).exists(),
        "no record of an ended game"
    );
    step_to(&mut r, 31);
    // A load that works ends it, with its record.
    r.load(&file).unwrap();
    assert!(crate::record::restart_path(&rec, 1).exists());
    std::fs::remove_dir_all(&dir).ok();
}

/// A refused load keeps the model pack of `--models` (the new scene takes it only once it is made), and a load
/// that works hands it on to the loaded scene.
#[test]
fn a_refused_load_keeps_the_model_pack() {
    let dir = scratch("pack");
    let file = dir.join("ai.sfsave");
    let mut saved = runner(&format!("--match m1_ai --save-at 10 {}", file.display()));
    step_to(&mut saved, 10);
    wait_save(&mut saved).unwrap();
    drop(saved);
    let o = options("--match m1_ai");
    let map = make_map(&o).unwrap();
    let pack = load_pack(crate::args::DEMO_PACK).expect("the test pack loads");
    let mut r = Runner::with_sim(
        o,
        map,
        sf_render::TerrainConfig::embedded().lod,
        Some(pack),
        Arc::new(AtomicBool::new(false)),
        SimConfig::manual(),
    )
    .unwrap();
    step_to(&mut r, 12);
    assert!(r.pack.is_some());
    let e = r.load(&dir.join("missing.sfsave")).unwrap_err();
    assert!(e.contains("cannot read"), "{e}");
    let mut level = r.options.clone();
    level.match_file = None;
    level.ai_level = Some("no_such_level".to_owned());
    level.load = Some(file.clone());
    assert!(r.load_with(level).is_err());
    assert!(r.pack.is_some(), "a refused load keeps the pack");
    r.load(&file).unwrap();
    assert!(r.pack.is_some(), "the loaded scene has it");
    std::fs::remove_dir_all(&dir).ok();
}

/// After `--load`, the menu's Restart plays the match from its start (not the save again), and the menu's "match
/// against the computer" at the save's level does not reuse the loaded game as an unplayed one.
#[test]
fn a_restart_after_a_load_plays_the_match_from_its_start() {
    let dir = scratch("restart");
    let file = dir.join("normal.sfsave");
    let at = 60;
    let mut saved = runner(&format!(
        "--match m1_ai --ai normal --save-at {at} {}",
        file.display()
    ));
    step_to(&mut saved, at);
    wait_save(&mut saved).unwrap();
    drop(saved);
    let start = runner("--match m1_ai --ai normal").sim.latest().tick();
    assert!(start.0 < at);
    let line = format!("--load {} --match m1_ai --ai normal", file.display());
    let mut r = runner(&line);
    assert!(!r.pristine, "a loaded game is not an unplayed scene");
    assert_eq!(r.sim.latest().tick(), Tick(at));
    assert!(r.apply_to_game(vec![Outcome::Restart]).is_empty());
    assert_eq!(r.sim.latest().tick(), start, "the match from its start");
    assert_eq!(r.options.load, None);
    let mut r = runner(&line);
    assert!(
        r.apply_to_game(vec![Outcome::StartAiMatch { level: "normal" }])
            .is_empty()
    );
    assert_eq!(
        r.sim.latest().tick(),
        start,
        "a new match, not the loaded one"
    );
    assert_eq!(r.options.load, None);
    std::fs::remove_dir_all(&dir).ok();
}

/// One frame of the runner's HUD at the clock `ms` or without one, as the window's frame builds it.
fn hud_frame(r: &mut Runner, ms: Option<u64>) {
    let stats = crate::hud::HudStats {
        motion_ms: ms,
        ..r.frame_stats(Instant::now(), 1.0)
    };
    r.hud.frame_from(
        sf_ui::UiInput::default(),
        (1920, 1080),
        1.0,
        &mut r.camera,
        &r.snap,
        &r.ghosts,
        stats,
        None,
    );
}

/// WP11.17m-6: after a restart and after a load the HUD's first frame stands still. The plate of what was selected
/// and the foot of the tab that was open do not move on over the new game.
#[test]
fn the_first_frame_after_a_restart_or_a_load_stands_still() {
    let dir = scratch("stands_still");
    let file = dir.join("game.sfsave");
    for load in [false, true] {
        let mut r = runner("--match m1_ai");
        r.pristine = false;
        step_to(&mut r, 60);
        if load {
            save_now(&mut r, &file).unwrap();
        }
        r.hud.bake_minimap_for_test(&r.map);
        let snap = r.snap.clone();
        let mut own = snap.views().iter();
        let own = own.find(|v| v.owner == commands::LOCAL_PLAYER).unwrap().id;
        r.selection.click(&snap, Some(own), false);
        r.hud.show_sidebar_tab(crate::sidebar::Tab::Vehicles);
        hud_frame(&mut r, Some(1000));
        hud_frame(&mut r, Some(1500));
        let old = r.hud.drawn_for_test();
        match load {
            true => r.load(&file).unwrap(),
            false => assert!(r.apply_to_game(vec![Outcome::Restart]).is_empty()),
        }
        assert!(r.selection.is_empty());
        hud_frame(&mut r, Some(1520));
        let first = r.hud.drawn_for_test();
        hud_frame(&mut r, None);
        assert!(first == r.hud.drawn_for_test(), "load {load}: it moves");
        assert!(first != old, "load {load}: the old frame");
    }
    std::fs::remove_dir_all(&*dir).ok();
}

/// A rename that fails (a directory stands at the target) leaves no temporary file and the directory as it was;
/// a write that works replaces the directory entry and does not write into the old file (a hard link to the old
/// file keeps the old bytes: a copy over the target would change them). That the bytes reached the disk
/// (`sync_all`) is not observable in a test: it is checked by reading the code.
#[test]
fn a_failed_rename_leaves_no_temporary_file_and_a_write_replaces_the_file() {
    let dir = scratch("rename");
    let path = dir.join("game.sfsave");
    std::fs::create_dir(&path).unwrap();
    std::fs::write(path.join("inside"), b"x").unwrap();
    assert!(write_atomic(&path, b"new").is_err());
    assert!(
        !save::temp_path(&path).exists(),
        "the temporary file is removed"
    );
    assert_eq!(std::fs::read(path.join("inside")).unwrap(), b"x");
    std::fs::remove_dir_all(&path).unwrap();
    write_atomic(&path, b"old save").unwrap();
    let link = dir.join("old.link");
    std::fs::hard_link(&path, &link).unwrap();
    write_atomic(&path, b"new save").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"new save");
    assert_eq!(
        std::fs::read(&link).unwrap(),
        b"old save",
        "the old file was replaced, not overwritten"
    );
    assert!(!save::temp_path(&path).exists());
    std::fs::remove_dir_all(&dir).ok();
}

/// `sf_game --load FILE` at the start of the program: the window's `on_start` makes the announcer again
/// (`Runner::new_announcer`, with the audio system's config), and it is the loaded game's, without a settle
/// window: after the first snapshot (the baseline) an event is announced at once. A new match keeps its window.
#[test]
fn a_game_started_with_load_announces_at_once() {
    let dir = scratch("start_load");
    let file = dir.join("ai.sfsave");
    let mut saved = runner(&format!("--match m1_ai --save-at 300 {}", file.display()));
    step_to(&mut saved, 300);
    wait_save(&mut saved).unwrap();
    drop(saved);
    for line in [
        format!("--load {}", file.display()),
        "--match m1_ai".to_owned(),
    ] {
        let mut r = runner(&line);
        // What `on_start` does once the audio system exists.
        r.new_announcer(AudioConfig::embedded().announce);
        observe_base(&mut r.announcer, &r.snap, r.catalog.as_ref(), 1_000);
        let tick = r.sim.latest().tick().0;
        step_to(&mut r, tick + 1);
        observe_base(&mut r.announcer, &r.snap, r.catalog.as_ref(), 1_050);
        let said = r
            .announcer
            .raise_live(announce::Announcement::BaseUnderAttack, 1_100);
        assert_eq!(
            said,
            r.options.load.is_some(),
            "{line}: settled at once only after a load"
        );
    }
}

/// WP13.1h: `--load` without `--match` follows only a relative path of plain names from section `I`.
#[test]
fn a_saved_match_path_outside_the_assets_is_not_followed() {
    let root = Path::new("assets_root");
    assert_eq!(
        save::saved_match_path("matches/m1_ai.ron", root),
        Some(root.join("matches/m1_ai.ron"))
    );
    assert_eq!(
        save::saved_match_path("./m.ron", root),
        Some(root.join("./m.ron"))
    );
    for bad in [
        "",
        "/etc/passwd",
        "../secret.ron",
        "matches/../../x.ron",
        "C:\\x.ron",
        "matches\\..\\x.ron",
    ] {
        assert_eq!(save::saved_match_path(bad, root), None, "{bad:?}");
    }
}

/// WP13.1h: `prepare_load` itself refuses a save whose section `I` names its match outside the assets, and
/// takes a plain relative name under the assets.
#[test]
fn prepare_load_does_not_follow_a_match_path_outside_the_assets() {
    let dir = scratch("outside_path");
    let write = |file: &str, name: &str| {
        let identity = savefile::Identity {
            kind: savefile::SaveKind::Match,
            name: name.to_owned(),
            ai_level: None,
            seed: 1,
            cells: (8, 8),
            speed_raw: 1,
            local_player: 0,
        };
        let bytes = savefile::write_bytes(&identity, 0, Tick(1), 0, &[], &[], &[], &[]).unwrap();
        let path = dir.join(file);
        std::fs::write(&path, bytes).unwrap();
        path
    };
    for (file, name) in [("abs.sav", "/etc/passwd"), ("up.sav", "../x.ron")] {
        let path = write(file, name);
        let mut o = options(&format!("--load {}", path.display()));
        let refused = prepare_load(&mut o).unwrap_err();
        assert!(refused.contains("give --match"), "{name}: {refused}");
        assert_eq!(o.match_file, None, "{name}: no match taken from the file");
    }
    let path = write("rel.sav", "matches/m1_ai.ron");
    let mut o = options(&format!("--load {}", path.display()));
    prepare_load(&mut o).unwrap();
    assert_eq!(o.match_file, Some(Some(assets().join("matches/m1_ai.ron"))));
}

/// WP9.4b-2 (review of #210): `--ai unfair --record` through the Runner writes the level into the record
/// (`Runner::write_record` -> `record::write_at_level`), and the record builds the world with the income bonus.
/// A record written without the level (`write`, or `None`) fails here: the test goes through the Runner's own path.
#[test]
fn the_runner_writes_the_ai_level_into_its_record() {
    let dir = scratch("record_level");
    let rec = dir.join("unfair.ron");
    let mut r = runner(&format!(
        "--match m1_ai --ai unfair --record {}",
        rec.display()
    ));
    step_to(&mut r, 25);
    let exit = r.sim.stop().clone();
    r.write_record(&exit, None);
    let scenario = sf_headless::scenario::Scenario::load(&rec).expect("the record was written");
    let game = scenario.game.as_ref().expect("a game record");
    assert_eq!(game.ai_level.as_deref(), Some("unfair"));
    let world = scenario.build_fresh_world().unwrap();
    assert_eq!(world.income_bonus(PlayerId(1)), 250);
    assert_eq!(world.income_bonus(PlayerId(0)), 0);

    // Without `--ai` the record carries no level and builds no bonus.
    let plain = dir.join("plain.ron");
    let mut p = runner(&format!("--match m1_ai --record {}", plain.display()));
    step_to(&mut p, 25);
    let exit = p.sim.stop().clone();
    p.write_record(&exit, None);
    let scenario = sf_headless::scenario::Scenario::load(&plain).unwrap();
    assert_eq!(scenario.game.as_ref().unwrap().ai_level, None);
    assert_eq!(
        scenario
            .build_fresh_world()
            .unwrap()
            .income_bonus(PlayerId(1)),
        0
    );
}

/// WP9.4b-2 (review of #210): `--replay RECORD` plays at the level the record carries, as `--replay SAVE` does,
/// and an explicit `--ai` that contradicts it is refused.
#[test]
fn a_record_replays_at_the_level_it_was_played_at() {
    let dir = scratch("replay_level");
    let rec = dir.join("unfair.ron");
    let mut r = runner(&format!(
        "--match m1_ai --ai unfair --record {}",
        rec.display()
    ));
    step_to(&mut r, 25);
    let exit = r.sim.stop().clone();
    r.write_record(&exit, None);
    let f = rec.display();

    let level = |line: &str| try_runner(line).map(|r| r.options.ai_level.clone());
    assert_eq!(
        level(&format!("--match m1_ai --replay {f}"))
            .unwrap()
            .as_deref(),
        Some("unfair"),
        "taken from the record"
    );
    assert_eq!(
        level(&format!("--match m1_ai --ai unfair --replay {f}"))
            .unwrap()
            .as_deref(),
        Some("unfair")
    );
    let refused = level(&format!("--match m1_ai --ai hard --replay {f}")).unwrap_err();
    assert!(
        refused.contains("unfair") && refused.contains("hard"),
        "{refused}"
    );

    // A record without a level leaves `--ai` alone.
    let plain = dir.join("plain.ron");
    let mut p = runner(&format!("--match m1_ai --record {}", plain.display()));
    step_to(&mut p, 25);
    let exit = p.sim.stop().clone();
    p.write_record(&exit, None);
    let g = plain.display();
    assert_eq!(level(&format!("--match m1_ai --replay {g}")).unwrap(), None);
    assert_eq!(
        level(&format!("--match m1_ai --ai hard --replay {g}"))
            .unwrap()
            .as_deref(),
        Some("hard")
    );
}
