//! What a mission's triggers tell the player (WP10.3a, `docs/rules/triggers.md`): the text of a `Message`
//! in a panel at the top middle of the window, and a `CameraTo` that moves the camera of the local player.
//!
//! Presentation only: the simulation decides when (it puts a [`TriggerNote`] in the step's notes, which the
//! sim thread queues without loss, [`crate::sim_thread::SimHandle::drain_notes`]); nothing here reaches
//! `sf_sim`. The texts and the zones are the mission file's ([`MissionHost::of`]); the look is
//! `assets/config/mission_look.ron` ([`sf_data::mission_look`]).
//!
//! A message is for every player (the action has no player); a camera move only for the local player. The
//! board is not saved: a loaded game starts with an empty panel.

use std::collections::VecDeque;

use sf_data::mission::MissionDef;
use sf_data::mission_look::MissionLook;
use sf_sim::triggers::TriggerNote;
use sf_sim::{PlayerId, Tick};
use sf_ui::{Rect, Ui};

use crate::hud_material::{FACE, measure};
use crate::hud_mounts::{MOST_ROWS, PlateSizes, alert_plate, quiet_plate, text_plate};

/// The shipped look, read once.
pub fn shipped_look() -> &'static MissionLook {
    static LOOK: std::sync::OnceLock<MissionLook> = std::sync::OnceLock::new();
    LOOK.get_or_init(MissionLook::embedded)
}

/// What the host needs of the mission to show its notes: the message texts and the zones, by index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MissionHost {
    /// The texts, as `sf_bridge::mission_messages` numbers them.
    pub messages: Vec<String>,
    /// The zones in file order: `(min, max)` cells, both included.
    pub zones: Vec<((u32, u32), (u32, u32))>,
    /// What the player has to do.
    pub objectives: crate::objectives::ObjectiveList,
}

impl MissionHost {
    /// The texts and zones of `def`.
    pub fn of(def: &MissionDef) -> MissionHost {
        MissionHost {
            messages: sf_bridge::mission_messages(def),
            zones: def.zones.iter().map(|z| (z.min, z.max)).collect(),
            objectives: crate::objectives::ObjectiveList::of(def),
        }
    }

    /// The middle of zone `zone` on the ground, in metres (a cell is
    /// [`sf_math::render_bridge::METRES_PER_CELL`] across); `None` for an index the mission does not have.
    pub fn zone_focus_metres(&self, zone: u16) -> Option<(f64, f64)> {
        let ((x0, y0), (x1, y1)) = *self.zones.get(usize::from(zone))?;
        let cell = f64::from(sf_math::render_bridge::METRES_PER_CELL);
        // The middle of the rectangle: from the west edge of `min` to the east edge of `max`.
        let mid = |a: u32, b: u32| (f64::from(a) + f64::from(b) + 1.0) * 0.5 * cell;
        Some((mid(x0, x1), mid(y0, y1)))
    }
}

/// The lines on the panel and when each goes.
#[derive(Clone, Debug, Default)]
pub struct NoteBoard {
    lines: VecDeque<(String, u64)>,
    /// Messages that wait for a place, oldest first: at most `max_lines` stand, none is lost.
    waiting: VecDeque<String>,
    /// When [`NoteBoard::hold`] was last asked.
    last_ms: u64,
}

impl NoteBoard {
    /// An empty board.
    pub fn new() -> NoteBoard {
        NoteBoard::default()
    }

    /// Takes the notes in order: a message joins the panel until `now_ms + look.show_ms`; when
    /// `look.max_lines` already stand it waits, and its time starts when it comes on. A camera move for
    /// `local` is returned, the last one wins. A message index without a text shows nothing.
    pub fn apply(
        &mut self,
        notes: &[TriggerNote],
        host: &MissionHost,
        local: PlayerId,
        now_ms: u64,
        look: &MissionLook,
    ) -> Option<(f64, f64)> {
        let mut camera = None;
        for n in notes {
            match *n {
                TriggerNote::Message { text, .. } => {
                    if let Some(t) = host.messages.get(usize::from(text)) {
                        self.waiting.push_back(t.clone());
                    }
                }
                TriggerNote::Camera { zone, player, .. } => {
                    if player == local
                        && let Some(f) = host.zone_focus_metres(zone)
                    {
                        camera = Some(f);
                    }
                }
            }
        }
        self.fill(now_ms, look);
        camera
    }

