//! GPU frame time from timestamp queries (WP1.14, `sf_demo --bench`).
//!
//! Ten timestamps are written per frame (WP11.11a, WP11.11c, WP11.11k, WP11.11l): at the start, after the sun shadow pass
//! (written also when there is none), after the scene pass, after the grade pass, round the ambient
//! occlusion (WP11.11i: two, always written, together when it is off; WP11.11k: a third in between, at the start of
//! the composite pass) and at the end (UI
//! and overlay passes included). They are resolved into a buffer, copied into one of a
//! few read-back buffers and mapped without waiting: the result of a frame
//! shows up two or three frames later, when [`GpuTimer::poll`] finds the
//! mapping done. Nothing here ever blocks on the GPU, so measuring does not
//! change the frame it measures (apart from the few commands it records).
//!
//! Needs the device features `TIMESTAMP_QUERY` and
//! `TIMESTAMP_QUERY_INSIDE_ENCODERS` ([`crate::gpu::Gpu::timestamps`]); when
//! the adapter lacks them there is no timer and the benchmark says "n/a".

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::gpu::Gpu;

const MAPPING: u8 = 0;
const MAPPED: u8 = 1;
const FAILED: u8 = 2;

/// Frames that may be in flight at once; further frames are not measured
/// until a slot frees up (rare: the CPU would have to run far ahead).
const SLOTS: usize = 4;

struct Slot {
    buffer: wgpu::Buffer,
    /// Set by the map callback (`MAPPING` until then); `None` = free.
    pending: Option<Arc<AtomicU8>>,
    /// The caller's tag of the frame in this slot (see [`GpuTimer::submitted`]).
    tag: u64,
}

/// Number of timestamps per frame: start, after the sun shadow pass, after the scene pass, after the
/// grade pass, before and after the ambient occlusion (WP11.11i), before its composite pass (WP11.11k), round the bloom
/// (WP11.11l: two, always written, together when it is off), end.
const STAMPS: u32 = 10;
const BYTES: u64 = STAMPS as u64 * 8;

/// GPU time of one frame and of its two main passes, in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PassTimes {
    /// Start to end of the frame's commands (scene, grade, icons, UI, overlay).
    pub frame_ms: f64,
    /// Start to the end of the sun shadow pass (WP11.11c): that pass and whatever was recorded before
    /// it in the frame (the overlay's buffer uploads); about 0 while the sun shadow is off.
    pub shadow_ms: f64,
    /// The scene pass (from the end of the sun shadow pass).
    pub scene_ms: f64,
    /// The grade pass (the full-screen pass from the HDR target to the frame).
    pub post_ms: f64,
    /// The ambient occlusion (WP11.11i): its four passes and the composite; about 0 while it is off or past
    /// the zoom where it fades out. Not part of `scene_ms`.
    pub ao_ms: f64,
    /// The composite pass alone (WP11.11k: the occlusion's blend and the distance haze, or the haze alone), the
    /// last part of `ao_ms`; about 0 while neither is recorded.
    pub composite_ms: f64,
    /// The bloom (WP11.11l): the emissive pass and its chain; about 0 while it is off or while nothing glows.
    /// Not part of `scene_ms`.
    pub bloom_ms: f64,
}

/// Measures the GPU time of whole frames.
pub struct GpuTimer {
    queries: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    slots: Vec<Slot>,
    /// Nanoseconds per timestamp tick.
    period_ns: f32,
    /// Finished measurements: the tag of the frame and its GPU time in
    /// milliseconds, oldest first.
    done: Vec<(u64, PassTimes)>,
}

