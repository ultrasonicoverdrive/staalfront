//! wgpu instance, adapter and device setup, with or without a window surface.

use std::fmt;
use std::sync::{Condvar, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// Errors from setting up or driving the renderer.
#[derive(Debug)]
pub enum RenderError {
    /// No adapter satisfied the request (e.g. no Vulkan driver installed).
    NoAdapter(String),
    Device(String),
    Surface(String),
    /// Reading pixels back from the GPU failed.
    Readback(String),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoAdapter(e) => write!(f, "no suitable GPU adapter: {e}"),
            Self::Device(e) => write!(f, "cannot create GPU device: {e}"),
            Self::Surface(e) => write!(f, "surface error: {e}"),
            Self::Readback(e) => write!(f, "pixel readback failed: {e}"),
        }
    }
}

impl std::error::Error for RenderError {}

/// How to pick the adapter.
#[derive(Clone, Copy, Debug)]
pub struct GpuOptions {
    pub backends: wgpu::Backends,
    pub power_preference: wgpu::PowerPreference,
    /// Only accept a software ("fallback") adapter: Mesa lavapipe on Linux,
    /// DX12 WARP on Windows.
    pub force_fallback: bool,
    /// How frames reach the window (ignored without one).
    pub present: Present,
    /// Let a window frame be copied out for screenshots
    /// ([`crate::Renderer::capture_next_frame`]). Off by default: the extra
    /// surface usage can change how a driver allocates the swap chain, so a
    /// benchmark leaves it off and measures the normal surface (ignored
    /// without a window; the offscreen target can always be captured).
    pub capture: bool,
    /// Show this colour (sRGB) in the window as soon as there is a device, before any pipeline is made (WP11.11t), so the
    /// window is not white for seconds. `None` = nothing until the first frame (ignored without a window).
    pub first_fill: Option<[u8; 3]>,
}

/// How a window presents its frames.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Present {
    /// Wait for the display refresh (`Fifo`): no tearing, frame rate capped
    /// at the refresh rate. What the game uses.
    #[default]
    Vsync,
    /// Do not wait: `Immediate`, else `Mailbox`, else (with a note) `Fifo`.
    /// What the benchmark uses, so that frame times measure the work and not
    /// the display (progress.md follow-up 13).
    Uncapped,
}

impl Present {
    /// The present mode to configure from what the surface supports, and a
    /// note when the request could not be met.
    pub fn choose(self, supported: &[wgpu::PresentMode]) -> (wgpu::PresentMode, Option<String>) {
        use wgpu::PresentMode as M;
        match self {
            Present::Vsync => (M::Fifo, None),
            Present::Uncapped => {
                let pick = [M::Immediate, M::Mailbox]
                    .into_iter()
                    .find(|m| supported.contains(m));
                match pick {
                    Some(m) => (m, None),
                    None => (
                        M::Fifo,
                        Some(format!(
                            "the surface supports neither Immediate nor Mailbox ({supported:?}); \
                             vsync stays on and frame times are capped by the display"
                        )),
                    ),
                }
            }
        }
    }
}

impl Default for GpuOptions {
    fn default() -> Self {
        Self {
            backends: wgpu::Backends::all(),
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback: false,
            present: Present::Vsync,
            capture: false,
            first_fill: None,
        }
    }
}

impl GpuOptions {
    /// What the game window uses: DX12 on Windows, the native APIs elsewhere
    /// (Vulkan, Metal; GL only if `WGPU_BACKEND=gl` asks for it), the discrete
    /// GPU first. `WGPU_BACKEND`
    /// (e.g. `dx12`, `vulkan`) and `WGPU_POWER_PREF` (`high`, `low`) override
    /// both, so a driver that hangs on one API can be worked around without a
    /// rebuild.
    ///
    /// Windows uses DX12 only because Vulkan hung during adapter creation on
    /// the test laptop (NVIDIA GTX 1650 with Optimus, 2026-10-15), while DX12
    /// started at once. DX12 is also what the CI screenshot tests use (WARP).
    pub fn window() -> Self {
        Self {
            backends: Self::native_backends().with_env(),
            power_preference: wgpu::PowerPreference::from_env()
                .unwrap_or(wgpu::PowerPreference::HighPerformance),
            force_fallback: false,
            present: Present::Vsync,
            capture: false,
            first_fill: None,
        }
    }

