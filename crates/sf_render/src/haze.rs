//! Distance haze (WP11.11k, `docs/rules/haze_look.md`). Presentation only; no checksum depends on it.
//!
//! The haze is part of the composite pass ([`crate::composite`]): after the scene pass, from the scene's depth,
//! a full-screen pass over the resolved HDR target blended as `dst * a + rgb`: `rgb` the haze colour times the
//! haze, `a` what the haze leaves (times the ambient occlusion where that is recorded too). Smoke is drawn
//! after the composite and applies the same function itself (`smoke.wgsl`), once per puff.
//!
//! The haze of a point of the world is, with `u` the distance from the eye in focus distances (the distance
//! from the eye to the point the camera looks at is 1):
//!
//! ```text
//! layer(l)  = l.max * (1 - exp(-max(u - l.start, 0) / l.reach))
//! distance  = 1 - (1 - layer(near)) * (1 - layer(far))
//! amount    = distance * ((1 - share) + share * exp(-max(y, 0) / falloff_m)) * explored
//! ```
//!
//! `explored` is 1 where the cell under the point was explored (the terrain shader's `smoothstep` of the red
//! channel of the fog texture) and 0 in the shroud, so the shroud is the colour it was. The colour is
//! `colour`, turned towards `sun_tint` by `amount * max(cos, 0) ^ power` where the horizontal view direction
//! and the horizontal direction to the sun agree. [`amount`] is the CPU copy of `haze_amount` in
//! `composite.wgsl` and `smoke.wgsl` (the three texts are compared by a test).
//!
//! The numbers are `assets/config/haze_look.ron` ([`sf_data::haze_look`]), the colours the light preset's
//! `haze` ([`sf_data::light_look::HazeColours`]). Without [`crate::Renderer::set_haze`] nothing here is made
//! and no picture changes.

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3, Vec4};
use sf_data::haze_look::HazeLook;
use sf_data::light_look::HazeColours;

use crate::ao::{depth_entry, entry, fullscreen_pipeline, run_pass, shader_source, uniform_entry};

/// The uniform of the haze: `inv_view_proj` and nine `vec4` (208 bytes), the layout of `HazeParams` in
/// `composite.wgsl` and `smoke.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct HazeParams {
    /// Clip space to the world.
    pub inv_view_proj: [[f32; 4]; 4],
    /// The eye in the world, and the focus distance in metres.
    pub eye: [f32; 4],
    /// `near`: start, reach, max (focus distances), 0.
    pub near: [f32; 4],
    /// `far`: start, reach, max, 0.
    pub far: [f32; 4],
    /// `height.falloff_m`, `height.share`, `sun_glow.amount`, `sun_glow.power`.
    pub height: [f32; 4],
    /// The haze colour (linear) and `sky_amount`.
    pub colour: [f32; 4],
    /// The sun side's colour (linear) and 1 when the haze is on this frame (0: smoke leaves its colour).
    pub sun_tint: [f32; 4],
    /// The horizontal unit vector towards the sun (x, z), 0, 0 (zero when the sun stands straight above).
    pub sun: [f32; 4],
    /// 1 when the fog texture is read, `1 / (cell metres * width)`, `1 / (cell metres * height)`, 0.
    pub fog: [f32; 4],
    /// The screen's width and height in pixels, 0, 0.
    pub size: [f32; 4],
}

/// The focus distance of a frame with no better one: where the view axis meets the ground plane `y = ground_y`,
/// metres from the eye. `None` when the axis does not reach it (the haze is then off).
pub fn focus_from_ground(view_proj: Mat4, ground_y: f32) -> Option<f32> {
    let eye = crate::surface::eye_from_view_proj(view_proj);
    let far = view_proj.inverse() * Vec4::new(0.0, 0.0, 1.0, 1.0);
    if far.w.abs() < 1e-12 {
        return None;
    }
    let dir = (far.truncate() / far.w - eye).normalize_or_zero();
    if dir.y > -1e-6 {
        return None;
    }
    let t = (ground_y - eye.y) / dir.y;
    (t.is_finite() && t > 0.0).then_some(t)
}

