//! The pipelines of the ground and the decals, made on threads of their own (WP11.11v). The driver takes seconds over the terrain
//! shader, so a game with a menu starts them ([`TerrainPipelines::start`]), shows its menu and looks every frame whether they
//! are there ([`TerrainPipelines::poll`]); one that comes when the ground is drawn already is taken by the next
//! frame ([`TerrainPipelines::take_finished`]). Everybody else waits for them ([`TerrainPipelines::finish`]).
//!
//! `plain` draws the chunks without a shore or a bridge, `full` has the code for those too (`override WATERSIDE`, WP11.18c4).
//! `water` draws the moving water over its bed (`water.wgsl`, WP11.19a). They belong to the renderer and not to a map: the
//! next map with the same sample count uses them again.
//! `decal` is the pipeline of the ground decals: it takes the layout of the ground too, so it is made here, once, beside
//! the others, and the ground is not drawn before it is there.
//!
//! A thread that panics (a wrong shader panics in wgpu), one that ends without an answer and one that is not done after
//! [`PATIENCE`] all come out as an error text, never as a wait without end.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::terrain_gpu::{ShaderCode, build_pipeline};
use crate::water_gpu;

/// How long a pipeline may take. Far over the slowest seen (under a minute, a software adapter with other work beside it): it
/// only ends a driver that hangs.
const PATIENCE: Duration = Duration::from_secs(10 * 60);

/// Something a thread is making.
struct Making<T> {
    answer: Receiver<Result<T, String>>,
    thread: Option<JoinHandle<()>>,
    since: Instant,
    /// Wait for the thread when nobody wants its answer any more. A headless renderer does: the next software device may
    /// not be made while a thread still works on this one ([`crate::gpu::HeadlessSlot`]). A window does not, so that
    /// closing it never waits for the driver; the end of the process ends the thread.
    join: bool,
}

impl<T> Drop for Making<T> {
    fn drop(&mut self) {
        if let (true, Some(thread)) = (self.join, self.thread.take()) {
            let _ = thread.join();
        }
    }
}

enum Slot<T> {
    Empty,
    Making(Making<T>),
    Ready(T),
    Failed(String),
}

impl<T: Send + 'static> Slot<T> {
    /// Nothing is in the slot any more. The thread that was still at work, if somebody has to join it.
    fn empty(&mut self) -> Option<JoinHandle<()>> {
        match std::mem::replace(self, Slot::Empty) {
            Slot::Making(mut m) if m.join => m.thread.take(),
            _ => None,
        }
    }

    fn start(name: &str, join: bool, make: impl FnOnce() -> T + Send + 'static) -> Self {
        let (tx, answer) = channel();
        let work = move || {
            let made = catch_unwind(AssertUnwindSafe(make)).map_err(|cause| {
                let text = cause.downcast_ref::<String>().map(String::as_str);
                text.or_else(|| cause.downcast_ref::<&str>().copied())
                    .unwrap_or("panic without a text")
                    .to_owned()
            });
            let _ = tx.send(made);
        };
        match std::thread::Builder::new().name(name.into()).spawn(work) {
            Ok(thread) => Slot::Making(Making {
                answer,
                thread: Some(thread),
                since: Instant::now(),
                join,
            }),
            Err(e) => Slot::Failed(format!("no thread: {e}")),
        }
    }

    /// Takes the answer if there is one; with `wait` it stays until there is, or until `patience` is over.
    fn settle(&mut self, wait: bool, patience: Duration) {
        let Slot::Making(m) = self else {
            return;
        };
        let left = patience.saturating_sub(m.since.elapsed());
        let answer = if wait {
            m.answer.recv_timeout(left)
        } else {
            m.answer.try_recv().map_err(|e| match e {
                TryRecvError::Empty => RecvTimeoutError::Timeout,
                TryRecvError::Disconnected => RecvTimeoutError::Disconnected,
            })
        };
        let next = match answer {
            Ok(Ok(made)) => Slot::Ready(made),
            Ok(Err(text)) => Slot::Failed(text),
            Err(RecvTimeoutError::Disconnected) => {
                Slot::Failed("its thread ended without an answer".into())
            }
            Err(RecvTimeoutError::Timeout) if wait || left.is_zero() => {
                // Left alone: joining a thread that hangs would hang too.
                m.join = false;
                Slot::Failed(format!("not ready after {} s", patience.as_secs()))
            }
            Err(RecvTimeoutError::Timeout) => return,
        };
        *self = next;
    }

    fn ready(&self) -> Option<&T> {
        match self {
            Slot::Ready(made) => Some(made),
            _ => None,
        }
    }

    fn error(&self) -> Option<&str> {
        match self {
            Slot::Failed(text) => Some(text),
            _ => None,
        }
    }
}

