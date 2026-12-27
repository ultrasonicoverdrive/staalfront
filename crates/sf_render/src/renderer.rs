//! The forward renderer: window surface or offscreen texture, depth buffer,
//! one directional light + ambient, the built-in test scene.

use std::cell::Cell;
use std::ops::Range;

use glam::Mat4;
use sf_data::grade_look::GradeParams;
use wgpu::util::DeviceExt;

use crate::effects::EffectInstance;
use crate::frustum::Frustum;
use crate::gpu::{Gpu, GpuOptions, HeadlessSlot, RenderError};
use crate::gpu_timer::{GpuTimer, PassTimes};
use crate::grade_gpu::{HDR_FORMAT, PostPass};
use crate::icon_atlas::{ICON_SIDE, IconAtlas};
use crate::icons::{IconConfig, IconInstance, IconParams};
use crate::image::Rgba8;
use crate::instancing::Instancer;
use crate::lod::{LodConfig, LodView, TerrainConfig, TerrainStats};
use crate::mesh::{MeshData, Vertex};
use crate::model::{BUILTIN_MESHES, MeshId};
use crate::overlay::{Overlay, OverlayFrame};
use crate::scene::{
    Globals, Instance, Lighting, MeshKind, PlaceholderCamera, SceneObject, test_scene,
};
use crate::terrain::LOD_LEVELS;
use crate::terrain_pipelines::{ALL, Needs};

/// The shader embedded at build time. Release builds always use this; debug
/// builds start from it and may hot-reload from disk (see
/// [`Renderer::watch_shader_file`]).
pub const EMBEDDED_SHADER: &str = include_str!("../../../assets/shaders/scene.wgsl");

/// The strategic icon shader (WP1.9), embedded at build time. Not
/// hot-reloaded: it is small and stable, and the scene shader's reload
/// path rebuilds a different pipeline.
pub const ICON_SHADER: &str = include_str!("../../../assets/shaders/icon.wgsl");

/// The particle and tracer shader (WP5.6a).
pub const EFFECT_SHADER: &str = include_str!("../../../assets/shaders/effect.wgsl");

/// How many effect instances (particles and tracer dots) one frame can draw: the buffer is made once at
/// this size, so drawing them never allocates. `sf_data::effects::MAX_INSTANCES` is the same number (a test
/// keeps them equal).
pub const EFFECT_CAPACITY: u32 = 8192;

/// The sample counts the scene pass can run at (WP11.11d): 1 is off. 4 is the one multisampled
/// count every GPU that renders `Rgba16Float` and `Depth32Float` has (WebGPU guarantees it for both);
/// 2 and 8 are not offered, so the setting is a switch and the matrix of looks stays small.
pub const MSAA_SAMPLES: [u32; 2] = [1, 4];

pub(crate) const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Format of the offscreen target (sRGB, so shader output is linear light).
const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
/// Linear-light clear color (a muted sky blue).
const CLEAR: wgpu::Color = wgpu::Color {
    r: 0.08,
    g: 0.14,
    b: 0.24,
    a: 1.0,
};

/// What [`Renderer::scene_sample_counts`] reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SceneSamples {
    /// The setting in force.
    pub requested: u32,
    /// Samples of the scene pass's depth buffer.
    pub depth: u32,
    /// Samples of its multisampled colour target (1 when it has none).
    pub colour: u32,
    /// Samples of the HDR target it resolves into: always 1.
    pub hdr: u32,
}

enum Target {
    Window {
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
    },
    Offscreen {
        texture: wgpu::Texture,
    },
}

struct GpuMesh {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    /// The mesh's own UV buffer (vertex buffer 2), `None` = the shared zeros.
    uvs: Option<wgpu::Buffer>,
    /// Index into the material bind groups (0 = the white texel).
    material: usize,
    /// A skinned mesh (WP11.7e-1): its joint/weight buffer (vertex buffer 3) and the index of its
    /// baked animation bind group. `None` = rigid, drawn by the rigid pipeline as before.
    skin: Option<(wgpu::Buffer, usize)>,
    /// Cutout foliage (WP11.11g): the per-vertex `[sway weight, alpha cutoff]` buffer (vertex buffer 3
    /// of the cutout pipeline). `None` = an ordinary mesh.
    foliage: Option<wgpu::Buffer>,
    /// Running gear (WP11.11o): the per-vertex `[ax, ay, rate, wrap_m, kind, channel]` buffer (vertex
    /// buffer 3 of the gear pipeline). `None` = a mesh that stands still, drawn by the rigid pipeline.
    gear: Option<wgpu::Buffer>,
}

/// What an extra pass drawn on top of the scene needs: the device and queue,
/// the frame's command encoder (record a render pass with `LoadOp::Load` on
/// `view`), and the target's format and size in pixels.
pub struct FrameTarget<'a> {
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub encoder: &'a mut wgpu::CommandEncoder,
    pub view: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    pub size: (u32, u32),
}

/// The decal atlas on the GPU (WP11.11e); the pipeline is one of [`crate::terrain_pipelines`].
struct DecalGpu {
    atlas_group: wgpu::BindGroup,
    indices: wgpu::Buffer,
}

/// The soft smoke on the GPU (WP11.11f): the flipbook with the parameter buffer (group 1), the scene's
/// depth (group 2) and the pipeline of the pass that draws after the scene pass.
struct SmokeGpu {
    look: sf_data::smoke_look::SmokeLook,
    shape: crate::smoke::BookShape,
    params: wgpu::Buffer,
    book_group: wgpu::BindGroup,
    depth_layout: wgpu::BindGroupLayout,
    depth_group: wgpu::BindGroup,
    pipeline: wgpu::RenderPipeline,
}

/// The haze colours before [`Renderer::set_haze_light`]: those of the `neutral` light preset (a test compares).
pub const DEFAULT_HAZE_LIGHT: sf_data::light_look::HazeColours = sf_data::light_look::HazeColours {
    colour: [0.28, 0.31, 0.36],
    sun_tint: [0.36, 0.33, 0.28],
};

/// The bloom's strength and gain before [`Renderer::set_bloom_light`]: those of the `neutral` light preset (a test
/// compares).
pub const DEFAULT_BLOOM_LIGHT: sf_data::light_look::BloomLight = sf_data::light_look::BloomLight {
    strength: 0.8,
    gain: 2.5,
    scene: sf_data::light_look::SceneBloom::OFF,
};

/// A per-frame instance buffer for one mesh kind (grows, never shrinks).
#[derive(Default)]
struct DynamicInstances {
    buffer: Option<wgpu::Buffer>,
    capacity: u64,
    count: u32,
    /// The first `hazed` instances of a model slot are hazed like the ground: they write
    /// [`crate::haze_mask::STATIC_CLEAR`] into the haze mask, the rest the units' value (WP11.11t: structures
    /// and objects without a contact shadow, [`Instancer::mesh_hazed`]). 0 for every other buffer.
    hazed: u32,
}

/// Draw-call counters of the last rendered frame, for the debug panel.
///
/// Counted where the `draw_indexed` calls are recorded, so a call that is
/// skipped (or added) in [`Renderer::render`] shows up here by construction.
/// The egui overlay pass is not included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DrawStats {
    /// Instances drawn from the per-frame lists (units).
    pub dynamic_instances: u32,
    /// Draw calls for the per-frame instance lists.
    pub dynamic_draw_calls: u32,
    /// Instances drawn from the static scene.
    pub scene_instances: u32,
    /// Draw calls for the static scene objects (one per mesh kind used).
    pub scene_draw_calls: u32,
    /// Draw calls for the terrain: chunks of the same level of detail that
    /// are neighbours in the chunk list share one call.
    pub terrain_draw_calls: u32,
    /// Triangles drawn from the per-frame lists (the unit models).
    pub dynamic_triangles: u32,
    /// Units drawn as strategic icons.
    pub icon_instances: u32,
    /// Draw calls for the icons: 1 when there are any, else 0.
    pub icon_draw_calls: u32,
    /// Terrain chunks in the map.
    pub terrain_chunks_total: u32,
    /// Terrain chunks that passed the frustum test and were drawn.
    pub terrain_chunks_visible: u32,
    /// Terrain triangles drawn (surface and skirts).
    pub terrain_triangles: u32,
    /// Visible terrain chunks per level of detail (index 0 = full detail).
    pub terrain_chunks_per_level: [u32; LOD_LEVELS],
    /// Draw calls of the cell grid overlay (WP2.4): the terrain's draws once
    /// more, 0 when the overlay is off.
    pub cell_overlay_draw_calls: u32,
    /// Particles and tracer dots drawn (WP5.6a).
    pub effect_instances: u32,
    /// Draw calls for them: 1 when there are any, else 0. One call for every effect.
    pub effect_draw_calls: u32,
    /// Contact shadows drawn (WP11.7a): one per unit drawn as a model.
    pub shadow_instances: u32,
    /// Draw calls for them: 1 when there are any, else 0. One call for every shadow.
    pub shadow_draw_calls: u32,
    /// Of the per-frame draw calls (`dynamic_draw_calls`), those of the skinned pipeline
    /// (WP11.7e-1): one per skinned mesh with instances, 0 for a scene of rigid models.
    pub skinned_draw_calls: u32,
    /// Instances drawn by those calls (also in `dynamic_instances`).
    pub skinned_instances: u32,
    /// Draw calls of the sun shadow pass (WP11.11c): every static mesh, rigid and skinned unit mesh
    /// once more into the shadow map; 0 while the sun shadow is off.
    pub sun_shadow_draw_calls: u32,
    /// Instances drawn into the shadow map by those calls.
    pub sun_shadow_instances: u32,
    /// Ground decals drawn (WP11.11e): aprons, scorch marks, craters, track pieces.
    pub decal_instances: u32,
    /// Draw calls for them: 1 when there are any, else 0. One call for every decal.
    pub decal_draw_calls: u32,
    /// Of the per-frame draw calls (`dynamic_draw_calls`), those of the cutout foliage pipeline
    /// (WP11.11g): one per cutout mesh with instances.
    pub cutout_draw_calls: u32,
    /// Instances drawn by those calls (also in `dynamic_instances`).
    pub cutout_instances: u32,
    /// Soft smoke puffs drawn (WP11.11f).
    pub smoke_instances: u32,
    /// Draw calls for them: 1 when there are any, else 0 (one call, in a pass of its own).
    pub smoke_draw_calls: u32,
    /// Effect sprites and short lights drawn (WP11.11q1b): one call each when there are any, in one pass.
    pub sprite_instances: u32,
    pub fx_light_instances: u32,
    pub fx_draw_calls: u32,
    /// Passes the ambient occlusion recorded (WP11.11i): depth, occlusion, two blurs and the composite
    /// ([`crate::ao::PASSES`]); 0 while it is off, and past the zoom where it fades out.
    pub ao_passes: u32,
    /// Passes the distance haze recorded alone (WP11.11k): 1 where the haze is on and the occlusion's passes are
    /// not recorded (it is off, or the zoom is past its fade); 0 otherwise (with the occlusion the haze rides on
    /// its composite pass and adds none).
    pub haze_passes: u32,
    /// Passes the bloom recorded (WP11.11l): the emissive pass and every step of its chain
    /// ([`crate::bloom::BloomGpu::passes`]); 0 while it is off and while no glow source is in the frame.
    pub bloom_passes: u32,
    /// Draw calls of the haze's clear islands (WP11.11k-2): 1 while the haze is on and a unit has a contact
    /// shadow, else 0.
    pub haze_island_draw_calls: u32,
    /// Clear islands drawn: one per contact shadow while the haze is on.
    pub haze_island_instances: u32,
    /// Draw calls of the debug gizmo lines (WP1.18): 1 while the buffer is not empty, else 0 (no bind,
    /// no draw with nothing to show).
    pub gizmo_draw_calls: u32,
    /// Line segments drawn by that call.
    pub gizmo_instances: u32,
    /// Draw calls of the grass tufts (WP11.11j2): one per run of neighbouring chunks, 0 past their fade.
    pub tuft_draw_calls: u32,
    /// Tufts in those calls, hidden and faded ones included.
    pub tuft_instances: u32,
    /// Draw calls of the moving water (WP11.19a): one per run of neighbouring chunks that hold water.
    pub water_draw_calls: u32,
}

impl DrawStats {
    pub fn total_draw_calls(&self) -> u32 {
        self.dynamic_draw_calls
            + self.scene_draw_calls
            + self.terrain_draw_calls
            + self.icon_draw_calls
            + self.cell_overlay_draw_calls
            + self.effect_draw_calls
            + self.shadow_draw_calls
            + self.sun_shadow_draw_calls
            + self.decal_draw_calls
            + self.smoke_draw_calls
            + self.fx_draw_calls
            + self.haze_island_draw_calls
            + self.gizmo_draw_calls
            + self.tuft_draw_calls
            + self.water_draw_calls
    }
}

pub struct Renderer {
    gpu: Gpu,
    target: Target,
    format: wgpu::TextureFormat,
    size: (u32, u32),
    /// Samples a pixel of the scene pass (WP11.11d): 1 = off, or [`MSAA_SAMPLES`]. Every pipeline that
    /// draws into the scene pass, the depth buffer and `msaa_color` use this number.
    samples: u32,
    /// The multisampled colour target of the scene pass, resolved into the HDR target; `None` at 1.
    msaa_color: Option<wgpu::TextureView>,
    /// The haze mask (WP11.11k-2): the second colour target of the scene pass, always there.
    haze_mask: crate::haze_mask::HazeMask,
    depth_view: wgpu::TextureView,
    /// The scene shader in force (the embedded one unless [`Renderer::reload_shader`] replaced it), so
    /// the pipelines can be made again for another sample count.
    scene_wgsl: String,
    effect_pipeline_layout: wgpu::PipelineLayout,
    shadow_layout: wgpu::PipelineLayout,
    pipeline_layout: wgpu::PipelineLayout,
    pipeline: wgpu::RenderPipeline,
    /// The skinned meshes' pipeline (WP11.7e-1): the same shader file, entry `vs_skinned`, with the
    /// baked animation as group 2 and two more vertex buffers.
    skinned_layout: wgpu::PipelineLayout,
    skinned_pipeline: wgpu::RenderPipeline,
    /// The running gear's pipeline (WP11.11o): `vs_gear` and `fs_main`, the rigid pipeline's state.
    gear_pipeline: wgpu::RenderPipeline,
    /// The cutout foliage's pipeline (WP11.11g): the same shader file, entry `vs_cutout` and
    /// `fs_cutout` (or `fs_cutout_a2c` with alpha to coverage), two-sided, with the per-vertex sway and
    /// cutoff as vertex buffer 3. The layout is the rigid pipeline's.
    cutout_pipeline: wgpu::RenderPipeline,
    /// The foliage look in force (the shipped `foliage_look.ron` unless [`Renderer::set_foliage_look`]
    /// replaced it) and the wind of this frame ([`Renderer::set_wind`]).
    foliage_look: sf_data::foliage_look::FoliageLook,
    /// The surface look in force (WP11.11h; the shipped `surface_look.ron` unless
    /// [`Renderer::set_surface_look`] replaced it).
    surface_look: sf_data::surface_look::SurfaceLook,
    wind: crate::foliage::WindFrame,
    animations: crate::skin_gpu::Animations,
    /// Per-instance animation of each mesh (parallel to `dynamic`; used by skinned meshes only).
    dynamic_anim: Vec<DynamicInstances>,
    /// Scratch for the animation of one mesh's instances (reused, so no allocation per frame).
    anim_scratch: Vec<crate::skin::AnimInstance>,
    globals: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    globals_layout: wgpu::BindGroupLayout,
    terrain: Option<crate::terrain_gpu::TerrainGpu>,
    /// What draws the ground, made on threads of their own and kept from map to map (WP11.11v).
    terrain_pipelines: crate::terrain_pipelines::TerrainPipelines,
    /// A ground could be drawn before: from then on another one is waited for ([`Renderer::make_ground_pipelines`]).
    ground_was_there: bool,
    /// What the next `set_terrain` makes the ground from; by default no tiles, no tufts and no moving water.
    ground_sources: crate::GroundSources,
    /// Where no tuft is drawn (structures), kept over a new terrain.
    tuft_blockers: Vec<crate::tufts::TuftBlocker>,
    /// The tufts of the terrain in force; `None` without a set, without the splat, or with no tuft.
    tufts: Option<crate::tufts_gpu::TuftsGpu>,
    /// The moving water of the terrain in force; `None` without a look, without the splat, or with no water on the map.
    water: Option<crate::water_gpu::WaterGpu>,
    /// The clock of the water, seconds ([`Renderer::set_water_time`]).
    water_time_s: f64,
    meshes: Vec<GpuMesh>,
    /// Base-colour textures and their bind groups (WP11.7b), group 1 of the scene pipeline.
    materials: crate::material_gpu::Materials,
    instances: wgpu::Buffer,
    /// `(mesh index, instance range)` per draw call.
    draws: Vec<(usize, Range<u32>)>,
    /// Per-frame instances (units), one buffer per mesh (a kind at a level of detail).
    dynamic: Vec<DynamicInstances>,
    /// `ModelSet::revision` of the extra meshes uploaded (0 = none yet).
    model_revision: u64,
    /// A model set on its way up over several frames ([`Renderer::upload_models_step`]): its revision and how many of its
    /// meshes are there.
    model_upload: Option<(u64, usize)>,
    /// Which leaf mesh casts the sun shadow of which (WP11.20w-1, [`Renderer::set_cutout_casters`]), and the
    /// `shadow_level` of the foliage look it was made for.
    cutout_casters: Vec<MeshId>,
    cutout_casters_level: u8,
    /// The strategic icons (WP1.9): their own pipeline, one instance buffer
    /// and one draw call. No depth test, drawn after the units.
    icon_pipeline: wgpu::RenderPipeline,
    icon_params: wgpu::Buffer,
    /// Layout of the icon bind group: the uniform, the atlas and its sampler.
    icon_layout: wgpu::BindGroupLayout,
    icon_bind_group: wgpu::BindGroup,
    /// Layers of the icon atlas uploaded (at least the four base shapes).
    icon_layers: u32,
    icon_indices: wgpu::Buffer,
    /// What the frame is cleared to; the sky blue unless a test sets it.
    background: wgpu::Color,
    icon_sizes: IconParams,
    icons: DynamicInstances,
    /// The particles and tracers (WP5.6a): one pipeline, one buffer made once at [`EFFECT_CAPACITY`]
    /// instances, one draw call, drawn after the units and the icons.
    effect_pipeline: wgpu::RenderPipeline,
    /// The ground dust's pipeline (`vs_ground`, WP11.11p).
    ground_effect_pipeline: wgpu::RenderPipeline,
    effect_params: wgpu::Buffer,
    effect_bind_group: wgpu::BindGroup,
    effect_buffer: wgpu::Buffer,
    effect_count: u32,
    /// The ground dust (WP11.11p): flat discs of the effects pipeline in a buffer of their own (made when the
    /// first dust is set), one draw call after the contact shadows and **before** the models, so a model is
    /// never under it. Nothing is drawn while it is empty.
    ground_effects: DynamicInstances,
    /// The contact shadows (WP11.7a): one pipeline, one instance buffer, one draw call, drawn after the
    /// terrain and before the models.
    shadow_pipeline: wgpu::RenderPipeline,
    shadows: DynamicInstances,
    /// The ground decals (WP11.11e): the atlas on the GPU and the pipeline (which needs the terrain's
    /// layout, so it exists once there are both), one instance buffer, one draw call, drawn after the
    /// terrain and before the contact shadows.
    decal: Option<DecalGpu>,
    decal_layout: wgpu::BindGroupLayout,
    decals: DynamicInstances,
    /// The soft smoke (WP11.11f): `None` until [`Renderer::set_smoke_flipbook`] gives it its flipbook; one
    /// instance buffer, one draw call in a pass of its own after the scene pass.
    smoke: Option<SmokeGpu>,
    smoke_book_layout: wgpu::BindGroupLayout,
    smokes: DynamicInstances,
    /// The effect sprites and lights (WP11.11q1b): `None` until [`Renderer::set_sprite_sheet`].
    fx: Option<crate::sprite::FxGpu>,
    /// The share of the light in force in the short lights ([`Renderer::set_flash`]).
    flash: f32,
    /// The ambient occlusion (WP11.11i): `None` until [`Renderer::set_ao`] gives it a look.
    ao: Option<crate::ao::AoGpu>,
    /// Whether this frame records the occlusion passes (decided in `prepare_frame`: the look is on and the
    /// radius on the nearest ground is wide enough on the screen).
    ao_active: bool,
    /// Draw the occlusion alone, as grey, instead of blending it into the picture (tests, debugging).
    ao_debug: bool,
    /// The distance haze (WP11.11k): `None` until [`Renderer::set_haze`] gives it a look. Its uniform and its copy
    /// of the fog map are always there (the smoke and the composite bind them); the uniform stays zero, so the
    /// smoke leaves its colour, while the haze is off.
    haze: Option<crate::haze::HazeGpu>,
    haze_look: Option<sf_data::haze_look::HazeLook>,
    haze_params: wgpu::Buffer,
    haze_fog: crate::haze::HazeFog,
    haze_light: sf_data::light_look::HazeColours,
    /// Whether this frame hazes (a look is in force, the camera has a focus and the haze reaches the screen).
    haze_active: bool,
    /// The eye-to-focus distance the game gives (`None`: the view axis against the ground decides).
    focus_m: Option<f32>,
    /// The bloom (WP11.11l): `None` until [`Renderer::set_bloom`] gives it a look.
    bloom: Option<crate::bloom::BloomGpu>,
    bloom_look: Option<sf_data::bloom_look::BloomLook>,
    bloom_light: sf_data::light_look::BloomLight,
    /// Whether this frame records the bloom: a look is in force, the light gives it strength and gain, and the
    /// effect buffer holds a glow instance.
    bloom_active: bool,
    /// Glow-class instances in the effect buffer (blend alpha 0 and some light).
    glow_count: u32,
    /// The index of the first tracer dot in the effect buffer; the instances before it are particles.
    first_tracer: u32,
    effect_layout: wgpu::BindGroupLayout,
    /// The contact shadows as given, scaled by `blob_factor` while the sun shadow is on (reused).
    shadow_scratch: Vec<crate::shadow::ShadowInstance>,
    /// The sun shadow in force (WP11.11c); `None` = off, the renderer's default.
    sun: Option<crate::sun_shadow::SunShadow>,
    /// Its map, light globals and caster pipelines, made by [`Renderer::set_sun_shadow`].
    sun_gpu: Option<crate::sun_shadow::SunShadowGpu>,
    /// The 1 x 1 map bound while the sun shadow is off, and the comparison sampler.
    sun_dummy_view: wgpu::TextureView,
    sun_sampler: wgpu::Sampler,
    /// Layout of the light's globals (binding 0 only) for the caster pipelines.
    light_layout: wgpu::BindGroupLayout,
    /// The lowest and highest ground height of the terrain (metres), for fitting the map.
    ground_range: (f32, f32),
    /// The height of the map's lowest vertex (metres), 0 without terrain: how far down the ground on the screen
    /// can lie when no chunk is in view; else the lowest of those counts ([`LodPlanner::lowest_in_view`],
    /// [`crate::haze::shows`]). `ground_range` reads every second vertex and can miss it.
    lowest_ground: f32,
    /// Where the sun's shadow map was fitted this frame (WP1.18: [`Renderer::sun_light_frame`]); `None`
    /// while the sun shadow is off. One frame behind the picture it fits, like the shadow map itself.
    sun_light_frame: Option<crate::sun_shadow::LightFrame>,
    /// Debug gizmo lines (WP1.18): one pipeline, one growing instance buffer, drawn last in the scene
    /// pass. The 2-index buffer (`0, 1`) that picks `a` or `b` per vertex.
    gizmo_layout: wgpu::PipelineLayout,
    gizmo_pipeline: wgpu::RenderPipeline,
    gizmo_indices: wgpu::Buffer,
    gizmos: DynamicInstances,
    /// The `depth_pull` the gizmo pipeline was last built with; it is an override constant, so the
    /// pipeline is only rebuilt when this changes (debug_look.ron reloading, or never).
    gizmo_depth_pull: f32,
    camera: PlaceholderCamera,
    /// When set, replaces the placeholder camera (see [`Renderer::set_view_proj`]).
    view_proj: Option<Mat4>,
    lighting: Lighting,
    /// Counters of the last rendered frame.
    last_stats: Cell<DrawStats>,
    /// Terrain debug visualisations (LOD tint, cell grid).
    debug_view: DebugView,
    /// See [`Renderer::draw_open_water_last`].
    open_water_last: bool,
    /// The cell grid overlay (WP2.4), once [`Renderer::set_cell_layer`] gave
    /// it a map; drawn only while [`DebugView::cells`] is on.
    cell_overlay: Option<crate::cell_overlay::CellOverlayGpu>,
    /// The egui painter, created on the first [`Renderer::set_overlay`].
    overlay: Option<Overlay>,
    #[cfg(debug_assertions)]
    watch: Option<crate::shader_watch::ShaderWatch>,
    /// How the window presents and what was asked for (WP1.14).
    present: PresentInfo,
    /// The HDR target the scene is drawn into, the grade LUT and the pass that grades it into the
    /// frame (WP11.11a).
    post: PostPass,
    /// The grade in force ([`Renderer::set_grade`]); neutral until a game sets one.
    grade: GradeParams,
    /// Seed of the grain of the frame ([`Renderer::set_grade_seed`]): the same number gives the same
    /// grain, so a test fixes it and the game changes it about 24 times a second.
    grade_seed: u32,
    /// GPU frame timing, created by [`Renderer::enable_gpu_timing`].
    gpu_timer: Option<GpuTimer>,
    /// Caller's number for the frames submitted now (GPU timing).
    gpu_frame_tag: u64,
    /// Cumulative GPU buffer allocations made while running.
    allocs: AllocStats,
    /// The next frame is also copied out of the window (see
    /// [`Renderer::capture_next_frame`]).
    capture_requested: bool,
    captured: Option<Rgba8>,
    /// Time the last [`Renderer::render_with`] spent waiting for the swap
    /// chain to hand out an image (the display pacing it, not CPU work).
    acquire_wait: std::time::Duration,
    /// How long the last frame's `queue.submit` and `queue.present` took (WP1.16a, the hitch log).
    submit_time: std::time::Duration,
    acquire_outcome: AcquireOutcome,
    present_time: std::time::Duration,
    /// An offscreen renderer holds the process's one headless slot
    /// ([`HeadlessSlot`]). **Keep this the last field**: fields drop in
    /// order, so the slot is released only after the device and every
    /// resource are gone.
    headless_slot: Option<HeadlessSlot>,
}