/// The largest distance (metres) from the eye to ground no lower than `lowest_ground` on this screen: that of the
/// four corners on the plane at that height (between them a ray meets it nearer, and higher ground lies nearer
/// along the same ray). Infinite when a corner's ray misses the plane.
pub fn farthest_ground(view_proj: Mat4, lowest_ground: f32) -> f32 {
    let inv = view_proj.inverse();
    let eye = crate::surface::eye_from_view_proj(view_proj);
    let mut far = 0.0_f32;
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let (a, b) = (
            inv.project_point3(Vec3::new(x, y, 0.0)),
            inv.project_point3(Vec3::new(x, y, 1.0)),
        );
        let t = (lowest_ground - a.y) / (b.y - a.y);
        let d = (a + (b - a) * t - eye).length();
        // Written so that a NaN counts as a miss.
        far = far.max(if t > 0.0 && d.is_finite() {
            d
        } else {
            f32::INFINITY
        });
    }
    far
}

/// Whether the haze of `look` can change a pixel of this frame (WP11.18b): it is not 0 on the farthest ground of
/// the screen ([`farthest_ground`]; the haze grows with the distance and is thickest at height 0), or the pixels
/// with nothing drawn take some. When it cannot, the renderer records nothing of the haze.
pub fn shows(look: &HazeLook, view_proj: Mat4, focus_m: f32, lowest_ground: f32) -> bool {
    look.sky_amount > 0.0
        || amount(
            look,
            farthest_ground(view_proj, lowest_ground),
            focus_m,
            0.0,
        ) > 0.0
}

/// The horizontal unit vector towards the sun for a light that travels `direction`; zero when the light is
/// vertical.
pub fn sun_horizontal(direction: Vec3) -> Vec2 {
    Vec2::new(-direction.x, -direction.z).normalize_or_zero()
}

impl HazeParams {
    /// The uniform for a frame. `focus_m` is the distance from the eye to the point the camera looks at; `None`
    /// puts the focus out of reach, so nothing is hazed. `fog` is [`HazeFog::vector`].
    pub fn new(
        view_proj: Mat4,
        look: &HazeLook,
        colours: &HazeColours,
        sun_direction: Vec3,
        focus_m: Option<f32>,
        fog: [f32; 4],
        size: (u32, u32),
    ) -> HazeParams {
        let eye = crate::surface::eye_from_view_proj(view_proj);
        let layer = |l: &sf_data::haze_look::Layer| [l.start, l.reach, l.max, 0.0];
        let sun = sun_horizontal(sun_direction);
        HazeParams {
            inv_view_proj: view_proj.inverse().to_cols_array_2d(),
            eye: [eye.x, eye.y, eye.z, focus_m.unwrap_or(NO_FOCUS)],
            near: layer(&look.near),
            far: layer(&look.far),
            height: [
                look.height.falloff_m,
                look.height.share,
                look.sun_glow.amount,
                look.sun_glow.power,
            ],
            colour: [
                colours.colour[0],
                colours.colour[1],
                colours.colour[2],
                look.sky_amount,
            ],
            sun_tint: [
                colours.sun_tint[0],
                colours.sun_tint[1],
                colours.sun_tint[2],
                1.0,
            ],
            sun: [sun.x, sun.y, 0.0, 0.0],
            fog,
            size: [size.0 as f32, size.1 as f32, 0.0, 0.0],
        }
    }
}

/// The focus distance of a frame whose camera has none: far past anything on a map, so `u` stays under every
/// layer's start.
pub const NO_FOCUS: f32 = 1.0e9;

/// The haze of a point `distance_m` from the eye and `height_m` above the world's zero, with the camera
/// focused `focus_m` away, before the explored factor: the CPU copy of `haze_amount`.
pub fn amount(look: &HazeLook, distance_m: f32, focus_m: f32, height_m: f32) -> f32 {
    let u = distance_m / focus_m;
    let layer =
        |l: &sf_data::haze_look::Layer| l.max * (1.0 - (-((u - l.start).max(0.0)) / l.reach).exp());
    let distance = 1.0 - (1.0 - layer(&look.near)) * (1.0 - layer(&look.far));
    let share = look.height.share;
    let height = (1.0 - share) + share * (-(height_m.max(0.0)) / look.height.falloff_m).exp();
    distance * height
}

