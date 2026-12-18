//! Screen-space ambient occlusion (WP11.11i, `docs/rules/ao_look.md`). Presentation only.
//!
//! After the scene pass, from the scene's depth alone (sample 0 of a multisampled one), in this order:
//!
//! 1. `fs_depth`: the depth as view depth in metres, `R32Float`, at half the screen's size (or full: `half_res`),
//! 2. `fs_ao`: `samples` taps in a spiral, as far as `radius_m` reaches on the screen, the normal rebuilt from the
//!    depth's neighbours, `R8Unorm`,
//! 3. `fs_blur_x`, `fs_blur_y`: a depth-aware blur in two halves,
//! 4. the composite pass ([`crate::composite`]): at full size over the resolved HDR target, blended as
//!    `dst * a`; the distance haze (WP11.11k, [`crate::haze`]) rides on this pass.
//!
//! The numbers are `assets/config/ao_look.ron` ([`sf_data::ao_look`]). The radius is in world metres, so on the
//! screen it follows the zoom; where it is only a few pixels across the darkening fades out and, when no pixel
//! of the ground has a radius above `fade_px.to`, the passes are not recorded at all ([`worth_recording`]).
//! Without [`crate::Renderer::set_ao`] nothing here is made and no picture changes.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec4};
use sf_data::ao_look::AoLook;

use crate::composite::CompositeGpu;

/// The occlusion shader. The token [`DEPTH_TOKEN`] stands for the type of the depth texture.
pub const AO_SHADER: &str = include_str!("../../../assets/shaders/ao.wgsl");

/// What `ao.wgsl` and `composite.wgsl` have in the place of the depth texture's type.
pub const DEPTH_TOKEN: &str = "DEPTH_TEXTURE_TYPE";

/// The format of the view depth: metres, a float.
pub const LINEAR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;

/// The format of the occlusion: `0..1` in 255 steps.
pub const AO_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

/// Passes the occlusion records: depth, occlusion, blur x, blur y and the composite.
pub const PASSES: u32 = 5;

/// The shader text for a scene drawn with `multisampled` depth or not.
pub fn shader_source(text: &str, multisampled: bool) -> String {
    let ty = if multisampled {
        "texture_depth_multisampled_2d"
    } else {
        "texture_depth_2d"
    };
    text.replace(DEPTH_TOKEN, ty)
}

/// The uniform of the occlusion passes: 5 `vec4` (80 bytes), the layout of `AoParams` in `ao.wgsl` and
/// `composite.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct AoParams {
    /// `tan(half fov)` across and up, the step of the occlusion's resolution in full pixels (1 or 2), taps.
    pub cam: [f32; 4],
    /// The depth buffer's terms `a`, `b` (view depth = `b / (z - a)`), 0, 0.
    pub depth: [f32; 4],
    /// The full size in pixels, then the occlusion's size.
    pub size: [f32; 4],
    /// Radius (m), strength, bias (m), the most the radius is across (full pixels).
    pub look: [f32; 4],
    /// Fade from, fade to (pixels), blur sharpness, upsample footprints.
    pub fade: [f32; 4],
}

impl AoParams {
    /// The uniform for a frame: the camera of `view_proj`, the numbers of `look` and the screen's `size`.
    pub fn new(view_proj: Mat4, look: &AoLook, size: (u32, u32)) -> AoParams {
        let (tx, ty) = tangents(view_proj);
        let (a, b) = crate::smoke::depth_terms(view_proj);
        let ao = ao_size(size, look.half_res);
        AoParams {
            cam: [tx, ty, step(look.half_res) as f32, look.samples as f32],
            depth: [a, b, 0.0, 0.0],
            size: [size.0 as f32, size.1 as f32, ao.0 as f32, ao.1 as f32],
            look: [
                look.radius_m,
                look.strength,
                look.bias_m,
                look.max_radius_px,
            ],
            fade: [
                look.fade_px.from,
                look.fade_px.to,
                look.blur_sharpness,
                look.upsample_footprints,
            ],
        }
    }
}

