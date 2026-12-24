//! The sun's shadow map (WP11.11c, `docs/rules/shadow_look.md`).
//!
//! One depth map, rendered from the sun before the scene pass by the vertex stages of `scene.wgsl`
//! (`vs_main` for static meshes and rigid units, `vs_skinned` for skinned ones, so a soldier's shadow
//! moves with his animation), with a second globals buffer whose `view_proj` is the light's. The
//! receivers (`scene.wgsl`, `terrain.wgsl`) read it with a 3 x 3 filter of hardware comparison samples
//! (`sun_visibility`) and take that share of the sun's light; the hemisphere ambient is never shadowed.
//!
//! The map is fitted to the footprint of the camera on the ground ([`fit`]): the camera frustum cut at
//! the lowest and highest ground, seen from the sun. Its side in metres is rounded up to a multiple of
//! `extent_step` and its centre is moved in whole texels only, so a camera pan moves the map by whole
//! texels and a shadow that does not move keeps its pixels (no shimmer). One map, no cascades: the RTS
//! camera looks down at a bounded footprint (the numbers are in the PR body of WP11.11c).
//!
//! The numbers are in `assets/config/light_look.ron` (`shadow_map` and `shadow` per preset).
//! Presentation only: nothing here reads or changes the simulation.

use glam::camera::rh;
use glam::{Mat4, Vec3, Vec4};
use sf_data::light_look::{GroundShadow, ShadowMapParams, ShadowParams};

use crate::scene::Lighting;

/// The depth format of the shadow map.
pub const SHADOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// The sun shadow the renderer draws: one preset's strength and softness and the map settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SunShadow {
    /// Share of the sun's light a fully shadowed surface loses, 0..=1.
    pub strength: f32,
    /// Spacing of the 3 x 3 filter taps, in shadow-map texels.
    pub softness: f32,
    /// The shadow on the ground when it has numbers of its own (WP11.18a); `None` = the two above.
    pub ground: Option<GroundShadow>,
    pub map: ShadowMapParams,
}

impl SunShadow {
    /// The shadow of a preset of `light_look.ron` with the file's map settings.
    pub fn from_params(shadow: &ShadowParams, map: &ShadowMapParams) -> Self {
        Self {
            strength: shadow.strength,
            softness: shadow.softness,
            ground: shadow.ground,
            map: *map,
        }
    }

    /// Whether this shadow darkens anything. A strength of 0 is the same as off: the renderer then
    /// runs no shadow pass and draws the contact blobs at full opacity, as without a sun shadow
    /// (`docs/rules/shadow_look.md`).
    pub fn casts(&self) -> bool {
        self.strength > 0.0
    }

    /// The light a surface receives where the map says it is fully in shadow: the sun's light times
    /// `1 - strength`, the ambient as it is: a unit, a structure, a prop. The CPU copy of `sun_visibility` = 0 in the shaders
    /// (`lit = ambient + sun * diffuse * (1 - strength * (1 - visibility))`).
    pub fn in_full_shadow(&self, light: &Lighting) -> Lighting {
        Lighting {
            color: light.color * (1.0 - self.strength),
            ..*light
        }
    }

    /// [`SunShadow::in_full_shadow`] for the ground (terrain, tufts, decals): its own strength where the preset
    /// gives it one (WP11.18a), the same one otherwise. The CPU copy of `ground_visibility`.
    pub fn ground_in_full_shadow(&self, light: &Lighting) -> Lighting {
        let strength = self.ground.map_or(self.strength, |g| g.strength);
        Lighting {
            color: light.color * (1.0 - strength),
            ..*light
        }
    }

    /// `Globals::shadow2`: the ground's strength, its radius in texels and the flag that it has them.
    pub fn ground_field(&self) -> [f32; 4] {
        self.ground
            .map_or([0.0; 4], |g| [g.strength, g.softness, 1.0, 0.0])
    }
}