    /// The native APIs: DX12 on Windows, the primary APIs (Vulkan, Metal)
    /// elsewhere, never GL.
    fn native_backends() -> wgpu::Backends {
        if cfg!(windows) {
            wgpu::Backends::DX12
        } else {
            wgpu::Backends::PRIMARY
        }
    }

    /// The backends the tests may use: [`GpuOptions::native_backends`], with
    /// `WGPU_BACKEND` replacing the set (it does not narrow it, so
    /// `WGPU_BACKEND=vulkan` on Windows brings the hang back; that is the
    /// caller's explicit choice) but with GL taken out again, so a test never
    /// runs on a GL emulation. If the variable names only GL the native set
    /// is used.
    ///
    /// Windows must not include Vulkan by default: on the test laptop (NVIDIA
    /// GTX 1650 with Optimus) the Vulkan driver hangs during adapter
    /// enumeration (see [`GpuOptions::window`], 2026-10-15), which made every
    /// screenshot test hang at 100 % of one core. DX12 enumerates fine and
    /// also gives the WARP software adapter, which is what Windows CI uses.
    fn test_backends() -> wgpu::Backends {
        Self::test_backends_from(Self::native_backends().with_env())
    }

    /// `env_set` without GL; the native set if that leaves nothing.
    fn test_backends_from(env_set: wgpu::Backends) -> wgpu::Backends {
        let without_gl = env_set & !wgpu::Backends::GL;
        if without_gl.is_empty() {
            Self::native_backends()
        } else {
            without_gl
        }
    }

    /// What the screenshot tests use: software adapter first (lavapipe on
    /// Linux, WARP on Windows), on the backends of [`GpuOptions::test_hardware`].
    ///
    /// Local opt-in (WP0.11): `SF_TEST_GPU=hardware` returns
    /// [`GpuOptions::test_hardware`] instead, to run the GPU tests on the
    /// machine's own video card. Ignored (with a printed line) when `CI` is
    /// set; panics together with `SF_UPDATE_GOLDEN`, because goldens are made
    /// on a software adapter only. The decision is `test_gpu_choice`.
    pub fn software() -> Self {
        let choice = test_gpu_choice(
            std::env::var("SF_TEST_GPU").ok().as_deref(),
            std::env::var_os("CI").is_some(),
            std::env::var_os("SF_UPDATE_GOLDEN").is_some(),
        );
        match choice {
            TestGpuChoice::Software => {}
            TestGpuChoice::SoftwareCiIgnoresHardware => {
                println!("SF_TEST_GPU=hardware ignored: CI is set, the software adapter is used");
            }
            TestGpuChoice::Hardware => {
                println!("SF_TEST_GPU=hardware: the screenshot tests use the machine's own GPU");
                if let Some(w) = hardware_picture_warning(
                    std::env::var_os("SF_SAVE_SHOTS").is_some(),
                    std::env::var_os("SF_SAVE_BACKGROUND").is_some(),
                ) {
                    println!("{w}");
                }
                return Self::test_hardware();
            }
            TestGpuChoice::RefuseGolden => panic!(
                "SF_TEST_GPU=hardware together with SF_UPDATE_GOLDEN: goldens are made on the \
                 software adapter only; unset SF_TEST_GPU"
            ),
        }
        Self::software_only()
    }

    /// The software-adapter options of [`GpuOptions::software`], without the
    /// `SF_TEST_GPU` switch: for tools that are not tests (e.g. the cutscene
    /// frame writer), so the variable only steers tests.
    pub fn software_only() -> Self {
        Self {
            backends: Self::test_backends(),
            power_preference: wgpu::PowerPreference::LowPower,
            force_fallback: true,
            present: Present::Vsync,
            capture: false,
            first_fill: None,
        }
    }

    /// The fallback of the screenshot tests outside CI when no software
    /// adapter exists: the machine's own GPU, on the same backends as
    /// [`GpuOptions::software`] (so Vulkan is never touched on Windows).
    pub fn test_hardware() -> Self {
        Self {
            backends: Self::test_backends(),
            ..Self::default()
        }
    }
}

/// What [`GpuOptions::software`] does with the `SF_TEST_GPU`, `CI` and
/// `SF_UPDATE_GOLDEN` environment (WP0.11).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TestGpuChoice {
    /// The software adapter (the default).
    Software,
    /// `SF_TEST_GPU=hardware` was set but `CI` is too: software, with a note.
    SoftwareCiIgnoresHardware,
    /// `SF_TEST_GPU=hardware` locally: the machine's own GPU.
    Hardware,
    /// `SF_TEST_GPU=hardware` with `SF_UPDATE_GOLDEN`: refused.
    RefuseGolden,
}