/// The colour of the haze for a view direction (horizontal part `view_h`, unit or zero) and the sun's
/// horizontal direction `sun_h`: the CPU copy of `haze_colour`. `amount` is the haze of the point.
pub fn colour(
    look: &HazeLook,
    colours: &HazeColours,
    view_h: Vec2,
    sun_h: Vec2,
    amount: f32,
) -> Vec3 {
    let toward = view_h.dot(sun_h).max(0.0);
    let g =
        (look.sun_glow.amount * toward.powf(look.sun_glow.power) * amount.min(1.0)).clamp(0.0, 1.0);
    Vec3::from_array(colours.colour).lerp(Vec3::from_array(colours.sun_tint), g)
}

/// The colour a pixel of colour `dst` gets under the haze `amount` of colour `haze`: what the composite's blend
/// `dst * (1 - amount) + haze * amount` does.
pub fn blend(dst: Vec3, haze: Vec3, amount: f32) -> Vec3 {
    dst * (1.0 - amount) + haze * amount
}

/// The fog-of-war map the haze reads (the red channel, explored), kept apart from the terrain's own texture so
/// that the composite does not depend on the terrain's lifetime: [`crate::Renderer::set_fog`] writes both.
/// One texel per gameplay cell, like the terrain's; a 1 x 1 stand-in (not read) until the terrain is there.
pub struct HazeFog {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    sampler: wgpu::Sampler,
    size: (u32, u32),
    /// Whether a fog image was given since the terrain was set (the shader reads it only then).
    on: bool,
}

impl HazeFog {
    pub(crate) fn new(device: &wgpu::Device, size: (u32, u32)) -> HazeFog {
        let size = (size.0.max(1), size.1.max(1));
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("haze fog"),
            size: wgpu::Extent3d {
                width: size.0,
                height: size.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rg8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("haze fog sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        HazeFog {
            texture,
            view,
            sampler,
            size,
            on: false,
        }
    }

    pub(crate) fn size(&self) -> (u32, u32) {
        self.size
    }

    /// Writes the `Rg8` image of [`crate::fog::texels`] (the same bytes the terrain gets).
    pub(crate) fn write(&mut self, queue: &wgpu::Queue, texels: &[u8]) {
        queue.write_texture(
            self.texture.as_image_copy(),
            texels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(self.size.0 * 2),
                rows_per_image: Some(self.size.1),
            },
            wgpu::Extent3d {
                width: self.size.0,
                height: self.size.1,
                depth_or_array_layers: 1,
            },
        );
        self.on = true;
    }

    pub(crate) fn clear(&mut self) {
        self.on = false;
    }

    /// The `fog` field of [`HazeParams`].
    pub fn vector(&self) -> [f32; 4] {
        let cell = sf_math::render_bridge::METRES_PER_CELL;
        [
            f32::from(u8::from(self.on)),
            1.0 / (cell * self.size.0 as f32),
            1.0 / (cell * self.size.1 as f32),
            0.0,
        ]
    }

    pub(crate) fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub(crate) fn sampler(&self) -> &wgpu::Sampler {
        &self.sampler
    }
}

/// The bind group layout entries of the fog map and its sampler at `map` and `sampler`.
pub(crate) fn fog_entries(map: u32, sampler: u32) -> [wgpu::BindGroupLayoutEntry; 2] {
    [
        entry(
            map,
            wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
        ),
        entry(
            sampler,
            wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        ),
    ]
}

/// What the composite passes read of the haze besides the depth: its uniform, the fog map and the haze mask of the
/// scene pass (WP11.11k-2, [`crate::haze_mask`]). One struct, so the constructors take one argument for them.
#[derive(Clone, Copy)]
pub struct HazeBindings<'a> {
    pub params: &'a wgpu::Buffer,
    pub fog: &'a HazeFog,
    /// The resolved (single-sample) haze mask.
    pub mask: &'a wgpu::TextureView,
}

/// The bind group layout entries of the fog map, its sampler (5, 6) and the haze mask (7).
pub(crate) fn haze_entries() -> [wgpu::BindGroupLayoutEntry; 3] {
    let [map, sampler] = fog_entries(5, 6);
    [map, sampler, crate::ao::load_entry(7)]
}

