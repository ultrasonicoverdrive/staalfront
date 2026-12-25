//! How a destroyed structure comes down (WP11.14l-3, `docs/rules/destruction.md`): its shell sinks into the ground in a
//! cloud of dust, the rubble comes up under it, and at the end of its time the rubble sinks away.
//!
//! Everything is worked out from the record of the rubble ([`WreckView`]): how long it has lain, how long it still lies,
//! and a hash of where and when it was made. There is no memory, so the same tick gives the same picture after a pause, a
//! loaded game or a replay, whatever frames came before, and rubble that has lain longer simply lies there. The numbers
//! are the block `collapse` of `assets/config/wrecks.ron`. Presentation only: nothing here reaches the simulation.

use serde::Deserialize;
use sf_render::FallPose;
use sf_sim::WreckView;

/// The longest any part of it takes, ticks.
pub const MAX_TICKS: u32 = 200;
/// The most rows of dust.
pub const MAX_ROWS: usize = 12;

/// Where the pieces of a row of dust start.
#[derive(Copy, Clone, Debug, Deserialize, PartialEq, Eq)]
pub enum DustFrom {
    /// Along the four sides of the footprint, each going out from its side.
    Sides,
    /// Spread over the footprint, each going its own way.
    Floor,
    /// Over the middle of it: what rises highest.
    Middle,
}

/// One row of the cloud. The words are those of a `piece` and an emitter of `sprites.ron`.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DustRow {
    /// The entry of the sprite atlas.
    pub entry: String,
    pub from: DustFrom,
    /// One piece for so many metres of side, or for a square of so many metres of floor.
    pub every_m: f32,
    /// Times the size of the entry at the start, and how many times that at the end.
    pub size: f32,
    pub grow: f32,
    pub time_ms: u32,
    /// It begins so long after the death; each piece up to `jitter_ms` later.
    pub delay_ms: u32,
    pub jitter_ms: u32,
    pub out_mps: f32,
    pub rise_mps: f32,
    pub gravity_mps2: f32,
    pub drag_per_s: f32,
    /// The share of the wind that takes it along.
    pub drift: f32,
    /// sRGB; multiplied into the entry, together with the colour of the ground.
    pub colour: (u8, u8, u8),
    pub opacity: f32,
}

/// The block `collapse` of `wrecks.ron`, checked with it.
#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CollapseLooks {
    /// The shell is drawn so long, and has then sunk `shell_sink_m`.
    pub shell_ticks: u32,
    pub shell_sink_m: f32,
    /// How far it has tipped by then, degrees, from and to.
    pub tilt_degrees: (f32, f32),
    /// The share of its light it still shows once the rubble comes up: it goes dark with dust and soot.
    pub shell_dim: f32,
    /// It shakes by so much at first, metres, and no more after `shake_ticks`.
    pub shake_m: f32,
    pub shake_ticks: u32,
    /// The rubble is not drawn before `rubble_from_ticks` and lies in its place `rubble_rise_ticks` later.
    pub rubble_from_ticks: u32,
    pub rubble_rise_ticks: u32,
    /// The fire of the rubble starts then, small, and has its full size `fire_grow_ticks` later.
    pub fire_from_ticks: u32,
    pub fire_grow_ticks: u32,
    /// How deep it is when nothing of it is seen, metres.
    pub rubble_sink_m: f32,
    /// It sinks away over the last so many ticks.
    pub end_ticks: u32,
    /// The largest piece of dust on the screen, pixels.
    pub dust_max_px: f32,
    /// What the dust of all collapses together covers at most, screens; over it every piece is drawn smaller.
    pub dust_fill_screens: f32,
    pub dust: Vec<DustRow>,
}

/// How far a shell has come: the pose, and how far it is shaken off its place, metres.
#[derive(Copy, Clone, Debug, Default, PartialEq)]
pub struct ShellPose {
    pub fall: FallPose,
    pub shift: [f32; 2],
    /// The share of its light it shows.
    pub dim: f32,
}