/// What the ground of a map needs beside the plain pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Needs {
    /// The map has a shore or a bridge.
    pub full: bool,
    /// Moving water lies on the map.
    pub water: bool,
}

/// Every pipeline: what a start that does not know its map yet begins with.
pub(crate) const ALL: Needs = Needs {
    full: true,
    water: true,
};

/// The pipelines the ground is drawn with.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Chosen<'a, P> {
    /// For the chunks without a shore or a bridge, and for those with one.
    pub dry: &'a P,
    pub waterside: &'a P,
    /// For the moving water; `None` = there is none on the map.
    pub water: Option<&'a P>,
}

/// What draws the ground, from `[plain, full, water]` as far as they are there; `None` = it cannot be drawn yet. The full
/// pipeline alone draws everything (the picture is the same, WP11.18c4); the plain one alone draws only a map that has no
/// shore and no bridge. With moving water on the map there is no ground at all without its pipeline: the bed is left out where
/// the water hides it, so the bed alone would show black.
fn choose<'a, P>(there: [Option<&'a P>; 3], needs: Needs) -> Option<Chosen<'a, P>> {
    let [plain, full, water] = there;
    let (dry, waterside) = match (plain, full) {
        (Some(p), Some(f)) => (p, f),
        (None, Some(f)) => (f, f),
        (Some(p), None) if !needs.full => (p, p),
        _ => return None,
    };
    let water = if needs.water { Some(water?) } else { None };
    Some(Chosen {
        dry,
        waterside,
        water,
    })
}

/// Whether the ground can be drawn ([`crate::Renderer::poll_ground`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GroundState {
    /// All of it.
    Ready,
    /// Its pipelines are still being made; none of it is drawn.
    Waiting,
    /// It will never be drawn, and why.
    Failed(String),
}

/// What the pipelines are made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    pub samples: u32,
    /// The photo tiles of the dev switch.
    pub photo: bool,
}

/// A pipeline's thread waits for a message on its gate before it starts, so a GPU test can hold it back; a gate whose sender
/// is dropped makes the thread panic. `[plain, full, water, decal]`.
pub type Gates = [Option<Receiver<()>>; 4];

pub(crate) struct TerrainPipelines {
    /// The layout of group 1, shared with every terrain and with what draws on it (decals, tufts).
    pub layout: wgpu::BindGroupLayout,
    /// The layout of group 2 of the moving water, shared with the water of every map.
    pub water_layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    water_pipeline_layout: wgpu::PipelineLayout,
    decal_pipeline_layout: wgpu::PipelineLayout,
    formats: (wgpu::TextureFormat, wgpu::TextureFormat),
    join: bool,
    key: Option<Key>,
    plain: Slot<wgpu::RenderPipeline>,
    full: Slot<wgpu::RenderPipeline>,
    water: Slot<wgpu::RenderPipeline>,
    decal: Slot<wgpu::RenderPipeline>,
    /// How many threads of the ground were started so far (tests).
    pub started: u32,
    /// Threads that still work for a key nobody wants any more, joined when the renderer goes (only with `join`).
    left: Vec<JoinHandle<()>>,
}

impl Drop for TerrainPipelines {
    fn drop(&mut self) {
        for thread in self.left.drain(..) {
            let _ = thread.join();
        }
    }
}

