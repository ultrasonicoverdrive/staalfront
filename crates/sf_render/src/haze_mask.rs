//! The haze mask and the clear islands (WP11.11k-2, `docs/rules/haze_look.md`). Presentation only.
//!
//! The scene pass has a second colour target, `R8Unorm`, at the scene's sample count and resolved to one sample:
//! 1 = keep clear of the haze, 0 = hazed. It is cleared to 0 each frame. The ground pipelines (terrain, cell
//! overlay, decals, contact shadows) and the effects leave it alone (write mask empty, no output). The rigid,
//! skinned and gear pipelines write 1 times the blend constant ([`unit_target`]): the renderer sets the constant
//! to 0 for the static meshes and to `1 - units.share` for the units. Cutout foliage writes 0 ([`cutout_target`]):
//! a tree in front of a unit is hazed. One ground quad per unit (the **clear island**, `haze_island.wgsl`, one
//! instanced draw of the contact shadows' instances) raises the mask round it with `Max`: fully clear inside the
//! ellipse `clear_flat`, fading to nothing at `clear_outer` (`haze_look.ron` `units`). The composite multiplies the
//! haze by `1 - mask`, so inside the flat part a unit and the ground it stands on are the picture without haze, bit
//! for bit.

use sf_data::haze_look::HazeLook;

use crate::shadow::ShadowInstance;

/// The island shader.
pub const ISLAND_SHADER: &str = include_str!("../../../assets/shaders/haze_island.wgsl");

/// The format of the mask: one byte a pixel, resolvable under MSAA.
pub const MASK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R8Unorm;

/// The mask target of a pipeline that leaves the mask alone (terrain, overlay, decals, contact shadows, effects):
/// no blend, nothing written; the fragment stage has no output at location 1.
pub(crate) fn untouched_target() -> Option<wgpu::ColorTargetState> {
    Some(wgpu::ColorTargetState {
        format: MASK_FORMAT,
        blend: None,
        write_mask: wgpu::ColorWrites::empty(),
    })
}

/// The blend of the rigid, skinned and gear pipelines on the mask: `src * constant`, replacing what is there. The
/// shader writes 1; the renderer sets the blend constant per group of draws ([`STATIC_CLEAR`], [`unit_clear`]).
pub const UNIT_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Constant,
        dst_factor: wgpu::BlendFactor::Zero,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Constant,
        dst_factor: wgpu::BlendFactor::Zero,
        operation: wgpu::BlendOperation::Add,
    },
};

/// The mask target of the rigid, skinned and gear pipelines.
pub(crate) fn unit_target() -> Option<wgpu::ColorTargetState> {
    Some(wgpu::ColorTargetState {
        format: MASK_FORMAT,
        blend: Some(UNIT_BLEND),
        write_mask: wgpu::ColorWrites::ALL,
    })
}

/// The mask target of the cutout foliage: replaced by what the shader writes (0, hazed).
pub(crate) fn cutout_target() -> Option<wgpu::ColorTargetState> {
    Some(wgpu::ColorTargetState {
        format: MASK_FORMAT,
        blend: Some(wgpu::BlendState::REPLACE),
        write_mask: wgpu::ColorWrites::ALL,
    })
}

/// The blend of the islands: the larger of what is there and the island.
pub const ISLAND_BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Max,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Max,
    },
};

/// The blend constant of the static meshes (structures, props): they are hazed like the ground.
pub const STATIC_CLEAR: f64 = 0.0;

/// The blend constant of the units: what of the haze they leave, `1 - units.share`. 1 without a haze look.
pub fn unit_clear(look: Option<&HazeLook>) -> f64 {
    look.map_or(1.0, |l| 1.0 - f64::from(l.units.share))
}

/// The mask of the scene pass: the multisampled target (`None` at one sample) and the single-sample one the
/// composite reads (the resolve, or the target itself at one sample).
pub struct HazeMask {
    msaa: Option<wgpu::TextureView>,
    resolved: wgpu::TextureView,
    size: (u32, u32),
    samples: u32,
}

