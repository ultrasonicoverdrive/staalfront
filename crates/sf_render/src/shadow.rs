//! The contact shadow under every unit (WP11.7a, `docs/rules/shadow_look.md`).
//!
//! A soft dark ellipse on the ground, sized from the model's bounds, turned with the unit's facing and
//! laid on the ground under it (the terrain height at its four corners). The [`Instancer`](crate::Instancer) makes one [`ShadowInstance`] per
//! unit it draws as a model (so a unit the game leaves out because the local player does not see it, a
//! unit in a tile outside the view, and a unit drawn only as an icon have none), the renderer draws all
//! of them in **one** instanced call (`assets/shaders/shadow.wgsl`) after the terrain and before the
//! models. All numbers (opacity, softness, size per class, colour, lift, on/off) are in
//! `assets/config/shadow_look.ron` ([`sf_data::shadow_look`]).
//!
//! Presentation only: nothing here reads or changes the simulation.

use sf_data::shadow_look::{ClassShadow, ShadowLook};

use crate::fog::rgb_to_linear;

/// The shadow shader (WP11.7a).
pub const SHADOW_SHADER: &str = include_str!("../../../assets/shaders/shadow.wgsl");

/// The steepest ground the decal follows, as rise per metre of distance from its centre (45 degrees). A
/// steeper step in the terrain is a cliff or a sampling artefact, and a decal on it would stand up like a wall.
pub const MAX_SLOPE: f32 = 1.0;

/// What kind of shadow a unit gets: the factors of `shadow_look.ron` per class. The game sets it from
/// the role's category ([`crate::Motion::with_shadow_class`]); a motion left alone is a vehicle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShadowClass {
    /// A person on foot.
    Infantry,
    /// A land vehicle, and anything that is not one of the others.
    #[default]
    Vehicle,
    /// A vessel on water.
    Vessel,
    /// No shadow at all: a terrain resource such as an ore field, which lies in the ground and is not
    /// a thing standing on it.
    None,
}

impl ShadowClass {
    /// The look of this class; `None` for [`ShadowClass::None`].
    pub fn look(self, look: &ShadowLook) -> Option<ClassShadow> {
        match self {
            Self::Infantry => Some(look.infantry),
            Self::Vehicle => Some(look.vehicle),
            Self::Vessel => Some(look.vessel),
            Self::None => None,
        }
    }

    /// Whether a unit of this class has a shadow at all.
    pub fn casts(self) -> bool {
        self != Self::None
    }
}

/// One shadow as the shader reads it: four `vec4` (the layout is documented at the top of
/// `shadow.wgsl`; a test pins the size).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct ShadowInstance {
    /// The middle of the ellipse on the ground (lifted), and the opacity in the middle.
    pub centre: [f32; 4],
    /// Half length along the facing, half width across it (metres), the facing in radians, softness.
    pub shape: [f32; 4],
    /// The ground's height at the four corners of the quad (along, across: `(-,-)`, `(+,-)`, `(+,+)`,
    /// `(-,+)`, the order of the shader's corners) relative to `centre.y - lift`, raised so that their mean
    /// is not below the ground at the centre.
    pub ground: [f32; 4],
    /// Colour in linear light; the rest is padding.
    pub colour: [f32; 4],
}

/// What [`make`] needs to know about one unit.
#[derive(Clone, Copy, Debug)]
pub struct ShadowSpec {
    pub class: ShadowClass,
    /// The middle of the model's footprint on the ground: `x`, the ground height there, `z`.
    pub centre: [f32; 3],
    /// The facing in 1/256 turns, as `Motion::at` gives it (unwrapped).
    pub steps: f32,
    /// The model's box as drawn: along the facing, across it (metres).
    pub footprint: [f32; 2],
    /// The terrain height at the four corners of the ellipse's bounding rectangle, in the shader's
    /// corner order `(-,-)`, `(+,-)`, `(+,+)`, `(-,+)` (along, across), in metres (absolute).
    pub corners: [f32; 4],
    /// The model's weight in the model/icon cross-fade, `0.0..=1.0`: the shadow fades with it.
    pub weight: f32,
}

