//! World-space debug lines (WP1.18, `docs/rules/debug_gizmos.md`): a CPU buffer the game fills from
//! the F1 panel's "Debug lines" toggles ([`crate::renderer::Renderer::set_gizmos`]), and the line-list
//! pipeline that draws it last in the scene pass. Presentation only; no checksum depends on it.
//!
//! One instance per segment (two vertices, picked by `vertex_index` in `gizmo.wgsl`): one-pixel lines,
//! no viewport size needed, drawn in one instanced call. Depth tested but not written; no pipeline
//! depth bias (WebGPU does not allow one on line topologies), so a world lift plus a clip-space pull
//! from `assets/config/debug_look.ron` keep a line that lies on the ground from z-fighting it.

use glam::{Mat4, Vec4};

use crate::haze_mask;

/// The gizmo shader.
pub const GIZMO_SHADER: &str = include_str!("../../../assets/shaders/gizmo.wgsl");

/// One line segment as the shader reads it: two endpoints and a colour, 48 bytes (`w` of `a` and `b`
/// unused; linear RGB, straight alpha).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GizmoLine {
    pub a: [f32; 4],
    pub b: [f32; 4],
    pub colour: [f32; 4],
}

/// The 12 edges of a box given as 8 corners in the order `box_lines` and `clip_box` build them: the 4
/// bottom corners, then the 4 top ones, each ascending `(x, y)` within its level (`--`, `+-`, `++`,
/// `-+`).
const BOX_EDGES: [(usize, usize); 12] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 0),
    (4, 5),
    (5, 6),
    (6, 7),
    (7, 4),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];

/// The CPU buffer of gizmo lines for one frame. Grows up to `cap`; a line asked for past it is
/// dropped and counted, so a frame with too much to show degrades instead of growing without bound
/// or panicking.
#[derive(Clone, Debug, Default)]
pub struct Gizmos {
    pub lines: Vec<GizmoLine>,
    pub cap: usize,
    pub dropped: u32,
}

impl Gizmos {
    /// An empty buffer with room for `cap` lines before it starts dropping.
    pub fn new(cap: usize) -> Self {
        Self {
            lines: Vec::new(),
            cap,
            dropped: 0,
        }
    }

    /// Empties the buffer and resets the dropped count, keeping the capacity.
    pub fn clear(&mut self) {
        self.lines.clear();
        self.dropped = 0;
    }

    /// One segment from `a` to `b`. Dropped (and counted) once `cap` lines are in the buffer.
    pub fn line(&mut self, a: [f32; 3], b: [f32; 3], colour: [f32; 4]) {
        if self.lines.len() >= self.cap {
            self.dropped += 1;
            return;
        }
        self.lines.push(GizmoLine {
            a: [a[0], a[1], a[2], 0.0],
            b: [b[0], b[1], b[2], 0.0],
            colour,
        });
    }

    /// Three axis-aligned segments through `centre`, each reaching `size` metres either way.
    pub fn cross(&mut self, centre: [f32; 3], size: f32, colour: [f32; 4]) {
        let [x, y, z] = centre;
        self.line([x - size, y, z], [x + size, y, z], colour);
        self.line([x, y - size, z], [x, y + size, z], colour);
        self.line([x, y, z - size], [x, y, z + size], colour);
    }

    /// The 12 edges of the axis-aligned box `min..=max`.
    pub fn box_lines(&mut self, min: [f32; 3], max: [f32; 3], colour: [f32; 4]) {
        let corners = [
            [min[0], min[1], min[2]],
            [max[0], min[1], min[2]],
            [max[0], max[1], min[2]],
            [min[0], max[1], min[2]],
            [min[0], min[1], max[2]],
            [max[0], min[1], max[2]],
            [max[0], max[1], max[2]],
            [min[0], max[1], max[2]],
        ];
        for (i, j) in BOX_EDGES {
            self.line(corners[i], corners[j], colour);
        }
    }

    /// The 12 edges of the clip-space cube (`-1..=1` in x and y, WebGPU's `0.0..=1.0` depth in z)
    /// carried into the world by `inverse_view_proj`: the frustum of the matrix `inverse_view_proj`
    /// inverts.
    pub fn clip_box(&mut self, inverse_view_proj: Mat4, colour: [f32; 4]) {
        let ndc: [[f32; 3]; 8] = [
            [-1.0, -1.0, 0.0],
            [1.0, -1.0, 0.0],
            [1.0, 1.0, 0.0],
            [-1.0, 1.0, 0.0],
            [-1.0, -1.0, 1.0],
            [1.0, -1.0, 1.0],
            [1.0, 1.0, 1.0],
            [-1.0, 1.0, 1.0],
        ];
        let corners: Vec<[f32; 3]> = ndc
            .iter()
            .map(|&[x, y, z]| {
                let p = inverse_view_proj * Vec4::new(x, y, z, 1.0);
                if p.w.abs() < 1e-6 {
                    return [0.0, 0.0, 0.0];
                }
                let p = p.truncate() / p.w;
                [p.x, p.y, p.z]
            })
            .collect();
        for (i, j) in BOX_EDGES {
            self.line(corners[i], corners[j], colour);
        }
    }

