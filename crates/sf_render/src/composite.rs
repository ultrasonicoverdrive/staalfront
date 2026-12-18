//! The composite pass (WP11.11i): one full-screen pass over the resolved HDR target after the scene pass and
//! before the smoke, blended as `dst * src.a + src.rgb`. The ambient occlusion is `src = (0, 0, 0, ao)`
//! (`assets/shaders/composite.wgsl`); the distance haze (WP11.11k, [`crate::haze`]) adds its light to `src.rgb` and scales
//! `src.a` by what it leaves, in the same pass, so the HDR target is touched once.

use crate::ao::{
    depth_entry, fullscreen_pipeline, load_entry, run_pass, shader_source, uniform_entry,
    view_entry,
};
use crate::haze::{HazeFog, fog_entries, haze_resources};

/// The composite shader. The token [`crate::ao::DEPTH_TOKEN`] stands for the type of the depth texture.
pub const COMPOSITE_SHADER: &str = include_str!("../../../assets/shaders/composite.wgsl");

/// The blend of the composite: `dst * src.a + src.rgb` (the alpha channel of the target is kept).
pub const BLEND: wgpu::BlendState = wgpu::BlendState {
    color: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::One,
        dst_factor: wgpu::BlendFactor::SrcAlpha,
        operation: wgpu::BlendOperation::Add,
    },
    alpha: wgpu::BlendComponent {
        src_factor: wgpu::BlendFactor::Zero,
        dst_factor: wgpu::BlendFactor::One,
        operation: wgpu::BlendOperation::Add,
    },
};

/// The pipelines and the bind group of the composite pass over the occlusion: the occlusion alone, the occlusion
/// with the haze (`fs_both`) and the debug view. The pass with the haze alone is [`crate::haze::HazeGpu`].
pub struct CompositeGpu {
    pipeline: wgpu::RenderPipeline,
    both_pipeline: wgpu::RenderPipeline,
    debug_pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
}

impl CompositeGpu {
    // One more argument each for the haze's uniform and its fog map (WP11.11k): plain handles of the renderer.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        multisampled: bool,
        params: &wgpu::Buffer,
        depth: &wgpu::TextureView,
        lin: &wgpu::TextureView,
        ao: &wgpu::TextureView,
        haze: &wgpu::Buffer,
        fog: &HazeFog,
    ) -> CompositeGpu {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("composite.wgsl"),
            source: wgpu::ShaderSource::Wgsl(shader_source(COMPOSITE_SHADER, multisampled).into()),
        });
        let [fog_map, fog_sampler] = fog_entries(5, 6);
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("composite layout"),
            entries: &[
                uniform_entry(0),
                depth_entry(1, multisampled),
                load_entry(2),
                load_entry(3),
                uniform_entry(4),
                fog_map,
                fog_sampler,
            ],
        });
        let [haze_params, fog_view, fog_sampler_resource] = haze_resources(haze, fog, (4, 5, 6));
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("composite pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        CompositeGpu {
            pipeline: fullscreen_pipeline(
                device,
                "composite",
                &pl,
                &module,
                "fs_main",
                hdr_format,
                Some(BLEND),
            ),
            both_pipeline: fullscreen_pipeline(
                device,
                "composite with haze",
                &pl,
                &module,
                "fs_both",
                hdr_format,
                Some(BLEND),
            ),
            debug_pipeline: fullscreen_pipeline(
                device,
                "composite debug",
                &pl,
                &module,
                "fs_debug",
                hdr_format,
                None,
            ),
            group: device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("composite"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: params.as_entire_binding(),
                    },
                    view_entry(1, depth),
                    view_entry(2, lin),
                    view_entry(3, ao),
                    haze_params,
                    fog_view,
                    fog_sampler_resource,
                ],
            }),
        }
    }

    /// Records the pass over `hdr`: blended, with the haze too when `haze`, or (`debug`) the occlusion as grey
    /// replacing the picture.
    pub(crate) fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        hdr: &wgpu::TextureView,
        debug: bool,
        haze: bool,
    ) {
        let pipeline = if debug {
            &self.debug_pipeline
        } else if haze {
            &self.both_pipeline
        } else {
            &self.pipeline
        };
        run_pass(
            encoder,
            "composite",
            hdr,
            wgpu::LoadOp::Load,
            pipeline,
            &self.group,
        );
    }
}