    /// Puts waiting messages on the panel while it has room.
    fn fill(&mut self, now_ms: u64, look: &MissionLook) {
        while self.lines.len() < usize::from(look.max_lines) {
            let Some(text) = self.waiting.pop_front() else {
                break;
            };
            self.lines
                .push_back((text, now_ms + u64::from(look.show_ms)));
        }
    }

    /// Stops the time of the lines the last frame could not show whole, since that frame: `cut` has bit `i` for
    /// line `i` of [`NoteBoard::lines`] ([`Drawn::cut`]). Once per frame, before the notes of the new one.
    pub fn hold(&mut self, cut: u32, now_ms: u64) {
        let passed = now_ms.saturating_sub(self.last_ms);
        self.last_ms = now_ms;
        for (i, (_, until)) in self.lines.iter_mut().enumerate().take(32) {
            if cut >> i & 1 == 1 {
                *until += passed;
            }
        }
    }

    /// The lines that stand at `now_ms`, oldest first; the ones that went are dropped and waiting ones
    /// take their places.
    pub fn lines(&mut self, now_ms: u64, look: &MissionLook) -> Vec<String> {
        self.lines.retain(|(_, until)| *until > now_ms);
        self.fill(now_ms, look);
        self.lines.iter().map(|(t, _)| t.clone()).collect()
    }
}

/// What the runner keeps of a mission: its texts and zones, the panel, and a reused buffer for the notes.
#[derive(Debug, Default)]
pub struct MissionView {
    host: MissionHost,
    board: NoteBoard,
    scratch: Vec<TriggerNote>,
    /// The newest message and the tick it came in: the closing line of the result (WP12.8-6).
    last: Option<(Tick, u16)>,
}

impl MissionView {
    /// The view of a scene with `host` (empty outside a match).
    pub fn new(host: MissionHost) -> MissionView {
        MissionView {
            host,
            board: NoteBoard::new(),
            scratch: Vec::new(),
            last: None,
        }
    }

    /// The objectives as they stand in `snap` for `local`; `None` for a mission without them.
    pub fn objectives(
        &self,
        snap: &crate::sim_snapshot::SimSnapshot,
        local: PlayerId,
    ) -> Option<crate::objectives::Objectives> {
        let (variables, result) = (snap.trigger_variables(), snap.match_result());
        self.host.objectives.now(variables, result, local)
    }

    /// The text of the newest message when it came at most `within` ticks before `end`, or after it: what the mission
    /// says about its end. An older one is about something else.
    pub fn last_message(&self, end: Tick, within: u32) -> Option<&str> {
        let (tick, text) = self.last?;
        (tick.0 + u64::from(within) >= end.0)
            .then(|| self.host.messages.get(usize::from(text)))
            .flatten()
            .map(String::as_str)
    }

    /// Once per frame: takes the notes the sim thread queued, puts the messages on the panel and returns
    /// where the local player's camera must go, if a note says so. Returns the lines to draw. `cut` = which
    /// lines of the last frame the panel under them cut ([`Drawn::cut`]): their time stands still.
    pub fn frame(
        &mut self,
        sim: &crate::sim_thread::SimHandle,
        local: PlayerId,
        now_ms: u64,
        cut: u32,
    ) -> (Option<(f64, f64)>, Vec<String>) {
        self.board.hold(cut, now_ms);
        self.scratch.clear();
        sim.drain_notes(&mut self.scratch);
        for note in &self.scratch {
            if let TriggerNote::Message { tick, text } = *note {
                self.last = Some((tick, text));
            }
        }
        let camera = self
            .board
            .apply(&self.scratch, &self.host, local, now_ms, shipped_look());
        (camera, self.board.lines(now_ms, shipped_look()))
    }
}