/// How the window presents frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresentInfo {
    /// The wgpu present mode in use (`Fifo`, `Immediate`, `Mailbox`, ...),
    /// or `offscreen`.
    pub mode: String,
    /// Set when the requested mode was not available.
    pub note: Option<String>,
}

/// GPU buffers created after start-up, for the hitch analysis: every
/// allocation is a possible stall on the frame that makes it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AllocStats {
    /// Instance buffers created or grown (cumulative).
    pub instance_buffers: u64,
    /// Bytes of those buffers (cumulative).
    pub instance_bytes: u64,
}

/// What asking the swap chain for an image gave (WP1.16a). A `Timeout` was silently dropped before: on
/// DX12 wgpu waits at most 1,000 ms for the display, so a frame of about a second with a long acquire
/// is this outcome.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum AcquireOutcome {
    /// An image, as configured.
    #[default]
    Success,
    /// An image, but the surface wants configuring again.
    Suboptimal,
    /// No image within the wait; the frame was skipped.
    Timeout,
    /// The window is hidden or minimised; the frame was skipped.
    Occluded,
    /// The surface changed; it was configured again and the frame skipped.
    Outdated,
    /// The surface was lost; it was configured again and the frame skipped.
    Lost,
    /// A validation error, or anything else; the frame was skipped.
    Other,
}

impl AcquireOutcome {
    /// The outcome of a `get_current_texture` result.
    pub fn of(result: &wgpu::CurrentSurfaceTexture) -> AcquireOutcome {
        use wgpu::CurrentSurfaceTexture as C;
        match result {
            C::Success(_) => AcquireOutcome::Success,
            C::Suboptimal(_) => AcquireOutcome::Suboptimal,
            C::Timeout => AcquireOutcome::Timeout,
            C::Occluded => AcquireOutcome::Occluded,
            C::Outdated => AcquireOutcome::Outdated,
            C::Lost => AcquireOutcome::Lost,
            _ => AcquireOutcome::Other,
        }
    }

    /// True for an outcome that is not a normal image: the hitch log writes these down.
    pub fn is_trouble(self) -> bool {
        !matches!(self, AcquireOutcome::Success)
    }

    pub fn name(self) -> &'static str {
        match self {
            AcquireOutcome::Success => "success",
            AcquireOutcome::Suboptimal => "suboptimal",
            AcquireOutcome::Timeout => "timeout",
            AcquireOutcome::Occluded => "occluded",
            AcquireOutcome::Outdated => "outdated",
            AcquireOutcome::Lost => "lost",
            AcquireOutcome::Other => "other",
        }
    }
}

/// Terrain debug visualisations, switched from the F1 panel (WP1.11).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DebugView {
    /// Tint terrain chunks by their level of detail (`lod::LOD_TINT`: red for
    /// full detail, then orange, yellow, green, blue, purple).
    pub lod_tint: bool,
    /// Opacity `0..=1` of the gameplay cell grid lines (one per 4 m cell,
    /// B12); `0` = off.
    pub grid_alpha: f32,
    /// The cell grid overlay (WP2.4): cells tinted by terrain type and
    /// occupancy. Needs [`Renderer::set_cell_layer`].
    pub cells: bool,
}

impl DebugView {
    /// The level tint and the cell grid are drawn on the bed: no moving water lies over it then (WP11.19a).
    pub(crate) fn shows_the_bed(self) -> bool {
        self.lod_tint || self.grid_alpha > 0.0
    }

    /// Camera distance in cells up to which the grid is fully visible, and
    /// from which it is gone. They are cells, not metres, so that they follow
    /// the cell size (B12: 40 and 140 when a cell was a metre, now 160 m and
    /// 560 m).
    pub const GRID_FULL_UNTIL_CELLS: f64 = 40.0;
    pub const GRID_GONE_AT_CELLS: f64 = 140.0;

    /// Grid opacity for a camera distance in metres: fully visible when
    /// zoomed in, gone when zoomed far out (where the cell lines are
    /// sub-pixel).
    pub fn grid_alpha_for_distance(distance: f64) -> f32 {
        let cell = f64::from(sf_math::render_bridge::METRES_PER_CELL);
        let full_until = Self::GRID_FULL_UNTIL_CELLS * cell;
        let gone_at = Self::GRID_GONE_AT_CELLS * cell;
        (1.0 - (distance - full_until) / (gone_at - full_until)).clamp(0.0, 1.0) as f32
    }
}