/// The decision of [`GpuOptions::software`], from the value of `SF_TEST_GPU`
/// and whether `CI` and `SF_UPDATE_GOLDEN` are set. Any value other than
/// `hardware` keeps the software adapter. CI wins over the golden refusal:
/// in CI the variable is ignored entirely.
pub(crate) fn test_gpu_choice(
    sf_test_gpu: Option<&str>,
    ci: bool,
    update_golden: bool,
) -> TestGpuChoice {
    if sf_test_gpu != Some("hardware") {
        TestGpuChoice::Software
    } else if ci {
        TestGpuChoice::SoftwareCiIgnoresHardware
    } else if update_golden {
        TestGpuChoice::RefuseGolden
    } else {
        TestGpuChoice::Hardware
    }
}

/// The warning [`GpuOptions::software`] prints on the own GPU when PR pictures
/// (`SF_SAVE_SHOTS`) or a saved background (`SF_SAVE_BACKGROUND`) are being
/// written: those, and every threshold measurement, are made on software.
pub(crate) fn hardware_picture_warning(
    save_shots: bool,
    save_background: bool,
) -> Option<&'static str> {
    (save_shots || save_background).then_some(
        "WARNING: SF_TEST_GPU=hardware with SF_SAVE_SHOTS or SF_SAVE_BACKGROUND: PR pictures and \
         saved backgrounds are made on the software adapter; unset SF_TEST_GPU",
    )
}

/// Instance, adapter, device and queue.
pub struct Gpu {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// The device can time whole frames (`TIMESTAMP_QUERY` and
    /// `TIMESTAMP_QUERY_INSIDE_ENCODERS`), see [`crate::gpu_timer`].
    pub timestamps: bool,
}

impl Gpu {
    /// DX12 compiles with FXC, by name and not by wgpu's default: the goldens and every number of docs/rules/ are made with
    /// it, and another compiler needs a file beside the game.
    fn backend_options() -> wgpu::BackendOptions {
        wgpu::BackendOptions {
            dx12: wgpu::Dx12BackendOptions {
                shader_compiler: wgpu::Dx12Compiler::Fxc,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// Create an instance with the options' backends.
    pub fn instance(options: &GpuOptions) -> wgpu::Instance {
        let _lap = Lap::new("GPU instance");
        trace(&format!("instance ({:?})", options.backends));
        wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: options.backends,
            backend_options: Self::backend_options(),
            ..wgpu::InstanceDescriptor::new_without_display_handle()
        })
    }

    /// Adapter + device, optionally constrained to present to `surface`.
    pub fn new(
        instance: wgpu::Instance,
        options: &GpuOptions,
        surface: Option<&wgpu::Surface<'_>>,
    ) -> Result<Self, RenderError> {
        let _lap = Lap::new("GPU adapter and device");
        trace(&format!("request adapter ({:?})", options.power_preference));
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: options.power_preference,
            force_fallback_adapter: options.force_fallback,
            compatible_surface: surface,
            ..Default::default()
        }))
        .map_err(|e| RenderError::NoAdapter(e.to_string()))?;
        let info = adapter.get_info();
        trace(&format!(
            "adapter: {} [{:?}, {:?}]",
            info.name, info.device_type, info.backend
        ));

        // Frame timing is optional: ask for it only when both features exist.
        let timing =
            wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS;
        let timestamps = adapter.features().contains(timing);
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("sf_render device"),
            required_features: if timestamps {
                timing
            } else {
                wgpu::Features::empty()
            },
            ..Default::default()
        }))
        .map_err(|e| RenderError::Device(e.to_string()))?;
        trace("device ready");

        Ok(Self {
            instance,
            adapter,
            device,
            queue,
            timestamps,
        })
    }

    /// Headless device (no surface).
    pub fn headless(options: &GpuOptions) -> Result<Self, RenderError> {
        Self::new(Self::instance(options), options, None)
    }

    /// Human-readable adapter description, e.g.
    /// `llvmpipe (LLVM 20.1.2, 256 bits) [Cpu, Vulkan]`.
    pub fn adapter_summary(&self) -> String {
        let info = self.adapter.get_info();
        format!("{} [{:?}, {:?}]", info.name, info.device_type, info.backend)
    }
}