/// The rows of the messages `lines` (oldest first), each on a plate of its own of at most `room` pixels of
/// text, in at most `allowed` pixels of height: a message has at most [`MOST_ROWS`] rows, and the last row
/// of one that is longer ends in "...". The oldest messages go first, as whole messages; a newest message
/// that is still too tall loses its last rows. One row always stays, whatever `allowed` is. With them which
/// lines `allowed` cut, as [`Drawn::cut`].
fn fit_plates(
    lines: &[String],
    room: f32,
    allowed: f32,
    sizes: &PlateSizes,
    measure: &dyn Fn(&str) -> f32,
    shorten: &dyn Fn(&str) -> String,
) -> (Vec<Vec<String>>, u32) {
    let mut kept: Vec<Vec<String>> = Vec::new();
    let mut left = allowed;
    let mut cut = 0;
    for (i, line) in lines.iter().enumerate().rev() {
        let mut rows = crate::menu_view::wrap(line, room, measure);
        let mut most = MOST_ROWS;
        if kept.is_empty() {
            while most > 1 && sizes.height(most.min(rows.len())) > left {
                most -= 1;
            }
        } else if sizes.height(rows.len().min(most)) > left {
            // This one and every older one.
            cut |= u32::MAX >> (31 - i.min(31));
            break;
        }
        if most < MOST_ROWS && rows.len() > most {
            cut |= 1 << i.min(31);
        }
        if rows.len() > most {
            rows.truncate(most);
            if let Some(last) = rows.last_mut() {
                *last = shorten(&format!("{}...", last.trim_end()));
            }
        }
        left -= sizes.height(rows.len()) + sizes.gap;
        kept.push(rows);
    }
    kept.reverse();
    (kept, cut)
}

/// What [`draw_in`] drew.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drawn {
    /// The box the plates took, `None` for nothing.
    pub at: Option<Rect>,
    /// Bit `i`: line `i` is left out or has lost rows for want of height (not for being longer than a plate).
    pub cut: u32,
}