impl Renderer {
    /// Renderer drawing into a window. Vsync (`Fifo`) by default.
    ///
    /// `target` is typically `Arc<winit::window::Window>`; sf_render itself
    /// does not depend on winit.
    pub fn for_window(
        target: impl Into<wgpu::SurfaceTarget<'static>>,
        width: u32,
        height: u32,
        options: &GpuOptions,
    ) -> Result<Self, RenderError> {
        let instance = Gpu::instance(options);
        crate::gpu::trace("create surface");
        let surface = instance
            .create_surface(target)
            .map_err(|e| RenderError::Surface(e.to_string()))?;
        let gpu = Gpu::new(instance, options, Some(&surface))?;
        let (width, height) = (width.max(1), height.max(1));
        let mut config = surface
            .get_default_config(&gpu.adapter, width, height)
            .ok_or_else(|| RenderError::Surface("adapter cannot present to surface".into()))?;
        let caps = surface.get_capabilities(&gpu.adapter);
        if let Some(srgb) = caps.formats.iter().copied().find(|f| f.is_srgb()) {
            config.format = srgb;
        }
        let (present_mode, note) = options.present.choose(&caps.present_modes);
        config.present_mode = present_mode;
        // So that a frame can be copied out for screenshots (`capture_next_frame`),
        // only when asked for: the benchmark measures the normal surface.
        let can_capture = caps.usages.contains(wgpu::TextureUsages::COPY_SRC);
        if options.capture && can_capture {
            config.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        let present = PresentInfo {
            mode: format!("{present_mode:?}"),
            note,
        };
        let lap = crate::gpu::Lap::new("configure surface and first fill");
        crate::gpu::trace("configure surface");
        surface.configure(&gpu.device, &config);
        crate::gpu::trace("surface ready");
        if let Some(srgb) = options.first_fill {
            show_fill(&gpu, &surface, config.format, srgb);
            crate::gpu::trace_start("first frame presented");
        }
        drop(lap);
        let format = config.format;
        Ok(Self::build(
            gpu,
            Target::Window { surface, config },
            format,
            (width, height),
            present,
        ))
    }

    /// Renderer drawing into an offscreen texture (screenshots, tests).
    ///
    /// Only one headless renderer exists per process at a time: this waits
    /// until the previous one is dropped (see [`HeadlessSlot`]), so tests that
    /// run in parallel threads take turns on the GPU. Do not keep two alive in
    /// one thread.
    pub fn headless(width: u32, height: u32, options: &GpuOptions) -> Result<Self, RenderError> {
        let slot = HeadlessSlot::acquire();
        let _lap = crate::gpu::Lap::new("Renderer::headless (incl. device)");
        let gpu = Gpu::headless(options)?;
        let (width, height) = (width.max(1), height.max(1));
        let texture = offscreen_texture(&gpu.device, width, height);
        let present = PresentInfo {
            mode: "offscreen".into(),
            note: None,
        };
        let mut renderer = Self::build(
            gpu,
            Target::Offscreen { texture },
            OFFSCREEN_FORMAT,
            (width, height),
            present,
        );
        renderer.headless_slot = Some(slot);
        Ok(renderer)
    }

    fn build(
        gpu: Gpu,
        target: Target,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        present: PresentInfo,
    ) -> Self {
        let _lap = crate::gpu::Lap::new("Renderer::build");
        let device = &gpu.device;
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // The sun shadow map and its comparison sampler (WP11.11c).
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                    count: None,
                },
            ],
        });
        let light_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("light globals layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let sun_dummy_view = crate::sun_shadow::map_texture(device, 1);
        let sun_sampler = crate::sun_shadow::compare_sampler(device);
        let mut materials = crate::material_gpu::Materials::new(device, &gpu.queue);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("scene pipeline layout"),
            bind_group_layouts: &[Some(&bind_group_layout), Some(&materials.layout)],
            immediate_size: 0,
        });
        let pipeline = build_pipeline(
            device,
            &pipeline_layout,
            EMBEDDED_SHADER,
            HDR_FORMAT,
            false,
            1,
        )
        .unwrap_or_else(|e| panic!("embedded shader scene.wgsl is invalid: {e}"));
        let animations = crate::skin_gpu::Animations::new(device);
        let skinned_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("skinned pipeline layout"),
            bind_group_layouts: &[
                Some(&bind_group_layout),
                Some(&materials.layout),
                Some(&animations.layout),
            ],
            immediate_size: 0,
        });
        let skinned_pipeline = build_pipeline(
            device,
            &skinned_layout,
            EMBEDDED_SHADER,
            HDR_FORMAT,
            true,
            1,
        )
        .unwrap_or_else(|e| panic!("embedded shader scene.wgsl (skinned) is invalid: {e}"));
        let gear_pipeline =
            build_gear_pipeline(device, &pipeline_layout, EMBEDDED_SHADER, HDR_FORMAT, 1)
                .unwrap_or_else(|e| panic!("embedded shader scene.wgsl (gear) is invalid: {e}"));
        let foliage_look = sf_data::foliage_look::FoliageLook::embedded();
        let surface_look = sf_data::surface_look::SurfaceLook::embedded();
        materials.set_detail_enabled(surface_look.enabled);
        let cutout_pipeline = build_cutout_pipeline(
            device,
            &pipeline_layout,
            EMBEDDED_SHADER,
            HDR_FORMAT,
            1,
            &foliage_look,
        )
        .unwrap_or_else(|e| panic!("embedded shader scene.wgsl (cutout) is invalid: {e}"));

        let camera = PlaceholderCamera::default();
        let lighting = Lighting::default();
        let globals = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("globals"),
            contents: bytemuck::bytes_of(&Globals::new(camera.view_proj(aspect(size)), &lighting)),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bind_group = globals_bind_group(
            device,
            &bind_group_layout,
            &globals,
            &sun_dummy_view,
            &sun_sampler,
        );

        // Strategic icons: a second small uniform (viewport and icon sizes)
        // next to the shared globals.
        let icon_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("icon params layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let icon_params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("icon params"),
            size: std::mem::size_of::<[f32; 8]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        // Until a game loads its icons: the four plain shapes.
        let base_atlas = IconAtlas::base();
        let icon_bind_group =
            icon_bind_group(device, &gpu.queue, &icon_layout, &icon_params, &base_atlas);
        let icon_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("icon pipeline layout"),
            bind_group_layouts: &[Some(&bind_group_layout), Some(&icon_layout)],
            immediate_size: 0,
        });
        let icon_pipeline = build_icon_pipeline(device, &icon_pipeline_layout, ICON_SHADER, format)
            .unwrap_or_else(|e| panic!("embedded shader icon.wgsl is invalid: {e}"));
        let icon_indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("icon quad indices"),
            contents: bytemuck::cast_slice(&[0_u16, 1, 2, 0, 2, 3]),
            usage: wgpu::BufferUsages::INDEX,
        });

        // Particles and tracers: a uniform with the viewport next to the shared globals, one pipeline and
        // one instance buffer for the largest frame, made now and never again.
        let effect_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("effect params layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let effect_params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("effect params"),
            size: std::mem::size_of::<[f32; 4]>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let effect_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("effect params bind group"),
            layout: &effect_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: effect_params.as_entire_binding(),
            }],
        });
        let effect_pipeline_layout =
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("effect pipeline layout"),
                bind_group_layouts: &[Some(&bind_group_layout), Some(&effect_layout)],
                immediate_size: 0,
            });
        let effect_pipeline = build_effect_pipeline(
            device,
            &effect_pipeline_layout,
            EFFECT_SHADER,
            HDR_FORMAT,
            1,
        )
        .unwrap_or_else(|e| panic!("embedded shader effect.wgsl is invalid: {e}"));
        let ground_effect_pipeline = build_ground_effect_pipeline(
            device,
            &effect_pipeline_layout,
            EFFECT_SHADER,
            HDR_FORMAT,
            1,
        )
        .unwrap_or_else(|e| panic!("embedded shader effect.wgsl is invalid: {e}"));
        let effect_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("effect instances"),
            size: u64::from(EFFECT_CAPACITY) * std::mem::size_of::<EffectInstance>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let shadow_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shadow pipeline layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let shadow_pipeline = crate::shadow::build_pipeline(
            device,
            &shadow_layout,
            crate::shadow::SHADOW_SHADER,
            HDR_FORMAT,
            DEPTH_FORMAT,
            1,
        )
        .unwrap_or_else(|e| panic!("embedded shader shadow.wgsl is invalid: {e}"));

        let decal_layout = crate::decal::atlas_layout(device);
        let haze_params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("haze params"),
            size: std::mem::size_of::<crate::haze::HazeParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let haze_fog = crate::haze::HazeFog::new(device, (1, 1));
        let smoke_book_layout = crate::smoke::book_layout(device);

        // Debug gizmo lines (WP1.18): their own small layout (globals only, no material), line-list
        // topology, built with the shipped `depth_pull` so the first frame already has one in case the
        // panel's toggles turn gizmos on before any look ever reloads.
        let gizmo_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("gizmo pipeline layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let gizmo_depth_pull = sf_data::debug_look::DebugLook::embedded().gizmos.depth_pull;
        let gizmo_pipeline = crate::gizmo::build_pipeline(
            device,
            &gizmo_layout,
            crate::gizmo::GIZMO_SHADER,
            HDR_FORMAT,
            DEPTH_FORMAT,
            1,
            gizmo_depth_pull,
        )
        .unwrap_or_else(|e| panic!("embedded shader gizmo.wgsl is invalid: {e}"));
        let gizmo_indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("gizmo line indices"),
            contents: bytemuck::cast_slice(&[0_u16, 1]),
            usage: wgpu::BufferUsages::INDEX,
        });

        let terrain_pipelines = crate::terrain_pipelines::TerrainPipelines::new(
            device,
            &bind_group_layout,
            (HDR_FORMAT, DEPTH_FORMAT),
            matches!(target, Target::Offscreen { .. }),
            &decal_layout,
        );
        let meshes = MeshKind::ALL
            .iter()
            .map(|kind| {
                let data = match kind {
                    MeshKind::Plane => MeshData::plane(),
                    MeshKind::Cube => MeshData::cube(),
                    MeshKind::Pyramid => MeshData::pyramid(),
                    MeshKind::Cylinder => MeshData::cylinder(),
                    MeshKind::Cone => MeshData::cone(),
                };
                upload_mesh(device, &gpu.queue, &mut materials, &data)
            })
            .collect();
        let (instances, draws) = upload_scene(device, &test_scene());
        let depth_view = depth_texture(device, size.0, size.1, 1);
        let post = PostPass::new(device, format, size);
        let haze_mask = crate::haze_mask::HazeMask::new(device, size, 1);

        Self {
            gpu,
            target,
            format,
            size,
            samples: 1,
            msaa_color: None,
            haze_mask,
            depth_view,
            scene_wgsl: EMBEDDED_SHADER.to_string(),
            effect_pipeline_layout,
            shadow_layout,
            pipeline_layout,
            pipeline,
            skinned_layout,
            skinned_pipeline,
            gear_pipeline,
            cutout_pipeline,
            foliage_look,
            surface_look,
            wind: crate::foliage::WindFrame::CALM,
            animations,
            dynamic_anim: MeshKind::ALL
                .iter()
                .map(|_| DynamicInstances::default())
                .collect(),
            anim_scratch: Vec::new(),
            globals,
            bind_group,
            globals_layout: bind_group_layout,
            terrain: None,
            terrain_pipelines,
            ground_was_there: false,
            ground_sources: crate::GroundSources::default(),
            tuft_blockers: Vec::new(),
            tufts: None,
            water: None,
            water_time_s: 0.0,
            meshes,
            materials,
            instances,
            draws,
            dynamic: MeshKind::ALL
                .iter()
                .map(|_| DynamicInstances::default())
                .collect(),
            model_revision: 0,
            model_upload: None,
            cutout_casters: Vec::new(),
            cutout_casters_level: 0,
            icon_pipeline,
            icon_params,
            icon_layout,
            icon_bind_group,
            icon_layers: base_atlas.len() as u32,
            icon_indices,
            background: CLEAR,
            icon_sizes: IconConfig::default().params(1.0),
            icons: DynamicInstances::default(),
            effect_pipeline,
            ground_effect_pipeline,
            effect_params,
            effect_bind_group,
            effect_buffer,
            effect_count: 0,
            ground_effects: DynamicInstances::default(),
            shadow_pipeline,
            shadows: DynamicInstances::default(),
            decal: None,
            decal_layout,
            decals: DynamicInstances::default(),
            smoke: None,
            smoke_book_layout,
            smokes: DynamicInstances::default(),
            fx: None,
            flash: 1.0,
            ao: None,
            ao_active: false,
            ao_debug: false,
            haze: None,
            haze_look: None,
            haze_params,
            haze_fog,
            haze_light: DEFAULT_HAZE_LIGHT,
            haze_active: false,
            focus_m: None,
            bloom: None,
            bloom_look: None,
            bloom_light: DEFAULT_BLOOM_LIGHT,
            bloom_active: false,
            glow_count: 0,
            first_tracer: 0,
            effect_layout,
            shadow_scratch: Vec::new(),
            sun: None,
            sun_gpu: None,
            sun_dummy_view,
            sun_sampler,
            light_layout,
            ground_range: (0.0, 0.0),
            lowest_ground: 0.0,
            sun_light_frame: None,
            gizmo_layout,
            gizmo_pipeline,
            gizmo_indices,
            gizmos: DynamicInstances::default(),
            gizmo_depth_pull,
            camera,
            view_proj: None,
            lighting,
            last_stats: Cell::new(DrawStats::default()),
            debug_view: DebugView::default(),
            open_water_last: false,
            cell_overlay: None,
            overlay: None,
            #[cfg(debug_assertions)]
            watch: None,
            present,
            post,
            grade: GradeParams::NEUTRAL,
            grade_seed: 0,
            gpu_timer: None,
            gpu_frame_tag: 0,
            allocs: AllocStats::default(),
            capture_requested: false,
            captured: None,
            acquire_wait: std::time::Duration::ZERO,
            submit_time: std::time::Duration::ZERO,
            acquire_outcome: AcquireOutcome::Success,
            present_time: std::time::Duration::ZERO,
            headless_slot: None,
        }
    }

    /// How the window presents (the mode in use and why it differs from the
    /// request, if it does).
    pub fn present_info(&self) -> &PresentInfo {
        &self.present
    }

    /// Change how the window presents (WP11.5a: vsync on or off in the settings) without making the
    /// renderer again: the mode is chosen from what the surface supports as at the start
    /// ([`Present::choose`]) and the surface is configured again. Returns the info of the mode now
    /// in use. An offscreen renderer has no presenting; it is left alone.
    pub fn set_present(&mut self, present: crate::gpu::Present) -> &PresentInfo {
        if let Target::Window { surface, config } = &mut self.target {
            let caps = surface.get_capabilities(&self.gpu.adapter);
            let (mode, note) = present.choose(&caps.present_modes);
            config.present_mode = mode;
            surface.configure(&self.gpu.device, config);
            self.present = PresentInfo {
                mode: format!("{mode:?}"),
                note,
            };
        }
        &self.present
    }

    /// Start timing the GPU side of every frame. Returns `false` when the
    /// device has no timestamp queries (the results then stay empty).
    pub fn enable_gpu_timing(&mut self) -> bool {
        if self.gpu_timer.is_none() {
            self.gpu_timer = GpuTimer::new(&self.gpu);
        }
        self.gpu_timer.is_some()
    }

    /// Number the frames submitted from now on (until the next call) with
    /// `tag`; [`Renderer::take_gpu_frame_times`] hands it back with each GPU
    /// time, so a result that arrives frames late can be credited to the
    /// frame it measured.
    pub fn set_gpu_frame_tag(&mut self, tag: u64) {
        self.gpu_frame_tag = tag;
    }

    /// GPU frame times that finished since the last call, as `(tag, ms)`
    /// with the tag from [`Renderer::set_gpu_frame_tag`] at the time the
    /// frame was submitted (a frame's result arrives a few frames late).
    pub fn take_gpu_frame_times(&mut self) -> Vec<(u64, f64)> {
        if let Some(timer) = &mut self.gpu_timer {
            let _ = self.gpu.device.poll(wgpu::PollType::Poll);
            timer.collect();
            return timer.take();
        }
        Vec::new()
    }

    /// GPU times of the passes of frames that finished since the last call (WP11.11a): the whole
    /// frame, the scene pass and the grade pass, with the tag as for [`Renderer::take_gpu_frame_times`].
    /// Takes from the same list: use one of the two.
    pub fn take_gpu_pass_times(&mut self) -> Vec<(u64, PassTimes)> {
        if let Some(timer) = &mut self.gpu_timer {
            let _ = self.gpu.device.poll(wgpu::PollType::Poll);
            timer.collect();
            return timer.take_passes();
        }
        Vec::new()
    }

    /// Use this colour grade from the next frame on (WP11.11a): the 3D LUT is baked from
    /// [`crate::grade::grade`] when the look is not the one in it, so call it when the look changes,
    /// not every frame. The neutral look (the default) copies the scene as it is and bakes nothing.
    pub fn set_grade(&mut self, look: GradeParams) {
        self.post.set_look(&self.gpu.queue, &look);
        self.grade = look;
    }

    /// Use this light (sun, hemisphere ambient, team colour mute) from the next frame on (WP11.11b). The
    /// default is `Lighting::default()`, the light every golden of the engine was made with.
    pub fn set_lighting(&mut self, lighting: Lighting) {
        self.lighting = lighting;
    }

    /// The light in force.
    pub fn lighting(&self) -> &Lighting {
        &self.lighting
    }

    /// The grade in force.
    pub fn grade(&self) -> &GradeParams {
        &self.grade
    }

    /// The seed of the grain of the next frames: the same seed gives the same grain on every pixel.
    /// The game changes it about 24 times a second; a test leaves it at 0.
    pub fn set_grade_seed(&mut self, seed: u32) {
        self.grade_seed = seed;
    }

    /// Grade a picture instead of a scene (WP11.11a; tests and tools): the sRGB bytes of `image`
    /// become the linear light of the HDR target, the grade pass runs on them as it does on a frame
    /// (the look and grain seed in force, no icons, no UI) and the frame is read back. The image has
    /// the size of the renderer. Offscreen renderers only.
    pub fn grade_image(&mut self, image: &Rgba8) -> Result<Rgba8, RenderError> {
        if (image.width, image.height) != self.size {
            return Err(RenderError::Readback(format!(
                "grade_image: the picture is {}x{}, the renderer {}x{}",
                image.width, image.height, self.size.0, self.size.1
            )));
        }
        let light: Vec<[f32; 3]> = image
            .pixels
            .chunks_exact(4)
            .map(|p| [p[0], p[1], p[2]].map(crate::grade::srgb8_to_linear))
            .collect();
        self.grade_light(&light)
    }

    /// [`Renderer::grade_image`] on linear light of any brightness (WP11.18a), row by row, one colour per pixel of
    /// the renderer: what the scene pass could have drawn.
    pub fn grade_light(&mut self, light: &[[f32; 3]]) -> Result<Rgba8, RenderError> {
        if light.len() != self.size.0 as usize * self.size.1 as usize {
            return Err(RenderError::Readback(format!(
                "grade_light: {} colours for a renderer of {}x{}",
                light.len(),
                self.size.0,
                self.size.1
            )));
        }
        let Target::Offscreen { texture } = &self.target else {
            return Err(RenderError::Readback(
                "grade_light needs a headless renderer".into(),
            ));
        };
        let half = crate::grade_gpu::f32_to_f16_bits;
        let texels: Vec<u16> = light
            .iter()
            .flat_map(|c| [half(c[0]), half(c[1]), half(c[2]), half(1.0)])
            .collect();
        self.post.upload(&self.gpu.queue, &texels);
        // A picture is graded as it is: no bloom is added to it (WP11.11l).
        self.post.set_bloom_strength(0.0);
        self.post
            .write_uniform(&self.gpu.queue, &self.grade, self.grade_seed);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("grade image"),
            });
        self.post.record(&mut encoder, &view);
        let readback = queue_readback(&self.gpu.device, &mut encoder, texture, self.size);
        self.gpu.queue.submit([encoder.finish()]);
        finish_readback(&self.gpu.device, readback, self.size, false)
    }

    /// Size and generation of the HDR target the scene is drawn into: the generation counts the
    /// targets made (1 at the start, one more for every resize to another size).
    pub fn hdr_target(&self) -> ((u32, u32), u32) {
        (self.post.size(), self.post.generation())
    }

    /// How long the last frame waited for the window's swap chain to give
    /// it an image. With vsync this is the wait for the display; subtracted
    /// from a frame's wall time it leaves the CPU work.
    pub fn last_acquire_wait(&self) -> std::time::Duration {
        self.acquire_wait
    }

    /// What the swap chain gave the last frame (WP1.16a). Anything but `Success` is a frame that was
    /// skipped or drawn on a surface that wants configuring again.
    pub fn last_acquire_outcome(&self) -> AcquireOutcome {
        self.acquire_outcome
    }

    /// How long the last frame's `queue.submit` took, and its `queue.present` (zero when the frame
    /// was not presented). With [`Renderer::last_acquire_wait`] these are the parts of a frame that
    /// can wait for the display or the driver (the hitch log, WP1.16a).
    pub fn last_submit_and_present(&self) -> (std::time::Duration, std::time::Duration) {
        (self.submit_time, self.present_time)
    }

    /// GPU buffers created after start-up so far.
    pub fn alloc_stats(&self) -> AllocStats {
        self.allocs
    }

    /// Copy the next frame rendered to the window into an image, to be
    /// fetched with [`Renderer::take_capture`]. Works for the window only
    /// when the renderer was made with [`GpuOptions::capture`] and the
    /// surface allows copying out of it (otherwise nothing is captured). Offscreen renderers use [`Renderer::render_to_image`].
    pub fn capture_next_frame(&mut self) {
        self.capture_requested = true;
    }

    /// The image requested with [`Renderer::capture_next_frame`], once the
    /// frame has been rendered.
    pub fn take_capture(&mut self) -> Option<Rgba8> {
        self.captured.take()
    }

    /// The adapter in use, for logs.
    pub fn adapter_summary(&self) -> String {
        self.gpu.adapter_summary()
    }

    pub fn size(&self) -> (u32, u32) {
        self.size
    }

    pub fn color_format(&self) -> wgpu::TextureFormat {
        self.format
    }

    pub fn is_offscreen(&self) -> bool {
        matches!(self.target, Target::Offscreen { .. })
    }

    /// Resize the target and depth buffer. A zero size (minimized window) is
    /// ignored.
    pub fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == self.size {
            return;
        }
        self.size = (width, height);
        match &mut self.target {
            Target::Window { surface, config } => {
                config.width = width;
                config.height = height;
                surface.configure(&self.gpu.device, config);
            }
            Target::Offscreen { texture } => {
                *texture = offscreen_texture(&self.gpu.device, width, height);
            }
        }
        self.depth_view = depth_texture(&self.gpu.device, width, height, self.samples);
        self.msaa_color = msaa_color_texture(&self.gpu.device, width, height, self.samples);
        self.haze_mask = crate::haze_mask::HazeMask::new(&self.gpu.device, self.size, self.samples);
        self.post.resize(&self.gpu.device, (width, height));
        self.rebuild_smoke_depth();
        self.rebuild_ao();
        self.rebuild_haze();
        self.rebuild_bloom();
    }

    /// Replace the scene's shader. On a compile or pipeline error the old
    /// pipeline stays and the message is returned.
    pub fn reload_shader(&mut self, wgsl: &str) -> Result<(), String> {
        let pipeline = build_pipeline(
            &self.gpu.device,
            &self.pipeline_layout,
            wgsl,
            HDR_FORMAT,
            false,
            self.samples,
        )?;
        let skinned = build_pipeline(
            &self.gpu.device,
            &self.skinned_layout,
            wgsl,
            HDR_FORMAT,
            true,
            self.samples,
        )?;
        let cutout = build_cutout_pipeline(
            &self.gpu.device,
            &self.pipeline_layout,
            wgsl,
            HDR_FORMAT,
            self.samples,
            &self.foliage_look,
        )?;
        let gear = build_gear_pipeline(
            &self.gpu.device,
            &self.pipeline_layout,
            wgsl,
            HDR_FORMAT,
            self.samples,
        )?;
        self.pipeline = pipeline;
        self.skinned_pipeline = skinned;
        self.cutout_pipeline = cutout;
        self.gear_pipeline = gear;
        self.scene_wgsl = wgsl.to_string();
        Ok(())
    }

    /// Samples a pixel of the scene pass in force: 1 (off, the default) or 4 ([`MSAA_SAMPLES`]).
    pub fn msaa(&self) -> u32 {
        self.samples
    }

    /// Whether the adapter can render the HDR target and the depth buffer with `samples` samples.
    pub fn msaa_supported(&self, samples: u32) -> bool {
        let ok = |format: wgpu::TextureFormat| {
            self.gpu
                .adapter
                .get_texture_format_features(format)
                .flags
                .sample_count_supported(samples)
        };
        MSAA_SAMPLES.contains(&samples)
            && ok(HDR_FORMAT)
            && ok(DEPTH_FORMAT)
            && ok(crate::haze_mask::MASK_FORMAT)
    }

    /// Draw the scene pass with `samples` samples a pixel (1 = off, 4), resolved into the HDR target
    /// before the grade; the shadow, grade and icon passes stay single-sample. Makes the multisampled
    /// targets and every pipeline of the scene pass again. A count the adapter cannot render, or is
    /// not in [`MSAA_SAMPLES`], leaves it at 1. Returns the count in force.
    pub fn set_msaa(&mut self, samples: u32) -> u32 {
        let samples = if self.msaa_supported(samples) {
            samples
        } else {
            1
        };
        if samples == self.samples {
            return samples;
        }
        let _lap = crate::gpu::Lap::new("set_msaa");
        self.samples = samples;
        let device = &self.gpu.device;
        let (width, height) = self.size;
        self.depth_view = depth_texture(device, width, height, samples);
        self.msaa_color = msaa_color_texture(device, width, height, samples);
        self.haze_mask = crate::haze_mask::HazeMask::new(device, self.size, samples);
        let rebuilt = (|| -> Result<_, String> {
            Ok((
                build_pipeline(
                    device,
                    &self.pipeline_layout,
                    &self.scene_wgsl,
                    HDR_FORMAT,
                    false,
                    samples,
                )?,
                build_pipeline(
                    device,
                    &self.skinned_layout,
                    &self.scene_wgsl,
                    HDR_FORMAT,
                    true,
                    samples,
                )?,
                build_effect_pipeline(
                    device,
                    &self.effect_pipeline_layout,
                    EFFECT_SHADER,
                    HDR_FORMAT,
                    samples,
                )?,
                build_ground_effect_pipeline(
                    device,
                    &self.effect_pipeline_layout,
                    EFFECT_SHADER,
                    HDR_FORMAT,
                    samples,
                )?,
                crate::shadow::build_pipeline(
                    device,
                    &self.shadow_layout,
                    crate::shadow::SHADOW_SHADER,
                    HDR_FORMAT,
                    DEPTH_FORMAT,
                    samples,
                )?,
                build_cutout_pipeline(
                    device,
                    &self.pipeline_layout,
                    &self.scene_wgsl,
                    HDR_FORMAT,
                    samples,
                    &self.foliage_look,
                )?,
                build_gear_pipeline(
                    device,
                    &self.pipeline_layout,
                    &self.scene_wgsl,
                    HDR_FORMAT,
                    samples,
                )?,
                crate::gizmo::build_pipeline(
                    device,
                    &self.gizmo_layout,
                    crate::gizmo::GIZMO_SHADER,
                    HDR_FORMAT,
                    DEPTH_FORMAT,
                    samples,
                    self.gizmo_depth_pull,
                )?,
            ))
        })();
        match rebuilt {
            Ok((pipeline, skinned, effect, ground_effect, shadow, cutout, gear, gizmo)) => {
                self.ground_effect_pipeline = ground_effect;
                self.pipeline = pipeline;
                self.skinned_pipeline = skinned;
                self.cutout_pipeline = cutout;
                self.gear_pipeline = gear;
                self.effect_pipeline = effect;
                self.shadow_pipeline = shadow;
                self.gizmo_pipeline = gizmo;
            }
            Err(e) => panic!("the scene pipelines at {samples} samples are invalid: {e}"),
        }
        if let Some(o) = &mut self.cell_overlay {
            o.set_samples(device, HDR_FORMAT, DEPTH_FORMAT, samples);
        }
        self.make_ground_pipelines();
        self.rebuild_tuft_pipeline();
        self.rebuild_smoke_depth();
        self.rebuild_ao();
        self.rebuild_haze();
        self.rebuild_bloom();
        samples
    }

    /// Turn the ambient occlusion on with this look, or off with `None` or a look with `enabled: false`
    /// (WP11.11i, `docs/rules/ao_look.md`). Off is the default: every picture is then the one from before
    /// WP11.11i, bit for bit, and no target is made. A look the GPU cannot take is refused with the reason
    /// and leaves the old one in place.
    pub fn set_ao(&mut self, look: Option<sf_data::ao_look::AoLook>) -> Result<(), String> {
        let Some(look) = look.filter(|l| l.enabled) else {
            self.ao = None;
            self.ao_active = false;
            return Ok(());
        };
        let _lap = crate::gpu::Lap::new("set_ao");
        let ao = crate::ao::AoGpu::new(
            &self.gpu.device,
            HDR_FORMAT,
            self.size,
            self.samples > 1,
            &self.depth_view,
            &look,
            &self.haze_bindings(),
        )?;
        self.ao = Some(ao);
        Ok(())
    }

    /// Turn the distance haze on with this look, or off with `None` or a look with `enabled: false`
    /// (WP11.11k, `docs/rules/haze_look.md`). Off is the default: every picture is then the one from before
    /// WP11.11k, bit for bit. A look the GPU cannot take is refused with the reason and leaves the old one in
    /// place. The colours come from [`Renderer::set_haze_light`], the focus from [`Renderer::set_focus_distance`].
    pub fn set_haze(&mut self, look: Option<sf_data::haze_look::HazeLook>) -> Result<(), String> {
        let Some(look) = look.filter(|l| l.enabled) else {
            self.haze = None;
            self.haze_look = None;
            self.haze_active = false;
            // The smoke keys on the uniform: a zeroed one leaves its colour, as before the haze was ever on.
            self.gpu.queue.write_buffer(
                &self.haze_params,
                0,
                bytemuck::bytes_of(&crate::haze::HazeParams::default()),
            );
            return Ok(());
        };
        let _lap = crate::gpu::Lap::new("set_haze");
        let haze = crate::haze::HazeGpu::new(
            &self.gpu.device,
            HDR_FORMAT,
            self.samples,
            &self.haze_bindings(),
            &self.depth_view,
            &look,
            &self.shadow_layout,
        )?;
        self.haze = Some(haze);
        self.haze_look = Some(look);
        Ok(())
    }

    /// What the composite passes read of the haze besides the depth.
    fn haze_bindings(&self) -> crate::haze::HazeBindings<'_> {
        crate::haze::HazeBindings {
            params: &self.haze_params,
            fog: &self.haze_fog,
            mask: self.haze_mask.resolved(),
        }
    }

    /// Video memory of the haze mask in bytes (WP11.11k-2; always there, the second target of the scene pass).
    pub fn haze_mask_vram_bytes(&self) -> u64 {
        self.haze_mask.vram_bytes()
    }

    /// The look of the haze in force, `None` while it is off.
    pub fn haze_look(&self) -> Option<&sf_data::haze_look::HazeLook> {
        self.haze_look.as_ref()
    }

    /// The colours of the haze in the light now in force (the preset's `haze` of `light_look.ron`).
    pub fn set_haze_light(&mut self, colours: sf_data::light_look::HazeColours) {
        self.haze_light = colours;
    }

    /// The distance from the eye to the point the camera looks at, in metres: the unit the haze is measured in.
    /// Without one (`None`, the default) the point where the view axis meets the middle of the map's heights is
    /// used.
    pub fn set_focus_distance(&mut self, metres: Option<f32>) {
        self.focus_m = metres.filter(|m| m.is_finite() && *m > 0.0);
    }

    /// Turn the bloom on with this look, or off with `None` or a look with `enabled: false` (WP11.11l,
    /// `docs/rules/bloom_look.md`). Off is the default: every picture is then the one from before WP11.11l, bit for
    /// bit, and no target is made. A look the GPU cannot take is refused with the reason and leaves the old one in
    /// place. The strength and the gain come from [`Renderer::set_bloom_light`].
    pub fn set_bloom(
        &mut self,
        look: Option<sf_data::bloom_look::BloomLook>,
    ) -> Result<(), String> {
        let Some(look) = look.filter(|l| l.enabled) else {
            self.bloom = None;
            self.bloom_look = None;
            self.bloom_active = false;
            self.post.set_bloom(&self.gpu.device, None, 0.0);
            return Ok(());
        };
        let _lap = crate::gpu::Lap::new("set_bloom");
        let bloom = crate::bloom::BloomGpu::new(
            &self.gpu.device,
            self.size,
            self.samples > 1,
            [&self.depth_view, self.post.hdr_view()],
            [&self.globals_layout, &self.effect_layout],
            &look,
        )?;
        self.post
            .set_bloom(&self.gpu.device, Some(bloom.result()), 0.0);
        self.bloom = Some(bloom);
        self.bloom_look = Some(look);
        Ok(())
    }

    /// The look of the bloom in force, `None` while it is off.
    pub fn bloom_look(&self) -> Option<&sf_data::bloom_look::BloomLook> {
        self.bloom_look.as_ref()
    }

    /// The strength and gain of the bloom in the light now in force (the preset's `bloom` of `light_look.ron`).
    pub fn set_bloom_light(&mut self, light: sf_data::light_look::BloomLight) {
        self.bloom_light = light;
    }

    /// Video memory of the bloom's targets in bytes (0 while it is off).
    pub fn bloom_vram_bytes(&self) -> u64 {
        self.bloom.as_ref().map_or(0, |b| b.vram_bytes())
    }

    /// The bloom's targets, for the tests that read them back (`None` while it is off).
    pub fn bloom_gpu(&self) -> Option<&crate::bloom::BloomGpu> {
        self.bloom.as_ref()
    }

    /// Made again with the depth texture (a resize, a new sample count).
    fn rebuild_bloom(&mut self) {
        let Some(look) = self.bloom_look else {
            return;
        };
        if let Err(e) = self.set_bloom(Some(look)) {
            panic!("embedded shader bloom.wgsl or effect.wgsl (emissive) is invalid: {e}");
        }
    }

    /// Made again with the depth texture (a resize, a new sample count) and the fog map.
    fn rebuild_haze(&mut self) {
        let Some(look) = self.haze_look else {
            return;
        };
        if let Err(e) = self.set_haze(Some(look)) {
            panic!("embedded shader composite.wgsl (haze) is invalid: {e}");
        }
    }

    /// The look of the occlusion in force, `None` while it is off.
    pub fn ao_look(&self) -> Option<&sf_data::ao_look::AoLook> {
        self.ao.as_ref().map(|a| a.look())
    }

    /// Video memory of the occlusion's targets in bytes (0 while it is off).
    pub fn ao_vram_bytes(&self) -> u64 {
        self.ao.as_ref().map_or(0, |a| a.vram_bytes())
    }

    /// Draw the occlusion alone, as grey, instead of blending it into the picture (tests, debugging).
    pub fn set_ao_debug(&mut self, on: bool) {
        self.ao_debug = on;
    }

    /// The depth texture was made again (a resize, a new sample count): the occlusion's targets and bind groups
    /// follow it.
    fn rebuild_ao(&mut self) {
        let Some(look) = self.ao.as_ref().map(|a| *a.look()) else {
            return;
        };
        if let Err(e) = self.set_ao(Some(look)) {
            panic!("embedded shaders ao.wgsl and composite.wgsl are invalid: {e}");
        }
    }

    /// Use this foliage look (WP11.11g): the cutout's alpha to coverage and the cures of a wood's cost
    /// (WP11.20w-1); the pipeline is made again when they changed. The wind numbers are read by
    /// [`crate::foliage::WindFrame::new`] from the same look, by the caller.
    pub fn set_foliage_look(&mut self, look: sf_data::foliage_look::FoliageLook) {
        let changed = look.cutout.alpha_to_coverage != self.foliage_look.cutout.alpha_to_coverage
            || look.cost != self.foliage_look.cost;
        self.foliage_look = look;
        if changed {
            self.cutout_pipeline = build_cutout_pipeline(
                &self.gpu.device,
                &self.pipeline_layout,
                &self.scene_wgsl,
                HDR_FORMAT,
                self.samples,
                &look,
            )
            .unwrap_or_else(|e| panic!("the cutout pipeline is invalid: {e}"));
            self.rebuild_tuft_pipeline();
        }
    }

    /// Use this surface look (WP11.11h). Its numbers reach the shader with the next frame; `enabled`
    /// also decides whether the detail images of models loaded **after** this call are uploaded, so
    /// set it before `set_models` (the game does, from `--surface`). Switching it off later keeps the
    /// images in memory but shades every mesh as before.
    pub fn set_surface_look(&mut self, look: sf_data::surface_look::SurfaceLook) {
        self.surface_look = look;
        self.materials.set_detail_enabled(look.enabled);
    }

    /// The surface look in force.
    pub fn surface_look(&self) -> &sf_data::surface_look::SurfaceLook {
        &self.surface_look
    }

    /// The foliage look in force.
    pub fn foliage_look(&self) -> &sf_data::foliage_look::FoliageLook {
        &self.foliage_look
    }

    /// Give the cutout foliage this frame's wind (WP11.11g): the game makes it with
    /// [`crate::foliage::WindFrame::new`] from its clock and the camera zoom. Stays until replaced;
    /// [`crate::foliage::WindFrame::CALM`] (the default) stands the foliage still.
    pub fn set_wind(&mut self, wind: crate::foliage::WindFrame) {
        self.wind = wind;
    }

    /// The sample counts of the targets of the scene pass, for the test that they agree with the
    /// setting (the pipelines are checked by drawing: wgpu refuses a draw whose pipeline and
    /// attachments differ in sample count).
    pub fn scene_sample_counts(&self) -> SceneSamples {
        SceneSamples {
            requested: self.samples,
            depth: self.depth_view.texture().sample_count(),
            colour: self
                .msaa_color
                .as_ref()
                .map_or(1, |v| v.texture().sample_count()),
            hdr: self.post.hdr_view().texture().sample_count(),
        }
    }

    /// Bytes the multisampled colour target and the depth buffer take now (for the VRAM report).
    pub fn scene_target_bytes(&self) -> u64 {
        let (w, h) = (u64::from(self.size.0), u64::from(self.size.1));
        let s = u64::from(self.samples);
        let hdr = w * h * 8;
        let colour = if self.samples > 1 { w * h * 8 * s } else { 0 };
        let depth = w * h * 4 * s;
        hdr + colour + depth
    }

    /// Debug builds: reload the shader whenever `path` changes on disk,
    /// checking at most every `interval`. Errors are logged and the previous
    /// pipeline keeps rendering. Does nothing in release builds.
    pub fn watch_shader_file(&mut self, path: std::path::PathBuf, interval: std::time::Duration) {
        #[cfg(debug_assertions)]
        {
            eprintln!("sf_render: hot-reloading shader {}", path.display());
            self.watch = Some(crate::shader_watch::ShaderWatch::new(path, interval));
        }
        #[cfg(not(debug_assertions))]
        let _ = (path, interval);
    }

    /// Check the watched shader file once and reload it if it changed.
    /// Returns `Some(result)` when a reload was attempted.
    pub fn poll_shader_reload(&mut self) -> Option<Result<(), String>> {
        #[cfg(debug_assertions)]
        {
            let text = self.watch.as_mut()?.poll()?;
            let name = self
                .watch
                .as_ref()
                .map(|w| w.path().display().to_string())
                .unwrap_or_default();
            let result = self.reload_shader(&text);
            match &result {
                Ok(()) => eprintln!("sf_render: reloaded shader {name}"),
                Err(e) => eprintln!("sf_render: shader {name} rejected, keeping old one:\n{e}"),
            }
            Some(result)
        }
        #[cfg(not(debug_assertions))]
        None
    }

    /// The device and queue, for crates that draw their own passes
    /// (`sf_ui` creates its pipeline and textures from these).
    pub fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// Draw one frame: present to the window, or fill the offscreen texture.
    pub fn render(&mut self) -> Result<(), RenderError> {
        self.render_with(|_| {})
    }

    /// Like [`Renderer::render`], plus `overlay`: it is called after the scene
    /// pass with the frame's encoder and colour target, to record a pass on
    /// top (the player-facing UI of `sf_ui`). The egui overlay of
    /// [`Renderer::set_overlay`] is still painted after it. Draws recorded by
    /// the hook are not in [`DrawStats`] (the caller counts them).
    pub fn render_with(
        &mut self,
        overlay: impl FnOnce(&mut FrameTarget),
    ) -> Result<(), RenderError> {
        self.render_frame(None, overlay)
    }

    /// Like [`Renderer::render_with`] with one colour (sRGB) in place of the whole scene: the frames of a game that cannot
    /// draw its ground yet (WP11.11v).
    pub fn render_fill_with(
        &mut self,
        fill: [u8; 3],
        overlay: impl FnOnce(&mut FrameTarget),
    ) -> Result<(), RenderError> {
        self.render_frame(Some(fill), overlay)
    }

    /// The scene, or `fill` in its place.
    fn draw_or_fill(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        fill: Option<[u8; 3]>,
        timed: bool,
    ) {
        match fill {
            Some(srgb) => {
                self.last_stats.set(DrawStats::default());
                record_fill(encoder, view, self.format, srgb);
            }
            None => self.draw(encoder, view, timed),
        }
    }

    fn render_frame(
        &mut self,
        fill: Option<[u8; 3]>,
        overlay: impl FnOnce(&mut FrameTarget),
    ) -> Result<(), RenderError> {
        self.acquire_wait = std::time::Duration::ZERO;
        self.acquire_outcome = AcquireOutcome::Success;
        self.submit_time = std::time::Duration::ZERO;
        self.present_time = std::time::Duration::ZERO;
        if fill.is_none() {
            let _ = self.poll_shader_reload();
            self.prepare_frame();
        }
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });

        let mut frame = None;
        let view = match &self.target {
            Target::Offscreen { texture } => {
                texture.create_view(&wgpu::TextureViewDescriptor::default())
            }
            Target::Window { surface, config } => {
                use wgpu::CurrentSurfaceTexture as C;
                let waiting = std::time::Instant::now();
                let acquired = surface.get_current_texture();
                self.acquire_wait = waiting.elapsed();
                self.acquire_outcome = AcquireOutcome::of(&acquired);
                match acquired {
                    C::Success(t) | C::Suboptimal(t) => {
                        let v = t
                            .texture
                            .create_view(&wgpu::TextureViewDescriptor::default());
                        frame = Some(t);
                        v
                    }
                    C::Outdated | C::Lost => {
                        surface.configure(&self.gpu.device, config);
                        return Ok(());
                    }
                    // Timeout, occluded or anything else: skip this frame (the outcome is kept,
                    // `Renderer::last_acquire_outcome`).
                    _ => return Ok(()),
                }
            }
        };

        let slot = self
            .gpu_timer
            .as_mut()
            .filter(|_| fill.is_none())
            .and_then(|timer| timer.begin(&mut encoder));
        let extra = self.prepare_overlay(&mut encoder);
        self.draw_or_fill(&mut encoder, &view, fill, slot.is_some());
        overlay(&mut FrameTarget {
            device: &self.gpu.device,
            queue: &self.gpu.queue,
            encoder: &mut encoder,
            view: &view,
            format: self.format,
            size: self.size,
        });
        self.paint_overlay(&mut encoder, &view);
        let readback = match (&frame, self.capture_requested) {
            (Some(t), true) => {
                self.capture_requested = false;
                let can = t.texture.usage().contains(wgpu::TextureUsages::COPY_SRC);
                can.then(|| queue_readback(&self.gpu.device, &mut encoder, &t.texture, self.size))
            }
            _ => None,
        };
        if let (Some(timer), Some(slot)) = (&mut self.gpu_timer, slot) {
            timer.end(&mut encoder, slot);
        }
        let submitting = std::time::Instant::now();
        self.gpu
            .queue
            .submit(extra.into_iter().chain([encoder.finish()]));
        self.submit_time = submitting.elapsed();
        if let (Some(timer), Some(slot)) = (&mut self.gpu_timer, slot) {
            timer.submitted(slot, self.gpu_frame_tag);
        }
        self.present_time = std::time::Duration::ZERO;
        if let Some(frame) = frame {
            let presenting = std::time::Instant::now();
            self.gpu.queue.present(frame);
            self.present_time = presenting.elapsed();
        }
        if let Some(readback) = readback {
            let bgra = matches!(
                self.format,
                wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
            );
            self.captured = finish_readback(&self.gpu.device, readback, self.size, bgra).ok();
        }
        if let Some(overlay) = &mut self.overlay {
            overlay.free_pending();
        }
        Ok(())
    }

    /// Render and read the offscreen texture back as sRGB RGBA8.
    pub fn render_to_image(&mut self) -> Result<Rgba8, RenderError> {
        self.render_to_image_with(|_| {})
    }

    /// Like [`Renderer::render_to_image`], with the same `overlay` hook as
    /// [`Renderer::render_with`] (the UI screenshot tests use it).
    pub fn render_to_image_with(
        &mut self,
        overlay: impl FnOnce(&mut FrameTarget),
    ) -> Result<Rgba8, RenderError> {
        self.frame_to_image(None, overlay)
    }

    /// [`Renderer::render_fill_with`] read back, for tests.
    pub fn render_fill_to_image_with(
        &mut self,
        fill: [u8; 3],
        overlay: impl FnOnce(&mut FrameTarget),
    ) -> Result<Rgba8, RenderError> {
        self.frame_to_image(Some(fill), overlay)
    }

    fn frame_to_image(
        &mut self,
        fill: Option<[u8; 3]>,
        overlay: impl FnOnce(&mut FrameTarget),
    ) -> Result<Rgba8, RenderError> {
        let Target::Offscreen { .. } = self.target else {
            return Err(RenderError::Readback(
                "render_to_image needs a headless renderer".into(),
            ));
        };
        if fill.is_none() {
            self.prepare_frame();
        }
        let mut encoder = self
            .gpu
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("screenshot"),
            });
        let extra = self.prepare_overlay(&mut encoder);
        let Target::Offscreen { texture } = &self.target else {
            unreachable!("checked above");
        };
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.draw_or_fill(&mut encoder, &view, fill, false);
        overlay(&mut FrameTarget {
            device: &self.gpu.device,
            queue: &self.gpu.queue,
            encoder: &mut encoder,
            view: &view,
            format: self.format,
            size: self.size,
        });
        self.paint_overlay(&mut encoder, &view);

        let Target::Offscreen { texture } = &self.target else {
            unreachable!("checked above");
        };
        let readback = queue_readback(&self.gpu.device, &mut encoder, texture, self.size);
        self.gpu
            .queue
            .submit(extra.into_iter().chain([encoder.finish()]));
        if let Some(overlay) = &mut self.overlay {
            overlay.free_pending();
        }
        finish_readback(&self.gpu.device, readback, self.size, false)
    }

    /// Use this view-projection (wgpu clip space, depth `0..1`) instead of the
    /// fixed placeholder camera. The caller rebuilds it when the size changes.
    pub fn set_view_proj(&mut self, view_proj: Mat4) {
        self.view_proj = Some(view_proj);
    }

    /// Replace the scene (all objects are re-uploaded; call on scene changes,
    /// not every frame).
    pub fn set_scene(&mut self, objects: &[SceneObject]) {
        let (instances, draws) = upload_scene(&self.gpu.device, objects);
        self.instances = instances;
        self.draws = draws;
    }

    /// Replace the per-frame instances of one mesh kind (units): one instance
    /// buffer per mesh kind, one draw call. Cheap enough to call every frame;
    /// the buffer grows when needed and is reused otherwise. An empty slice
    /// hides the kind.
    pub fn set_instances(&mut self, mesh: MeshKind, instances: &[Instance]) {
        self.set_mesh_instances(MeshId::of(mesh), instances);
    }

    /// Like [`Renderer::set_instances`] for any entry of the mesh table: a
    /// mesh kind at a level of detail, or a mesh registered with
    /// [`Renderer::set_model_meshes`]. An id that is not in the table is
    /// ignored.
    pub fn set_mesh_instances(&mut self, mesh: MeshId, instances: &[Instance]) {
        self.fill_mesh_instances(mesh, instances, 0);
        // A skinned mesh's instances start in the rest pose until
        // [`Renderer::set_mesh_animation`] gives them their clips.
        if self
            .meshes
            .get(mesh.index())
            .is_some_and(|m| m.skin.is_some())
        {
            self.set_mesh_animation(mesh, &[]);
        }
    }

    /// The instance buffer of one mesh, without touching its animation buffer.
    /// The instances of one model slot; the first `hazed` of them are hazed like the ground (WP11.11t).
    fn fill_mesh_instances(&mut self, mesh: MeshId, instances: &[Instance], hazed: u32) {
        if let Some(slot) = self.dynamic.get_mut(mesh.index()) {
            fill_instances(
                &self.gpu,
                &mut self.allocs,
                slot,
                "unit instances",
                instances,
            );
            slot.hazed = hazed.min(slot.count);
        }
    }

    /// The clip and time of every instance of a skinned mesh (WP11.7e-1), in the order of the
    /// instances given to [`Renderer::set_mesh_instances`] (call it after that, every frame the
    /// instances change). Missing entries draw the rest pose, extra ones are ignored. Ignored for
    /// a rigid mesh. [`crate::skin::Animator::pose`] makes the entries.
    pub fn set_mesh_animation(&mut self, mesh: MeshId, anims: &[crate::skin::AnimInstance]) {
        let index = mesh.index();
        let (Some(count), Some(true)) = (
            self.dynamic.get(index).map(|d| d.count as usize),
            self.meshes.get(index).map(|m| m.skin.is_some()),
        ) else {
            return;
        };
        self.anim_scratch.clear();
        self.anim_scratch.extend(anims.iter().copied().take(count));
        self.anim_scratch
            .resize(count, crate::skin::AnimInstance::REST);
        if let Some(slot) = self.dynamic_anim.get_mut(index) {
            fill_instances(
                &self.gpu,
                &mut self.allocs,
                slot,
                "animation instances",
                &self.anim_scratch,
            );
        }
    }

    /// The baked animation textures on the GPU (WP11.7e-1): how many and their bytes.
    pub fn animation_stats(&self) -> crate::skin_gpu::AnimationStats {
        self.animations.stats()
    }

    /// Replace the meshes after the built-in kinds (ids `BUILTIN_MESHES..`):
    /// the lower levels of detail of the placeholder shapes, later the glTF
    /// models. Their instance lists start empty. Call when the model set
    /// changes, not every frame; [`Renderer::upload_units`] does it when
    /// needed.
    pub fn set_model_meshes<M: std::borrow::Borrow<MeshData>>(&mut self, meshes: &[M]) {
        let _lap = crate::gpu::Lap::new("set_model_meshes");
        self.begin_model_meshes();
        for m in meshes {
            self.push_model_mesh(m.borrow());
        }
        self.end_model_meshes();
    }

    /// Uploads meshes of `units`' model set until `budget` is spent (at least one), so that the set comes up over several
    /// frames; `true` once all of it is there. Until then none of its meshes has an instance list, so none is drawn.
    pub fn upload_models_step(&mut self, units: &Instancer, budget: std::time::Duration) -> bool {
        let models = units.models();
        let revision = models.revision();
        if self.model_revision == revision {
            return true;
        }
        let next = match self.model_upload {
            Some((of, next)) if of == revision => next,
            _ => {
                self.begin_model_meshes();
                // Half a set: whoever uploads the set at once must do it again.
                self.model_revision = 0;
                0
            }
        };
        let meshes = models.extra_meshes();
        let started = std::time::Instant::now();
        let next = upload_batch(
            next,
            meshes.len(),
            budget,
            || started.elapsed(),
            |i| self.push_model_mesh(std::borrow::Borrow::borrow(&meshes[i])),
        );
        if next < meshes.len() {
            self.model_upload = Some((revision, next));
            return false;
        }
        self.end_model_meshes();
        self.model_revision = revision;
        let shadow_level = self.foliage_look.cost.shadow_level;
        self.set_cutout_casters(models.shadow_casters(shadow_level));
        self.cutout_casters_level = shadow_level;
        true
    }

    /// The meshes of the set in force go; the next ones are pushed one by one.
    fn begin_model_meshes(&mut self) {
        self.model_upload = None;
        self.meshes.truncate(BUILTIN_MESHES);
        self.cutout_casters.clear();
        // The built-in meshes use only the white texel; the old set's textures go.
        self.materials.reset();
        self.animations.reset();
        self.dynamic.truncate(BUILTIN_MESHES);
        self.dynamic_anim.truncate(BUILTIN_MESHES);
    }

    fn push_model_mesh(&mut self, m: &MeshData) {
        let mut gpu = upload_mesh(&self.gpu.device, &self.gpu.queue, &mut self.materials, m);
        if let (true, Some(anim)) = (m.is_skinned(), &m.animation) {
            let group = self
                .animations
                .group_for(&self.gpu.device, &self.gpu.queue, anim);
            gpu.skin = Some((
                crate::skin_gpu::skin_buffer(&self.gpu.device, &m.skin),
                group,
            ));
        }
        self.meshes.push(gpu);
    }

    fn end_model_meshes(&mut self) {
        // Those of another model set would only take room.
        self.materials.ahead = crate::ModelMips::default();
        self.dynamic
            .resize_with(self.meshes.len(), DynamicInstances::default);
        self.dynamic_anim.truncate(BUILTIN_MESHES);
        self.dynamic_anim
            .resize_with(self.meshes.len(), DynamicInstances::default);
    }

    /// Which mesh casts the sun shadow of which (tests).
    #[doc(hidden)]
    pub fn cutout_casters(&self) -> &[MeshId] {
        &self.cutout_casters
    }

    /// The mip chains of the models that the next [`Renderer::set_model_meshes`] uploads, made ahead (WP11.11v).
    pub fn set_model_mips(&mut self, mips: crate::ModelMips) {
        // A set half up is of the scene before these.
        self.model_upload = None;
        self.materials.ahead = mips;
    }

    /// The base-colour textures on the GPU (WP11.7b): how many, how many were
    /// uploaded and found in the cache, and their bytes with full mip chains.
    pub fn texture_stats(&self) -> crate::material_gpu::TextureStats {
        self.materials.stats()
    }

    /// Upload the pictures of the strategic icons (WP3.6): one texture array,
    /// once, when the game has loaded its icon directory. The icons of a frame
    /// ([`IconInstance::icon`]) are layers of it. Until this is called the
    /// renderer has the four plain base shapes, which is all the placeholder
    /// shapes of `units.ron` need. Not for every frame: it creates a texture.
    pub fn set_icon_atlas(&mut self, atlas: &IconAtlas) {
        self.icon_bind_group = icon_bind_group(
            &self.gpu.device,
            &self.gpu.queue,
            &self.icon_layout,
            &self.icon_params,
            atlas,
        );
        self.icon_layers = atlas.len() as u32;
    }

    /// The colour the frame is cleared to (sRGB bytes), where no terrain or
    /// model is drawn. For the contact sheet of the icons, which shows them on
    /// flat terrain colours; the game draws terrain over all of it.
    pub fn set_background(&mut self, srgb: [u8; 3]) {
        let c = srgb.map(|b| f64::from(crate::style::srgb_to_linear(b)));
        self.background = wgpu::Color {
            r: c[0],
            g: c[1],
            b: c[2],
            a: 1.0,
        };
    }

    /// Layers of the icon atlas on the GPU.
    pub fn icon_layers(&self) -> u32 {
        self.icon_layers
    }

    /// Replace the strategic icons of the frame: one instance buffer and one
    /// draw call, drawn over the scene without a depth test. `params` are the
    /// icon sizes in physical pixels (`Instancer::icon_params`). An empty
    /// slice draws no icons.
    pub fn set_icons(&mut self, icons: &[IconInstance], params: IconParams) {
        self.icon_sizes = params;
        fill_instances(
            &self.gpu,
            &mut self.allocs,
            &mut self.icons,
            "icon instances",
            icons,
        );
    }

    /// Replace the frame's debug gizmo lines (WP1.18, `docs/rules/debug_gizmos.md`): one instance
    /// buffer, drawn last in the scene pass. An empty slice binds nothing and draws nothing. The
    /// pipeline is rebuilt only when `depth_pull` (from `debug_look.ron`) changed, since it is an
    /// override constant of the shader.
    pub fn set_gizmos(&mut self, lines: &[crate::gizmo::GizmoLine], depth_pull: f32) {
        if depth_pull != self.gizmo_depth_pull {
            self.gizmo_depth_pull = depth_pull;
            self.gizmo_pipeline = crate::gizmo::build_pipeline(
                &self.gpu.device,
                &self.gizmo_layout,
                crate::gizmo::GIZMO_SHADER,
                HDR_FORMAT,
                DEPTH_FORMAT,
                self.samples,
                depth_pull,
            )
            .unwrap_or_else(|e| panic!("embedded shader gizmo.wgsl is invalid: {e}"));
        }
        fill_instances(
            &self.gpu,
            &mut self.allocs,
            &mut self.gizmos,
            "gizmo lines",
            lines,
        );
    }

    /// Replace the frame's particles and tracer dots (WP5.6a): copied into the buffer that was made at
    /// start-up, drawn in one call after the units and the icons. At most [`EFFECT_CAPACITY`] are
    /// taken; the rest are cut off and the number cut is returned (the game keeps its budget under it, so it
    /// is zero). Allocates nothing.
    pub fn set_effects(&mut self, instances: &[EffectInstance]) -> usize {
        self.set_effects_with_tracers(instances, instances.len())
    }

    /// [`Renderer::set_effects`] where the instances from index `first_tracer` on are tracer dots (the bloom gives
    /// them their own share, `bloom_look.ron`); the ones before are particles.
    pub fn set_effects_with_tracers(
        &mut self,
        instances: &[EffectInstance],
        first_tracer: usize,
    ) -> usize {
        let taken = instances.len().min(EFFECT_CAPACITY as usize);
        self.effect_count = taken as u32;
        self.first_tracer = first_tracer.min(taken) as u32;
        // Glow class: blend alpha 0 and some light (what `vs_emissive` lets into the bloom).
        self.glow_count = instances[..taken]
            .iter()
            .filter(|i| i.color[3] == 0.0 && i.color[..3].iter().any(|c| *c > 0.0))
            .count() as u32;
        if taken > 0 {
            self.gpu.queue.write_buffer(
                &self.effect_buffer,
                0,
                bytemuck::cast_slice(&instances[..taken]),
            );
        }
        instances.len() - taken
    }

    /// Replace the frame's ground dust (WP11.11p, `docs/rules/dust.md`): smoke-class discs (blend alpha above 0)
    /// lying flat on the ground, `position_size[3]` their diameter in metres ([`crate::ParticlePool::emit_ground`]),
    /// drawn with the effects shader's `vs_ground` in one call after the terrain, the decals and the contact shadows and
    /// before every model, which therefore covers the dust where it stands: a unit or a structure is never
    /// under it. They write no depth and leave the haze mask alone, like every effect, and never enter the
    /// bloom (they are not in the buffer its emissive draw reads). At most [`EFFECT_CAPACITY`] are taken; the
    /// number cut is returned. An empty slice draws nothing: the picture is the one without dust.
    pub fn set_ground_effects(&mut self, instances: &[EffectInstance]) -> usize {
        let taken = instances.len().min(EFFECT_CAPACITY as usize);
        fill_instances(
            &self.gpu,
            &mut self.allocs,
            &mut self.ground_effects,
            "ground effect instances",
            &instances[..taken],
        );
        instances.len() - taken
    }

    /// Upload everything the instancer built for the frame: the extra model
    /// meshes if the model set changed, every instance list (one draw call
    /// each) and the icons.
    pub fn upload_units(&mut self, units: &Instancer) {
        self.sync_models(units);
        for id in 0..units.models().mesh_count() {
            let id = MeshId(id as u16);
            // Structures and objects without a contact shadow come first in their list and are hazed
            // (WP11.11t, owner decision of 18-12-2026: buildings are hazed).
            self.fill_mesh_instances(id, units.mesh_instances(id), units.mesh_hazed(id));
            // A skinned mesh has a clip and a time per instance (WP11.7e-2), set in one fill with
            // its instances; a rigid one has none.
            if units.any_skinned()
                && self
                    .meshes
                    .get(id.index())
                    .is_some_and(|m| m.skin.is_some())
            {
                self.set_mesh_animation(id, units.mesh_anims(id));
            }
        }
        self.set_icons(units.icon_instances(), units.icon_params());
        self.set_shadows(units.shadow_instances());
    }

    /// Replace the frame's contact shadows (WP11.7a): drawn in one call after the terrain and before the
    /// models. [`Renderer::upload_units`] sets them from the instancer.
    ///
    /// While the sun shadow is on (WP11.11c) their opacity is multiplied by `blob_factor` of
    /// `light_look.ron`: they stay as a weaker darkening of the ground right under the unit.
    pub fn set_shadows(&mut self, shadows: &[crate::shadow::ShadowInstance]) {
        let shadows = crate::sun_shadow::blobs_under_the_sun(
            self.sun.as_ref(),
            shadows,
            &mut self.shadow_scratch,
        )
        .unwrap_or(shadows);
        fill_instances(
            &self.gpu,
            &mut self.allocs,
            &mut self.shadows,
            "shadow instances",
            shadows,
        );
    }

    /// Give the ground decals their atlas (WP11.11e, `docs/rules/decal_look.md`). Until it is given
    /// nothing is drawn, whatever [`Renderer::set_decals`] gets. An atlas the GPU cannot take (a texture
    /// side too large) is refused with the reason and leaves the old one in place.
    pub fn set_decal_atlas(&mut self, atlas: &crate::decal::DecalAtlas) -> Result<(), String> {
        use wgpu::util::DeviceExt;
        let _lap = crate::gpu::Lap::new("set_decal_atlas");
        let device = &self.gpu.device;
        let atlas_group =
            crate::decal::atlas_group(device, &self.gpu.queue, &self.decal_layout, atlas)?;
        let indices = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("decal indices"),
            contents: bytemuck::cast_slice(&crate::decal::INDICES),
            usage: wgpu::BufferUsages::INDEX,
        });
        self.decal = Some(DecalGpu {
            atlas_group,
            indices,
        });
        Ok(())
    }

    /// Replace the frame's ground decals (WP11.11e): drawn in one call after the terrain and before the
    /// contact shadows, and only while there is a terrain and an atlas ([`Renderer::set_decal_atlas`]).
    pub fn set_decals(&mut self, decals: &[crate::decal::DecalInstance]) {
        fill_instances(
            &self.gpu,
            &mut self.allocs,
            &mut self.decals,
            "decal instances",
            decals,
        );
    }

    /// Give the soft smoke its flipbook and its look (WP11.11f, `docs/rules/smoke_look.md`). Until it is
    /// given nothing is drawn, whatever [`Renderer::set_smoke`] gets. A flipbook the GPU cannot take is
    /// refused with the reason and leaves the old one in place.
    pub fn set_smoke_flipbook(
        &mut self,
        book: &crate::smoke::Flipbook,
        look: &sf_data::smoke_look::SmokeLook,
    ) -> Result<(), String> {
        let _lap = crate::gpu::Lap::new("set_smoke_flipbook");
        let device = &self.gpu.device;
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("smoke params"),
            size: std::mem::size_of::<crate::smoke::SmokeParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let book_group = crate::smoke::book_group(
            device,
            &self.gpu.queue,
            &self.smoke_book_layout,
            &params,
            book,
        )?;
        let multisampled = self.samples > 1;
        let depth_layout = crate::smoke::depth_layout(device, multisampled);
        let depth_group = crate::smoke::depth_group(
            device,
            &depth_layout,
            &self.depth_view,
            &self.haze_params,
            &self.haze_fog,
        );
        let pipeline = self.smoke_pipeline(&depth_layout, multisampled)?;
        self.smoke = Some(SmokeGpu {
            look: look.clone(),
            shape: book.shape(),
            params,
            book_group,
            depth_layout,
            depth_group,
            pipeline,
        });
        Ok(())
    }

    fn smoke_pipeline(
        &self,
        depth_layout: &wgpu::BindGroupLayout,
        multisampled: bool,
    ) -> Result<wgpu::RenderPipeline, String> {
        let device = &self.gpu.device;
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("smoke pipeline layout"),
            bind_group_layouts: &[
                Some(&self.globals_layout),
                Some(&self.smoke_book_layout),
                Some(depth_layout),
            ],
            immediate_size: 0,
        });
        crate::smoke::build_pipeline(
            device,
            &layout,
            &crate::smoke::shader_source(multisampled),
            HDR_FORMAT,
        )
    }

    /// The depth texture was made again (a resize, a new sample count): the smoke and the effect sprites read the new one, and
    /// their pipeline and layout follow the sample count.
    fn rebuild_smoke_depth(&mut self) {
        if let Some(mut fx) = self.fx.take() {
            let scene = self.fx_scene();
            fx.rebind(&self.gpu.device, &self.globals_layout, &scene, HDR_FORMAT);
            self.fx = Some(fx);
        }
        if self.smoke.is_none() {
            return;
        }
        let _lap = crate::gpu::Lap::new("rebuild_smoke_depth");
        let multisampled = self.samples > 1;
        let device = &self.gpu.device;
        let depth_layout = crate::smoke::depth_layout(device, multisampled);
        let pipeline = self
            .smoke_pipeline(&depth_layout, multisampled)
            .unwrap_or_else(|e| panic!("embedded shader smoke.wgsl is invalid: {e}"));
        let depth_group = crate::smoke::depth_group(
            device,
            &depth_layout,
            &self.depth_view,
            &self.haze_params,
            &self.haze_fog,
        );
        if let Some(s) = &mut self.smoke {
            s.depth_layout = depth_layout;
            s.depth_group = depth_group;
            s.pipeline = pipeline;
        }
    }

    /// Replace the frame's soft smoke puffs (WP11.11f): drawn in one call in a pass after the scene pass,
    /// and only while there is a flipbook ([`Renderer::set_smoke_flipbook`]).
    pub fn set_smoke(&mut self, puffs: &[crate::smoke::SmokeInstance]) {
        fill_instances(
            &self.gpu,
            &mut self.allocs,
            &mut self.smokes,
            "smoke instances",
            puffs,
        );
    }

    /// Give the effect sprites their atlas and table (WP11.11q1b, `docs/rules/sprite_pass.md`), or take them away with
    /// `None`. Until they are given no sprite and no light is drawn. A sheet that does not fit its picture is refused
    /// with the reason and leaves the old one in place.
    pub fn set_sprite_sheet(
        &mut self,
        sheet: Option<&crate::sprite::SpriteSheet>,
    ) -> Result<(), String> {
        self.fx = match sheet {
            None => None,
            Some(sheet) => Some(crate::sprite::FxGpu::new(
                &self.gpu.device,
                &self.gpu.queue,
                &self.globals_layout,
                &self.fx_scene(),
                sheet,
                HDR_FORMAT,
            )?),
        };
        Ok(())
    }

    /// The short lights times this from now on (`flash` of the preset in `light_look.ron`); 1 until it is set.
    pub fn set_flash(&mut self, flash: f32) {
        self.flash = flash;
    }

    /// Whether a sheet is in place.
    pub fn has_sprite_sheet(&self) -> bool {
        self.fx.is_some()
    }

    /// Replace the frame's effect sprites, in any order. At most [`crate::sprite::SPRITE_CAPACITY`] are taken; returns
    /// how many were cut off. Allocates nothing.
    pub fn set_sprites(&mut self, sprites: &[crate::sprite::SpriteInstance]) -> usize {
        self.fx.as_mut().map_or(0, |fx| fx.set_sprites(sprites))
    }

    /// Replace the frame's short lights. At most [`crate::sprite::LIGHT_CAPACITY`] are taken; returns how many were cut
    /// off, the weakest. They cost what they cover: hand over what [`crate::sprite::lights_in_budget`] keeps.
    pub fn set_fx_lights(&mut self, lights: &[crate::sprite::FxLight]) -> usize {
        let queue = &self.gpu.queue;
        self.fx
            .as_mut()
            .map_or(0, |fx| fx.set_lights(queue, lights))
    }

    /// What the fx pass reads of the scene.
    fn fx_scene(&self) -> crate::sprite::SceneViews<'_> {
        crate::sprite::SceneViews {
            depth: &self.depth_view,
            multisampled: self.samples > 1,
            haze: &self.haze_params,
            fog: &self.haze_fog,
        }
    }

    /// Whether the frame has a smoke pass: a flipbook and at least one puff.
    fn smoke_drawn(&self) -> bool {
        self.smoke.is_some() && self.smokes.buffer.is_some() && self.smokes.count > 0
    }

    /// Turn the sun shadow on with these numbers, or off with `None` (WP11.11c,
    /// `docs/rules/shadow_look.md`). Off is the default: every picture is then the one from before
    /// WP11.11c, bit for bit; so is a shadow of strength 0. The map and the caster pipelines are made again only when the map's
    /// size or bias changed.
    pub fn set_sun_shadow(&mut self, sun: Option<crate::sun_shadow::SunShadow>) {
        // A strength of 0 is off: no map, no pass, the blobs as without a sun (`SunShadow::casts`).
        match sun.filter(|s| s.casts()) {
            None => self.sun_gpu = None,
            Some(new) => {
                let stale = self.sun_gpu.is_none() || self.sun.map(|old| old.map) != Some(new.map);
                if stale {
                    self.sun_gpu = Some(self.build_sun_gpu(&new.map));
                }
            }
        }
        self.sun = sun;
        let view = self
            .sun_gpu
            .as_ref()
            .map_or(&self.sun_dummy_view, |g| &g.view);
        self.bind_group = globals_bind_group(
            &self.gpu.device,
            &self.globals_layout,
            &self.globals,
            view,
            &self.sun_sampler,
        );
    }

    /// The sun shadow in force (`None` = off).
    pub fn sun_shadow(&self) -> Option<&crate::sun_shadow::SunShadow> {
        self.sun.as_ref()
    }

    /// Where the sun's shadow map was fitted on the last frame (WP1.18: the gizmo sun fit box and
    /// camera footprint); `None` while the sun shadow is off. One frame behind the picture it fits,
    /// like the shadow map itself.
    pub fn sun_light_frame(&self) -> Option<crate::sun_shadow::LightFrame> {
        self.sun_light_frame
    }

    fn build_sun_gpu(
        &self,
        map: &sf_data::light_look::ShadowMapParams,
    ) -> crate::sun_shadow::SunShadowGpu {
        let device = &self.gpu.device;
        let view = crate::sun_shadow::map_texture(device, map.size);
        let light_globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("light globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let light_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("light globals bind group"),
            layout: &self.light_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: light_globals.as_entire_binding(),
            }],
        });
        let rigid_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sun shadow caster layout"),
            bind_group_layouts: &[Some(&self.light_layout)],
            immediate_size: 0,
        });
        let skinned_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sun shadow skinned caster layout"),
            bind_group_layouts: &[
                Some(&self.light_layout),
                None,
                Some(&self.animations.layout),
            ],
            immediate_size: 0,
        });
        let cutout_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("sun shadow cutout caster layout"),
            bind_group_layouts: &[Some(&self.light_layout), Some(&self.materials.layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("scene.wgsl (sun shadow casters)"),
            source: wgpu::ShaderSource::Wgsl(EMBEDDED_SHADER.into()),
        });
        let rigid = crate::sun_shadow::build_caster(
            device,
            &rigid_layout,
            &module,
            &scene_vertex_buffers(false),
            false,
            map,
        );
        let skinned = crate::sun_shadow::build_caster(
            device,
            &skinned_layout,
            &module,
            &scene_vertex_buffers(true),
            true,
            map,
        );
        let cutout = crate::sun_shadow::build_cutout_caster(
            device,
            &cutout_layout,
            &module,
            &cutout_vertex_buffers(),
            map,
        );
        let gear = crate::sun_shadow::build_gear_caster(
            device,
            &rigid_layout,
            &module,
            &gear_vertex_buffers(),
            map,
        );
        crate::sun_shadow::SunShadowGpu {
            size: map.size,
            view,
            sampler: crate::sun_shadow::compare_sampler(device),
            light_globals,
            light_bind_group,
            rigid,
            skinned,
            cutout,
            gear,
        }
    }

    /// Upload the model set's extra meshes if the set changed.
    fn sync_models(&mut self, units: &Instancer) {
        let models = units.models();
        let shadow_level = self.foliage_look.cost.shadow_level;
        if self.model_revision != models.revision() {
            self.set_model_meshes(models.extra_meshes());
            self.model_revision = models.revision();
            self.set_cutout_casters(models.shadow_casters(shadow_level));
        } else if self.cutout_casters_level != shadow_level {
            self.set_cutout_casters(models.shadow_casters(shadow_level));
        }
        self.cutout_casters_level = shadow_level;
    }

    /// The mesh that casts the sun shadow of each mesh, by mesh index (WP11.20w-1,
    /// [`crate::model::ModelSet::shadow_casters`]); a mesh beyond the list casts for itself, and so does a leaf mesh
    /// whose caster is none, and a rigid one whose caster is not rigid. The scene pass does not read it. [`Renderer::upload_units`] sets it from the
    /// foliage look; [`Renderer::set_model_meshes`] forgets it.
    pub fn set_cutout_casters(&mut self, casters: Vec<MeshId>) {
        self.cutout_casters = casters;
    }

    /// Allocate every unit instance buffer at the largest size the
    /// instancer's entities can ever need ([`Instancer::mesh_capacity`]),
    /// once, at load. Without it a buffer is created on the first frame its
    /// list is not empty and again whenever the list outgrows it, which is
    /// what happens when the camera first zooms out over the whole crowd
    /// (progress.md follow-up 14). Call again if the number of entities grows.
    pub fn reserve_units(&mut self, units: &Instancer) {
        self.sync_models(units);
        for (index, &count) in units.mesh_capacity().iter().enumerate() {
            if count > 0
                && let Some(slot) = self.dynamic.get_mut(index)
            {
                let bytes = u64::from(count) * std::mem::size_of::<Instance>() as u64;
                reserve_instances(&self.gpu, &mut self.allocs, slot, "unit instances", bytes);
            }
            // A skinned mesh's per-instance animation grows with it (WP11.7e-1).
            if count > 0
                && self.meshes.get(index).is_some_and(|m| m.skin.is_some())
                && let Some(slot) = self.dynamic_anim.get_mut(index)
            {
                let bytes =
                    u64::from(count) * std::mem::size_of::<crate::skin::AnimInstance>() as u64;
                reserve_instances(
                    &self.gpu,
                    &mut self.allocs,
                    slot,
                    "animation instances",
                    bytes,
                );
            }
        }
        let shadow_bytes =
            units.len() as u64 * std::mem::size_of::<crate::shadow::ShadowInstance>() as u64;
        reserve_instances(
            &self.gpu,
            &mut self.allocs,
            &mut self.shadows,
            "shadow instances",
            shadow_bytes,
        );
        let bytes = units.len() as u64 * std::mem::size_of::<IconInstance>() as u64;
        reserve_instances(
            &self.gpu,
            &mut self.allocs,
            &mut self.icons,
            "icon instances",
            bytes,
        );
    }

    /// Draw-call counters of the last rendered frame (all zero before the
    /// first). They are counted at the `draw_indexed` calls themselves.
    pub fn draw_stats(&self) -> DrawStats {
        self.last_stats.get()
    }

    /// Choose the terrain debug visualisations (LOD tint, cell grid).
    /// Cheap enough to call every frame.
    pub fn set_debug_view(&mut self, view: DebugView) {
        // Unchanged: no uniform write (`set_terrain` re-applies the view).
        if view == self.debug_view {
            return;
        }
        self.debug_view = view;
        if let Some(t) = &mut self.terrain {
            t.write_debug_view(&self.gpu.queue, view);
        }
    }

    /// Shows the fog of war on the terrain (WP8.3): `texels` is the `Rg8` image of
    /// [`crate::fog::texels`] (one texel per gameplay cell of the terrain, `size` cells), `shading` the
    /// look as linear light. Call when what the player sees changed, not every frame. Returns false
    /// (nothing changed) without terrain or when `size` is not the terrain's.
    pub fn set_fog(
        &mut self,
        size: (u32, u32),
        texels: &[u8],
        shading: crate::terrain_gpu::FogShading,
    ) -> bool {
        let taken = match &mut self.terrain {
            Some(t) => t.set_fog(&self.gpu.queue, size, texels, shading),
            None => false,
        };
        // The haze reads its own copy of the explored map (WP11.11k).
        if taken && size == self.haze_fog.size() {
            self.haze_fog.write(&self.gpu.queue, texels);
        }
        taken
    }

    /// Takes the fog of war off the terrain: it is drawn as it was before WP8.3 (a world without
    /// vision rules, a new scene).
    pub fn clear_fog(&mut self) {
        if let Some(t) = &mut self.terrain {
            t.clear_fog(&self.gpu.queue);
        }
        self.haze_fog.clear();
    }

    /// Whether the terrain shows the fog of war now.
    pub fn fog_on(&self) -> bool {
        self.terrain.as_ref().is_some_and(|t| t.fog_on())
    }

    /// The terrain's fog texture size in cells (what [`Renderer::set_fog`] takes); `None` without terrain.
    pub fn fog_size(&self) -> Option<(u32, u32)> {
        self.terrain.as_ref().map(|t| t.fog_size())
    }

    /// Give the cell grid overlay its map (WP2.4): terrain type and
    /// passability per cell, and the colours. Call on map changes.
    pub fn set_cell_layer(&mut self, layer: crate::cell_overlay::CellLayer) {
        self.cell_overlay = Some(crate::cell_overlay::CellOverlayGpu::new(
            &self.gpu.device,
            &self.gpu.queue,
            &self.globals_layout,
            HDR_FORMAT,
            DEPTH_FORMAT,
            self.samples,
            layer,
        ));
    }

    /// New occupancy for the cell grid overlay: the cells that hold units and
    /// the cells structures occupy. Only the rows that changed are uploaded.
    /// Call at most once per sim tick, and only while the overlay is on.
    /// Returns the number of rows uploaded.
    pub fn update_cell_occupancy(
        &mut self,
        units: impl IntoIterator<Item = (u32, u32)>,
        structures: impl IntoIterator<Item = (u32, u32)>,
    ) -> u32 {
        let Some(o) = &mut self.cell_overlay else {
            return 0;
        };
        match o.layer.update(units, structures) {
            Some(rows) => {
                o.upload(&self.gpu.queue, rows.clone());
                rows.end - rows.start
            }
            None => 0,
        }
    }

    /// The cell grid overlay's texels (`None` before
    /// [`Renderer::set_cell_layer`]), for tests.
    pub fn cell_layer(&self) -> Option<&crate::cell_overlay::CellLayer> {
        self.cell_overlay.as_ref().map(|o| &o.layer)
    }

    /// Hand over the egui output for the next frame(s): drawn on top of the
    /// scene by [`Renderer::render`] and [`Renderer::render_to_image`] until
    /// replaced or cleared. The painter is created on the first call.
    pub fn set_overlay(&mut self, frame: OverlayFrame) {
        let (device, format) = (&self.gpu.device, self.format);
        self.overlay
            .get_or_insert_with(|| Overlay::new(device, format))
            .set(device, &self.gpu.queue, frame);
    }

    /// Stop drawing the overlay (the panels are off): no extra render pass.
    pub fn clear_overlay(&mut self) {
        if let Some(o) = &mut self.overlay {
            o.clear();
        }
    }

    /// Show a terrain with the shipped settings (`assets/config/terrain.ron`):
    /// builds the chunk meshes of all levels of detail, the material texture
    /// array and the cell index texture from `map` (from its gameplay terrain
    /// types when it has them, WP2.2) and draws it before
    /// the scene objects. Replaces a previous terrain. Call on map changes,
    /// not every frame.
    pub fn set_terrain(&mut self, map: &sf_data::map::Map) {
        self.set_terrain_with(map, &TerrainConfig::embedded());
    }

    /// Show how much ore the cells hold (WP7.1): each `(x, y, level)` draws cell `(x, y)` with
    /// the texture of fill level `level` of the resource look (`terrain_look.ron`, `resource`;
    /// see `ResourceLooks::level_of`). Uploads only the rows that changed. Returns the rows
    /// uploaded; zero without terrain, without resource looks, or when nothing changed.
    pub fn update_resource_levels(&mut self, cells: &[(u32, u32, u8)]) -> u32 {
        match &mut self.terrain {
            Some(t) => t.set_resource_levels(&self.gpu.queue, cells),
            None => 0,
        }
    }

    /// The layer and style the terrain index holds for a cell (for tests).
    pub fn terrain_cell_texel(&self, x: u32, y: u32) -> Option<[u8; 2]> {
        self.terrain.as_ref()?.cell_texel(x, y)
    }

    /// Photo tiles for the terrain that the next [`Renderer::set_terrain`] builds (WP11.10-0, behind a
    /// dev switch); `None` draws the generated look, as before.
    pub fn set_terrain_photo(&mut self, photo: Option<crate::terrain_photo::PhotoSet>) {
        self.ground_sources.photo = photo;
    }

    /// Grass-family splat tiles for the terrain that the next [`Renderer::set_terrain`] builds
    /// (WP11.11j1); `None` disables splatting and leaves existing GPU tests bit-identical.
    /// If photo tiles are also active, photo mode wins (`splat_on = 0`).
    pub fn set_terrain_splat(&mut self, splat: Option<crate::terrain_splat::SplatSet>) {
        self.ground_sources.splat = splat;
    }

    /// Override `terrain_look.ron`'s `splat` settings for the next [`Renderer::set_terrain`] (tests).
    #[doc(hidden)]
    pub fn set_terrain_splat_look(&mut self, look: Option<crate::terrain_look::SplatLook>) {
        self.ground_sources.splat_look = look;
    }

    /// Other looks than `terrain_look.ron` for the next [`Renderer::set_terrain`] (tests).
    #[doc(hidden)]
    pub fn set_terrain_looks(&mut self, looks: Option<crate::terrain_look::TerrainLooks>) {
        self.ground_sources.looks = looks;
    }

    /// Override how the ore ground of the next [`Renderer::set_terrain`] is laid (tests).
    #[doc(hidden)]
    pub fn set_terrain_ore_ground(&mut self, ground: Option<crate::terrain_look::GroundLay>) {
        self.ground_sources.ore_ground = ground;
    }

    /// Override j0's generated weight mask for the next [`Renderer::set_terrain`] (tests).
    #[doc(hidden)]
    pub fn set_terrain_splat_weights(
        &mut self,
        mask: Option<sf_data::terrain_weights::WeightMask>,
    ) {
        self.ground_sources.splat_weights = mask;
    }

    /// The grass tuft atlas for the terrain that the next [`Renderer::set_terrain`] builds (WP11.11j2);
    /// `None`, the default, draws no tufts. They need the splat's weight mask: without an active splat
    /// ([`Renderer::set_terrain_splat`]) there are none either.
    pub fn set_terrain_tufts(&mut self, tufts: Option<crate::tufts::TuftSet>) {
        self.ground_sources.tufts = tufts;
    }

    /// Override `terrain_look.ron`'s `tufts` settings for the next [`Renderer::set_terrain`] (tests).
    #[doc(hidden)]
    pub fn set_terrain_tuft_look(&mut self, look: Option<crate::terrain_look::TuftLook>) {
        self.ground_sources.tuft_look = look;
    }

    /// Draw no tuft whose root stands in one of these rectangles (the structures the player sees). The
    /// list replaces the one before; the same list again costs a compare, a change rewrites the
    /// instances of the chunks it touches. Kept when the terrain is built again.
    pub fn set_tuft_blockers(&mut self, blockers: &[crate::tufts::TuftBlocker]) {
        if self.tuft_blockers == blockers {
            return;
        }
        self.tuft_blockers = blockers.to_vec();
        if let Some(t) = &mut self.tufts {
            t.set_blockers(&self.gpu.queue, blockers);
        }
    }

    /// GPU bytes of the tuft atlas (with mips) and the instance buffer; 0 without tufts.
    pub fn terrain_tuft_bytes(&self) -> u64 {
        self.tufts.as_ref().map_or(0, |t| t.gpu_bytes())
    }

    /// Tufts on the map in force, hidden ones included; 0 without tufts.
    pub fn terrain_tuft_count(&self) -> usize {
        self.tufts.as_ref().map_or(0, |t| t.count())
    }

    /// Make the tuft pipeline again (a new terrain, a new sample count, alpha to coverage switched).
    fn rebuild_tuft_pipeline(&mut self) {
        let (Some(tufts), Some(t)) = (&mut self.tufts, &self.terrain) else {
            return;
        };
        let _lap = crate::gpu::Lap::new("rebuild_tuft_pipeline");
        tufts.rebuild_pipeline(
            &self.gpu.device,
            [&self.globals_layout, &t.layout],
            HDR_FORMAT,
            DEPTH_FORMAT,
            self.samples,
            self.foliage_look.cutout.alpha_to_coverage,
        );
    }

    /// The moving water for the terrain that the next [`Renderer::set_terrain`] builds (WP11.19a); `None`, the default,
    /// leaves the flat look of the type, bit for bit. It needs an active splat ([`Renderer::set_terrain_splat`]), whose
    /// shore and bridge decks it is drawn against. A look with `enabled: false` is drawn all the same: that switch is the
    /// caller's.
    pub fn set_terrain_water(&mut self, look: Option<crate::water::WaterLook>) {
        self.ground_sources.water = look;
    }

    /// The bed of the moving water in the map of the next [`Renderer::set_terrain`], when it is worked out already; `None`, the default:
    /// it is made then. It serves that one map.
    pub fn set_terrain_bed(&mut self, bed: Option<std::sync::Arc<crate::water_bed::WaterBed>>) {
        self.ground_sources.bed = bed;
    }

    /// Where the moving water is: seconds on the caller's clock (the game gives its game clock). The same time gives the
    /// same picture. Stays until replaced; 0 is the default.
    pub fn set_water_time(&mut self, time_s: f64) {
        self.water_time_s = time_s;
    }

    /// How many chunks of the terrain are drawn with the pipeline that knows of water.
    pub fn waterside_chunks(&self) -> usize {
        let of = |t: &crate::terrain_gpu::TerrainGpu| {
            t.planner.waterside().iter().filter(|w| **w).count()
        };
        self.terrain.as_ref().map_or(0, of)
    }

    /// GPU bytes of the wave tile (with mips) and the map of the water; 0 without moving water.
    pub fn terrain_water_bytes(&self) -> u64 {
        self.water.as_ref().map_or(0, |w| w.gpu_bytes())
    }

    /// Exact GPU bytes allocated for splat textures, weight mask mips and wear map.
    /// Returns 14 (dummy textures) when terrain exists and splatting is off, or 0 without terrain.
    pub fn terrain_splat_bytes(&self) -> u64 {
        self.terrain.as_ref().map_or(0, |t| t.splat_bytes())
    }

    /// Upload a dirty rectangle (`w * h` bytes, row-major) into the terrain wear map.
    pub fn write_terrain_wear_rect(&mut self, x: u32, y: u32, w: u32, h: u32, data: &[u8]) {
        if let Some(t) = &mut self.terrain {
            t.write_wear_rect(&self.gpu.queue, x, y, w, h, data);
        }
    }

    /// Upload what use did to a rectangle (`x, z, width, height`) of the ground: the wear (a byte a texel) and the ruts (two).
    pub fn write_terrain_use_rect(&mut self, rect: [u32; 4], wear: &[u8], ruts: &[u8]) {
        if let Some(t) = &mut self.terrain {
            t.write_use_rect(&self.gpu.queue, rect, wear, ruts);
        }
    }

    /// A check for tests: the terrain works out all of its bed, also where moving water hides it, until the next map.
    pub fn work_out_the_hidden_bed(&mut self) {
        if let Some(t) = &mut self.terrain {
            t.work_out_the_hidden_bed(&self.gpu.queue);
        }
    }

    /// A check for tests: the open water drawn after its bed, like its edge, or before it. The picture is the same.
    pub fn draw_open_water_last(&mut self, last: bool) {
        self.open_water_last = last;
    }

    /// Whether the terrain leaves its bed out where moving water hides it (WP11.19a).
    pub fn leaves_out_the_hidden_bed(&self) -> bool {
        (self.terrain.as_ref()).is_some_and(|t| t.leaves_out_the_hidden_bed())
    }

    /// A check for tests: every chunk drawn with the shader that has shores and bridges, or only those with one of them.
    pub fn draw_all_terrain_as_waterside(&mut self, all: bool) {
        if let Some(t) = &mut self.terrain {
            t.draw_all_as_waterside(all);
        }
    }

    /// Fill the entire terrain wear map with a uniform byte value (`0..=255`).
    pub fn fill_terrain_wear(&mut self, value: u8) {
        if let Some(t) = &mut self.terrain {
            t.fill_wear(&self.gpu.queue, value);
        }
    }

    /// Like [`Renderer::set_terrain`] with explicit settings.
    pub fn set_terrain_with(&mut self, map: &sf_data::map::Map, config: &TerrainConfig) {
        let _lap = crate::gpu::Lap::new("set_terrain_with");
        // Moved and not copied: they come back with the ground.
        let sources = std::mem::take(&mut self.ground_sources);
        let made = self.job_from(sources).make(map, config);
        self.take_ground(made);
    }

    /// What makes the ground of a map on another thread, from what the renderer was given so far; the result goes into
    /// [`Renderer::take_ground`] (WP11.11v).
    pub fn ground_job(&self) -> crate::GroundJob {
        self.job_from(self.ground_sources.clone())
    }

    fn job_from(&self, sources: crate::GroundSources) -> crate::GroundJob {
        crate::GroundJob {
            device: self.gpu.device.clone(),
            queue: self.gpu.queue.clone(),
            layout: self.terrain_pipelines.layout.clone(),
            water_layout: self.terrain_pipelines.water_layout.clone(),
            blockers: self.tuft_blockers.clone(),
            sources,
        }
    }

    /// Draws `made` from now on, and makes what depends on the ground again: its pipelines, the decals', the tufts', the
    /// haze and the occlusion.
    pub fn take_ground(&mut self, made: crate::MadeGround) {
        let _lap = crate::gpu::Lap::new("take_ground");
        self.ground_sources = made.sources;
        self.terrain = Some(made.terrain);
        if let Some(t) = &mut self.terrain {
            t.write_debug_view(&self.gpu.queue, self.debug_view);
        }
        // Before the pipelines: whether the map has moving water says which it needs.
        self.water = made.water;
        self.make_ground_pipelines();
        self.ground_range = made.range;
        self.lowest_ground = made.lowest;
        self.tufts = made.tufts;
        self.rebuild_tuft_pipeline();
        // The haze's copy of the explored map has the terrain's size (WP11.11k); what binds it follows.
        self.haze_fog = crate::haze::HazeFog::new(&self.gpu.device, made.size_in_cells);
        self.rebuild_smoke_depth();
        self.rebuild_ao();
        self.rebuild_haze();
    }

    /// Starts making the pipelines of the ground for `samples` samples a pixel on threads of their own and returns at once
    /// (WP11.11v): call it before [`Renderer::set_msaa`] and [`Renderer::set_terrain`], which then do not wait either. No
    /// ground is drawn, and nothing that lies on it, until [`Renderer::poll_ground`] says it is ready.
    pub fn start_ground_pipelines(&mut self, samples: u32) {
        self.start_gated_ground_pipelines(samples, [None, None, None, None]);
    }

    /// [`Renderer::start_ground_pipelines`] with gates, for tests that hold a pipeline back or let its thread fail. Drop the
    /// senders before the renderer, which waits for its threads.
    #[doc(hidden)]
    pub fn start_gated_ground_pipelines(&mut self, samples: u32, gates: crate::Gates) {
        let samples = if self.msaa_supported(samples) {
            samples
        } else {
            1
        };
        let key = crate::terrain_pipelines::Key {
            samples,
            photo: self.ground_sources.photo.is_some(),
        };
        self.terrain_pipelines
            .start(&self.gpu.device, key, ALL, gates);
    }

    /// Whether the ground can be drawn; takes the pipelines that became ready. Never waits: call it every frame.
    pub fn poll_ground(&mut self) -> crate::GroundState {
        let needs = self.ground_needs();
        let state = self.terrain_pipelines.poll(needs.unwrap_or(ALL));
        self.ground_was_there |= needs.is_some() && state == crate::GroundState::Ready;
        state
    }

    /// What the ground in force needs beside the plain pipeline; `None` = there is no ground.
    fn ground_needs(&self) -> Option<Needs> {
        self.terrain.as_ref().map(|t| Needs {
            full: t.has_waterside,
            water: self.water.is_some(),
        })
    }

    /// Waits for every pipeline that was started, so that measurements and pictures are those of a game that has them all.
    pub fn finish_ground_pipelines(&mut self) -> Result<(), String> {
        self.terrain_pipelines.finish()
    }

    /// Which pipelines of the ground are there: the plain one, the one with shores and bridges, that of the water (tests).
    #[doc(hidden)]
    pub fn ground_pipelines_taken(&self) -> [bool; 3] {
        self.terrain_pipelines.taken()
    }

    /// How many pipelines of the ground this renderer has made or begun (tests).
    #[doc(hidden)]
    pub fn ground_pipelines_started(&self) -> u32 {
        self.terrain_pipelines.started
    }

    /// The pipelines of the ground for the terrain and the sample count in force. While threads are at work and no ground was
    /// there yet it only makes sure they work on the right thing; otherwise it waits for what the ground needs. So another
    /// sample count or another map after the start never leaves a match without ground: nobody would wait for it there.
    /// What is there already is not waited for, and [`Renderer::set_msaa`] with the count in force does not come here.
    ///
    /// # Panics
    /// Without a window, if a pipeline cannot be made. In a window the game is told ([`Renderer::poll_ground`]).
    fn make_ground_pipelines(&mut self) {
        let (Some(t), Some(needs)) = (&self.terrain, self.ground_needs()) else {
            return;
        };
        let key = crate::terrain_pipelines::Key {
            samples: self.samples,
            photo: t.photo_on(),
        };
        let pipelines = &mut self.terrain_pipelines;
        // An answer nobody has taken is not work under way.
        let _ = pipelines.poll(needs);
        let busy = pipelines.busy();
        let wanted = if busy { ALL } else { needs };
        pipelines.start(&self.gpu.device, key, wanted, [None, None, None, None]);
        if busy && !self.ground_was_there {
            return;
        }
        pipelines.wait_for_pair(needs);
        if pipelines.pair(needs).is_none() {
            let e = pipelines.finish().err().unwrap_or_default();
            assert!(self.headless_slot.is_none(), "{e}");
            eprintln!("sf_render: {e}");
        }
    }

    /// The level of detail settings in use (`None` without terrain).
    pub fn terrain_lod(&self) -> Option<LodConfig> {
        self.terrain.as_ref().map(|t| t.config.lod)
    }

    /// Change the level of detail settings live: error budget, hysteresis,
    /// draw-call cost, forced level. The tint by level is
    /// [`DebugView::lod_tint`], the skirts (`seams`) are part of the mesh and
    /// change only with [`Renderer::set_terrain_with`].
    pub fn set_terrain_lod(&mut self, lod: LodConfig) {
        if let Some(t) = &mut self.terrain {
            t.config.lod = lod;
        }
    }

    /// Debug and tests: draw chunk `i` at level `levels[i]` (clamped to what
    /// the chunk has) instead of selecting by error; `None` goes back to the
    /// automatic selection. Chunks outside the view are still culled.
    pub fn set_terrain_levels(&mut self, levels: Option<Vec<u8>>) {
        if let Some(t) = &mut self.terrain {
            t.level_override = levels;
        }
    }

    /// The lowest and highest ground height of the terrain (metres), both 0.0 without terrain
    /// (WP1.18: the gizmo camera footprint uses the same range the sun shadow was fitted with).
    pub fn ground_range(&self) -> (f32, f32) {
        self.ground_range
    }

    /// Terrain counters of the last frame (all zero without terrain or before
    /// the first frame).
    pub fn terrain_stats(&self) -> TerrainStats {
        self.terrain
            .as_ref()
            .map(|t| t.planner.selection().stats)
            .unwrap_or_default()
    }

    /// Remove the terrain.
    pub fn clear_terrain(&mut self) {
        self.terrain = None;
        self.tufts = None;
        self.water = None;
        self.lowest_ground = 0.0;
        self.haze_fog.clear();
    }

    /// Number of terrain chunks (0 without terrain); the visible ones are
    /// drawn each frame, see [`Renderer::terrain_stats`].
    pub fn terrain_chunk_count(&self) -> usize {
        self.terrain.as_ref().map_or(0, |t| t.planner.chunk_count())
    }

    /// Every terrain chunk's box and its last selection: `Some(level)` for a chunk that was drawn,
    /// `None` for one the frustum culled (WP1.18, the terrain tile gizmos). Empty without terrain or
    /// before the first frame.
    pub fn terrain_chunk_boxes(&self) -> Vec<(crate::frustum::Aabb, Option<u8>)> {
        let Some(t) = &self.terrain else {
            return Vec::new();
        };
        let levels = &t.planner.selection().level;
        (0..t.planner.chunk_count())
            .map(|i| {
                let level = levels.get(i).copied().unwrap_or(crate::lod::NOT_DRAWN);
                let level = (level != crate::lod::NOT_DRAWN).then_some(level);
                (*t.planner.chunk_aabb(i), level)
            })
            .collect()
    }

    /// Upload the overlay's buffers; returns command buffers its paint
    /// callbacks want submitted first (none for plain egui).
    fn prepare_overlay(&mut self, encoder: &mut wgpu::CommandEncoder) -> Vec<wgpu::CommandBuffer> {
        match &mut self.overlay {
            Some(o) if o.has_jobs() => {
                o.prepare(&self.gpu.device, &self.gpu.queue, encoder, self.size)
            }
            _ => Vec::new(),
        }
    }

    fn current_view_proj(&self) -> Mat4 {
        self.view_proj
            .unwrap_or_else(|| self.camera.view_proj(aspect(self.size)))
    }

    /// Everything that depends on the camera and happens before drawing: the
    /// globals and the terrain's level selection and culling.
    fn prepare_frame(&mut self) {
        self.terrain_pipelines.take_finished();
        let needs = self.ground_needs();
        self.ground_was_there |= needs.is_some_and(|n| self.terrain_pipelines.pair(n).is_some());
        let view_proj = self.current_view_proj();
        let mut globals = Globals::new(view_proj, &self.lighting);
        globals.wind = self.wind.wind;
        globals.wind2 = self.wind.wind2;
        globals.wind3 = self.wind.wind3;
        globals.eye = crate::surface::eye_field(view_proj, &self.surface_look);
        let (surface, surface2) = crate::surface::surface_fields(&self.surface_look);
        globals.surface = surface;
        // Only x: the rest of `surface2` is the window openings' (`Globals::new`).
        globals.surface2[0] = surface2[0];
        // The sun shadow (WP11.11c): fit the map to this view and give both passes the light's matrix.
        self.sun_light_frame = None;
        if let (Some(sun), Some(gpu)) = (&self.sun, &self.sun_gpu) {
            let frame = crate::sun_shadow::fit(
                view_proj,
                self.lighting.direction,
                self.ground_range,
                &sun.map,
            );
            self.sun_light_frame = Some(frame);
            let mut light = Globals::new(frame.view_proj, &self.lighting);
            // The shadow of a leaf sways with the leaf.
            light.wind = self.wind.wind;
            light.wind2 = self.wind.wind2;
            light.wind3 = self.wind.wind3;
            self.gpu
                .queue
                .write_buffer(&gpu.light_globals, 0, bytemuck::bytes_of(&light));
            globals.shadow_view_proj = frame.view_proj.to_cols_array_2d();
            globals.shadow = [
                sun.strength,
                sun.softness,
                1.0 / sun.map.size as f32,
                sun.map.normal_offset * frame.texel,
            ];
            globals.shadow2 = sun.ground_field();
        }
        self.gpu
            .queue
            .write_buffer(&self.globals, 0, bytemuck::bytes_of(&globals));
        // Icons: viewport, icon side and outline width, all in pixels.
        let icon = self
            .icon_sizes
            .uniform([self.size.0 as f32, self.size.1 as f32]);
        self.gpu
            .queue
            .write_buffer(&self.icon_params, 0, bytemuck::bytes_of(&icon));
        // The effect sprites (WP11.11q1b): sorted for this camera; those that give light glow.
        let (queue, size, flash) = (&self.gpu.queue, self.size, self.flash);
        let sprite_glow =
            (self.fx.as_mut()).map_or(0, |fx| fx.prepare(queue, view_proj, size, flash));
        // The bloom (WP11.11l): recorded while a glow source is in the effect buffer; without one the grade pass
        // adds nothing (strength 0) and reads nothing of it. A light whose scene blooms (WP11.18a) needs no source.
        self.bloom_active = self.bloom.is_some()
            && self.bloom_light.strength > 0.0
            && ((self.glow_count + sprite_glow > 0 && self.bloom_light.gain > 0.0)
                || self.bloom_light.scene.share > 0.0);
        if let (true, Some(bloom)) = (self.bloom_active, &self.bloom) {
            bloom.write_params(&self.gpu.queue, &self.bloom_light);
        }
        self.post.set_bloom_strength(if self.bloom_active {
            self.bloom_light.strength
        } else {
            0.0
        });
        // The grade pass: the look's per-pixel numbers and this frame's grain seed.
        self.post
            .write_uniform(&self.gpu.queue, &self.grade, self.grade_seed);
        // Effects: the viewport, to size the quads in pixels.
        self.gpu.queue.write_buffer(
            &self.effect_params,
            0,
            bytemuck::bytes_of(&[self.size.0 as f32, self.size.1 as f32, 0.0, 0.0]),
        );
        // The soft smoke: the camera's axes, the depth terms and the look's numbers.
        if let Some(smoke) = &self.smoke {
            let params = crate::smoke::SmokeParams::new(view_proj, &smoke.look, smoke.shape);
            self.gpu
                .queue
                .write_buffer(&smoke.params, 0, bytemuck::bytes_of(&params));
        }
        // The ambient occlusion (WP11.11i): recorded while the radius on the nearest ground is wide enough on
        // the screen; its uniform is this frame's camera.
        self.ao_active = self.ao.as_ref().is_some_and(|ao| {
            crate::ao::worth_recording(
                view_proj,
                self.ground_range.1,
                ao.look(),
                self.size.1 as f32,
            )
        });
        if let (true, Some(ao)) = (self.ao_active, &self.ao) {
            ao.write_params(&self.gpu.queue, view_proj);
        }
        if let Some(t) = &mut self.terrain {
            let view = LodView::from_view_proj(view_proj, self.size.1 as f32);
            let frustum = Frustum::from_view_proj(view_proj);
            t.planner
                .select(&view, &frustum, &t.config.lod, t.level_override.as_deref());
            if let Some(tufts) = &mut self.tufts {
                let eye = crate::surface::eye_from_view_proj(view_proj);
                tufts.select(&frustum, (eye != glam::Vec3::ZERO).then_some(eye));
            }
            if let Some(water) = &mut self.water {
                water.prepare(&self.gpu.queue, &t.planner, self.water_time_s);
            }
        }
        // The distance haze (WP11.11k): its uniform is this frame's camera, the light's colours and the focus.
        // Written while a look is in force only: until then the buffer is zero and the smoke keeps its colour.
        self.haze_active = false;
        if let Some(look) = &self.haze_look {
            let focus = self.focus_m.or_else(|| {
                let (lo, hi) = self.ground_range;
                crate::haze::focus_from_ground(view_proj, (lo + hi) * 0.5)
            });
            let params = crate::haze::HazeParams::new(
                view_proj,
                look,
                &self.haze_light,
                self.lighting.direction,
                focus,
                self.haze_fog.vector(),
                self.size,
            );
            self.gpu
                .queue
                .write_buffer(&self.haze_params, 0, bytemuck::bytes_of(&params));
            // WP11.18b: a frame the haze cannot reach records nothing of it (no pass, no islands, no mask resolve).
            // The uniform above is written all the same: a puff of smoke is hazed at its own distance.
            // The ground in view decides, not a valley elsewhere on the map: on a hill the plane at the lowest vertex of the map lies far enough
            // away for haze at the top corners, and the islands and the mask cost milliseconds for nothing (WP11.19c).
            let lowest = self
                .terrain
                .as_ref()
                .and_then(|t| t.planner.lowest_in_view())
                .map_or(self.lowest_ground, |y| y.max(self.lowest_ground));
            self.haze_active =
                focus.is_some_and(|f| crate::haze::shows(look, view_proj, f, lowest));
        }
    }

    /// Record the frame's picture and count the draw calls into `last_stats`: the scene pass into
    /// the HDR target, the grade pass from it into `color`, then the strategic icons on `color`
    /// (they keep their full colour: the grade is for the world, not for what marks it). With
    /// `measure` the GPU timestamps of the passes are written (see [`GpuTimer`]).
    fn draw(&self, encoder: &mut wgpu::CommandEncoder, color: &wgpu::TextureView, measure: bool) {
        let mark = |encoder: &mut wgpu::CommandEncoder, index: u32| {
            if let (true, Some(timer)) = (measure, &self.gpu_timer) {
                timer.mark(encoder, index);
            }
        };
        let sun_stats = self.draw_sun_shadow(encoder);
        mark(encoder, 1);
        let mut pass = CountedPass::new(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("scene"),
            color_attachments: &[
                Some(wgpu::RenderPassColorAttachment {
                    view: self.msaa_color.as_ref().unwrap_or(self.post.hdr_view()),
                    depth_slice: None,
                    resolve_target: self.msaa_color.as_ref().map(|_| self.post.hdr_view()),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.background),
                        // Multisampled: only the resolve is kept.
                        store: if self.msaa_color.is_some() {
                            wgpu::StoreOp::Discard
                        } else {
                            wgpu::StoreOp::Store
                        },
                    },
                }),
                // The haze mask (WP11.11k-2): cleared to 0 (hazed); resolved and kept only while the haze is on.
                Some(wgpu::RenderPassColorAttachment {
                    view: self.haze_mask.target(),
                    depth_slice: None,
                    resolve_target: self.haze_mask.resolve().filter(|_| self.haze_active),
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: if self.haze_active && self.haze_mask.resolve().is_none() {
                            wgpu::StoreOp::Store
                        } else {
                            wgpu::StoreOp::Discard
                        },
                    },
                }),
            ],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    // The soft smoke and the ambient occlusion read it after the pass; otherwise it is not kept.
                    store: if self.smoke_drawn()
                        || self.fx.as_ref().is_some_and(|fx| fx.drawn())
                        || self.ao_active
                        || self.haze_active
                        || self.bloom_active
                    {
                        wgpu::StoreOp::Store
                    } else {
                        wgpu::StoreOp::Discard
                    },
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        }));
        // The debug views of the terrain show the bed.
        let shows_water = !self.debug_view.shows_the_bed();
        // The ground and all that lies on it, once its pipelines are there (WP11.11v): the whole map or nothing.
        if let Some(t) = &self.terrain
            && let Some(needs) = self.ground_needs()
            && let Some(pipelines) = self.terrain_pipelines.pair(needs)
        {
            pass.set_bind_group(0, &self.bind_group);
            pass.set_bind_group(1, &t.bind_group);
            // Open water first (WP11.19c): it is opaque and lies over its bed, so the depth test keeps that bed from being worked out.
            let water = self.water.as_ref().filter(|_| shows_water);
            if let Some(water) =
                water.filter(|w| !w.open_draws().is_empty() && !self.open_water_last)
                && let (Some(pipeline), Some([vertices, indices])) =
                    (pipelines.water, &t.water_mesh)
            {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(2, water.bind_group());
                pass.set_vertex_buffer(0, vertices.slice(..));
                pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                for range in water.open_draws() {
                    pass.draw(DrawGroup::Water, range.clone(), 0..1);
                }
            }
            pass.set_pipeline(pipelines.dry);
            pass.set_vertex_buffer(0, t.vertices.slice(..));
            pass.set_index_buffer(t.indices.slice(..), wgpu::IndexFormat::Uint32);
            // One call per run of chunks with the same level (see `lod`).
            let chosen = t.planner.selection();
            let (dry, waterside) = chosen.draws.split_at(chosen.waterside_from);
            for range in dry {
                pass.draw(DrawGroup::Terrain, range.clone(), 0..1);
            }
            // The chunks with a shore or a bridge: the same shader with the code for them.
            if !waterside.is_empty() {
                pass.set_pipeline(pipelines.waterside);
                for range in waterside {
                    pass.draw(DrawGroup::Terrain, range.clone(), 0..1);
                }
            }
            // The moving water (WP11.19a) over its bed, under everything that lies or stands on the ground.
            if let Some(water) = water.filter(|w| !w.draws().is_empty() || self.open_water_last)
                && let Some(pipeline) = pipelines.water
            {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(2, water.bind_group());
                if let Some([vertices, indices]) = &t.water_mesh {
                    pass.set_vertex_buffer(0, vertices.slice(..));
                    pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
                }
                let last = if self.open_water_last {
                    water.open_draws()
                } else {
                    &[]
                };
                for range in last.iter().chain(water.draws()) {
                    pass.draw(DrawGroup::Water, range.clone(), 0..1);
                }
            }
            // The cell grid overlay over the same chunk draws, blended.
            if let (true, Some(o)) = (self.debug_view.cells, &self.cell_overlay) {
                pass.set_vertex_buffer(0, t.vertices.slice(..));
                pass.set_index_buffer(t.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.set_pipeline(&o.pipeline);
                pass.set_bind_group(1, &o.bind_group);
                for range in &t.planner.selection().draws {
                    pass.draw(DrawGroup::CellOverlay, range.clone(), 0..1);
                }
            }
            // Ground decals (WP11.11e): aprons, scorch marks, craters, tracks; one instanced call, straight
            // alpha over the terrain, lit, sun-shadowed and fogged like it. Before the contact shadows.
            if let (Some(d), Some(buffer), true) =
                (&self.decal, &self.decals.buffer, self.decals.count > 0)
                && let Some(pipeline) = self.terrain_pipelines.decal()
            {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &self.bind_group);
                pass.set_bind_group(1, &t.bind_group);
                pass.set_bind_group(2, &d.atlas_group);
                pass.set_vertex_buffer(0, buffer.slice(..));
                pass.set_index_buffer(d.indices.slice(..), wgpu::IndexFormat::Uint16);
                pass.draw(
                    DrawGroup::Decals,
                    0..crate::decal::INDICES.len() as u32,
                    0..self.decals.count,
                );
            }
            // Grass tufts (WP11.11j2): ground too, over the decals and under the contact shadows. Nothing
            // is bound where no chunk is near enough.
            if let Some(tufts) = self.tufts.as_ref().filter(|t| !t.draws().is_empty())
                && let Some(pipeline) = tufts.pipeline()
            {
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &self.bind_group);
                pass.set_bind_group(1, &t.bind_group);
                pass.set_bind_group(2, tufts.bind_group());
                pass.set_vertex_buffer(0, tufts.instances().slice(..));
                pass.set_index_buffer(tufts.indices().slice(..), wgpu::IndexFormat::Uint16);
                for range in tufts.draws() {
                    pass.draw(
                        DrawGroup::Tufts,
                        0..crate::tufts_gpu::INDICES.len() as u32,
                        range.clone(),
                    );
                }
            }
        }
        // Contact shadows (WP11.7a): one instanced quad each, straight alpha, depth tested against the
        // terrain. Before the models, which cover a shadow where they stand in front of it.
        if let (Some(buffer), true) = (&self.shadows.buffer, self.shadows.count > 0) {
            pass.set_pipeline(&self.shadow_pipeline);
            pass.set_bind_group(0, &self.bind_group);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.set_index_buffer(self.icon_indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw(DrawGroup::Shadows, 0..6, 0..self.shadows.count);
            // The clear islands of the haze (WP11.11k-2): one quad per contact shadow, one instanced call, into
            // the haze mask only. Only while the haze is on.
            if let (true, Some(haze)) = (self.haze_active, &self.haze) {
                pass.set_pipeline(haze.island_pipeline());
                pass.draw(DrawGroup::HazeIslands, 0..6, 0..self.shadows.count);
            }
        }
        // The ground dust (WP11.11p): after everything that lies on the ground, before every model.
        if let (Some(buffer), true) = (&self.ground_effects.buffer, self.ground_effects.count > 0) {
            pass.set_pipeline(&self.ground_effect_pipeline);
            pass.set_bind_group(0, &self.bind_group);
            pass.set_bind_group(1, &self.effect_bind_group);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.set_index_buffer(self.icon_indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw(DrawGroup::Effects, 0..6, 0..self.ground_effects.count);
        }
        // The static meshes are hazed like the ground: they write 0 into the haze mask (WP11.11k-2).
        pass.set_blend_constant(crate::haze_mask::STATIC_CLEAR);
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group);
        // Group 1 is the material (WP11.7b): rebound only when the next mesh has another one, so a
        // scene without textures binds the white texel once per frame.
        pass.set_bind_group(1, &self.materials.groups[0]);
        let mut bound_material = 0;
        // An empty instance buffer cannot be bound, so skip when there is nothing.
        if !self.draws.is_empty() {
            pass.set_vertex_buffer(1, self.instances.slice(..));
            for (mesh, range) in &self.draws {
                let mesh = &self.meshes[*mesh];
                if mesh.material != bound_material {
                    pass.set_bind_group(1, &self.materials.groups[mesh.material]);
                    bound_material = mesh.material;
                }
                pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                pass.set_vertex_buffer(
                    2,
                    mesh.uvs
                        .as_ref()
                        .unwrap_or(&self.materials.zero_uvs)
                        .slice(..),
                );
                pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw(DrawGroup::Scene, 0..mesh.index_count, range.clone());
            }
        }
        // Units: one buffer and one draw call per mesh kind. They (and the skinned and gear units) write
        // `1 - units.share` into the haze mask (WP11.11k-2); the structures and shadowless objects at the head of
        // a list (`hazed`) write 0, like the ground (WP11.11t): one more draw call for a list that has both.
        let unit_clear = crate::haze_mask::unit_clear(self.haze_look.as_ref());
        pass.set_blend_constant(unit_clear);
        for (index, slot) in self.dynamic.iter().enumerate() {
            let (Some(buffer), true) = (&slot.buffer, slot.count > 0) else {
                continue;
            };
            let mesh = &self.meshes[index];
            // An empty mesh (a glTF part that is only a frame) cannot be bound. Skinned meshes
            // come after, in their own pipeline.
            if mesh.index_count == 0
                || mesh.skin.is_some()
                || mesh.foliage.is_some()
                || mesh.gear.is_some()
            {
                continue;
            }
            if mesh.material != bound_material {
                pass.set_bind_group(1, &self.materials.groups[mesh.material]);
                bound_material = mesh.material;
            }
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, buffer.slice(..));
            pass.set_vertex_buffer(
                2,
                mesh.uvs
                    .as_ref()
                    .unwrap_or(&self.materials.zero_uvs)
                    .slice(..),
            );
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            draw_hazed_first(
                &mut pass,
                DrawGroup::Units,
                mesh.index_count,
                slot,
                unit_clear,
            );
        }
        // Skinned units (WP11.7e-1): their own pipeline, still one draw call per mesh.
        let mut skinned_bound = false;
        for (index, slot) in self.dynamic.iter().enumerate() {
            let (Some(buffer), true) = (&slot.buffer, slot.count > 0) else {
                continue;
            };
            let mesh = &self.meshes[index];
            let (Some((skin, group)), Some(anim)) = (&mesh.skin, &self.dynamic_anim[index].buffer)
            else {
                continue;
            };
            if mesh.index_count == 0 || self.dynamic_anim[index].count < slot.count {
                continue;
            }
            if !skinned_bound {
                pass.set_pipeline(&self.skinned_pipeline);
                pass.set_bind_group(0, &self.bind_group);
                pass.set_bind_group(1, &self.materials.groups[bound_material]);
                skinned_bound = true;
            }
            if mesh.material != bound_material {
                pass.set_bind_group(1, &self.materials.groups[mesh.material]);
                bound_material = mesh.material;
            }
            pass.set_bind_group(2, self.animations.group(*group));
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, buffer.slice(..));
            pass.set_vertex_buffer(
                2,
                mesh.uvs
                    .as_ref()
                    .unwrap_or(&self.materials.zero_uvs)
                    .slice(..),
            );
            pass.set_vertex_buffer(3, skin.slice(..));
            pass.set_vertex_buffer(4, anim.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            draw_hazed_first(
                &mut pass,
                DrawGroup::Skinned,
                mesh.index_count,
                slot,
                unit_clear,
            );
        }
        // Running gear (WP11.11o): its own pipeline (the vertex stage moves the wheels, shoes and band by the
        // instance's phases), one draw call per mesh, the rigid state otherwise.
        let mut gear_bound = false;
        for (index, slot) in self.dynamic.iter().enumerate() {
            let (Some(buffer), true) = (&slot.buffer, slot.count > 0) else {
                continue;
            };
            let mesh = &self.meshes[index];
            let Some(gear) = &mesh.gear else {
                continue;
            };
            if mesh.index_count == 0 {
                continue;
            }
            if !gear_bound {
                pass.set_pipeline(&self.gear_pipeline);
                pass.set_bind_group(0, &self.bind_group);
                pass.set_bind_group(1, &self.materials.groups[bound_material]);
                gear_bound = true;
            }
            if mesh.material != bound_material {
                pass.set_bind_group(1, &self.materials.groups[mesh.material]);
                bound_material = mesh.material;
            }
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, buffer.slice(..));
            pass.set_vertex_buffer(
                2,
                mesh.uvs
                    .as_ref()
                    .unwrap_or(&self.materials.zero_uvs)
                    .slice(..),
            );
            pass.set_vertex_buffer(3, gear.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            draw_hazed_first(
                &mut pass,
                DrawGroup::Units,
                mesh.index_count,
                slot,
                unit_clear,
            );
        }
        // Cutout foliage (WP11.11g): its own pipeline (alpha test, both faces, wind), one draw call per
        // mesh. Depth-tested and depth-writing like the rest, so no sorting.
        let mut cutout_bound = false;
        for (index, slot) in self.dynamic.iter().enumerate() {
            let (Some(buffer), true) = (&slot.buffer, slot.count > 0) else {
                continue;
            };
            let mesh = &self.meshes[index];
            let Some(foliage) = &mesh.foliage else {
                continue;
            };
            if mesh.index_count == 0 {
                continue;
            }
            if !cutout_bound {
                pass.set_pipeline(&self.cutout_pipeline);
                pass.set_bind_group(0, &self.bind_group);
                pass.set_bind_group(1, &self.materials.groups[bound_material]);
                cutout_bound = true;
            }
            if mesh.material != bound_material {
                pass.set_bind_group(1, &self.materials.groups[mesh.material]);
                bound_material = mesh.material;
            }
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, buffer.slice(..));
            pass.set_vertex_buffer(
                2,
                mesh.uvs
                    .as_ref()
                    .unwrap_or(&self.materials.zero_uvs)
                    .slice(..),
            );
            pass.set_vertex_buffer(3, foliage.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw(DrawGroup::Cutout, 0..mesh.index_count, 0..slot.count);
        }
        // Particles and tracers (WP5.6a), last: one instanced quad each, premultiplied alpha, depth tested
        // against the scene. They are part of the world and graded with it; since WP11.11a the icons
        // come after the grade, so at strategic zoom the icon of a wreck lies over the flash of its
        // death (before, the flash was drawn over the icon).
        if self.effect_count > 0 {
            pass.set_pipeline(&self.effect_pipeline);
            pass.set_bind_group(0, &self.bind_group);
            pass.set_bind_group(1, &self.effect_bind_group);
            pass.set_vertex_buffer(0, self.effect_buffer.slice(..));
            pass.set_index_buffer(self.icon_indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw(DrawGroup::Effects, 0..6, 0..self.effect_count);
        }
        // Debug gizmo lines (WP1.18), last of all: an empty buffer binds nothing and draws nothing, so
        // every picture with every toggle off is the one from before this package, bit for bit.
        if let (Some(buffer), true) = (&self.gizmos.buffer, self.gizmos.count > 0) {
            pass.set_pipeline(&self.gizmo_pipeline);
            pass.set_bind_group(0, &self.bind_group);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.set_index_buffer(self.gizmo_indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw(DrawGroup::Gizmos, 0..2, 0..self.gizmos.count);
        }
        let mut stats = pass.finish();
        stats.sun_shadow_draw_calls = sun_stats.sun_shadow_draw_calls;
        stats.sun_shadow_instances = sun_stats.sun_shadow_instances;
        // Ambient occlusion (WP11.11i): from the scene's depth, then the composite pass over the resolved HDR
        // target, before the smoke (which it does not darken). Its own two stamps; the scene pass's time
        // (stamp 2) counts it in and takes it out again.
        mark(encoder, 4);
        if let (true, Some(ao)) = (self.ao_active, &self.ao) {
            stats.ao_passes += ao.record(encoder);
            mark(encoder, 6);
            stats.ao_passes += ao.record_composite(
                encoder,
                self.post.hdr_view(),
                self.ao_debug,
                self.haze_active,
            );
        } else if let (true, Some(haze)) = (self.haze_active, &self.haze) {
            // Past the occlusion's fade zoom (or without it): the haze alone, no occlusion pass is recorded.
            mark(encoder, 6);
            stats.haze_passes += haze.record(encoder, self.post.hdr_view());
        } else {
            mark(encoder, 6);
        }
        mark(encoder, 5);
        // Soft smoke (WP11.11f): its own pass over the resolved HDR target, reading the scene's depth, one
        // instanced call, premultiplied alpha. Inside the scene pass's time (stamp 2 comes after it).
        if let (true, Some(smoke), Some(buffer)) =
            (self.smoke_drawn(), &self.smoke, &self.smokes.buffer)
        {
            let mut pass =
                CountedPass::new(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("smoke"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: self.post.hdr_view(),
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                }));
            pass.set_pipeline(&smoke.pipeline);
            pass.set_bind_group(0, &self.bind_group);
            pass.set_bind_group(1, &smoke.book_group);
            pass.set_bind_group(2, &smoke.depth_group);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.set_index_buffer(self.icon_indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw(DrawGroup::Smoke, 0..6, 0..self.smokes.count);
            let drawn = pass.finish();
            stats.smoke_draw_calls += drawn.smoke_draw_calls;
            stats.smoke_instances += drawn.smoke_instances;
        }
        // The effect sprites and their light (WP11.11q1b): a pass of the same kind.
        if let Some(fx) = self.fx.as_ref().filter(|fx| fx.drawn()) {
            let [lights, sprites] = fx.record(encoder, self.post.hdr_view(), &self.bind_group);
            stats.fx_light_instances = lights;
            stats.sprite_instances = sprites;
            stats.fx_draw_calls = u32::from(lights > 0) + u32::from(sprites > 0);
        }
        // Bloom (WP11.11l): the glow of the effect buffer into its own target, blurred; the grade pass adds it.
        // Its two stamps are always written, together when it is not recorded; the scene pass's time takes it out.
        mark(encoder, 7);
        if let (true, Some(bloom)) = (self.bloom_active, &self.bloom) {
            let split = self.first_tracer;
            stats.bloom_passes += bloom.record(
                encoder,
                &self.bind_group,
                &self.effect_bind_group,
                self.bloom_light.scene.share > 0.0,
                &[
                    crate::bloom::EmissiveBatch {
                        buffer: &self.effect_buffer,
                        instances: 0..split,
                        source: crate::bloom::Source::Particles,
                    },
                    crate::bloom::EmissiveBatch {
                        buffer: &self.effect_buffer,
                        instances: split..self.effect_count,
                        source: crate::bloom::Source::Tracers,
                    },
                    self.fx.as_ref().map_or(
                        crate::bloom::EmissiveBatch {
                            buffer: &self.effect_buffer,
                            instances: 0..0,
                            source: crate::bloom::Source::Flames,
                        },
                        |fx| fx.emissive(),
                    ),
                ],
            );
        }
        mark(encoder, 8);
        mark(encoder, 2);
        self.post.record(encoder, color);
        mark(encoder, 3);
        // Strategic icons over the graded picture, one instanced quad each, in a pass of their own
        // without a depth buffer (they were drawn with a depth test of `Always`, which is none).
        if let (Some(buffer), true) = (&self.icons.buffer, self.icons.count > 0) {
            let mut pass =
                CountedPass::new(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("icons"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: color,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                }));
            pass.set_pipeline(&self.icon_pipeline);
            pass.set_bind_group(0, &self.bind_group);
            pass.set_bind_group(1, &self.icon_bind_group);
            pass.set_vertex_buffer(0, buffer.slice(..));
            pass.set_index_buffer(self.icon_indices.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw(DrawGroup::Icons, 0..6, 0..self.icons.count);
            let icons = pass.finish();
            stats.icon_draw_calls += icons.icon_draw_calls;
            stats.icon_instances += icons.icon_instances;
        }
        if let Some(t) = &self.terrain {
            // Which chunks were culled is the planner's business, not a draw call's.
            let chunks = t.planner.selection().stats;
            stats.terrain_chunks_total = chunks.chunks_total;
            stats.terrain_chunks_visible = chunks.chunks_visible;
            stats.terrain_chunks_per_level = chunks.per_level;
        }
        self.last_stats.set(stats);
    }

    /// The sun shadow pass (WP11.11c): the static meshes and the units the scene pass draws, once
    /// more, depth only, from the sun into the shadow map. Nothing while the sun shadow is off.
    fn draw_sun_shadow(&self, encoder: &mut wgpu::CommandEncoder) -> DrawStats {
        let Some(sun) = &self.sun_gpu else {
            return DrawStats::default();
        };
        let mut pass = CountedPass::new(encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sun shadow"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &sun.view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        }));
        pass.set_pipeline(&sun.rigid);
        pass.set_bind_group(0, &sun.light_bind_group);
        let zero_uvs = &self.materials.zero_uvs;
        fn uv_slice<'a>(mesh: &'a GpuMesh, zero: &'a wgpu::Buffer) -> wgpu::BufferSlice<'a> {
            mesh.uvs.as_ref().unwrap_or(zero).slice(..)
        }
        if !self.draws.is_empty() {
            pass.set_vertex_buffer(1, self.instances.slice(..));
            for (mesh, range) in &self.draws {
                let mesh = &self.meshes[*mesh];
                if mesh.index_count == 0 {
                    continue;
                }
                pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                pass.set_vertex_buffer(2, uv_slice(mesh, zero_uvs));
                pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw(DrawGroup::SunShadow, 0..mesh.index_count, range.clone());
            }
        }
        for (index, slot) in self.dynamic.iter().enumerate() {
            let (Some(buffer), true) = (&slot.buffer, slot.count > 0) else {
                continue;
            };
            let rigid = |m: &&GpuMesh| {
                let other = m.skin.is_some() || m.foliage.is_some() || m.gear.is_some();
                m.index_count > 0 && !other
            };
            let Some(mesh) = Some(&self.meshes[index]).filter(rigid) else {
                continue;
            };
            // A coarser level of the same model where the model says so (WP11.20d-2).
            let caster = self.cutout_casters.get(index);
            let caster = caster.and_then(|m| self.meshes.get(m.index()));
            let mesh = caster.filter(rigid).unwrap_or(mesh);
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, buffer.slice(..));
            pass.set_vertex_buffer(2, uv_slice(mesh, zero_uvs));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw(DrawGroup::SunShadow, 0..mesh.index_count, 0..slot.count);
        }
        let mut skinned_bound = false;
        for (index, slot) in self.dynamic.iter().enumerate() {
            let (Some(buffer), true) = (&slot.buffer, slot.count > 0) else {
                continue;
            };
            let mesh = &self.meshes[index];
            let (Some((skin, group)), Some(anim)) = (&mesh.skin, &self.dynamic_anim[index].buffer)
            else {
                continue;
            };
            if mesh.index_count == 0 || self.dynamic_anim[index].count < slot.count {
                continue;
            }
            if !skinned_bound {
                pass.set_pipeline(&sun.skinned);
                pass.set_bind_group(0, &sun.light_bind_group);
                skinned_bound = true;
            }
            pass.set_bind_group(2, self.animations.group(*group));
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, buffer.slice(..));
            pass.set_vertex_buffer(2, uv_slice(mesh, zero_uvs));
            pass.set_vertex_buffer(3, skin.slice(..));
            pass.set_vertex_buffer(4, anim.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw(DrawGroup::SunShadow, 0..mesh.index_count, 0..slot.count);
        }
        // Running gear (WP11.11o): the same vertex stage as the scene's, so the shadow of a turning wheel is
        // the wheel's.
        let mut gear_bound = false;
        for (index, slot) in self.dynamic.iter().enumerate() {
            let (Some(buffer), true) = (&slot.buffer, slot.count > 0) else {
                continue;
            };
            let mesh = &self.meshes[index];
            let Some(gear) = &mesh.gear else {
                continue;
            };
            if mesh.index_count == 0 {
                continue;
            }
            if !gear_bound {
                pass.set_pipeline(&sun.gear);
                pass.set_bind_group(0, &sun.light_bind_group);
                gear_bound = true;
            }
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, buffer.slice(..));
            pass.set_vertex_buffer(2, uv_slice(mesh, zero_uvs));
            pass.set_vertex_buffer(3, gear.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw(DrawGroup::SunShadow, 0..mesh.index_count, 0..slot.count);
        }
        // Cutout foliage casts the shadow of its leaves: the same alpha test, the same sway, from a coarser level
        // of the same model where the look says so.
        let mut cutout_bound = false;
        for (index, slot) in self.dynamic.iter().enumerate() {
            let (Some(buffer), true) = (&slot.buffer, slot.count > 0) else {
                continue;
            };
            if self.meshes[index].foliage.is_none() {
                continue;
            }
            // The instances of the drawn level, the leaves of a coarser one (WP11.20w-1).
            let caster = self
                .cutout_casters
                .get(index)
                .and_then(|m| self.meshes.get(m.index()))
                .filter(|m| m.foliage.is_some());
            let mesh = caster.unwrap_or(&self.meshes[index]);
            let Some(foliage) = &mesh.foliage else {
                continue;
            };
            if mesh.index_count == 0 {
                continue;
            }
            if !cutout_bound {
                pass.set_pipeline(&sun.cutout);
                pass.set_bind_group(0, &sun.light_bind_group);
                cutout_bound = true;
            }
            pass.set_bind_group(1, &self.materials.groups[mesh.material]);
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, buffer.slice(..));
            pass.set_vertex_buffer(2, uv_slice(mesh, zero_uvs));
            pass.set_vertex_buffer(3, foliage.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw(DrawGroup::SunShadow, 0..mesh.index_count, 0..slot.count);
        }
        pass.finish()
    }

    /// The egui overlay pass, last: scene, then the `render_with` hook
    /// (`sf_ui`), then this, so the debug panels stay on top of the HUD.
    fn paint_overlay(&self, encoder: &mut wgpu::CommandEncoder, color: &wgpu::TextureView) {
        if let Some(overlay) = self.overlay.as_ref().filter(|o| o.has_jobs()) {
            overlay.paint(encoder, color, self.size);
        }
    }
}