impl GpuTimer {
    /// A timer, or `None` when the device cannot do timestamp queries.
    pub fn new(gpu: &Gpu) -> Option<Self> {
        if !gpu.timestamps {
            return None;
        }
        let device = &gpu.device;
        let queries = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("frame timestamps"),
            ty: wgpu::QueryType::Timestamp,
            count: STAMPS,
        });
        let resolve = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("timestamp resolve"),
            size: BYTES,
            usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        let slots = (0..SLOTS)
            .map(|_| Slot {
                buffer: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("timestamp readback"),
                    size: BYTES,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
                pending: None,
                tag: 0,
            })
            .collect();
        Some(Self {
            queries,
            resolve,
            slots,
            period_ns: gpu.queue.get_timestamp_period(),
            done: Vec::new(),
        })
    }

    /// Write the start timestamp. Returns the slot to hand to [`Self::end`],
    /// or `None` when all slots are busy (this frame is not measured).
    pub fn begin(&mut self, encoder: &mut wgpu::CommandEncoder) -> Option<usize> {
        let slot = self.slots.iter().position(|s| s.pending.is_none())?;
        encoder.write_timestamp(&self.queries, 0);
        Some(slot)
    }

    /// Write timestamp `index` (1 = after the sun shadow pass, 2 = after the scene pass, 3 = after the
    /// grade pass, 4 and 5 = round the ambient occlusion, 6 = its composite pass, 7 and 8 = round the bloom) of a frame that
    /// [`Self::begin`] gave a slot.
    pub fn mark(&self, encoder: &mut wgpu::CommandEncoder, index: u32) {
        debug_assert!((1..STAMPS - 1).contains(&index));
        encoder.write_timestamp(&self.queries, index);
    }

    /// Write the end timestamp and queue the copy into the slot's buffer.
    pub fn end(&mut self, encoder: &mut wgpu::CommandEncoder, slot: usize) {
        encoder.write_timestamp(&self.queries, STAMPS - 1);
        encoder.resolve_query_set(&self.queries, 0..STAMPS, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.slots[slot].buffer, 0, BYTES);
    }

    /// Start mapping the slot's buffer; call after the frame was submitted.
    /// `tag` is the caller's number for this frame; it comes back with the
    /// result, which is several frames later (see [`Self::take`]).
    pub fn submitted(&mut self, slot: usize, tag: u64) {
        let ready = Arc::new(AtomicU8::new(MAPPING));
        let flag = ready.clone();
        self.slots[slot]
            .buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                flag.store(
                    if result.is_ok() { MAPPED } else { FAILED },
                    Ordering::Release,
                );
            });
        self.slots[slot].pending = Some(ready);
        self.slots[slot].tag = tag;
    }

    /// Collect the frames whose mapping has finished (the caller polls the
    /// device without waiting first).
    pub fn collect(&mut self) {
        for slot in &mut self.slots {
            let Some(ready) = &slot.pending else { continue };
            let state = ready.load(Ordering::Acquire);
            if state == MAPPING {
                continue;
            }
            if state == MAPPED
                && let Ok(range) = slot.buffer.slice(..).get_mapped_range()
            {
                let word = |i: usize| {
                    let mut b = [0_u8; 8];
                    b.copy_from_slice(&range[i * 8..i * 8 + 8]);
                    u64::from_le_bytes(b)
                };
                let (start, end) = (word(0), word(STAMPS as usize - 1));
                let ms =
                    |a: u64, b: u64| b.saturating_sub(a) as f64 * f64::from(self.period_ns) / 1e6;
                if end > start {
                    self.done.push((
                        slot.tag,
                        PassTimes {
                            frame_ms: ms(start, end),
                            shadow_ms: ms(start, word(1)),
                            scene_ms: (ms(word(1), word(2))
                                - ms(word(4), word(5))
                                - ms(word(7), word(8)))
                            .max(0.0),
                            post_ms: ms(word(2), word(3)),
                            ao_ms: ms(word(4), word(5)),
                            composite_ms: ms(word(6), word(5)),
                            bloom_ms: ms(word(7), word(8)),
                        },
                    ));
                }
                drop(range);
                slot.buffer.unmap();
            }
            slot.pending = None;
        }
    }

    /// The measurements finished since the last call: the tag given to
    /// [`Self::submitted`] for the frame, and its GPU time in milliseconds.
    pub fn take(&mut self) -> Vec<(u64, f64)> {
        self.take_passes()
            .into_iter()
            .map(|(tag, t)| (tag, t.frame_ms))
            .collect()
    }

    /// Like [`Self::take`], with the time of the scene and grade passes as well.
    pub fn take_passes(&mut self) -> Vec<(u64, PassTimes)> {
        std::mem::take(&mut self.done)
    }
}