/// The contact blobs as they are drawn next to the sun shadow (WP11.11c): with the sun shadow on,
/// each one's opacity times `blob_factor`; with it off, unchanged (`None` is returned, draw them as
/// given). A sun shadow of strength 0 counts as off ([`SunShadow::casts`]). `out` is reused.
pub fn blobs_under_the_sun<'a>(
    sun: Option<&SunShadow>,
    blobs: &[crate::shadow::ShadowInstance],
    out: &'a mut Vec<crate::shadow::ShadowInstance>,
) -> Option<&'a [crate::shadow::ShadowInstance]> {
    let factor = sun.filter(|s| s.casts())?.map.blob_factor;
    out.clear();
    out.extend(blobs.iter().map(|b| {
        let mut b = *b;
        b.centre[3] *= factor;
        b
    }));
    Some(&out[..])
}

/// Where the shadow map lies this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightFrame {
    /// World to the light's clip space (x, y in -1..1, depth 0..1, y up).
    pub view_proj: Mat4,
    /// The side of the map in metres (perpendicular to the sun).
    pub extent: f32,
    /// The side of one texel in metres.
    pub texel: f32,
}

impl LightFrame {
    /// Where a world point falls in the map: texel coordinates (x right, y down, 0..size) and depth.
    pub fn texel_of(&self, world: Vec3, size: u32) -> (f32, f32, f32) {
        let c = self.view_proj * world.extend(1.0);
        let n = c.truncate() / c.w;
        let s = size as f32;
        ((n.x * 0.5 + 0.5) * s, (0.5 - n.y * 0.5) * s, n.z)
    }
}

/// The light's view: from the origin looking along the sun's light. Rotation only, so moving the
/// map in light space is moving it in the world.
fn light_view(sun_direction: Vec3) -> Mat4 {
    let dir = sun_direction.normalize_or(Vec3::NEG_Y);
    let up = if dir.y.abs() > 0.99 { Vec3::Z } else { Vec3::Y };
    rh::view::look_to_mat4(Vec3::ZERO, dir, up)
}

/// The camera footprint on the ground (the frustum's four side edges cut at the heights `ground.0`
/// and `ground.1`), in world space. An edge that does not reach a height (it points at the sky) is
/// cut at its far end instead.
pub fn footprint(camera_view_proj: Mat4, ground: (f32, f32)) -> Vec<Vec3> {
    let inv = camera_view_proj.inverse();
    let at = |x: f32, y: f32, z: f32| {
        let p = inv * Vec4::new(x, y, z, 1.0);
        p.truncate() / p.w
    };
    let mut out = Vec::with_capacity(8);
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let (near, far) = (at(x, y, 0.0), at(x, y, 1.0));
        for h in [ground.0, ground.1] {
            let dy = far.y - near.y;
            let t = if dy.abs() < 1e-6 {
                1.0
            } else {
                ((h - near.y) / dy).clamp(0.0, 1.0)
            };
            out.push(near + (far - near) * t);
        }
    }
    out
}

