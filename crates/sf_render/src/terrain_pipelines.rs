//! The two pipelines of the ground, made on threads of their own (WP11.11v). The driver takes seconds over the terrain
//! shader, so a game with a menu starts them ([`TerrainPipelines::start`]), shows its menu and looks every frame whether they
//! are there ([`TerrainPipelines::poll`]); one that comes when the ground is drawn already is taken by the next
//! frame ([`TerrainPipelines::take_finished`]). Everybody else waits for them ([`TerrainPipelines::finish`]).
//!
//! `plain` draws the chunks without a shore or a bridge, `full` has the code for those too (`override WATERSIDE`, WP11.18c4).
//! They belong to the renderer and not to a map: the next map with the same sample count uses them again.
//!
//! A thread that panics (a wrong shader panics in wgpu), one that ends without an answer and one that is not done after
//! [`PATIENCE`] all come out as an error text, never as a wait without end.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::terrain_gpu::{ShaderCode, build_pipeline};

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

/// What draws the dry chunks and what draws those with a shore or a bridge, from what is there; `None` = the ground cannot
/// be drawn yet. The full pipeline alone draws everything (the picture is the same, WP11.18c4); the plain one alone draws only
/// a map that has no shore and no bridge.
fn choose<'a, P>(
    plain: Option<&'a P>,
    full: Option<&'a P>,
    needs_full: bool,
) -> Option<(&'a P, &'a P)> {
    match (plain, full) {
        (Some(p), Some(f)) => Some((p, f)),
        (None, Some(f)) => Some((f, f)),
        (Some(p), None) if !needs_full => Some((p, p)),
        _ => None,
    }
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
/// is dropped makes the thread panic. `[plain, full]`.
pub type Gates = [Option<Receiver<()>>; 2];

pub(crate) struct TerrainPipelines {
    /// The layout of group 1, shared with every terrain and with what draws on it (decals, tufts).
    pub layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    formats: (wgpu::TextureFormat, wgpu::TextureFormat),
    join: bool,
    key: Option<Key>,
    plain: Slot<wgpu::RenderPipeline>,
    full: Slot<wgpu::RenderPipeline>,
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
    ) -> Self {
        let layout = crate::terrain_gpu::ground_layout(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("terrain pipeline layout"),
            bind_group_layouts: &[Some(globals_layout), Some(&layout)],
            immediate_size: 0,
        });
        Self {
            layout,
            pipeline_layout,
            formats,
            join,
            key: None,
            plain: Slot::Empty,
            full: Slot::Empty,
            left: Vec::new(),
        }
    }

    /// Starts the threads for what is not there yet for `key`: the plain pipeline and, if asked for, the full one. Those of
    /// another key are dropped. One that failed is not tried again.
    pub fn start(&mut self, device: &wgpu::Device, key: Key, full: bool, gates: Gates) {
        if self.key != Some(key) {
            self.key = Some(key);
            self.left.retain(|thread| !thread.is_finished());
            for slot in [&mut self.plain, &mut self.full] {
                // Not waited for here: what is wanted now is another one.
                self.left.extend(slot.empty());
            }
        }
        let [plain_gate, full_gate] = gates;
        let slots = [
            (&mut self.plain, true, false, plain_gate),
            (&mut self.full, full, true, full_gate),
        ];
        for (slot, wanted, waterside, gate) in slots {
            if !wanted || !matches!(slot, Slot::Empty) {
                continue;
            }
            let (device, layout) = (device.clone(), self.pipeline_layout.clone());
            let (format, depth) = self.formats;
            let code = ShaderCode {
                photo: key.photo,
                waterside,
            };
            *slot = Slot::start("terrain pipeline", self.join, move || {
                if let Some(gate) = gate {
                    gate.recv().expect("the gate of the pipeline was dropped");
                }
                build_pipeline(&device, &layout, format, depth, key.samples, code)
            });
        }
    }

    /// Whether a thread is at work whose answer has not been taken.
    pub fn busy(&self) -> bool {
        matches!(self.plain, Slot::Making(_)) || matches!(self.full, Slot::Making(_))
    }

    /// Takes what is ready, without waiting. `needs_full`: the map has a shore or a bridge.
    pub fn poll(&mut self, needs_full: bool) -> GroundState {
        self.settle(false);
        if self.pair(needs_full).is_some() {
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
    }

    /// Waits until the ground can be drawn, or until everything that was started has ended without that. What is not needed
    /// for it goes on being made.
    pub fn wait_for_pair(&mut self, needs_full: bool) {
        self.settle(false);
        if self.pair(needs_full).is_none() {
            self.plain.settle(true, PATIENCE);
        }
        if self.pair(needs_full).is_none() {
            self.full.settle(true, PATIENCE);
        }
    }

    /// Which are there: the plain one and the full one.
    pub fn taken(&self) -> [bool; 2] {
        [&self.plain, &self.full].map(|slot| slot.ready().is_some())
    }

    /// Whether they are made for `key`.
    pub fn are_for(&self, key: Key) -> bool {
        self.key == Some(key)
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
        ]
        .into_iter()
        .flatten()
        .collect();
        (!all.is_empty()).then(|| all.join("; "))
    }

    /// The pipelines of the dry chunks and of those with a shore or a bridge; `None` = draw no ground.
    pub fn pair(&self, needs_full: bool) -> Option<(&wgpu::RenderPipeline, &wgpu::RenderPipeline)> {
        choose(self.plain.ready(), self.full.ready(), needs_full)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Duration = Duration::from_secs(60);

    #[test]
    fn the_ground_is_drawn_whole_or_not_at_all() {
        let (p, f) = (&"plain", &"full");
        for needs in [false, true] {
            assert_eq!(choose::<&str>(None, None, needs), None);
            assert_eq!(choose(None, Some(f), needs), Some((f, f)));
            assert_eq!(choose(Some(p), Some(f), needs), Some((p, f)));
        }
        assert_eq!(choose(Some(p), None, false), Some((p, p)));
        assert_eq!(choose(Some(p), None, true), None, "never half a map");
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