/// Which counter a draw call belongs to.
#[derive(Clone, Copy)]
enum DrawGroup {
    Terrain,
    Scene,
    Units,
    Icons,
    CellOverlay,
    Effects,
    Shadows,
    /// Units drawn by the skinned pipeline: counted as units too.
    Skinned,
    /// Casters of the sun shadow pass (WP11.11c).
    SunShadow,
    /// Ground decals (WP11.11e).
    Decals,
    /// Soft smoke (WP11.11f).
    Smoke,
    /// Cutout foliage (WP11.11g): counted as units too.
    Cutout,
    /// The clear islands of the haze (WP11.11k-2).
    HazeIslands,
    /// Debug gizmo lines (WP1.18).
    Gizmos,
    /// Grass tufts (WP11.11j2).
    Tufts,
    /// Moving water (WP11.19a).
    Water,
}

/// A render pass whose only way to draw is [`CountedPass::draw`], which
/// issues the `draw_indexed` and counts it in one place: a draw cannot be
/// added, removed or skipped without the counters following. The inner pass
/// is private and only the state-setting calls are forwarded.
struct CountedPass<'a> {
    pass: wgpu::RenderPass<'a>,
    stats: DrawStats,
}

impl<'a> CountedPass<'a> {
    fn new(pass: wgpu::RenderPass<'a>) -> Self {
        Self {
            pass,
            stats: DrawStats::default(),
        }
    }