/// The corners of the shadow quad in the order the shader's `corners` array and `ShadowInstance::ground`
/// use: `(along, across)` signs. The instancer samples the terrain in this order, and a test reads
/// `shadow.wgsl` and compares its array with this one.
pub const CORNERS: [[f32; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];

/// The half extents of the ellipse for a footprint: half the footprint times the class's `size`, at
/// least `min_radius`. `[along, across]`; `[0, 0]` for a class without a shadow.
pub fn half_extents(look: &ShadowLook, class: ShadowClass, footprint: [f32; 2]) -> [f32; 2] {
    let Some(class) = class.look(look) else {
        return [0.0, 0.0];
    };
    let k = 0.5 * class.size;
    [
        (footprint[0] * k).max(look.min_radius),
        (footprint[1] * k).max(look.min_radius),
    ]
}

/// The shadow of one unit, or `None` when shadows are off or the unit's model has faded away. The only
/// place a [`ShadowInstance`] is made, so the instancer and the tests go through the same rule.
pub fn make(look: &ShadowLook, spec: &ShadowSpec) -> Option<ShadowInstance> {
    let weight = spec.weight.clamp(0.0, 1.0);
    // A NaN or infinite ground height at the centre (a broken terrain sample) gives no shadow rather than
    // a NaN in the shader.
    if !look.enabled || weight <= 0.0 || !spec.centre.iter().all(|v| v.is_finite()) {
        return None;
    }
    let class = spec.class.look(look)?;
    let [along, across] = half_extents(look, spec.class, spec.footprint);
    let [r, g, b] = rgb_to_linear(look.colour);
    // A corner can be at most `MAX_SLOPE` of its distance from the centre above or below it; a NaN is flat.
    let reach = along.hypot(across) * MAX_SLOPE;
    let mut ground = spec.corners.map(|h| {
        let o = h - spec.centre[1];
        if o.is_finite() {
            o.clamp(-reach, reach)
        } else {
            0.0
        }
    });
    // A hill under the unit: when the corners' mean lies below the ground at the centre, the whole decal
    // goes up by the difference, so the middle is not buried (the corners then float a little). The
    // clamp is applied again after the raise, so no corner is ever more than `reach` from the centre.
    let mean = ground.iter().sum::<f32>() / 4.0;
    let raise = (-mean).max(0.0);
    ground
        .iter_mut()
        .for_each(|o| *o = (*o + raise).clamp(-reach, reach));
    Some(ShadowInstance {
        centre: [
            spec.centre[0],
            spec.centre[1] + look.lift,
            spec.centre[2],
            class.opacity * weight,
        ],
        shape: [
            along,
            across,
            spec.steps * (std::f32::consts::TAU / 256.0),
            class.softness,
        ],
        ground,
        colour: [r, g, b, 0.0],
    })
}

const SHADOW_ATTRS: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
    0 => Float32x4, 1 => Float32x4, 2 => Float32x4, 3 => Float32x4
];

/// The shadow pipeline: instance data only (the quad's corners come from the vertex index), straight
/// alpha blending, depth tested against the terrain but not written, no culling.
pub(crate) fn build_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    wgsl: &str,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
) -> Result<wgpu::RenderPipeline, String> {
    let _lap = crate::gpu::Lap::new("contact shadow pipeline");
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shadow.wgsl"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("shadow pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<ShadowInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &SHADOW_ATTRS,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            // The bias of the decals and of low water: both lie in the ground's own depths, and low water writes its own a little nearer than
            // it lies. What stands on the ground is drawn after the shadows and covers them, so the bias shows them through nothing.
            bias: wgpu::DepthBiasState {
                constant: -2,
                slope_scale: -1.0,
                clamp: 0.0,
            },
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
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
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
mod tests;