impl TerrainPipelines {
    /// None made yet. `formats` are the colour and the depth format of the scene pass; `join`: see [`Making::join`].
    pub fn new(
        device: &wgpu::Device,
        globals_layout: &wgpu::BindGroupLayout,
        formats: (wgpu::TextureFormat, wgpu::TextureFormat),
        join: bool,
        decal_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let layout = crate::terrain_gpu::ground_layout(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain pipeline layout"),
            bind_group_layouts: &[Some(globals_layout), Some(&layout)],
            immediate_size: 0,
        });
        let water_layout = water_gpu::bind_layout(device);
        let water_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("water pipeline layout"),
                bind_group_layouts: &[Some(globals_layout), Some(&layout), Some(&water_layout)],
                immediate_size: 0,
            });
        let decal_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("decal pipeline layout"),
                bind_group_layouts: &[Some(globals_layout), Some(&layout), Some(decal_layout)],
                immediate_size: 0,
            });
        Self {
            decal_pipeline_layout,
            decal: Slot::Empty,
            layout,
            water_layout,
            pipeline_layout,
            water_pipeline_layout,
            formats,
            join,
            key: None,
            plain: Slot::Empty,
            full: Slot::Empty,
            water: Slot::Empty,
            started: 0,
            left: Vec::new(),
        }
    }

    /// Starts the threads for what is not there yet for `key`: the plain pipeline and those of `wanted`. Those of
    /// another key are dropped. One that failed is not tried again.
    pub fn start(&mut self, device: &wgpu::Device, key: Key, wanted: Needs, gates: Gates) {
        if self.key != Some(key) {
            self.key = Some(key);
            self.left.retain(|thread| !thread.is_finished());
            for slot in [
                &mut self.plain,
                &mut self.full,
                &mut self.water,
                &mut self.decal,
            ] {
                // Not waited for here: what is wanted now is another one.
                self.left.extend(slot.empty());
            }
        }
        let [plain_gate, full_gate, water_gate, decal_gate] = gates;
        if matches!(self.decal, Slot::Empty) {
            let device = device.clone();
            let layout = self.decal_pipeline_layout.clone();
            let (format, depth) = self.formats;
            self.decal = Slot::start("decal pipeline", self.join, move || {
                if let Some(gate) = decal_gate {
                    gate.recv().expect("the gate of the pipeline was dropped");
                }
                let _lap = crate::gpu::Lap::new("decal pipeline");
                crate::decal::build_pipeline(
                    &device,
                    &layout,
                    crate::decal::DECAL_SHADER,
                    format,
                    depth,
                    key.samples,
                )
                .unwrap_or_else(|e| panic!("embedded shader decal.wgsl is invalid: {e}"))
            });
        }
        let ground = |waterside| {
            Some(ShaderCode {
                photo: key.photo,
                waterside,
            })
        };
        // `None` = the shader of the moving water.
        let slots = [
            (&mut self.plain, true, ground(false), plain_gate),
            (&mut self.full, wanted.full, ground(true), full_gate),
            (&mut self.water, wanted.water, None, water_gate),
        ];
        for (slot, wanted, code, gate) in slots {
            if !wanted || !matches!(slot, Slot::Empty) {
                continue;
            }
            let device = device.clone();
            let layout = match code {
                Some(_) => self.pipeline_layout.clone(),
                None => self.water_pipeline_layout.clone(),
            };
            let (format, depth) = self.formats;
            self.started += 1;
            *slot = Slot::start("terrain pipeline", self.join, move || {
                if let Some(gate) = gate {
                    gate.recv().expect("the gate of the pipeline was dropped");
                }
                match code {
                    Some(code) => {
                        build_pipeline(&device, &layout, format, depth, key.samples, code)
                    }
                    None => water_gpu::build_pipeline(&device, &layout, format, depth, key.samples)
                        .unwrap_or_else(|e| panic!("embedded shader water.wgsl is invalid: {e}")),
                }
            });
        }
    }

    /// Whether a thread is at work whose answer has not been taken.
    pub fn busy(&self) -> bool {
        let slots = [&self.plain, &self.full, &self.water, &self.decal];
        slots.iter().any(|slot| matches!(slot, Slot::Making(_)))
    }

    /// Takes what is ready, without waiting, and says whether the ground of a map with these needs can be drawn.
    pub fn poll(&mut self, needs: Needs) -> GroundState {
        self.settle(false);
        if self.pair(needs).is_some() {
            GroundState::Ready
        } else if self.busy() {
            GroundState::Waiting
        } else {
            GroundState::Failed(self.errors().unwrap_or("never started".into()))
        }
    }

    /// Takes what became ready since the last frame, so that a ground that is drawn already gets the pipeline that came later
    /// too. One that fails now is told here: nobody asks any more whether the ground can be drawn.
    pub fn take_finished(&mut self) {
        if !self.busy() {
            return;
        }
        let known = self.errors();
        self.settle(false);
        if let Some(e) = self.errors().filter(|e| known.as_ref() != Some(e)) {
            eprintln!("sf_render: {e}");
        }
    }

    fn settle(&mut self, wait: bool) {
        self.plain.settle(wait, PATIENCE);
        self.full.settle(wait, PATIENCE);
        self.water.settle(wait, PATIENCE);
        self.decal.settle(wait, PATIENCE);
    }

    /// Waits until the ground can be drawn, or until everything that was started has ended without that. What is not needed
    /// for it goes on being made.
    pub fn wait_for_pair(&mut self, needs: Needs) {
        self.settle(false);
        for slot in 0..4 {
            if self.pair(needs).is_some() {
                return;
            }
            [
                &mut self.decal,
                &mut self.plain,
                &mut self.full,
                &mut self.water,
            ][slot]
                .settle(true, PATIENCE);
        }
    }

    /// Which are there: the plain one, the full one and that of the water.
    pub fn taken(&self) -> [bool; 3] {
        [&self.plain, &self.full, &self.water].map(|slot| slot.ready().is_some())
    }

    /// Waits for everything that was started.
    pub fn finish(&mut self) -> Result<(), String> {
        self.settle(true);
        self.errors().map_or(Ok(()), Err)
    }

    fn errors(&self) -> Option<String> {
        let of = |name: &str, slot: &Slot<_>| {
            let text = slot.error()?;
            Some(format!("terrain pipeline ({name}): {text}"))
        };
        let all: Vec<String> = [
            of("plain", &self.plain),
            of("shores and bridges", &self.full),
            of("moving water", &self.water),
            of("decals", &self.decal),
        ]
        .into_iter()
        .flatten()
        .collect();
        (!all.is_empty()).then(|| all.join("; "))
    }

    /// The pipelines the ground of a map with these needs is drawn with; `None` = draw no ground.
    pub fn pair(&self, needs: Needs) -> Option<Chosen<'_, wgpu::RenderPipeline>> {
        self.decal.ready()?;
        let there = [self.plain.ready(), self.full.ready(), self.water.ready()];
        choose(there, needs)
    }

    /// The pipeline of the ground decals; `None` = draw none yet.
    pub fn decal(&self) -> Option<&wgpu::RenderPipeline> {
        self.decal.ready()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn the_ground_is_drawn_whole_or_not_at_all() {
        let (p, f, w) = (Some(&"plain"), Some(&"full"), Some(&"water"));
        // What is drawn for the dry chunks, those with a shore and the water; `there` is the pipeline of the water.
        let of = |plain, full, there, needs_full, needs_water| {
            let needs = Needs {
                full: needs_full,
                water: needs_water,
            };
            choose([plain, full, there], needs).map(|c| (Some(c.dry), Some(c.waterside), c.water))
        };
        for needs_full in [false, true] {
            for (there, needs_water) in [(None, false), (w, false), (None, true), (w, true)] {
                let whole = there.is_some() || !needs_water;
                let water = there.filter(|_| needs_water);
                let want = |dry, waterside| whole.then_some((dry, waterside, water));
                assert_eq!(of(None, None, there, needs_full, needs_water), None);
                assert_eq!(of(None, f, there, needs_full, needs_water), want(f, f));
                assert_eq!(of(p, f, there, needs_full, needs_water), want(p, f));
                // Never half a map: a shore needs the full one.
                let alone = if needs_full { None } else { want(p, p) };
                assert_eq!(of(p, None, there, needs_full, needs_water), alone);
            }
        }
    }

    #[test]
    fn an_answer_is_taken_when_it_is_there_and_not_before() {
        let (go, gate) = channel::<()>();
        let mut slot = Slot::start("t", true, move || {
            gate.recv().unwrap();
            7
        });
        slot.settle(false, LONG);
        assert!(matches!(slot, Slot::Making(_)), "nothing has been made");
        go.send(()).unwrap();
        slot.settle(true, LONG);
        assert_eq!(slot.ready(), Some(&7));
    }

    #[test]
    fn a_panic_is_an_error_with_its_text() {
        let mut slot = Slot::<u8>::start("t", true, || panic!("shader {}", 3));
        slot.settle(true, LONG);
        assert_eq!(slot.error(), Some("shader 3"));
        let mut slot = Slot::<u8>::start("t", true, || panic!("plain text"));
        slot.settle(true, LONG);
        assert_eq!(slot.error(), Some("plain text"));
    }

    /// Neither a thread that is gone nor one that hangs is waited for, whether the caller waits or looks.
    #[test]
    fn a_dead_thread_and_a_hanging_one_are_errors() {
        for wait in [false, true] {
            let (tx, answer) = channel::<Result<u8, String>>();
            drop(tx);
            let mut dead = Slot::Making(Making {
                answer,
                thread: None,
                since: Instant::now(),
                join: true,
            });
            dead.settle(wait, LONG);
            assert_eq!(dead.error(), Some("its thread ended without an answer"));

            let (hold, gate) = channel::<()>();
            let mut hangs = Slot::start("t", true, move || {
                let _ = gate.recv();
                1_u8
            });
            hangs.settle(wait, Duration::ZERO);
            let told = hangs.error().map(str::to_owned);
            // Let go before anything can fail: a slot that is still being made joins its thread when it is dropped.
            drop(hold);
            assert_eq!(told.as_deref(), Some("not ready after 0 s"));
        }
    }
}