    fn set_pipeline(&mut self, pipeline: &wgpu::RenderPipeline) {
        self.pass.set_pipeline(pipeline);
    }

    /// The blend constant, the same in every channel.
    fn set_blend_constant(&mut self, value: f64) {
        self.pass.set_blend_constant(wgpu::Color {
            r: value,
            g: value,
            b: value,
            a: value,
        });
    }

    fn set_bind_group(&mut self, index: u32, group: &wgpu::BindGroup) {
        self.pass.set_bind_group(index, group, &[]);
    }

    fn set_vertex_buffer(&mut self, slot: u32, buffer: wgpu::BufferSlice<'_>) {
        self.pass.set_vertex_buffer(slot, buffer);
    }

    fn set_index_buffer(&mut self, buffer: wgpu::BufferSlice<'_>, format: wgpu::IndexFormat) {
        self.pass.set_index_buffer(buffer, format);
    }

    fn draw(&mut self, group: DrawGroup, indices: Range<u32>, instances: Range<u32>) {
        let n = instances.end - instances.start;
        let triangles = (indices.end - indices.start) / 3 * n;
        self.pass.draw_indexed(indices, 0, instances);
        let s = &mut self.stats;
        match group {
            DrawGroup::Terrain => {
                s.terrain_draw_calls += 1;
                s.terrain_triangles += triangles;
            }
            DrawGroup::Scene => {
                s.scene_draw_calls += 1;
                s.scene_instances += n;
            }
            DrawGroup::Units => {
                s.dynamic_draw_calls += 1;
                s.dynamic_instances += n;
                s.dynamic_triangles += triangles;
            }
            DrawGroup::SunShadow => {
                s.sun_shadow_draw_calls += 1;
                s.sun_shadow_instances += n;
            }
            DrawGroup::Skinned => {
                s.dynamic_draw_calls += 1;
                s.dynamic_instances += n;
                s.dynamic_triangles += triangles;
                s.skinned_draw_calls += 1;
                s.skinned_instances += n;
            }
            DrawGroup::Cutout => {
                s.dynamic_draw_calls += 1;
                s.dynamic_instances += n;
                s.dynamic_triangles += triangles;
                s.cutout_draw_calls += 1;
                s.cutout_instances += n;
            }
            DrawGroup::Icons => {
                s.icon_draw_calls += 1;
                s.icon_instances += n;
            }
            DrawGroup::CellOverlay => s.cell_overlay_draw_calls += 1,
            DrawGroup::Water => s.water_draw_calls += 1,
            DrawGroup::Effects => {
                s.effect_draw_calls += 1;
                s.effect_instances += n;
            }
            DrawGroup::Shadows => {
                s.shadow_draw_calls += 1;
                s.shadow_instances += n;
            }
            DrawGroup::Decals => {
                s.decal_draw_calls += 1;
                s.decal_instances += n;
            }
            DrawGroup::Smoke => {
                s.smoke_draw_calls += 1;
                s.smoke_instances += n;
            }
            DrawGroup::HazeIslands => {
                s.haze_island_draw_calls += 1;
                s.haze_island_instances += n;
            }
            DrawGroup::Gizmos => {
                s.gizmo_draw_calls += 1;
                s.gizmo_instances += n;
            }
            DrawGroup::Tufts => {
                s.tuft_draw_calls += 1;
                s.tuft_instances += n;
            }
        }
    }