/// How long [`HeadlessSlot::acquire`] waits for another headless device
/// before it gives up (a device held by the waiting thread itself would
/// otherwise wait forever).
const SLOT_WAIT: Duration = Duration::from_secs(20 * 60);

/// `true` while a headless renderer of this process exists.
static HEADLESS_SLOT: (Mutex<bool>, Condvar) = (Mutex::new(false), Condvar::new());

/// The right to have a headless (offscreen) device: only one exists per
/// process at a time, so a test binary whose tests run in parallel threads
/// never has two software devices creating or drawing at once.
///
/// Why: on Windows the DX12 software adapter (WARP) crashed with
/// STATUS_ACCESS_VIOLATION (0xc0000005) when several screenshot tests built
/// and used a device at the same moment (PR #18, run 39009873035, twice on the
/// same commit). CI used to work around it with `--test-threads=1` for all
/// tests; this lock serialises only the GPU tests (the other tests of the
/// binary still run in parallel) and sits where every offscreen renderer is
/// made, so no test helper can forget it.
///
/// [`Renderer::headless`](crate::Renderer::headless) takes the slot before it
/// creates the device and keeps it until the renderer is dropped, the last
/// thing that happens to it. Holding two headless renderers in one thread
/// would wait for the first one forever; the wait ends in a panic after
/// [`SLOT_WAIT`] instead of a hung test run. A window renderer takes no slot.
pub struct HeadlessSlot(());

impl HeadlessSlot {
    /// Wait for the slot and take it.
    ///
    /// # Panics
    /// After [`SLOT_WAIT`] (twenty minutes) without getting it.
    pub fn acquire() -> Self {
        let (lock, free) = &HEADLESS_SLOT;
        let mut taken = lock.lock().unwrap_or_else(PoisonError::into_inner);
        while *taken {
            let (guard, timeout) = free
                .wait_timeout(taken, SLOT_WAIT)
                .unwrap_or_else(PoisonError::into_inner);
            taken = guard;
            assert!(
                !(timeout.timed_out() && *taken),
                "waited {SLOT_WAIT:?} for the headless GPU slot: a headless renderer is held \
                 (by this thread?) and never dropped; only one can exist at a time"
            );
        }
        *taken = true;
        Self(())
    }
}

impl Drop for HeadlessSlot {
    fn drop(&mut self) {
        let (lock, free) = &HEADLESS_SLOT;
        *lock.lock().unwrap_or_else(PoisonError::into_inner) = false;
        free.notify_one();
    }
}

/// The start of the program, for the time stamps of the trace: the first call of [`mark_start`].
static START: OnceLock<Instant> = OnceLock::new();

/// Takes this moment as the start of the program for the time stamps of `SF_GPU_TRACE`; only the first call counts.
pub fn mark_start() {
    START.get_or_init(Instant::now);
}

fn tracing() -> bool {
    std::env::var_os("SF_GPU_TRACE").is_some()
}

/// Milliseconds since [`mark_start`] (since the first use, in a program that does not call it).
fn since_start_ms() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// Lap time of one setup step: prints `sf_render lap: <name> <ms> ms, done at <ms since the start> ms` on stderr when it
/// is dropped, only while `SF_GPU_TRACE` is set (WP0.114c). Reads the clock, never the sim (the game uses it for the steps
/// of its start, WP11.11t). Made after a step's early
/// returns, so a step that builds nothing prints nothing and the lines count real builds.
pub struct Lap(Option<(String, Instant)>);

impl Lap {
    pub fn new(name: &str) -> Self {
        Self(tracing().then(|| (name.to_owned(), Instant::now())))
    }
}

impl Drop for Lap {
    fn drop(&mut self) {
        if let Some((name, start)) = &self.0 {
            trace_lap(name, *start);
        }
    }
}

/// The line of a [`Lap`] for a step that began at `start` and ends now.
pub fn trace_lap(name: &str, start: Instant) {
    if tracing() {
        eprintln!(
            "sf_render lap: {name} {:.1} ms, done at {:.0} ms",
            start.elapsed().as_secs_f64() * 1000.0,
            since_start_ms()
        );
    }
}

/// Startup progress on stderr when the environment variable `SF_GPU_TRACE` is
/// set: shows at which step a driver hangs (instance, adapter, device, surface).
pub(crate) fn trace(step: &str) {
    if tracing() {
        eprintln!("sf_render gpu: {step}");
    }
}