/// Full pixels one occlusion pixel stands for.
pub fn step(half_res: bool) -> u32 {
    if half_res { 2 } else { 1 }
}

/// The size of the occlusion's targets for a screen of `size`.
pub fn ao_size(size: (u32, u32), half_res: bool) -> (u32, u32) {
    let s = step(half_res);
    (size.0.div_ceil(s).max(1), size.1.div_ceil(s).max(1))
}

/// The video memory of the targets for a screen of `size`: the view depth (4 bytes a pixel) and two occlusion
/// targets (1 byte each), at [`ao_size`].
pub fn vram_bytes(size: (u32, u32), half_res: bool) -> u64 {
    let (w, h) = ao_size(size, half_res);
    u64::from(w) * u64::from(h) * (4 + 1 + 1)
}

/// `tan(half fov)` across and up of a perspective view-projection of the engine's camera (right-handed look-at,
/// Direct3D depth range): the first two rows' xyz parts are the camera's right and up axes times `1 / tan`.
pub fn tangents(view_proj: Mat4) -> (f32, f32) {
    let t = |row: Vec4| {
        let len = row.truncate().length();
        if len > 1e-12 { 1.0 / len } else { 1.0 }
    };
    (t(view_proj.row(0)), t(view_proj.row(1)))
}

/// A depth-buffer value `z` as the view depth in metres (the shader's `b / (z - a)`); `None` for the far
/// plane (nothing drawn).
pub fn linear_depth(terms: (f32, f32), z: f32) -> Option<f32> {
    (z < 1.0).then(|| terms.1 / (z - terms.0))
}

/// How many pixels across `radius_m` is at view depth `depth_m`, on a screen `height_px` high (full pixels): the
/// `radius_full` of `fs_ao`.
pub fn projected_radius_px(view_proj: Mat4, radius_m: f32, depth_m: f32, height_px: f32) -> f32 {
    let (_, ty) = tangents(view_proj);
    radius_m * 0.5 * height_px / ty / depth_m.max(1e-6)
}

/// The share of the darkening that is left when the radius is `radius_px` across: 1 from `from` pixels, 0 at
/// `to`, a smoothstep between (the shader's `smoothstep(to, from, radius)`).
pub fn fade(radius_px: f32, from: f32, to: f32) -> f32 {
    let t = ((radius_px - to) / (from - to)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The view depth of the ground at the bottom middle of the screen, the nearest ground there is in view: the
/// ray through that pixel against the plane `y = ground_y`. `None` when the ray does not reach it.
pub fn nearest_ground_depth(view_proj: Mat4, ground_y: f32) -> Option<f32> {
    let inv = view_proj.inverse();
    let unproject = |z: f32| {
        let p = inv * Vec4::new(0.0, -1.0, z, 1.0);
        (p.w.abs() > 1e-12).then(|| p.truncate() / p.w)
    };
    let (near, far) = (unproject(0.0)?, unproject(1.0)?);
    let dy = far.y - near.y;
    if dy.abs() < 1e-9 {
        return None;
    }
    let t = (ground_y - near.y) / dy;
    if !(t > 0.0 && t.is_finite()) {
        return None;
    }
    let hit = near + (far - near) * t;
    let clip = view_proj * hit.extend(1.0);
    (clip.w > 0.0).then_some(clip.w)
}

/// Whether the frame's occlusion passes are worth recording: the radius on the nearest ground in view is more than
/// `fade_px.to` pixels across. Past that zoom every pixel of the ground fades to nothing, so nothing is drawn.
/// (A tall structure close to the camera at the bottom of the screen can still have a radius above it; at that
/// zoom it goes without.) A view that does not see the ground records them.
pub fn worth_recording(view_proj: Mat4, ground_y: f32, look: &AoLook, height_px: f32) -> bool {
    match nearest_ground_depth(view_proj, ground_y) {
        Some(w) => projected_radius_px(view_proj, look.radius_m, w, height_px) > look.fade_px.to,
        None => true,
    }
}

/// A texture of the occlusion's passes, one mip, single sampled.
fn target(
    device: &wgpu::Device,
    label: &str,
    size: (u32, u32),
    format: wgpu::TextureFormat,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// A bind group layout entry of the fragment stage.
pub(crate) fn entry(binding: u32, ty: wgpu::BindingType) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty,
        count: None,
    }
}

pub(crate) fn uniform_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    entry(
        binding,
        wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
    )
}