    /// The outline of the axis-aligned ground rectangle `min_xz..=max_xz`, each corner lifted by
    /// `lift` above `height(x, z)`.
    pub fn ground_rect(
        &mut self,
        min_xz: [f32; 2],
        max_xz: [f32; 2],
        lift: f32,
        height: impl Fn(f32, f32) -> f32,
        colour: [f32; 4],
    ) {
        let corners_xz = [
            [min_xz[0], min_xz[1]],
            [max_xz[0], min_xz[1]],
            [max_xz[0], max_xz[1]],
            [min_xz[0], max_xz[1]],
        ];
        let pts: Vec<[f32; 3]> = corners_xz
            .iter()
            .map(|&[x, z]| [x, height(x, z) + lift, z])
            .collect();
        for i in 0..4 {
            self.line(pts[i], pts[(i + 1) % 4], colour);
        }
    }

    /// A closed circle of `segments` lines round `centre_xz` at `radius` metres, each point lifted by
    /// `lift` above `height(x, z)`: it follows the ground's slope rather than lying flat.
    pub fn ground_circle(
        &mut self,
        centre_xz: [f32; 2],
        radius: f32,
        segments: u32,
        lift: f32,
        height: impl Fn(f32, f32) -> f32,
        colour: [f32; 4],
    ) {
        let segments = segments.max(3);
        let mut first = None;
        let mut prev: Option<[f32; 3]> = None;
        for i in 0..segments {
            let t = (i as f32 / segments as f32) * std::f32::consts::TAU;
            let x = centre_xz[0] + radius * t.cos();
            let z = centre_xz[1] + radius * t.sin();
            let p = [x, height(x, z) + lift, z];
            if first.is_none() {
                first = Some(p);
            }
            if let Some(prev) = prev {
                self.line(prev, p, colour);
            }
            prev = Some(p);
        }
        if let (Some(first), Some(prev)) = (first, prev) {
            self.line(prev, first, colour);
        }
    }
}

const GIZMO_ATTRS: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
    0 => Float32x4, 1 => Float32x4, 2 => Float32x4
];

/// The gizmo pipeline: instance data only (the endpoint comes from the vertex index), line-list
/// topology, straight alpha into the HDR target, the haze mask left untouched, depth tested
/// (`LessEqual`) but not written, no pipeline depth bias (the shader pulls the clip depth by
/// `depth_pull` instead, as an override constant so a changed value need not rebuild every frame it
/// stays the same).
pub(crate) fn build_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    wgsl: &str,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
    depth_pull: f32,
) -> Result<wgpu::RenderPipeline, String> {
    let _lap = crate::gpu::Lap::new("gizmo pipeline");
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("gizmo.wgsl"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    let constants: [(&str, f64); 1] = [("DEPTH_PULL", f64::from(depth_pull))];
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("gizmo pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &constants,
                ..Default::default()
            },
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<GizmoLine>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &GIZMO_ATTRS,
            })],
        },
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::LineList,
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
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
            // `DEPTH_PULL` is read only in `vs_main`; `fs_main` needs no override constants.
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[
                Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                }),
                haze_mask::untouched_target(),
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

    #[test]
    fn a_fresh_buffer_reserves_nothing() {
        let g = Gizmos::new(65_536);
        assert_eq!(g.lines.capacity(), 0);
        assert_eq!(g.cap, 65_536);
    }

    #[test]
    fn the_instance_is_48_bytes() {
        assert_eq!(std::mem::size_of::<GizmoLine>(), 48);
        assert_eq!(GIZMO_ATTRS[0].offset, 0);
        assert_eq!(GIZMO_ATTRS[1].offset, 16);
        assert_eq!(GIZMO_ATTRS[2].offset, 32);
    }

    #[test]
    fn a_box_has_twelve_edges() {
        let mut g = Gizmos::new(1024);
        g.box_lines([0.0, 0.0, 0.0], [1.0, 2.0, 3.0], [1.0, 1.0, 1.0, 1.0]);
        assert_eq!(g.lines.len(), 12);
        assert_eq!(g.dropped, 0);
    }

    #[test]
    fn a_full_buffer_drops_and_counts() {
        let mut g = Gizmos::new(4);
        for _ in 0..6 {
            g.line([0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 1.0]);
        }
        assert_eq!(g.lines.len(), 4);
        assert_eq!(g.dropped, 2);
        g.clear();
        assert_eq!(g.lines.len(), 0);
        assert_eq!(g.dropped, 0);
    }

    #[test]
    fn a_ground_circle_closes_and_follows_a_slope() {
        let mut g = Gizmos::new(1024);
        let segments = 16;
        let lift = 0.1_f32;
        let centre = [10.0_f32, 5.0_f32];
        let radius = 3.0_f32;
        let height = |x: f32, _z: f32| 0.5 * x;
        g.ground_circle(centre, radius, segments, lift, height, [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(g.lines.len() as u32, segments);
        for line in &g.lines {
            for p in [line.a, line.b] {
                let expected_y = 0.5 * p[0] + lift;
                assert!(
                    (p[1] - expected_y).abs() < 1e-4,
                    "y {} should be 0.5*x + lift ({expected_y})",
                    p[1]
                );
                let dx = p[0] - centre[0];
                let dz = p[2] - centre[1];
                let dist = (dx * dx + dz * dz).sqrt();
                assert!(
                    (dist - radius).abs() < 1e-3,
                    "distance to centre {dist} should be the radius {radius}"
                );
            }
        }
        let first_a = g.lines.first().unwrap().a;
        let last_b = g.lines.last().unwrap().b;
        assert_eq!(first_a, last_b);
    }
}