    fn finish(self) -> DrawStats {
        self.stats
    }
}

/// A texture copy waiting to be mapped (see [`queue_readback`]).
struct Readback {
    buffer: wgpu::Buffer,
    padded_row: u32,
}

/// Record a copy of `texture` (4 bytes per pixel) into a buffer that can be
/// mapped; call [`finish_readback`] after the encoder was submitted.
fn queue_readback(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    texture: &wgpu::Texture,
    (width, height): (u32, u32),
) -> Readback {
    let unpadded = width * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_row = unpadded.div_ceil(align) * align;
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("readback"),
        size: u64::from(padded_row) * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    Readback { buffer, padded_row }
}

/// Wait for a submitted [`Readback`] and return its pixels as RGBA
/// (`bgra`: the texture stores blue first, as a window surface often does).
fn finish_readback(
    device: &wgpu::Device,
    readback: Readback,
    (width, height): (u32, u32),
    bgra: bool,
) -> Result<Rgba8, RenderError> {
    let (tx, rx) = std::sync::mpsc::channel();
    readback
        .buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
    device
        .poll(wgpu::PollType::wait_indefinitely())
        .map_err(|e| RenderError::Readback(e.to_string()))?;
    rx.recv()
        .map_err(|e| RenderError::Readback(e.to_string()))?
        .map_err(|e| RenderError::Readback(e.to_string()))?;
    let mapped = readback
        .buffer
        .slice(..)
        .get_mapped_range()
        .map_err(|e| RenderError::Readback(e.to_string()))?;
    let unpadded = width as usize * 4;
    let mut pixels = Vec::with_capacity(unpadded * height as usize);
    for row in mapped.chunks_exact(readback.padded_row as usize) {
        pixels.extend_from_slice(&row[..unpadded]);
    }
    drop(mapped);
    readback.buffer.unmap();
    if bgra {
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2);
        }
    }
    Ok(Rgba8::new(width, height, pixels))
}