pub(crate) fn depth_entry(binding: u32, multisampled: bool) -> wgpu::BindGroupLayoutEntry {
    entry(
        binding,
        wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Depth,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled,
        },
    )
}

/// A single-sample texture read with `textureLoad` only (`R32Float` cannot be filtered).
pub(crate) fn load_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    entry(
        binding,
        wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
    )
}

/// A bind group entry for a texture view.
pub(crate) fn view_entry(binding: u32, v: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(v),
    }
}

/// A full-screen pipeline: one triangle, `fragment` of `module` into one target of `format`.
pub(crate) fn fullscreen_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    fragment: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Records one full-screen pass into `target`.
pub(crate) fn run_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    target: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    pipeline: &wgpu::RenderPipeline,
    group: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, group, &[]);
    pass.draw(0..3, 0..1);
}

/// The occlusion on the GPU: its targets, four pipelines and the composite pass. Made again when the screen's
/// size, the sample count of the scene or the look's resolution change.
pub struct AoGpu {
    look: AoLook,
    size: (u32, u32),
    multisampled: bool,
    params: wgpu::Buffer,
    lin: wgpu::TextureView,
    ao_a: wgpu::TextureView,
    ao_b: wgpu::TextureView,
    depth_pipeline: wgpu::RenderPipeline,
    ao_pipeline: wgpu::RenderPipeline,
    blur_x_pipeline: wgpu::RenderPipeline,
    blur_y_pipeline: wgpu::RenderPipeline,
    depth_group: wgpu::BindGroup,
    ao_group: wgpu::BindGroup,
    blur_x_group: wgpu::BindGroup,
    blur_y_group: wgpu::BindGroup,
    composite: CompositeGpu,
}