/// What the player sees of the start, on stderr with its time since [`mark_start`] while `SF_GPU_TRACE` is set
/// (WP11.11t): the first frame, the menu, the ground, the match.
pub fn trace_start(step: &str) {
    if tracing() {
        eprintln!("sf_render start: {step} at {:.0} ms", since_start_ms());
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dx12_compiles_with_fxc() {
        let o = super::Gpu::backend_options();
        assert!(matches!(o.dx12.shader_compiler, wgpu::Dx12Compiler::Fxc));
    }

    #[test]
    fn sf_test_gpu_choice() {
        use super::{TestGpuChoice as T, test_gpu_choice as c};
        // Unset or any other value: software, whatever CI and the golden flag say.
        for ci in [false, true] {
            for gold in [false, true] {
                assert_eq!(c(None, ci, gold), T::Software);
                assert_eq!(c(Some("software"), ci, gold), T::Software);
                assert_eq!(c(Some("Hardware"), ci, gold), T::Software);
                assert_eq!(c(Some(""), ci, gold), T::Software);
            }
        }
        // `hardware`: CI ignores it, a golden update refuses it, else the own GPU.
        assert_eq!(
            c(Some("hardware"), true, false),
            T::SoftwareCiIgnoresHardware
        );
        assert_eq!(
            c(Some("hardware"), true, true),
            T::SoftwareCiIgnoresHardware
        );
        assert_eq!(c(Some("hardware"), false, true), T::RefuseGolden);
        assert_eq!(c(Some("hardware"), false, false), T::Hardware);
    }

    #[test]
    fn saving_pictures_on_the_own_gpu_warns() {
        use super::hardware_picture_warning as w;
        assert!(w(false, false).is_none());
        assert!(w(true, false).is_some());
        assert!(w(false, true).is_some());
        assert!(w(true, true).is_some());
    }

    #[test]
    fn software_options_are_the_software_adapter() {
        // The default path of `software()` (no SF_TEST_GPU in the test env):
        // a forced fallback adapter, never the own GPU.
        let o = GpuOptions::software_only();
        assert!(o.force_fallback);
        assert!(!GpuOptions::test_hardware().force_fallback);
    }

    #[test]
    fn test_backends_never_include_gl() {
        use wgpu::Backends as B;
        let native = GpuOptions::native_backends();
        assert_eq!(GpuOptions::test_backends_from(B::GL), native);
        assert_eq!(GpuOptions::test_backends_from(B::GL | B::VULKAN), B::VULKAN);
        assert_eq!(GpuOptions::test_backends_from(native), native);
        assert!(!GpuOptions::test_backends().contains(B::GL));
        #[cfg(windows)]
        assert_eq!(native, B::DX12);
        #[cfg(not(windows))]
        assert_eq!(native, B::PRIMARY);
    }

    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::thread;

    /// However many threads ask, only one holds the slot at a time, and each
    /// gets it in the end.
    #[test]
    fn the_headless_slot_is_held_by_one_thread_at_a_time() {
        static HOLDERS: AtomicUsize = AtomicUsize::new(0);
        static MOST: AtomicUsize = AtomicUsize::new(0);
        static DONE: AtomicUsize = AtomicUsize::new(0);
        let threads: Vec<_> = (0..8)
            .map(|_| {
                thread::spawn(|| {
                    let _slot = HeadlessSlot::acquire();
                    let now = HOLDERS.fetch_add(1, Ordering::SeqCst) + 1;
                    MOST.fetch_max(now, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(10));
                    HOLDERS.fetch_sub(1, Ordering::SeqCst);
                    DONE.fetch_add(1, Ordering::SeqCst);
                })
            })
            .collect();
        for t in threads {
            t.join().expect("no thread panicked");
        }
        assert_eq!(MOST.load(Ordering::SeqCst), 1);
        assert_eq!(DONE.load(Ordering::SeqCst), 8);
    }

    /// A thread that panics while it holds the slot does not lock the others
    /// out: the slot's drop runs while unwinding.
    #[test]
    fn a_panic_while_holding_the_slot_releases_it() {
        let held = thread::spawn(|| {
            let _slot = HeadlessSlot::acquire();
            panic!("a failing screenshot test");
        })
        .join();
        assert!(held.is_err());
        drop(HeadlessSlot::acquire());
    }
}