/// Draws the alert, if one stands, and under it `lines` (oldest first), each on a plate of its own, from the
/// upper left corner of `rect` (one row, as wide as a plate may be) down. The plates take no pointer. With a
/// `max_bottom` they end there at the latest: the oldest messages go first, and a last message that is still
/// too tall loses its last rows, but one row always stays (a selection slot under it keeps room for two rows
/// of its readout).
pub fn draw_in(
    ui: &mut Ui,
    alert: Option<&str>,
    lines: &[String],
    rect: Rect,
    sizes: &PlateSizes,
    max_bottom: Option<f32>,
) -> Drawn {
    let room = (rect.w - sizes.beside(true)).max(1.0);
    let mut plates = Vec::new();
    let mut y = rect.y;
    if let Some(alert) = alert {
        let alert = ui.shorten_in(FACE, alert, sizes.text_px, room);
        plates.push((vec![alert], alert_plate()));
        y += sizes.row + sizes.gap;
    }
    let allowed = max_bottom.map_or(f32::INFINITY, |b| b - y);
    let (rows, cut) = fit_plates(
        lines,
        room,
        allowed,
        sizes,
        &|t| measure(ui, t, sizes.text_px).0,
        &|t| ui.shorten_in(FACE, t, sizes.text_px, room),
    );
    plates.extend(rows.into_iter().map(|r| (r, quiet_plate())));
    let mut all: Option<Rect> = None;
    let mut y = rect.y;
    for (rows, look) in &plates {
        let mark = ui.mark();
        let at = text_plate(ui, (rect.x, y), rows, *look, sizes);
        if alert.is_some() && all.is_none() {
            // The alert is the first plate. It comes in; another one comes in in its place.
            let slide = crate::hud_motion::shipped().alert;
            let left = -f32::from(slide.px) * ui.scale();
            let version = crate::hud_motion::version(&rows[0]);
            ui.part("alert", version, mark, slide.glide, (left, 0.0));
        }
        y = at.bottom() + sizes.gap;
        let wide = all.map_or(0.0, |a| a.w).max(at.w);
        all = Some(Rect::new(rect.x, rect.y, wide, at.bottom() - rect.y));
    }
    Drawn { at: all, cut }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host() -> MissionHost {
        MissionHost {
            messages: vec!["one".into(), "two".into(), "three".into()],
            zones: vec![((64, 36), (68, 40)), ((0, 0), (0, 0))],
            ..MissionHost::default()
        }
    }

    fn msg(text: u16) -> TriggerNote {
        TriggerNote::Message {
            tick: Tick(5),
            text,
        }
    }

    /// The closing line of a mission's result (WP12.8-6): the newest message, and only one that came with the end.
    #[test]
    fn the_last_message_counts_only_near_the_end() {
        let mut view = MissionView::new(host());
        assert_eq!(view.last_message(Tick(0), 40), None, "no message yet");
        view.last = Some((Tick(100), 1));
        assert_eq!(view.last_message(Tick(100), 40), Some("two"));
        assert_eq!(view.last_message(Tick(140), 40), Some("two"));
        assert_eq!(
            view.last_message(Tick(141), 40),
            None,
            "about something else"
        );
        assert_eq!(
            view.last_message(Tick(90), 40),
            Some("two"),
            "after the end"
        );
        view.last = Some((Tick(100), 9));
        assert_eq!(view.last_message(Tick(100), 40), None, "no such text");
    }

    #[test]
    fn the_host_reads_the_texts_and_zones_of_the_mission() {
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../assets/scenarios/trigger_actions_defs/mission.ron"),
        )
        .unwrap();
        let def = MissionDef::from_ron(&text).unwrap();
        let h = MissionHost::of(&def);
        assert_eq!(
            h.messages,
            vec!["Take the ford.", "Charges set.", "The plant is down."]
        );
        assert_eq!(h.zones, vec![((64, 36), (68, 40)), ((84, 84), (95, 95))]);
    }

    /// The middle of a zone: cells 64..=68 are metres 256..276, so 266; a one-cell zone at 0 is 2 m.
    #[test]
    fn the_camera_goes_to_the_middle_of_the_zone() {
        assert_eq!(host().zone_focus_metres(0), Some((266.0, 154.0)));
        assert_eq!(host().zone_focus_metres(1), Some((2.0, 2.0)));
        assert_eq!(host().zone_focus_metres(2), None);
    }

    /// Plates of ten pixels a row, two apart, a pixel per letter, nine wide.
    fn fitted(lines: &[&str], allowed: f32, measured: &std::cell::Cell<u32>) -> Vec<Vec<String>> {
        let lines: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
        let measure = |t: &str| {
            measured.set(measured.get() + 1);
            t.len() as f32
        };
        let sizes = PlateSizes {
            text_px: 8.0,
            row: 10.0,
            step: 10.0,
            pad: 0.0,
            gap: 2.0,
            sign: 0.0,
        };
        fit_plates(&lines, 9.0, allowed, &sizes, &measure, &|t| t.to_owned()).0
    }

    /// Which lines the height cut: the newest that lost rows, and the older ones that are left out; not one
    /// that is longer than a plate may be.
    #[test]
    fn the_lines_that_are_cut_are_named() {
        let cut = |lines: &[&str], allowed: f32| {
            let lines: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
            let sizes = PlateSizes {
                text_px: 8.0,
                row: 10.0,
                step: 10.0,
                pad: 0.0,
                gap: 2.0,
                sign: 0.0,
            };
            let wide = |t: &str| t.len() as f32;
            fit_plates(&lines, 9.0, allowed, &sizes, &wide, &|t| t.to_owned()).1
        };
        let three = ["old", "older", "aaaa bbbb cccc"];
        assert_eq!(cut(&three, f32::INFINITY), 0);
        assert_eq!(cut(&three, 32.0), 0b001, "the oldest has no room");
        assert_eq!(cut(&three, 20.0), 0b011);
        assert_eq!(cut(&three, 10.0), 0b111, "the newest has lost a row");
        let long = "aaaa bbbb cccc dddd eeee ffff gggg";
        assert_eq!(cut(&[long], f32::INFINITY), 0);
    }

    /// The time of a line that is cut stands still, frame for frame; the others go on time.
    #[test]
    fn a_line_that_is_cut_waits_until_it_was_seen() {
        let look = MissionLook {
            show_ms: 1000,
            max_lines: 3,
            ..MissionLook::embedded()
        };
        let mut b = NoteBoard::new();
        b.hold(0, 5000);
        b.apply(&[msg(0), msg(1)], &host(), PlayerId(0), 5000, &look);
        assert_eq!(b.lines(5000, &look), ["one", "two"]);
        // Two is covered from 5400 to 9400, one is whole.
        b.hold(0, 5400);
        for now in (5500..=9400).step_by(100) {
            b.hold(0b10, now);
            assert_eq!(b.lines(now, &look).last().unwrap(), "two", "at {now}");
            // One has gone at 6000: two is the first line since then.
            if now >= 6000 {
                break;
            }
        }
        assert_eq!(b.lines(6000, &look), ["two"]);
        b.hold(0b1, 9400);
        // It had 600 ms left when it was covered.
        b.hold(0, 9900);
        assert_eq!(b.lines(9900, &look), ["two"]);
        b.hold(0, 10_000);
        assert!(b.lines(10_000, &look).is_empty());
    }

    /// The oldest messages go as whole messages, a newest one still too tall loses its last rows, and no
    /// allowed height, a negative one included, leaves more than one row over it.
    #[test]
    fn the_rows_keep_to_the_allowed_height_and_one_row_always_stays() {
        let n = &std::cell::Cell::new(0);
        // "old" is one row, "aaaa bbbb cccc" two ("aaaa bbbb" is nine wide): 10 + 2 + 20.
        let lines = ["old", "aaaa bbbb cccc"];
        let newest = vec!["aaaa bbbb".to_owned(), "cccc".to_owned()];
        let all = vec![vec!["old".to_owned()], newest.clone()];
        assert_eq!(fitted(&lines, f32::INFINITY, n), all);
        assert_eq!(fitted(&lines, 32.0, n), all);
        assert_eq!(fitted(&lines, 31.0, n), std::slice::from_ref(&newest));
        assert_eq!(fitted(&lines, 20.0, n), [newest]);
        for allowed in [19.0, 10.0, 3.0, 0.0, -1.0, -500.0] {
            let one = [vec!["aaaa bbbb...".to_owned()]];
            assert_eq!(fitted(&lines, allowed, n), one, "{allowed}");
        }
    }

    /// A plate has at most three rows, however much room there is; the third says that there was more.
    #[test]
    fn a_plate_has_at_most_three_rows() {
        let n = &std::cell::Cell::new(0);
        let three = fitted(&["aaaa bbbb cccc dddd eeee"], f32::INFINITY, n);
        assert_eq!(three, [["aaaa bbbb", "cccc dddd", "eeee"]]);
        let more = fitted(&["aaaa bbbb cccc dddd eeee ffff gggg"], f32::INFINITY, n);
        assert_eq!(more, [["aaaa bbbb", "cccc dddd", "eeee ffff..."]]);
    }

    /// A long text costs a number of measurements that grows with its words, not with their square, and
    /// a message behind one that has no place is not measured at all.
    #[test]
    fn each_message_is_measured_once() {
        let words = |n: usize| vec!["aaaa"; n].join(" ");
        let cost = |lines: &[&str]| {
            let count = std::cell::Cell::new(0);
            fitted(lines, 0.0, &count);
            count.get()
        };
        let long = words(400);
        assert!(cost(&[&long]) <= 2 * 400, "{}", cost(&[&long]));
        assert!(
            cost(&[&long, "b", "c"]) < 10,
            "{}",
            cost(&[&long, "b", "c"])
        );
    }

    #[test]
    fn a_camera_note_moves_only_the_local_players_camera() {
        let look = shipped_look();
        let mut b = NoteBoard::new();
        let cam = |zone, p| TriggerNote::Camera {
            tick: Tick(1),
            zone,
            player: PlayerId(p),
        };
        assert_eq!(b.apply(&[cam(0, 1)], &host(), PlayerId(0), 0, look), None);
        assert_eq!(
            b.apply(&[cam(1, 0), cam(0, 0)], &host(), PlayerId(0), 0, look),
            Some((266.0, 154.0)),
            "the last one wins"
        );
        assert!(b.lines(0, look).is_empty(), "a camera note writes no line");
    }

    #[test]
    fn messages_stand_for_their_time_and_the_next_waits_its_turn() {
        let look = MissionLook {
            show_ms: 1000,
            max_lines: 2,
            ..MissionLook::embedded()
        };
        let mut b = NoteBoard::new();
        b.apply(&[msg(0)], &host(), PlayerId(0), 0, &look);
        b.apply(&[msg(1), msg(9)], &host(), PlayerId(0), 500, &look);
        assert_eq!(b.lines(999, &look), vec!["one", "two"]);
        b.apply(&[msg(2)], &host(), PlayerId(0), 600, &look);
        assert_eq!(b.lines(601, &look), vec!["one", "two"], "three waits");
        // One goes; three comes on and has its whole time from then.
        assert_eq!(b.lines(1000, &look), vec!["two", "three"]);
        assert_eq!(b.lines(1500, &look), vec!["three"]);
        assert_eq!(b.lines(1999, &look), vec!["three"]);
        assert!(b.lines(2000, &look).is_empty());
    }
}