impl HazeMask {
    pub(crate) fn new(device: &wgpu::Device, size: (u32, u32), samples: u32) -> HazeMask {
        let make = |label: &str, count: u32, usage: wgpu::TextureUsages| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size.0.max(1),
                        height: size.1.max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: count,
                    dimension: wgpu::TextureDimension::D2,
                    format: MASK_FORMAT,
                    usage,
                    view_formats: &[],
                })
                .create_view(&wgpu::TextureViewDescriptor::default())
        };
        HazeMask {
            msaa: (samples > 1).then(|| {
                make(
                    "haze mask msaa",
                    samples,
                    wgpu::TextureUsages::RENDER_ATTACHMENT,
                )
            }),
            resolved: make(
                "haze mask",
                1,
                wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
            ),
            size,
            samples,
        }
    }

    /// The view the scene pass draws into.
    pub(crate) fn target(&self) -> &wgpu::TextureView {
        self.msaa.as_ref().unwrap_or(&self.resolved)
    }

    /// The resolve target under MSAA.
    pub(crate) fn resolve(&self) -> Option<&wgpu::TextureView> {
        self.msaa.as_ref().map(|_| &self.resolved)
    }

    /// The single-sample mask the composite reads.
    pub(crate) fn resolved(&self) -> &wgpu::TextureView {
        &self.resolved
    }

    /// Video memory of the mask in bytes: one byte a sample, plus the resolve under MSAA.
    pub fn vram_bytes(&self) -> u64 {
        vram_bytes(self.size, self.samples)
    }
}

/// Video memory of a mask of `size` at `samples` samples, in bytes.
pub fn vram_bytes(size: (u32, u32), samples: u32) -> u64 {
    let px = u64::from(size.0) * u64::from(size.1);
    if samples > 1 {
        px * u64::from(samples) + px
    } else {
        px
    }
}

/// The island numbers as the shader's `override` constants: flat radii and metres, outer radii and metres,
/// strength.
pub fn island_constants(look: &HazeLook) -> [(&'static str, f64); 5] {
    let u = &look.units;
    [
        ("FLAT_RADII", f64::from(u.clear_flat.radii)),
        ("FLAT_PLUS_M", f64::from(u.clear_flat.plus_m)),
        ("OUTER_RADII", f64::from(u.clear_outer.radii)),
        ("OUTER_PLUS_M", f64::from(u.clear_outer.plus_m)),
        ("STRENGTH", f64::from(u.clear_strength)),
    ]
}

/// The island's value at a point `(along, across)` metres from the middle of a unit whose contact shadow has
/// half extents `half`: the CPU copy of `fs_main` in `haze_island.wgsl`.
pub fn island_value(look: &HazeLook, half: [f32; 2], at: [f32; 2]) -> f32 {
    let u = &look.units;
    let edge = |e: &sf_data::haze_look::IslandEdge| {
        [half[0] * e.radii + e.plus_m, half[1] * e.radii + e.plus_m]
    };
    let (f, o) = (edge(&u.clear_flat), edge(&u.clear_outer));
    let tf = ((at[0] / f[0]).powi(2) + (at[1] / f[1]).powi(2)).sqrt();
    let to = ((at[0] / o[0]).powi(2) + (at[1] / o[1]).powi(2)).sqrt();
    if tf <= 1.0 {
        return u.clear_strength;
    }
    // Along the ray from the middle through the point: the flat edge at 1 / tf, the outer one at 1 / to.
    let x = ((1.0 - 1.0 / tf) / (1.0 / to - 1.0 / tf)).clamp(0.0, 1.0);
    u.clear_strength * (1.0 - x * x * (3.0 - 2.0 * x))
}

const ISLAND_ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
    0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4
];

/// The island pipeline: the contact shadows' instances, the scene's globals at group 0, nothing into the colour
/// target, `Max` into the mask. Not depth tested: the island lies on the ground round a unit that is drawn, and
/// what is drawn after it in front (structures, trees, units) writes the mask again. Errors come back as the reason.
pub(crate) fn build_island_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    hdr_format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
    look: &HazeLook,
) -> Result<wgpu::RenderPipeline, String> {
    let _lap = crate::gpu::Lap::new("haze island pipeline");
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("haze_island.wgsl"),
        source: wgpu::ShaderSource::Wgsl(ISLAND_SHADER.into()),
    });
    let constants = island_constants(look);
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("haze island pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            },
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<ShadowInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &ISLAND_ATTRS,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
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
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            },
            targets: &[
                Some(wgpu::ColorTargetState {
                    format: hdr_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::empty(),
                }),
                Some(wgpu::ColorTargetState {
                    format: MASK_FORMAT,
                    blend: Some(ISLAND_BLEND),
                    write_mask: wgpu::ColorWrites::ALL,
                }),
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
mod tests;