/// The tick of the snapshot minus `born`.
fn lain(w: &WreckView) -> u64 {
    w.lifetime.saturating_sub(w.ticks_left)
}

/// The ticks it had lain at the start of the tick the picture is in: the picture goes from the state of the snapshot
/// before to that of this one. In the first snapshot a wreck is 0 ticks old, and that picture stands still.
fn since(w: &WreckView) -> u64 {
    lain(w).saturating_sub(1)
}

/// The age of the picture, ticks, a share `alpha` of the way through the last tick.
pub fn age_at(w: &WreckView, alpha: f32) -> f32 {
    (lain(w) as f32 - 1.0 + alpha.clamp(0.0, 1.0)).max(0.0)
}

/// A number from 0 to 1 out of a hash and the place `nth`.
fn part_of(hash: u64, nth: u64) -> f32 {
    let mut x = hash ^ nth.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ (x >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

impl CollapseLooks {
    /// The reason, with the name of the number, when one is out of its bounds.
    pub(crate) fn check(&self) -> Result<(), String> {
        let ticks = [
            ("shell_ticks", self.shell_ticks, 1),
            ("shake_ticks", self.shake_ticks, 1),
            ("rubble_from_ticks", self.rubble_from_ticks, 0),
            ("rubble_rise_ticks", self.rubble_rise_ticks, 1),
            // Never before the rubble lies in its place.
            (
                "fire_from_ticks",
                self.fire_from_ticks,
                self.rubble_lies_after(),
            ),
            ("fire_grow_ticks", self.fire_grow_ticks, 1),
            ("end_ticks", self.end_ticks, 1),
        ];
        for (name, n, least) in ticks {
            if !(least..=MAX_TICKS).contains(&n) {
                return Err(format!("{name}: {n}, want {least} to {MAX_TICKS}"));
            }
        }
        if self.rubble_from_ticks > self.shell_ticks {
            return Err("rubble_from_ticks: after shell_ticks nothing would be there".to_owned());
        }
        within("shell_sink_m", self.shell_sink_m, 0.1, 30.0)?;
        within("tilt_degrees", self.tilt_degrees.0, 0.0, 20.0)?;
        within(
            "tilt_degrees",
            self.tilt_degrees.1,
            self.tilt_degrees.0,
            20.0,
        )?;
        within("shell_dim", self.shell_dim, 0.05, 1.0)?;
        within("shake_m", self.shake_m, 0.0, 1.0)?;
        within("rubble_sink_m", self.rubble_sink_m, 0.1, 10.0)?;
        within("dust_max_px", self.dust_max_px, 16.0, 1024.0)?;
        within("dust_fill_screens", self.dust_fill_screens, 0.0, 1.4)?;
        if self.dust.len() > MAX_ROWS {
            return Err(format!(
                "dust: {} rows, at most {MAX_ROWS}",
                self.dust.len()
            ));
        }
        for (i, d) in self.dust.iter().enumerate() {
            d.check()
                .map_err(|e| format!("dust[{i}] ({}): {e}", d.entry))?;
        }
        Ok(())
    }

    /// How the shell of `w` stands at the start and at the end of the tick the picture is in; `None` for what is no
    /// structure and once it is down.
    pub fn shell(&self, w: &WreckView) -> Option<[ShellPose; 2]> {
        let at = since(w);
        if w.footprint.is_none() || at >= u64::from(self.shell_ticks) {
            return None;
        }
        Some([at, lain(w)].map(|t| self.shell_at(w, t)))
    }

    fn shell_at(&self, w: &WreckView, tick: u64) -> ShellPose {
        let hash = crate::wreck_looks::hash_of(w);
        // Like a fall: slowly at first.
        let gone = tick as f32 / self.shell_ticks as f32;
        let gone = gone * gone;
        let (from, to) = self.tilt_degrees;
        let tilt = (from + (to - from) * part_of(hash, 1)).to_radians() * gone;
        let (side, ahead) = (part_of(hash, 2) * std::f32::consts::TAU).sin_cos();
        // To and fro along a line that turns, less and less; it starts and ends on its place.
        let left = 1.0 - tick as f32 / self.shake_ticks as f32;
        let shake = if tick == 0 || left <= 0.0 {
            0.0
        } else if tick.is_multiple_of(2) {
            self.shake_m * left
        } else {
            -self.shake_m * left
        };
        let dark = (tick as f32 / self.rubble_from_ticks.max(1) as f32).min(1.0);
        let (sz, sx) = (part_of(hash, 16 + tick) * std::f32::consts::PI).sin_cos();
        ShellPose {
            fall: FallPose {
                tilt: tilt * ahead,
                roll: tilt * side,
                sink: self.shell_sink_m * gone,
            },
            shift: [shake * sx, shake * sz],
            dim: 1.0 - (1.0 - self.shell_dim) * dark,
        }
    }

    /// How deep the rubble `w` lies at the start and at the end of the tick the picture is in, metres; `None` while it is
    /// not drawn yet. What is no structure lies on the ground.
    pub fn rubble(&self, w: &WreckView) -> Option<[f32; 2]> {
        if w.footprint.is_none() {
            return Some([0.0; 2]);
        }
        let at = since(w);
        let from = u64::from(self.rubble_from_ticks);
        if at < from {
            return None;
        }
        let deep = |(at, left): (u64, u64)| {
            let up = (at - from) as f32 / self.rubble_rise_ticks as f32;
            let to_come = (1.0 - up).max(0.0);
            let gone = (1.0 - left as f32 / self.end_ticks as f32).max(0.0);
            self.rubble_sink_m * (to_come * to_come).max(gone * gone)
        };
        Some([(at, w.ticks_left + 1), (lain(w), w.ticks_left)].map(deep))
    }

    /// The share of its fire that rubble of `age` ticks has: none before `fire_from_ticks`, then more and more.
    pub fn fire_share(&self, age: f32) -> f32 {
        ((age - self.fire_from_ticks as f32) / self.fire_grow_ticks as f32).clamp(0.0, 1.0)
    }

    /// The ticks after which the rubble lies in its place.
    pub fn rubble_lies_after(&self) -> u32 {
        self.rubble_from_ticks + self.rubble_rise_ticks
    }

    /// Seconds until the last of the dust is gone.
    pub fn dust_seconds(&self) -> f32 {
        let end = |d: &DustRow| (d.delay_ms + d.jitter_ms + d.time_ms) as f32 * 0.001;
        self.dust.iter().map(end).fold(0.0, f32::max)
    }
}

impl DustRow {
    fn check(&self) -> Result<(), String> {
        for (name, value, least, most) in [
            ("every_m", self.every_m, 0.25, 20.0),
            ("size", self.size, 0.1, 10.0),
            ("grow", self.grow, 1.0, 5.0),
            ("time_ms", self.time_ms as f32, 50.0, 8000.0),
            ("delay_ms", self.delay_ms as f32, 0.0, 3000.0),
            ("jitter_ms", self.jitter_ms as f32, 0.0, 1000.0),
            ("out_mps", self.out_mps, 0.0, 30.0),
            ("rise_mps", self.rise_mps, 0.0, 20.0),
            ("gravity_mps2", self.gravity_mps2, 0.0, 20.0),
            ("drag_per_s", self.drag_per_s, 0.0, 10.0),
            ("drift", self.drift, 0.0, 1.0),
            ("opacity", self.opacity, 0.05, 3.0),
        ] {
            within(name, value, least, most)?;
        }
        Ok(())
    }
}

/// A number that is none is in no range.
fn within(name: &str, value: f32, least: f32, most: f32) -> Result<(), String> {
    if (least..=most).contains(&value) {
        Ok(())
    } else {
        Err(format!("{name}: {value}, want {least} to {most}"))
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::sandbox_looks;