fn aspect((w, h): (u32, u32)) -> f32 {
    w as f32 / h.max(1) as f32
}

fn offscreen_texture(device: &wgpu::Device, width: u32, height: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("offscreen color"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    })
}

fn depth_texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    samples: u32,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            // The soft smoke (WP11.11f) reads the depth after the scene pass.
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// The multisampled colour target of the scene pass (`None` at one sample: the pass then draws into
/// the HDR target itself).
fn msaa_color_texture(
    device: &wgpu::Device,
    width: u32,
    height: u32,
    samples: u32,
) -> Option<wgpu::TextureView> {
    (samples > 1).then(|| {
        device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("scene msaa colour"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format: HDR_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            })
            .create_view(&wgpu::TextureViewDescriptor::default())
    })
}

/// Uploads items `next..len` in order until `spent` reaches `budget`, at least one while there is one; gives the next to do.
fn upload_batch(
    next: usize,
    len: usize,
    budget: std::time::Duration,
    spent: impl Fn() -> std::time::Duration,
    mut upload: impl FnMut(usize),
) -> usize {
    let mut next = next;
    while next < len {
        upload(next);
        next += 1;
        if spent() >= budget {
            break;
        }
    }
    next
}

/// Upload a mesh: its vertices and indices, its UVs (or room in the shared
/// zero buffer when it has none) and its texture through the cache.
fn upload_mesh(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    materials: &mut crate::material_gpu::Materials,
    data: &MeshData,
) -> GpuMesh {
    // The loader keeps one UV per vertex for every textured mesh; anything else would draw the
    // texel at (0, 0) everywhere, so it is a bug, not a fallback.
    assert!(
        data.texture.is_none() || data.uvs.len() == data.vertices.len(),
        "a textured mesh with {} UVs for {} vertices",
        data.uvs.len(),
        data.vertices.len()
    );
    let uvs = if data.uvs.len() == data.vertices.len() && !data.uvs.is_empty() {
        Some(
            device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("mesh uvs"),
                contents: bytemuck::cast_slice(&data.uvs),
                usage: wgpu::BufferUsages::VERTEX,
            }),
        )
    } else {
        materials.reserve_zero_uvs(device, data.vertices.len());
        None
    };
    let material =
        materials.material_for(device, queue, data.texture.as_ref(), data.detail.as_ref());
    // Cutout foliage (WP11.11g): one `[weight, cutoff]` per vertex, or none.
    let foliage = data.is_cutout().then(|| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh foliage"),
            contents: bytemuck::cast_slice(&data.foliage),
            usage: wgpu::BufferUsages::VERTEX,
        })
    });
    // Running gear (WP11.11o): six floats a vertex, or none.
    let gear = data.has_gear().then(|| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh gear"),
            contents: bytemuck::cast_slice(&data.gear),
            usage: wgpu::BufferUsages::VERTEX,
        })
    });
    GpuMesh {
        uvs,
        material,
        skin: None,
        foliage,
        gear,
        vertices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh vertices"),
            contents: bytemuck::cast_slice(&data.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        }),
        indices: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("mesh indices"),
            contents: bytemuck::cast_slice(&data.indices),
            usage: wgpu::BufferUsages::INDEX,
        }),
        index_count: data.indices.len() as u32,
    }
}