/// Bind group entries of the haze uniform, the fog map and its sampler at the given bindings (the smoke's).
pub(crate) fn haze_resources<'a>(
    params: &'a wgpu::Buffer,
    fog: &'a HazeFog,
    bindings: (u32, u32, u32),
) -> [wgpu::BindGroupEntry<'a>; 3] {
    [
        wgpu::BindGroupEntry {
            binding: bindings.0,
            resource: params.as_entire_binding(),
        },
        wgpu::BindGroupEntry {
            binding: bindings.1,
            resource: wgpu::BindingResource::TextureView(fog.view()),
        },
        wgpu::BindGroupEntry {
            binding: bindings.2,
            resource: wgpu::BindingResource::Sampler(fog.sampler()),
        },
    ]
}

/// Bind group entries of the composite passes: the haze uniform (4), the fog map (5), its sampler (6) and the
/// mask (7).
pub(crate) fn composite_resources<'a>(haze: &HazeBindings<'a>) -> [wgpu::BindGroupEntry<'a>; 4] {
    let [params, map, sampler] = haze_resources(haze.params, haze.fog, (4, 5, 6));
    [
        params,
        map,
        sampler,
        wgpu::BindGroupEntry {
            binding: 7,
            resource: wgpu::BindingResource::TextureView(haze.mask),
        },
    ]
}

/// The haze-only pipeline of the composite pass: used where the occlusion is not recorded (it is off, or the
/// zoom is past its fade), reading the depth, the haze uniform and the fog map only.
pub struct HazeGpu {
    look: HazeLook,
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    /// The clear islands of the scene pass (WP11.11k-2, [`crate::haze_mask`]).
    island: wgpu::RenderPipeline,
}

impl HazeGpu {
    /// The pass for a scene drawn with `samples` samples, and the island pipeline of its scene pass (`island_layout`:
    /// the scene's globals at group 0). An invalid shader or pipeline comes back as the reason.
    pub(crate) fn new(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        samples: u32,
        haze: &HazeBindings,
        depth: &wgpu::TextureView,
        look: &HazeLook,
        island_layout: &wgpu::PipelineLayout,
    ) -> Result<HazeGpu, String> {
        let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
        let built = Self::build(device, hdr_format, samples > 1, haze, depth);
        let island = crate::haze_mask::build_island_pipeline(
            device,
            island_layout,
            hdr_format,
            crate::renderer::DEPTH_FORMAT,
            samples,
            look,
        );
        match (pollster::block_on(scope.pop()), island) {
            (Some(e), _) => Err(e.to_string()),
            (None, Err(e)) => Err(e),
            (None, Ok(island)) => {
                let (pipeline, group) = built;
                Ok(HazeGpu {
                    look: *look,
                    pipeline,
                    group,
                    island,
                })
            }
        }
    }

    fn build(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        multisampled: bool,
        haze: &HazeBindings,
        depth: &wgpu::TextureView,
    ) -> (wgpu::RenderPipeline, wgpu::BindGroup) {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("composite.wgsl (haze only)"),
            source: wgpu::ShaderSource::Wgsl(
                shader_source(crate::composite::COMPOSITE_SHADER, multisampled).into(),
            ),
        });
        let [fog_map, fog_sampler, mask] = haze_entries();
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("haze layout"),
            entries: &[
                depth_entry(1, multisampled),
                uniform_entry(4),
                fog_map,
                fog_sampler,
                mask,
            ],
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("haze pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let [params, map, sampler, mask] = composite_resources(haze);
        (
            fullscreen_pipeline(
                device,
                "haze",
                &pl,
                &module,
                "fs_haze_only",
                hdr_format,
                Some(crate::composite::BLEND),
            ),
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("haze"),
                layout: &layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(depth),
                    },
                    params,
                    map,
                    sampler,
                    mask,
                ],
            }),
        )
    }

    /// The pipeline of the clear islands.
    pub(crate) fn island_pipeline(&self) -> &wgpu::RenderPipeline {
        &self.island
    }

    pub fn look(&self) -> &HazeLook {
        &self.look
    }

    /// Records the haze-only composite over `hdr`. Returns 1.
    pub(crate) fn record(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        hdr: &wgpu::TextureView,
    ) -> u32 {
        run_pass(
            encoder,
            "haze",
            hdr,
            wgpu::LoadOp::Load,
            &self.pipeline,
            &self.group,
        );
        1
    }
}

#[cfg(test)]
mod tests;
