//! wgpu rendering: terrain, models, camera, zoom, effects and LOD.
//!
//! WP1.4 basics: device/surface setup ([`gpu`]), a forward renderer with depth
//! buffer and one directional light + ambient ([`renderer`]), placeholder
//! meshes and scene ([`mesh`], [`scene`]), shader hot-reload in debug builds
//! and offscreen rendering to PNG for screenshot tests ([`image`]).
//!
//! WP1.5 adds the game camera ([`camera`]): log zoom toward the cursor, pitch
//! that follows the zoom, damped panning, plus a 256x256 m world scene.
//!
//! WP1.7 adds the terrain ([`terrain`]): 32x32-cell chunk meshes from an
//! `sf_data` map and a procedural material texture array.
//!
//! WP2.2 draws the terrain from the gameplay terrain types ([`terrain_look`]): one
//! procedural look per type (data in `assets/config/terrain_look.ron`), soft
//! borders between neighbouring cells in the shader, level flat water.
//!
//! WP1.6 adds instancing ([`instancing`], [`frustum`], [`style`]): interpolated
//! unit instances from two sim ticks, per-tile frustum culling, one instance
//! buffer and one draw call per placeholder mesh (cube, cylinder, cone).
//!
//! WP1.8 adds terrain level of detail and culling ([`lod`]), skirts that close the
//! seams between chunks of different levels, and ray picking against the
//! terrain ([`ground`]) for the camera.
//!
//! WP1.9 adds model levels of detail ([`model`]), strategic icons ([`icons`], an overlay
//! over the models in the farthest zoom band since the zoom work package, [`zoom`]) and picking per zoom ([`pick`]): a chain of
//! meshes per model chosen by projected size with hysteresis, screen-fixed
//! icons in player colour drawn over the models in the far band, and a click volume
//! that is the model's box when zoomed in and the icon's quad when zoomed out.
//!
//! WP1.11 adds the debug overlay layer ([`overlay`]): the egui painter
//! (`egui-wgpu`) on this crate's wgpu device, the terrain LOD tint and a 4 m cell
//! grid ([`DebugView`]), and draw-call counters taken at the actual draw calls.
//!
//! WP1.10 adds glTF models ([`glb`]): `.glb` loading with the axis/unit
//! conversion to the engine convention done once in the loader, the
//! per-material nodes of a part merged into one mesh (per-vertex material
//! colour, `team` = player colour), and parts (hull, turret, barrel) posed per
//! instance ([`model::pose_parts`]), one draw call per part per level.
//!
//! WP5.6a adds the effects ([`effects`]): a particle pool and tracer dots drawn as screen-facing soft discs
//! in one instanced, premultiplied-alpha call, with the zoom rules (pixel clamp, fade over the icon
//! band, fewer particles at middle zoom, a death flash kept at strategic zoom).
//!
//! This crate does not depend on `sf_sim` or on a windowing library; the
//! window is passed in as a `wgpu::SurfaceTarget` (e.g. `Arc<winit::Window>`).

pub mod anim;
pub mod ao;
pub mod bloom;
pub mod camera;
pub mod cell_overlay;
pub mod composite;
pub mod decal;
pub mod detail;
pub mod effects;
pub mod fog;
pub mod foliage;
pub mod frustum;
pub mod gear;
pub mod gizmo;
pub mod glb;
pub mod gpu;
pub mod gpu_timer;
pub mod grade;
pub mod grade_gpu;
pub mod ground;
pub mod ground_dress;
mod ground_make;
pub mod haze;
pub mod haze_mask;
pub mod icon_atlas;
pub mod icons;
pub mod image;
pub mod instancing;
pub mod lod;
mod material_gpu;
pub use material_gpu::{ModelMips, TextureStats};
pub mod mesh;
pub mod model;
pub mod overlay;
pub mod pick;
pub mod renderer;
pub mod road_map;
pub mod rock_line;
pub mod scene;
#[cfg(debug_assertions)]
mod shader_watch;
pub mod shadow;
pub mod skin;
mod skin_gpu;
pub mod smoke;
pub use skin_gpu::AnimationStats;
pub mod bridge;
pub mod sprite;
pub mod style;
pub mod sun_shadow;
pub mod surface;
pub mod terrain;
mod terrain_gpu;
pub mod terrain_photo;
mod terrain_pipelines;
pub mod terrain_splat;
pub mod texture;
pub mod tufts;
mod tufts_gpu;
pub mod water;
pub mod water_bed;
mod water_gpu;
pub mod water_map;
pub mod wear;
pub mod windows;
pub mod zoom;
pub use terrain_gpu::FogShading;
pub use terrain_pipelines::{Gates, GroundState};
pub mod terrain_look;

pub use anim::{AnimPose, AnimSource, AnimState, ClipTable, SkinClips};
pub use camera::{Camera, CameraConfig, CameraInput};
pub use effects::{EffectInstance, EmitView, ParticlePool, ZoomBand, effects_weight};
pub use frustum::{Aabb, Frustum, Visibility};
/// Re-exported so the game can name the `Mat4` and `Vec3` of the camera and the picking without a second dependency.
pub use glam;
pub use gpu::{
    Gpu, GpuOptions, Lap as StartLap, Present, RenderError, mark_start, trace_lap, trace_start,
};
pub use gpu_timer::PassTimes;
pub use ground::{FlatGround, Ground, TerrainGround};
pub use ground_make::{GroundJob, GroundSources, MadeGround};
pub use icon_atlas::IconAtlas;
pub use icons::{Blend, IconConfig, IconId, IconShape};
pub use image::{Rgba8, Tolerance};
pub use instancing::{DrawnUnit, FallPose, FrameView, GearPhase, InstanceStats, Instancer, Motion};
pub use lod::{LodConfig, TerrainConfig, TerrainStats};
pub use model::{EyeView, MeshId, ModelLods, ModelSet, WreckPose};
pub use overlay::OverlayFrame;
pub use pick::{Pick, PickQuery, PickRay, PickVia, RectQuery, ScreenRect, UnitId};
pub use renderer::{
    AcquireOutcome, AllocStats, DebugView, DrawStats, EMBEDDED_SHADER, FrameTarget, MSAA_SAMPLES,
    PresentInfo, Renderer, SceneSamples,
};
pub use shadow::{ShadowClass, ShadowInstance};
pub use style::{MAX_SHAPES, Style};
/// Re-exported so callers can name wgpu types (e.g. `SurfaceTarget`) without a second dependency.
pub use wgpu;
pub use zoom::{CameraSettings, ZoomBands};