/// Fit the map to the camera footprint (see the module docs). `ground` is the lowest and highest
/// ground height in view (metres).
pub fn fit(
    camera_view_proj: Mat4,
    sun_direction: Vec3,
    ground: (f32, f32),
    map: &ShadowMapParams,
) -> LightFrame {
    let view = light_view(sun_direction);
    let points: Vec<Vec3> = footprint(camera_view_proj, ground)
        .into_iter()
        .map(|p| view.transform_point3(p))
        .collect();
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for p in &points {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    // The side: the larger of the two spans, rounded up to whole steps, so that it changes in steps
    // and not with every small change of the view.
    let span = (hi.x - lo.x).max(hi.y - lo.y).max(1.0);
    let extent = (span / map.extent_step).ceil() * map.extent_step;
    let size = map.size as f32;
    let texel = extent / size;
    // The centre in whole texels: half the side is `size / 2` texels, so the edges are on the grid too.
    let snap = |v: f32| (v / texel).round() * texel;
    let (cx, cy) = (snap((lo.x + hi.x) * 0.5), snap((lo.y + hi.y) * 0.5));
    let half = extent * 0.5;
    // Depth: the light looks down -z. Casters stand up to `caster_height` above the highest ground,
    // which is that far along the light's way divided by its vertical share.
    let dir = sun_direction.normalize_or(Vec3::NEG_Y);
    let reach = map.caster_height / dir.y.abs().max(0.1);
    let near = -hi.z - reach;
    let far = -lo.z + 1.0;
    let proj =
        rh::proj::directx::orthographic(cx - half, cx + half, cy - half, cy + half, near, far);
    LightFrame {
        view_proj: proj * view,
        extent,
        texel,
    }
}

/// The GPU side: the map, its comparison sampler, the light's globals and the two caster pipelines.
pub struct SunShadowGpu {
    pub size: u32,
    pub view: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    /// `Globals` with the light's `view_proj`, read by the casters' vertex stages.
    pub light_globals: wgpu::Buffer,
    pub light_bind_group: wgpu::BindGroup,
    pub rigid: wgpu::RenderPipeline,
    pub skinned: wgpu::RenderPipeline,
    /// The caster of cutout foliage (WP11.11g): `vs_cutout` and `fs_cutout_shadow`, so the shadow has
    /// the holes of the leaf cards and sways with them.
    pub cutout: wgpu::RenderPipeline,
    /// The caster of the running gear (WP11.11o): `vs_gear`, so the shadow of a turning wheel is the wheel's.
    pub gear: wgpu::RenderPipeline,
}

/// The shadow map texture and its view (`size` x `size`; a 1 x 1 map stands in while shadows are off).
pub fn map_texture(device: &wgpu::Device, size: u32) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("sun shadow map"),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: SHADOW_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// The comparison sampler: linear, so each of the 3 x 3 taps is itself a 2 x 2 filter.
pub fn compare_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("sun shadow sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        compare: Some(wgpu::CompareFunction::LessEqual),
        ..Default::default()
    })
}

/// The caster pipeline: a vertex stage of `scene.wgsl`, no fragment stage, depth only, both faces
/// (the meshes are not all closed), the bias of `map`.
pub fn build_caster(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    skinned: bool,
    map: &ShadowMapParams,
) -> wgpu::RenderPipeline {
    let (label, entry) = if skinned {
        ("sun shadow skinned casters", "vs_skinned")
    } else {
        ("sun shadow casters", "vs_main")
    };
    build_caster_of(device, layout, module, buffers, (label, entry), map)
}

/// The caster of the running gear (WP11.11o): `vs_gear` in place of `vs_main`, otherwise the rigid caster.
pub fn build_gear_caster(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    map: &ShadowMapParams,
) -> wgpu::RenderPipeline {
    build_caster_of(
        device,
        layout,
        module,
        buffers,
        ("sun shadow gear casters", "vs_gear"),
        map,
    )
}

fn build_caster_of(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    (label, entry): (&str, &str),
    map: &ShadowMapParams,
) -> wgpu::RenderPipeline {
    let _lap = crate::gpu::Lap::new(label);
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: SHADOW_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState {
                constant: map.depth_bias,
                slope_scale: map.slope_bias,
                clamp: 0.0,
            },
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: None,
        multiview_mask: None,
        cache: None,
    })
}

/// The caster of cutout foliage (WP11.11g): `vs_cutout` with a fragment stage that only drops the
/// texels below the cutoff, no colour target, the bias of `map`. Both faces.
pub fn build_cutout_caster(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    buffers: &[Option<wgpu::VertexBufferLayout<'_>>],
    map: &ShadowMapParams,
) -> wgpu::RenderPipeline {
    let _lap = crate::gpu::Lap::new("sun shadow cutout casters");
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("sun shadow cutout casters"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_cutout"),
            compilation_options: Default::default(),
            buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: SHADOW_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState {
                constant: map.depth_bias,
                slope_scale: map.slope_bias,
                clamp: 0.0,
            },
        }),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_cutout_shadow"),
            compilation_options: Default::default(),
            targets: &[],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests;