impl AoGpu {
    /// The occlusion for a screen of `size` whose scene was drawn with `multisampled` depth, reading `depth`.
    /// An invalid shader or pipeline comes back as the reason.
    // One more argument each for the haze's uniform and its fog map (WP11.11k): plain handles of the renderer.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        size: (u32, u32),
        multisampled: bool,
        depth: &wgpu::TextureView,
        look: &AoLook,
        haze: &wgpu::Buffer,
        fog: &crate::haze::HazeFog,
    ) -> Result<AoGpu, String> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let built = Self::build(
            device,
            hdr_format,
            size,
            multisampled,
            depth,
            look,
            haze,
            fog,
        );
        match pollster::block_on(scope.pop()) {
            Some(e) => Err(e.to_string()),
            None => Ok(built),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        size: (u32, u32),
        multisampled: bool,
        depth: &wgpu::TextureView,
        look: &AoLook,
        haze: &wgpu::Buffer,
        fog: &crate::haze::HazeFog,
    ) -> AoGpu {
        let ao = ao_size(size, look.half_res);
        let params = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ao params"),
            size: std::mem::size_of::<AoParams>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let lin = target(device, "ao view depth", ao, LINEAR_FORMAT);
        let ao_a = target(device, "ao a", ao, AO_FORMAT);
        let ao_b = target(device, "ao b", ao, AO_FORMAT);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ao.wgsl"),
            source: wgpu::ShaderSource::Wgsl(shader_source(AO_SHADER, multisampled).into()),
        });
        let layout_of = |label: &str, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let depth_layout = layout_of(
            "ao depth layout",
            &[uniform_entry(0), depth_entry(1, multisampled)],
        );
        let ao_layout = layout_of("ao layout", &[uniform_entry(0), load_entry(2)]);
        let blur_layout = layout_of(
            "ao blur layout",
            &[uniform_entry(0), load_entry(2), load_entry(3)],
        );
        let pipeline = |label: &str, layout: &wgpu::BindGroupLayout, fragment: &str, format| {
            let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(layout)],
                immediate_size: 0,
            });
            fullscreen_pipeline(device, label, &pl, &module, fragment, format, None)
        };
        let uniform = || wgpu::BindGroupEntry {
            binding: 0,
            resource: params.as_entire_binding(),
        };
        let group =
            |label: &str, layout: &wgpu::BindGroupLayout, entries: &[wgpu::BindGroupEntry]| {
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(label),
                    layout,
                    entries,
                })
            };
        AoGpu {
            look: *look,
            size,
            multisampled,
            depth_pipeline: pipeline("ao depth", &depth_layout, "fs_depth", LINEAR_FORMAT),
            ao_pipeline: pipeline("ao", &ao_layout, "fs_ao", AO_FORMAT),
            blur_x_pipeline: pipeline("ao blur x", &blur_layout, "fs_blur_x", AO_FORMAT),
            blur_y_pipeline: pipeline("ao blur y", &blur_layout, "fs_blur_y", AO_FORMAT),
            depth_group: group(
                "ao depth",
                &depth_layout,
                &[uniform(), view_entry(1, depth)],
            ),
            ao_group: group("ao", &ao_layout, &[uniform(), view_entry(2, &lin)]),
            // x reads the raw occlusion and writes b, y reads b and writes a (the final one).
            blur_x_group: group(
                "ao blur x",
                &blur_layout,
                &[uniform(), view_entry(2, &lin), view_entry(3, &ao_a)],
            ),
            blur_y_group: group(
                "ao blur y",
                &blur_layout,
                &[uniform(), view_entry(2, &lin), view_entry(3, &ao_b)],
            ),
            composite: CompositeGpu::new(
                device,
                hdr_format,
                multisampled,
                &params,
                depth,
                &lin,
                &ao_a,
                haze,
                fog,
            ),
            params,
            lin,
            ao_a,
            ao_b,
        }
    }

    pub fn look(&self) -> &AoLook {
        &self.look
    }

    /// The screen size and sample count these targets were made for.
    pub fn made_for(&self) -> ((u32, u32), bool) {
        (self.size, self.multisampled)
    }

    /// Writes the frame's uniform.
    pub fn write_params(&self, queue: &wgpu::Queue, view_proj: Mat4) {
        let params = AoParams::new(view_proj, &self.look, self.size);
        queue.write_buffer(&self.params, 0, bytemuck::bytes_of(&params));
    }

    /// Records the four occlusion passes (depth, occlusion, blur x, blur y). Returns how many.
    pub fn record(&self, encoder: &mut wgpu::CommandEncoder) -> u32 {
        let clear = wgpu::LoadOp::Clear(wgpu::Color::WHITE);
        run_pass(
            encoder,
            "ao depth",
            &self.lin,
            clear,
            &self.depth_pipeline,
            &self.depth_group,
        );
        run_pass(
            encoder,
            "ao",
            &self.ao_a,
            clear,
            &self.ao_pipeline,
            &self.ao_group,
        );
        run_pass(
            encoder,
            "ao blur x",
            &self.ao_b,
            clear,
            &self.blur_x_pipeline,
            &self.blur_x_group,
        );
        run_pass(
            encoder,
            "ao blur y",
            &self.ao_a,
            clear,
            &self.blur_y_pipeline,
            &self.blur_y_group,
        );
        4
    }

    /// Records the composite pass over `hdr`, with the distance haze when `haze`; with `debug` the occlusion
    /// replaces the picture as grey. Returns 1.
    pub fn record_composite(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        hdr: &wgpu::TextureView,
        debug: bool,
        haze: bool,
    ) -> u32 {
        self.composite.record(encoder, hdr, debug, haze);
        1
    }

    /// Video memory of the targets, in bytes.
    pub fn vram_bytes(&self) -> u64 {
        vram_bytes(self.size, self.look.half_res)
    }
}

#[cfg(test)]
mod tests;