/// One instance buffer for the whole scene, grouped by mesh kind.
fn upload_scene(
    device: &wgpu::Device,
    objects: &[SceneObject],
) -> (wgpu::Buffer, Vec<(usize, Range<u32>)>) {
    let mut instances: Vec<Instance> = Vec::new();
    let mut draws = Vec::new();
    for kind in MeshKind::ALL {
        let start = instances.len() as u32;
        instances.extend(
            objects
                .iter()
                .filter(|o| o.mesh == kind)
                .map(SceneObject::instance),
        );
        let end = instances.len() as u32;
        if end > start {
            draws.push((kind.index(), start..end));
        }
    }
    let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("instances"),
        contents: bytemuck::cast_slice(&instances),
        usage: wgpu::BufferUsages::VERTEX,
    });
    (buffer, draws)
}

/// Make sure the buffer of `slot` holds at least `bytes` (see
/// [`Renderer::reserve_units`]); the count is left alone.
fn reserve_instances(
    gpu: &Gpu,
    allocs: &mut AllocStats,
    slot: &mut DynamicInstances,
    label: &'static str,
    bytes: u64,
) {
    if bytes == 0 || (slot.buffer.is_some() && slot.capacity >= bytes) {
        return;
    }
    let capacity = bytes.next_multiple_of(4096);
    slot.buffer = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: capacity,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    }));
    slot.capacity = capacity;
    allocs.instance_buffers += 1;
    allocs.instance_bytes += capacity;
}

/// Write `items` into a growing per-frame instance buffer and set its count.
/// One model slot's draw (WP11.11t): its first `slot.hazed` instances with the blend constant
/// [`crate::haze_mask::STATIC_CLEAR`] (hazed like the ground), the rest with `unit_clear`, which is the constant
/// in force before and after. A slot with only one kind is one draw call, as before.
fn draw_hazed_first(
    pass: &mut CountedPass<'_>,
    group: DrawGroup,
    index_count: u32,
    slot: &DynamicInstances,
    unit_clear: f64,
) {
    let hazed = slot.hazed.min(slot.count);
    if hazed > 0 {
        pass.set_blend_constant(crate::haze_mask::STATIC_CLEAR);
        pass.draw(group, 0..index_count, 0..hazed);
        pass.set_blend_constant(unit_clear);
    }
    if hazed < slot.count {
        pass.draw(group, 0..index_count, hazed..slot.count);
    }
}

fn fill_instances<T: bytemuck::Pod>(
    gpu: &Gpu,
    allocs: &mut AllocStats,
    slot: &mut DynamicInstances,
    label: &'static str,
    items: &[T],
) {
    slot.count = items.len() as u32;
    if items.is_empty() {
        return;
    }
    let bytes: &[u8] = bytemuck::cast_slice(items);
    let needed = bytes.len() as u64;
    if slot.buffer.is_none() || slot.capacity < needed {
        // Grow with headroom so a crowd changing size does not reallocate every frame.
        let capacity = (needed + needed / 4).next_multiple_of(4096);
        slot.buffer = Some(gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: capacity,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        }));
        slot.capacity = capacity;
        allocs.instance_buffers += 1;
        allocs.instance_bytes += capacity;
    }
    if let Some(buffer) = &slot.buffer {
        gpu.queue.write_buffer(buffer, 0, bytes);
    }
}

/// Mesh vertex: position, normal, material colour with the team weight
/// (location 7, after the instance attributes).
const VERTEX_ATTRS: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 7 => Float32x4];
/// An icon instance: world anchor, shape and flags, color with the model weight.
const ICON_ATTRS: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x3, 1 => Uint32, 2 => Float32x4];
const INSTANCE_ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
    2 => Float32x4, 3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4
];
/// The model instances: one step per instance, so every vertex of an instance
/// reads the same matrix and color, and with it the same model weight
/// (`color.a`, location 6; 1 in play, below 1 only for the debug display).
const INSTANCE_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: std::mem::size_of::<Instance>() as u64,
    step_mode: wgpu::VertexStepMode::Instance,
    attributes: &INSTANCE_ATTRS,
};

/// Texture coordinates (WP11.7b): a vertex buffer of their own (slot 2,
/// location 8), so [`Vertex`] stays 40 bytes for every other user of it.
const UV_ATTRS: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![8 => Float32x2];
const UV_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: 8,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &UV_ATTRS,
};

/// The globals bind group: the uniform, the sun shadow map (or the 1 x 1 stand-in) and its sampler.
fn globals_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    globals: &wgpu::Buffer,
    shadow_map: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("globals bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: globals.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(shadow_map),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// The height of the lowest vertex of `map`, metres. No triangle of any level of detail lies under it.
pub(crate) fn lowest_ground(map: &sf_data::map::Map) -> f32 {
    let raw = map.heights().iter().min().copied().unwrap_or(0);
    f32::from(raw) / 65535.0 * map.height_scale()
}

/// The lowest and highest ground of a map in metres (every second vertex), for fitting the sun's
/// shadow map (WP11.11c).
pub(crate) fn ground_range(map: &sf_data::map::Map) -> (f32, f32) {
    let (mut lo, mut hi) = (f64::MAX, f64::MIN);
    for z in (0..=map.height()).step_by(2) {
        for x in (0..=map.width()).step_by(2) {
            let h = crate::terrain::surface_height(map, f64::from(x), f64::from(z));
            lo = lo.min(h);
            hi = hi.max(h);
        }
    }
    if lo > hi {
        (0.0, 0.0)
    } else {
        (lo as f32, hi as f32)
    }
}

/// The vertex buffers of the scene shader: mesh, instance, uv, and for a skinned mesh the skin and
/// the per-instance animation.
fn scene_vertex_buffers(skinned: bool) -> Vec<Option<wgpu::VertexBufferLayout<'static>>> {
    let mut out = vec![
        Some(wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Vertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &VERTEX_ATTRS,
        }),
        Some(INSTANCE_LAYOUT),
        Some(UV_LAYOUT),
    ];
    if skinned {
        out.push(Some(crate::skin_gpu::SKIN_LAYOUT));
        out.push(Some(crate::skin_gpu::ANIM_LAYOUT));
    }
    out
}

/// The per-vertex sway weight and alpha cutoff of cutout foliage (WP11.11g): a vertex buffer of its own
/// (slot 3, location 13), so [`Vertex`] stays 40 bytes for every other user of it.
const FOLIAGE_ATTRS: [wgpu::VertexAttribute; 1] = wgpu::vertex_attr_array![13 => Float32x2];
const FOLIAGE_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: 8,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &FOLIAGE_ATTRS,
};

/// The per-vertex running gear (WP11.11o): `(ax, ay, rate, wrap_m)` and `(kind, channel)`, a vertex buffer
/// of its own (slot 3, locations 13 and 14), so [`Vertex`] stays 40 bytes for every other user of it.
const GEAR_ATTRS: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![13 => Float32x4, 14 => Float32x2];
const GEAR_LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
    array_stride: 24,
    step_mode: wgpu::VertexStepMode::Vertex,
    attributes: &GEAR_ATTRS,
};

/// The vertex buffers of the gear entry points: mesh, instance, uv, gear.
fn gear_vertex_buffers() -> Vec<Option<wgpu::VertexBufferLayout<'static>>> {
    let mut out = scene_vertex_buffers(false);
    out.push(Some(GEAR_LAYOUT));
    out
}

/// The vertex buffers of the cutout entry points: mesh, instance, uv, foliage.
fn cutout_vertex_buffers() -> Vec<Option<wgpu::VertexBufferLayout<'static>>> {
    let mut out = scene_vertex_buffers(false);
    out.push(Some(FOLIAGE_LAYOUT));
    out
}

/// The cutout foliage pipeline (WP11.11g): `vs_cutout` and `fs_cutout` of the scene shader, both faces
/// drawn. With more than one sample and `alpha_to_coverage` the fragment is `fs_cutout_a2c` and the
/// hardware turns its alpha into sample coverage; otherwise the fragment discards. The cures of
/// `look.cost` that live in the shader are its override constants. Errors come back like
/// [`build_pipeline`]'s.
fn build_cutout_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    wgsl: &str,
    format: wgpu::TextureFormat,
    samples: u32,
    look: &sf_data::foliage_look::FoliageLook,
) -> Result<wgpu::RenderPipeline, String> {
    let buffers = cutout_vertex_buffers();
    let coverage = look.cutout.alpha_to_coverage && samples > 1;
    let constants = [("LEAF_SHADOW_TAPS", f64::from(look.cost.shadow_taps))];
    let _lap = crate::gpu::Lap::new("cutout pipeline");
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("scene.wgsl (cutout)"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("cutout pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_cutout"),
            compilation_options: Default::default(),
            buffers: &buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            // A leaf card is seen from both sides.
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            alpha_to_coverage_enabled: coverage,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some(if coverage {
                "fs_cutout_a2c"
            } else {
                "fs_cutout"
            }),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            },
            targets: &[
                Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                crate::haze_mask::cutout_target(),
            ],
        }),
        multiview_mask: None,
        cache: None,
    });
    match pollster::block_on(scope.pop()) {
        Some(e) => Err(e.to_string()),
        None => Ok(pipeline),
    }
}

/// The running gear pipeline (WP11.11o): `vs_gear` with the rigid pipeline's fragment stage and state.
/// Errors come back like [`build_pipeline`]'s.
fn build_gear_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    wgsl: &str,
    format: wgpu::TextureFormat,
    samples: u32,
) -> Result<wgpu::RenderPipeline, String> {
    build_pipeline_of(device, layout, wgsl, format, PipelineKind::Gear, samples)
}

/// Which vertex stage and buffers a scene pipeline has.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PipelineKind {
    Rigid,
    Skinned,
    Gear,
}

/// Clears `view` (of `format`) to `srgb`.
fn record_fill(
    encoder: &mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    format: wgpu::TextureFormat,
    srgb: [u8; 3],
) {
    let [r, g, b] = srgb.map(|c| {
        if format.is_srgb() {
            f64::from(crate::style::srgb_to_linear(c))
        } else {
            f64::from(c) / 255.0
        }
    });
    let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("fill pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a: 1.0 }),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
}

/// One frame of `srgb` in the window. A surface that gives no texture is left as it is: the first real frame follows.
fn show_fill(gpu: &Gpu, surface: &wgpu::Surface<'_>, format: wgpu::TextureFormat, srgb: [u8; 3]) {
    use wgpu::CurrentSurfaceTexture as C;
    let (C::Success(frame) | C::Suboptimal(frame)) = surface.get_current_texture() else {
        return;
    };
    let view = frame
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = gpu
        .device
        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("first fill"),
        });
    record_fill(&mut encoder, &view, format, srgb);
    gpu.queue.submit([encoder.finish()]);
    gpu.queue.present(frame);
}

/// Compile `wgsl` and build the scene pipeline. Validation errors (WGSL
/// syntax, types, binding mismatches) come back as `Err` instead of
/// aborting, so a hot-reload typo cannot crash the game.
fn build_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    wgsl: &str,
    format: wgpu::TextureFormat,
    skinned: bool,
    samples: u32,
) -> Result<wgpu::RenderPipeline, String> {
    let kind = if skinned {
        PipelineKind::Skinned
    } else {
        PipelineKind::Rigid
    };
    build_pipeline_of(device, layout, wgsl, format, kind, samples)
}

fn build_pipeline_of(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    wgsl: &str,
    format: wgpu::TextureFormat,
    kind: PipelineKind,
    samples: u32,
) -> Result<wgpu::RenderPipeline, String> {
    let gear = gear_vertex_buffers();
    let mesh_layout = wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<Vertex>() as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &VERTEX_ATTRS,
    };
    let rigid = [
        Some(mesh_layout.clone()),
        Some(INSTANCE_LAYOUT),
        Some(UV_LAYOUT),
    ];
    let with_skin = [
        Some(mesh_layout),
        Some(INSTANCE_LAYOUT),
        Some(UV_LAYOUT),
        Some(crate::skin_gpu::SKIN_LAYOUT),
        Some(crate::skin_gpu::ANIM_LAYOUT),
    ];
    let label = match kind {
        PipelineKind::Skinned => "skinned pipeline",
        PipelineKind::Gear => "gear pipeline",
        PipelineKind::Rigid => "scene pipeline",
    };
    let _lap = crate::gpu::Lap::new(label);
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("scene.wgsl"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some(match kind {
                PipelineKind::Skinned => "vs_skinned",
                PipelineKind::Gear => "vs_gear",
                PipelineKind::Rigid => "vs_main",
            }),
            compilation_options: Default::default(),
            buffers: match kind {
                PipelineKind::Skinned => &with_skin[..],
                PipelineKind::Gear => &gear[..],
                PipelineKind::Rigid => &rigid[..],
            },
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[
                Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                crate::haze_mask::unit_target(),
            ],
        }),
        multiview_mask: None,
        cache: None,
    });
    match pollster::block_on(scope.pop()) {
        Some(e) => Err(e.to_string()),
        None => Ok(pipeline),
    }
}

/// The icon bind group for `atlas`: the parameter uniform, the atlas as a
/// texture array (two 8-bit distance fields per texel, see
/// [`crate::icon_atlas`]) and a linear, clamping sampler. The texture is
/// created and filled here, once per atlas.
fn icon_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    params: &wgpu::Buffer,
    atlas: &IconAtlas,
) -> wgpu::BindGroup {
    let layers = atlas.len() as u32;
    let side = ICON_SIDE as u32;
    let extent = wgpu::Extent3d {
        width: side,
        height: side,
        depth_or_array_layers: layers,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("icon atlas"),
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut texels = Vec::with_capacity(atlas.len() * crate::icon_atlas::LAYER_BYTES);
    for layer in 0..atlas.len() {
        texels.extend_from_slice(
            atlas
                .layer(crate::icons::IconId(layer as u16))
                .expect("the atlas has this layer"),
        );
    }
    queue.write_texture(
        texture.as_image_copy(),
        &texels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(side * 2),
            rows_per_image: Some(side),
        },
        extent,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        dimension: Some(wgpu::TextureViewDimension::D2Array),
        ..Default::default()
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("icon atlas sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("icon bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    })
}

/// The strategic icon pipeline: instance data only (the quad's corners come
/// from the vertex index), alpha blending for the antialiased edge, no depth
/// test and no depth write, no culling. Drawn after the grade, on the frame itself (WP11.11a), in a
/// pass without a depth buffer: a depth test of `Always` and no write is the same as none.
fn build_icon_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    wgsl: &str,
    format: wgpu::TextureFormat,
) -> Result<wgpu::RenderPipeline, String> {
    let _lap = crate::gpu::Lap::new("icon pipeline");
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("icon.wgsl"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("icon pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<IconInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &ICON_ATTRS,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    });
    match pollster::block_on(scope.pop()) {
        Some(e) => Err(e.to_string()),
        None => Ok(pipeline),
    }
}

/// An effect instance: world position with the side in pixels, premultiplied colour.
pub(crate) const EFFECT_ATTRS: [wgpu::VertexAttribute; 2] =
    wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4];

/// The particle pipeline: instance data only (the quad's corners come from the vertex index), premultiplied
/// alpha blending (`One, OneMinusSrcAlpha`, so light with blend alpha 0 is additive), depth tested against
/// the scene but not written, no culling.
fn build_effect_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    wgsl: &str,
    format: wgpu::TextureFormat,
    samples: u32,
) -> Result<wgpu::RenderPipeline, String> {
    build_effect_pipeline_from(device, layout, wgsl, format, samples, "vs_main")
}

/// The pipeline of the ground dust (WP11.11p): the effect pipeline with `vs_ground`, discs lying flat on the
/// ground in metres; the same targets, blending and depth test.
fn build_ground_effect_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    wgsl: &str,
    format: wgpu::TextureFormat,
    samples: u32,
) -> Result<wgpu::RenderPipeline, String> {
    build_effect_pipeline_from(device, layout, wgsl, format, samples, "vs_ground")
}

fn build_effect_pipeline_from(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    wgsl: &str,
    format: wgpu::TextureFormat,
    samples: u32,
    vertex_entry: &str,
) -> Result<wgpu::RenderPipeline, String> {
    let _lap = crate::gpu::Lap::new(&format!("effect pipeline ({vertex_entry})"));
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("effect.wgsl"),
        // The shader also has the bloom's entry points, which read the scene's depth (the token's type).
        source: wgpu::ShaderSource::Wgsl(crate::ao::shader_source(wgsl, samples > 1).into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("effect pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some(vertex_entry),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<EffectInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &EFFECT_ATTRS,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
            targets: &[
                Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                crate::haze_mask::untouched_target(),
            ],
        }),
        multiview_mask: None,
        cache: None,
    });
    match pollster::block_on(scope.pop()) {
        Some(e) => Err(e.to_string()),
        None => Ok(pipeline),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The effect buffer holds what the data file allows, and the file's limits fit it.
    #[test]
    fn the_effect_buffer_is_as_big_as_the_data_allows() {
        assert_eq!(EFFECT_CAPACITY, sf_data::effects::MAX_INSTANCES);
        let l = sf_data::effects::Effects::embedded().limits;
        assert!(l.max_particles + l.max_tracer_dots <= EFFECT_CAPACITY);
        // The shader's instance attributes are the struct's layout.
        assert_eq!(EFFECT_ATTRS[0].offset, 0);
        assert_eq!(EFFECT_ATTRS[1].offset, 16);
        assert_eq!(std::mem::size_of::<EffectInstance>(), 32);
    }

    /// The model weight (debug dither) is the alpha of the instance color: it
    /// must step per instance (every vertex of an instance carries the same
    /// weight) and reach the fragment shader flat, as in icon.wgsl, so the
    /// two dither tests see the identical number.
    #[test]
    fn the_model_weight_is_per_instance_and_flat() {
        assert_eq!(INSTANCE_LAYOUT.step_mode, wgpu::VertexStepMode::Instance);
        let color = INSTANCE_LAYOUT
            .attributes
            .iter()
            .find(|a| a.shader_location == 6)
            .expect("the color attribute");
        assert_eq!(color.offset, std::mem::offset_of!(Instance, color) as u64);
        assert_eq!(color.format, wgpu::VertexFormat::Float32x4);
        let flat = |src: &str| {
            src.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .contains("@interpolate(flat) weight: f32")
        };
        let scene = include_str!("../../../assets/shaders/scene.wgsl");
        assert!(scene.contains("out.weight = in.color.a;"));
        assert!(scene.contains("@location(6) color: vec4<f32>"));
        assert!(flat(scene), "scene.wgsl weight is flat");
        assert!(flat(include_str!("../../../assets/shaders/icon.wgsl")));
    }

    /// Every `draw_indexed` goes through `CountedPass::draw`, which counts it
    /// next to the call. If someone records a draw anywhere else (or splits
    /// the counting from the call again) this fails.
    #[test]
    fn there_is_exactly_one_draw_indexed_call_site() {
        let source = include_str!("renderer.rs");
        let production = source.split("#[cfg(test)]").next().unwrap();
        let needle = concat!(".draw", "_indexed(");
        assert_eq!(production.matches(needle).count(), 1);
        let helper = production.split("fn draw(&mut self, group").nth(1).unwrap();
        let body = helper.split("fn finish").next().unwrap();
        assert!(
            body.contains(needle),
            "the call site is the counting helper"
        );
        assert!(
            body.contains("draw_calls += 1"),
            "and it counts right there"
        );
    }
}

#[cfg(test)]
mod acquire_outcome_tests {
    use super::*;
    use wgpu::CurrentSurfaceTexture as C;

    #[test]
    fn every_way_the_swap_chain_can_refuse_has_its_own_outcome() {
        assert_eq!(AcquireOutcome::of(&C::Timeout), AcquireOutcome::Timeout);
        assert_eq!(AcquireOutcome::of(&C::Occluded), AcquireOutcome::Occluded);
        assert_eq!(AcquireOutcome::of(&C::Outdated), AcquireOutcome::Outdated);
        assert_eq!(AcquireOutcome::of(&C::Lost), AcquireOutcome::Lost);
        assert_eq!(AcquireOutcome::of(&C::Validation), AcquireOutcome::Other);
        for o in [
            AcquireOutcome::Suboptimal,
            AcquireOutcome::Timeout,
            AcquireOutcome::Occluded,
            AcquireOutcome::Outdated,
            AcquireOutcome::Lost,
            AcquireOutcome::Other,
        ] {
            assert!(o.is_trouble(), "{o:?}");
        }
        assert!(!AcquireOutcome::Success.is_trouble());
        assert_eq!(AcquireOutcome::Timeout.name(), "timeout");
    }
}

#[cfg(test)]
mod upload_budget_tests {
    use std::cell::Cell;
    use std::time::Duration;

    use super::upload_batch;

    #[test]
    fn a_frame_uploads_until_its_budget_is_spent_and_never_nothing() {
        let ms = Duration::from_millis;
        // Every item takes 5 ms.
        let run = |next, budget| {
            let spent = Cell::new(Duration::ZERO);
            let mut done = Vec::new();
            let to = upload_batch(
                next,
                7,
                ms(budget),
                || spent.get(),
                |i| {
                    spent.set(spent.get() + ms(5));
                    done.push(i);
                },
            );
            (to, done)
        };
        assert_eq!(run(0, 12), (3, vec![0, 1, 2]));
        assert_eq!(run(3, 10), (5, vec![3, 4]));
        assert_eq!(run(5, 100), (7, vec![5, 6]));
        assert_eq!(run(0, 0), (1, vec![0]), "one at least");
        assert_eq!(run(7, 12), (7, Vec::new()));
    }
}
