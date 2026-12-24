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
use sf_sim::PlayerId;
use sf_sim::triggers::TriggerNote;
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
}

impl MissionHost {
    /// The texts and zones of `def`.
    pub fn of(def: &MissionDef) -> MissionHost {
        MissionHost {
            messages: sf_bridge::mission_messages(def),
            zones: def.zones.iter().map(|z| (z.min, z.max)).collect(),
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
}

impl NoteBoard {
    /// An empty board.
    pub fn new() -> NoteBoard {
        NoteBoard::default()
    }

    /// Takes the notes in order: a message joins the panel until `now_ms + look.show_ms` (the oldest
    /// goes when there are more than `look.max_lines`); a camera move for `local` is returned, the last
    /// one wins. A message index without a text shows nothing.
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
                        self.lines
                            .push_back((t.clone(), now_ms + u64::from(look.show_ms)));
                        while self.lines.len() > usize::from(look.max_lines) {
                            self.lines.pop_front();
                        }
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
        camera
    }

    /// The lines that still stand at `now_ms`, oldest first; the ones that went are dropped.
    pub fn lines(&mut self, now_ms: u64) -> Vec<String> {
        self.lines.retain(|(_, until)| *until > now_ms);
        self.lines.iter().map(|(t, _)| t.clone()).collect()
    }
}

/// What the runner keeps of a mission: its texts and zones, the panel, and a reused buffer for the notes.
#[derive(Debug, Default)]
pub struct MissionView {
    host: MissionHost,
    board: NoteBoard,
    scratch: Vec<TriggerNote>,
}

impl MissionView {
    /// The view of a scene with `host` (empty outside a match).
    pub fn new(host: MissionHost) -> MissionView {
        MissionView {
            host,
            board: NoteBoard::new(),
            scratch: Vec::new(),
        }
    }

    /// Once per frame: takes the notes the sim thread queued, puts the messages on the panel and returns
    /// where the local player's camera must go, if a note says so. Returns the lines to draw.
    pub fn frame(
        &mut self,
        sim: &crate::sim_thread::SimHandle,
        local: PlayerId,
        now_ms: u64,
    ) -> (Option<(f64, f64)>, Vec<String>) {
        self.scratch.clear();
        sim.drain_notes(&mut self.scratch);
        let camera = self
            .board
            .apply(&self.scratch, &self.host, local, now_ms, shipped_look());
        (camera, self.board.lines(now_ms))
    }
}

/// The rows of the messages `lines` (oldest first), each on a plate of its own of at most `room` pixels of
/// text, in at most `allowed` pixels of height: a message has at most [`MOST_ROWS`] rows, and the last row
/// of one that is longer ends in "...". The oldest messages go first, as whole messages; a newest message
/// that is still too tall loses its last rows. One row always stays, whatever `allowed` is.
fn fit_plates(
    lines: &[String],
    room: f32,
    allowed: f32,
    sizes: &PlateSizes,
    measure: &dyn Fn(&str) -> f32,
    shorten: &dyn Fn(&str) -> String,
) -> Vec<Vec<String>> {
    let mut kept: Vec<Vec<String>> = Vec::new();
    let mut left = allowed;
    for line in lines.iter().rev() {
        let mut rows = crate::menu_view::wrap(line, room, measure);
        let mut most = MOST_ROWS;
        if kept.is_empty() {
            while most > 1 && sizes.height(most.min(rows.len())) > left {
                most -= 1;
            }
        } else if sizes.height(rows.len().min(most)) > left {
            break;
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
    kept
}

/// Draws the alert, if one stands, and under it `lines` (oldest first), each on a plate of its own, from the
/// upper left corner of `rect` (one row, as wide as a plate may be) down. The plates take no pointer. With a
/// `max_bottom` they end there at the latest: the oldest messages go first, and a last message that is still
/// too tall loses its last rows, but one row always stays (a selection slot under it keeps room for two rows
/// of its readout). Returns the box they took, `None` for nothing.
pub fn draw_in(
    ui: &mut Ui,
    alert: Option<&str>,
    lines: &[String],
    rect: Rect,
    sizes: &PlateSizes,
    max_bottom: Option<f32>,
) -> Option<Rect> {
    let room = (rect.w - sizes.beside(true)).max(1.0);
    let mut plates = Vec::new();
    let mut y = rect.y;
    if let Some(alert) = alert {
        let alert = ui.shorten_in(FACE, alert, sizes.text_px, room);
        plates.push((vec![alert], alert_plate()));
        y += sizes.row + sizes.gap;
    }
    let allowed = max_bottom.map_or(f32::INFINITY, |b| b - y);
    let rows = fit_plates(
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
        let at = text_plate(ui, (rect.x, y), rows, *look, sizes);
        y = at.bottom() + sizes.gap;
        let wide = all.map_or(0.0, |a| a.w).max(at.w);
        all = Some(Rect::new(rect.x, rect.y, wide, at.bottom() - rect.y));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_sim::Tick;

    fn host() -> MissionHost {
        MissionHost {
            messages: vec!["one".into(), "two".into(), "three".into()],
            zones: vec![((64, 36), (68, 40)), ((0, 0), (0, 0))],
        }
    }

    fn msg(text: u16) -> TriggerNote {
        TriggerNote::Message {
            tick: Tick(5),
            text,
        }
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
        fit_plates(&lines, 9.0, allowed, &sizes, &measure, &|t| t.to_owned())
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
        assert!(b.lines(0).is_empty(), "a camera note writes no line");
    }

    #[test]
    fn messages_stand_for_their_time_and_the_oldest_goes_first() {
        let look = MissionLook {
            show_ms: 1000,
            max_lines: 2,
        };
        let mut b = NoteBoard::new();
        b.apply(&[msg(0)], &host(), PlayerId(0), 0, &look);
        b.apply(&[msg(1), msg(9)], &host(), PlayerId(0), 500, &look);
        assert_eq!(b.lines(999), vec!["one", "two"]);
        b.apply(&[msg(2)], &host(), PlayerId(0), 600, &look);
        assert_eq!(b.lines(601), vec!["two", "three"]);
        assert_eq!(b.lines(1500), vec!["three"]);
        assert!(b.lines(1600).is_empty());
    }
}
