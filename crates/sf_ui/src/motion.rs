//! Motion of what the UI draws (WP11.17m-6): a value on its way to another, a part that comes and goes, a hit that
//! dies out. The caller asks every frame for the value as it is now and draws with it; what is kept between two
//! frames is here, in [`crate::Ui`].
//!
//! * **The clock** is the caller's ([`Ui::set_motion`]), in milliseconds, once per frame. Without one everything
//!   is at its end at once: that is "reduce motion", and every test that does not ask for motion. The same
//!   clocks give the same frames: nothing here reads the time.
//! * **What is seen for the first time stands at its end**, and in the first frame with a clock every part does: a HUD
//!   that is there from the start does not fly in. What is not asked for in a frame is forgotten.
//! * **Only the drawing moves.** What takes the pointer is where the part comes to rest ([`Ui::block_rect`]).

use std::collections::HashMap;

use serde::Deserialize;

use crate::draw::DrawList;
use crate::ui::Ui;

/// How a value goes from its start to its end.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Deserialize)]
pub enum Curve {
    Linear,
    /// Fast, then slower.
    Out,
    /// Faster, then much slower.
    CubicOut,
    /// Slow at both ends.
    CubicInOut,
}

impl Curve {
    /// The share of the way at the share `t` of the time, both 0 to 1.
    pub fn at(self, t: f64) -> f64 {
        let t = t.clamp(0.0, 1.0);
        let left = 1.0 - t;
        match self {
            Curve::Linear => t,
            Curve::Out => 1.0 - left * left,
            Curve::CubicOut => 1.0 - left * left * left,
            Curve::CubicInOut if t < 0.5 => 4.0 * t * t * t,
            Curve::CubicInOut => 1.0 - 4.0 * left * left * left,
        }
    }
}

/// How long a value takes upwards and downwards.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Glide {
    pub up_ms: u16,
    pub down_ms: u16,
    pub curve: Curve,
}

/// What moves: what it is, and which one of them.
pub type Key = (&'static str, u64);

/// A value on its way.
#[derive(Copy, Clone, Debug)]
struct Run {
    from: f64,
    to: f64,
    start_ms: u64,
    ms: u16,
    curve: Curve,
    /// Asked for in this frame.
    seen: bool,
}

impl Run {
    fn at(&self, now: u64) -> f64 {
        let gone = now.saturating_sub(self.start_ms) as f64;
        match f64::from(self.ms) {
            ms if gone >= ms => self.to,
            ms => self.from + (self.to - self.from) * self.curve.at(gone / ms),
        }
    }

    /// The run from the value now to `to`, from `start_ms` on.
    fn turn(&mut self, now: u64, to: f64, start_ms: u64, ms: u16, curve: Curve) {
        *self = Run {
            from: self.at(now),
            to,
            start_ms,
            ms,
            curve,
            seen: true,
        };
    }
}

/// A part of the HUD that comes and goes ([`Ui::part`]).
#[derive(Clone, Debug)]
struct Part {
    version: u64,
    glide: Glide,
    /// Its quads at rest, as they were drawn last.
    drawn: DrawList,
    seen: bool,
}

/// All that moves.
#[derive(Clone, Debug, Default)]
pub(crate) struct Motion {
    now: Option<u64>,
    /// The first frame with a clock.
    first: bool,
    runs: HashMap<Key, Run>,
    versions: HashMap<Key, (u64, Run)>,
    kicks: HashMap<&'static str, u64>,
    /// In the order they were seen first, so that two that go are drawn in the same order every time.
    parts: Vec<(&'static str, Part)>,
}

impl Motion {
    fn begin(&mut self, clock: Option<u64>) {
        let Some(now) = clock else {
            *self = Motion::default();
            return;
        };
        self.first = self.now.is_none();
        self.now = Some(now);
        self.runs.retain(|_, r| std::mem::take(&mut r.seen));
        self.versions
            .retain(|_, (_, r)| std::mem::take(&mut r.seen));
        self.parts.iter_mut().for_each(|(_, p)| p.seen = false);
    }

    /// Parts that go are not drawn on: their letters or their place are no longer right.
    pub(crate) fn forget_parts(&mut self) {
        self.parts.clear();
    }

    fn glide(&mut self, key: Key, start: f64, to: f64, g: Glide) -> f64 {
        let Some(now) = self.now else { return to };
        let start = if self.first { to } else { start };
        let run = self.runs.entry(key).or_insert(Run {
            from: start,
            to: start,
            start_ms: now,
            ms: 0,
            curve: g.curve,
            seen: true,
        });
        run.seen = true;
        if run.to != to {
            let ms = if to > run.to { g.up_ms } else { g.down_ms };
            run.turn(now, to, now, ms, g.curve);
        }
        run.at(now)
    }
}

impl Ui {
    /// The clock of this frame's motion, after [`Ui::begin_frame`]; `None` = nothing moves (the module docs).
    pub fn set_motion(&mut self, clock_ms: Option<u64>) {
        self.motion.begin(clock_ms);
    }

    /// The value of `key` on its way to `to`; one that is seen for the first time comes from `start`.
    pub fn glide(&mut self, key: Key, start: f64, to: f64, g: Glide) -> f64 {
        self.motion.glide(key, start, to, g)
    }

    /// The value of `key` that follows `to` upwards at once and downwards only after `hold_ms`, in `ms`: what a hit
    /// has taken from a bar. Never under `to`.
    pub fn trail(&mut self, key: Key, to: f64, hold_ms: u16, ms: u16) -> f64 {
        let Some(now) = self.motion.now else {
            return to;
        };
        let run = self.motion.runs.entry(key).or_insert(Run {
            from: to,
            to,
            start_ms: now,
            ms: 0,
            curve: Curve::Out,
            seen: true,
        });
        run.seen = true;
        if to < run.to {
            run.turn(now, to, now + u64::from(hold_ms), ms, Curve::Out);
        } else if to > run.to {
            // Mended while the trail stands: it goes on to the new value.
            run.turn(now, to, now, ms, Curve::Out);
        }
        run.at(now).max(to)
    }

    /// How far the new content of `key` has come since its `version` changed, 0 to 1; 1 for the first.
    pub fn changed(&mut self, key: Key, version: u64, g: Glide) -> f32 {
        let Some(now) = self.motion.now else {
            return 1.0;
        };
        let run = |ms| Run {
            from: 0.0,
            to: 1.0,
            start_ms: now,
            ms,
            curve: g.curve,
            seen: true,
        };
        let entry = self.motion.versions.entry(key);
        let (of, at) = entry.or_insert((version, run(0)));
        at.seen = true;
        if *of != version {
            (*of, *at) = (version, run(g.up_ms));
        }
        at.at(now) as f32
    }

    /// Something happened now: [`Ui::since`] counts from this frame.
    pub fn kick(&mut self, what: &'static str) {
        if let Some(now) = self.motion.now {
            self.motion.kicks.insert(what, now);
        }
    }

    /// The share of `ms` that has gone by since `what` was kicked, 0 to 1; `None` when it is over or never was.
    pub fn since(&self, what: &'static str, ms: u16) -> Option<f32> {
        let gone = self
            .motion
            .now?
            .saturating_sub(*self.motion.kicks.get(what)?);
        (gone < u64::from(ms)).then(|| gone as f32 / f32::from(ms))
    }

    /// A slow wave of one turn in `ms`, 0 to 1; 1 without a clock.
    pub fn wave(&self, ms: u16) -> f32 {
        self.motion.now.map_or(1.0, |now| {
            let turn = (now % u64::from(ms.max(1))) as f32 / f32::from(ms.max(1));
            0.5 + 0.5 * (turn * std::f32::consts::TAU).cos()
        })
    }

    /// What was drawn since `mark` ([`Ui::mark`]) is the part `name`: when it was not there in the last frame it
    /// comes in from `from` physical pixels off its place, out of nothing; another `version` comes in again. In a frame
    /// that does not draw it, it fades where it stood ([`Ui::close_parts`]).
    pub fn part(
        &mut self,
        name: &'static str,
        version: u64,
        mark: usize,
        glide: Glide,
        from: (f32, f32),
    ) {
        if self.motion.now.is_none() || mark >= self.mark() {
            return;
        }
        let parts = &mut self.motion.parts;
        let i = parts.iter().position(|(n, _)| *n == name);
        let i = i.unwrap_or_else(|| {
            let part = Part {
                version,
                glide,
                drawn: DrawList::default(),
                seen: true,
            };
            parts.push((name, part));
            parts.len() - 1
        });
        let part = &mut parts[i].1;
        (part.seen, part.glide) = (true, glide);
        part.drawn.clear();
        part.drawn.append(&self.list, mark);
        if part.version != version {
            part.version = version;
            self.motion.runs.remove(&(name, 0));
        }
        let t = self.motion.glide((name, 0), 0.0, 1.0, glide) as f32;
        if t < 1.0 {
            self.carry(mark, (from.0 * (1.0 - t), from.1 * (1.0 - t)), t);
        }
    }

    /// Draws the parts that were not drawn in this frame as they were, fainter until they are gone. They take no
    /// pointer. Once per frame, after everything else.
    pub fn close_parts(&mut self) {
        let mut parts = std::mem::take(&mut self.motion.parts);
        parts.retain(|(name, part)| {
            if part.seen {
                return true;
            }
            let t = self.motion.glide((*name, 0), 0.0, 0.0, part.glide) as f32;
            if t > 0.0 {
                let mark = self.mark();
                self.list.append(&part.drawn, 0);
                self.carry(mark, (0.0, 0.0), t);
            }
            t > 0.0
        });
        self.motion.parts = parts;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::{Color, UiConfig};
    use crate::layout::Rect;
    use crate::ui::UiInput;

    const G: Glide = Glide {
        up_ms: 100,
        down_ms: 200,
        curve: Curve::Linear,
    };

    fn ui() -> Ui {
        Ui::new(UiConfig::default())
    }

    fn at(ui: &mut Ui, ms: u64) {
        ui.begin_frame(UiInput::default(), (400, 300), 1.0);
        ui.set_motion(Some(ms));
    }

    #[test]
    fn every_curve_goes_from_nothing_to_all_and_never_back() {
        use Curve::*;
        for (c, half) in [
            (Linear, 0.5),
            (Out, 0.75),
            (CubicOut, 0.875),
            (CubicInOut, 0.5),
        ] {
            assert_eq!((c.at(0.0), c.at(1.0), c.at(7.0)), (0.0, 1.0, 1.0));
            assert_eq!(c.at(0.5), half, "{c:?}");
            let steps: Vec<f64> = (0..=50).map(|i| c.at(f64::from(i) / 50.0)).collect();
            assert!(steps.windows(2).all(|w| w[0] < w[1]), "{c:?}: {steps:?}");
        }
    }

    /// Up in 100 ms, down in 200; turned round on the way it goes on from where it is. Without a clock, and in the
    /// first frame with one, it is at its end.
    #[test]
    fn a_value_glides_and_turns_round_where_it_is() {
        let mut ui = ui();
        ui.begin_frame(UiInput::default(), (400, 300), 1.0);
        assert_eq!(ui.glide(("a", 0), 0.0, 8.0, G), 8.0);
        at(&mut ui, 1000);
        assert_eq!(ui.glide(("a", 0), 0.0, 0.0, G), 0.0);
        assert_eq!(ui.glide(("b", 0), 0.0, 8.0, G), 8.0, "the first frame");
        for (ms, to, want) in [
            (1010, 8.0, 0.0),
            (1060, 8.0, 4.0),
            (1070, 0.0, 4.8),
            (1170, 0.0, 2.4),
            (1270, 0.0, 0.0),
        ] {
            at(&mut ui, ms);
            let got = ui.glide(("a", 0), 0.0, to, G);
            assert!((got - want).abs() < 1e-9, "{ms}: {got}");
        }
        // Seen for the first time later on: from its start. Not asked for in a frame: forgotten.
        at(&mut ui, 1300);
        assert_eq!(ui.glide(("c", 0), 2.0, 8.0, G), 2.0);
        at(&mut ui, 1350);
        assert_eq!(ui.glide(("c", 0), 2.0, 8.0, G), 5.0);
        at(&mut ui, 1360);
        at(&mut ui, 1370);
        assert_eq!(ui.glide(("c", 0), 2.0, 8.0, G), 2.0);
        // The clock stops: everything is at its end, and comes back so.
        ui.set_motion(None);
        assert_eq!(ui.glide(("c", 0), 2.0, 8.0, G), 8.0);
    }

    #[test]
    fn a_trail_waits_and_then_follows() {
        let mut ui = ui();
        for (ms, to, want) in [
            (0, 100.0, 100.0),
            (10, 60.0, 100.0),
            (260, 60.0, 100.0),
            (460, 60.0, 70.0),
            (660, 60.0, 60.0),
            // Mended: never under the value.
            (670, 80.0, 80.0),
        ] {
            at(&mut ui, ms);
            assert_eq!(ui.trail(("t", 1), to, 250, 400), want, "{ms}");
        }
    }

    #[test]
    fn a_change_a_kick_and_a_wave() {
        let mut ui = ui();
        assert_eq!((ui.since("k", 100), ui.wave(1000)), (None, 1.0));
        for (ms, version, want) in [(0, 7, 1.0), (50, 8, 0.0), (75, 8, 0.25), (150, 8, 1.0)] {
            at(&mut ui, ms);
            assert_eq!(ui.changed(("p", 0), version, G), want, "{ms}");
        }
        ui.kick("k");
        assert_eq!(ui.since("k", 100), Some(0.0));
        at(&mut ui, 200);
        assert_eq!(ui.since("k", 100), Some(0.5));
        at(&mut ui, 250);
        assert_eq!(ui.since("k", 100), None);
        at(&mut ui, 1500);
        assert!(ui.wave(1000) < 1e-6);
    }

    /// A part that comes in slides to its place out of nothing, stands there, and fades there when it is gone; the
    /// frames of the same clocks are the same. One of another version comes in again. A new window forgets it.
    #[test]
    fn a_part_comes_in_and_fades_where_it_stood() {
        let film = || {
            let mut ui = ui();
            let mut frames = Vec::new();
            at(&mut ui, 0);
            for (ms, version) in [
                (1000, Some(1)),
                (1050, Some(1)),
                (1100, Some(1)),
                (1200, None),
                (1300, None),
                (1400, None),
                (1500, Some(1)),
                (1600, Some(1)),
                (1700, Some(2)),
            ] {
                at(&mut ui, ms);
                if let Some(version) = version {
                    let mark = ui.mark();
                    ui.fill(Rect::new(10.0, 50.0, 20.0, 10.0), Color(9, 9, 9, 200));
                    ui.part("p", version, mark, G, (0.0, 12.0));
                }
                ui.close_parts();
                let quads = ui.draw_list().vertices.chunks_exact(4);
                let quads: Vec<_> = quads.map(|q| (q[0].pos[1], q[0].color[3])).collect();
                frames.push(quads);
            }
            frames
        };
        let frames = film();
        let want: [&[(f32, u8)]; 9] = [
            &[(62.0, 0)],
            &[(56.0, 100)],
            &[(50.0, 200)],
            &[(50.0, 200)],
            &[(50.0, 100)],
            &[],
            &[(62.0, 0)],
            &[(50.0, 200)],
            &[(62.0, 0)],
        ];
        for (i, (got, want)) in frames.iter().zip(want).enumerate() {
            assert_eq!(got, want, "frame {i}");
        }
        assert_eq!(frames, film());

        let mut ui = ui();
        at(&mut ui, 0);
        let mark = ui.mark();
        ui.fill(Rect::new(10.0, 50.0, 20.0, 10.0), Color::WHITE);
        ui.part("p", 0, mark, G, (0.0, 0.0));
        ui.begin_frame(UiInput::default(), (500, 300), 1.0);
        ui.set_motion(Some(10));
        ui.close_parts();
        assert!(ui.draw_list().is_empty());
    }
}
