//! Soft, lit smoke and dust (WP11.11f, `docs/rules/smoke_look.md`). Presentation only.
//!
//! The smoke-class particles of the pool (`effects.rs`: everything that is not `glow`) become
//! [`SmokeInstance`]s ([`crate::effects::ParticlePool::emit_soft`]), which the renderer draws in **one**
//! instanced call (`assets/shaders/smoke.wgsl`) in a pass of its own after the scene pass, into the resolved
//! HDR target, so that the shader can read the scene's depth: a puff fades out where it meets the ground or a
//! model and is hidden behind them, whether the scene was drawn with 1 or 4 samples. A puff is a flipbook
//! frame on a card turned to the camera; the flipbook's normals are lit by the sun and the sky of the light in
//! force. The numbers are `assets/config/smoke_look.ron` ([`sf_data::smoke_look`]).
//!
//! The flipbook is the file of `tools/sf_fx_gen` (WP11.12f: RGB = baked normal, A = density, frames in a
//! grid) when the look names one and it is there and fits its manifest; otherwise [`Flipbook::placeholder`]
//! draws one from the numbers of the look, and [`Flipbook::load`] says why.

use std::path::Path;

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3, Vec4};
use serde::Deserialize;
use sf_data::smoke_look::{Placeholder, SmokeLook};

use crate::texture::BaseTexture;

/// The smoke shader. The token [`DEPTH_TOKEN`] stands for the type of the depth texture.
pub const SMOKE_SHADER: &str = include_str!("../../../assets/shaders/smoke.wgsl");

/// What `smoke.wgsl` has in the place of the depth texture's type.
pub const DEPTH_TOKEN: &str = "DEPTH_TEXTURE_TYPE";

/// The shader text for a scene drawn with `multisampled` depth or not.
pub fn shader_source(multisampled: bool) -> String {
    let ty = if multisampled {
        "texture_depth_multisampled_2d"
    } else {
        "texture_depth_2d"
    };
    SMOKE_SHADER.replace(DEPTH_TOKEN, ty)
}

/// One puff as the shader reads it: three `vec4` (48 bytes; the layout is at the top of `smoke.wgsl`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SmokeInstance {
    /// The middle in world metres, and the diameter in metres.
    pub position_size: [f32; 4],
    /// Linear colour (not premultiplied) and the alpha (the flipbook's density is multiplied in).
    pub tint: [f32; 4],
    /// The flipbook frame as a float, the card's angle (radians), a seed `0..1`, 0.
    pub anim: [f32; 4],
}

/// The uniform of the smoke pass: 7 `vec4` (112 bytes), the layout of `SmokeParams` in `smoke.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct SmokeParams {
    pub right: [f32; 4],
    pub up: [f32; 4],
    pub forward: [f32; 4],
    /// The depth terms `a`, `b` (view depth = `b / (z - a)`), `fade_m`, `thickness`.
    pub depth: [f32; 4],
    /// `sun`, `ambient`, `wrap`, `scatter`.
    pub light: [f32; 4],
    /// Frames across, down, in the book, and 1 when two frames are blended.
    pub flip: [f32; 4],
    /// 1 when the sun shadow darkens a puff, one texel of the flipbook (x, y), 0.
    pub extra: [f32; 4],
}

/// The camera's axes in the world, from a view-projection of the engine's camera (right-handed look-at,
/// Direct3D depth range): `(right, up, forward)`, unit vectors. A point `right` metres along `right`
/// moves to the right on the screen.
pub fn camera_axes(view_proj: Mat4) -> (Vec3, Vec3, Vec3) {
    let unit = |row: Vec4| row.truncate().normalize_or_zero();
    (
        unit(view_proj.row(0)),
        unit(view_proj.row(1)),
        unit(view_proj.row(3)),
    )
}

/// The terms `(a, b)` with which a depth-buffer value `z` of this camera is a view depth:
/// `w = b / (z - a)`, where `w` is the distance along the view axis. A point's clip depth is
/// `z * w = a * w + b` for `w = row3 . p`.
pub fn depth_terms(view_proj: Mat4) -> (f32, f32) {
    let (r2, r3) = (view_proj.row(2), view_proj.row(3));
    let w = r3.truncate();
    let a = r2.truncate().dot(w) / w.length_squared().max(1e-12);
    let b = r2.w - a * r3.w;
    (a, b)
}

/// Reusable scratch buffers for [`sort_back_to_front`]; avoids allocating after the first frame.
#[derive(Default)]
pub struct SortScratch {
    keys: Vec<(f32, u32)>,
    out: Vec<SmokeInstance>,
}

/// Sorts soft smoke puffs back to front (largest clip `w` first) using `view_proj`.
/// Equal depths keep their input order. Does not allocate after `scratch` has grown once,
/// and does not panic on `NaN` positions.
pub fn sort_back_to_front(
    puffs: &mut Vec<SmokeInstance>,
    view_proj: Mat4,
    scratch: &mut SortScratch,
) {
    let row = view_proj.row(3);
    scratch.keys.clear();
    scratch.out.clear();
    scratch
        .keys
        .reserve(puffs.len().saturating_sub(scratch.keys.capacity()));
    scratch
        .out
        .reserve(puffs.len().saturating_sub(scratch.out.capacity()));
    for (i, p) in puffs.iter().enumerate() {
        let pos = Vec3::new(p.position_size[0], p.position_size[1], p.position_size[2]);
        let w = row.dot(pos.extend(1.0));
        scratch.keys.push((w, i as u32));
    }
    scratch
        .keys
        .sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for &(_, i) in &scratch.keys {
        scratch.out.push(puffs[i as usize]);
    }
    std::mem::swap(puffs, &mut scratch.out);
}

/// The size and grid of a flipbook (what the shader needs of it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BookShape {
    pub width: u32,
    pub height: u32,
    pub cols: u32,
    pub rows: u32,
    pub frames: u32,
}

impl SmokeParams {
    /// The uniform for a frame: the camera of `view_proj`, the numbers of `look` and the flipbook's shape.
    pub fn new(view_proj: Mat4, look: &SmokeLook, book: BookShape) -> SmokeParams {
        let (right, up, forward) = camera_axes(view_proj);
        let (a, b) = depth_terms(view_proj);
        let v = |v: Vec3| [v.x, v.y, v.z, 0.0];
        SmokeParams {
            right: v(right),
            up: v(up),
            forward: v(forward),
            depth: [a, b, look.soft.fade_m, look.soft.thickness],
            light: [
                look.light.sun,
                look.light.ambient,
                look.light.wrap,
                look.light.scatter,
            ],
            flip: [
                book.cols as f32,
                book.rows as f32,
                book.frames as f32,
                f32::from(u8::from(look.motion.frame_blend)),
            ],
            extra: [
                f32::from(u8::from(look.light.shadowed)),
                1.0 / book.width as f32,
                1.0 / book.height as f32,
                0.0,
            ],
        }
    }
}

/// The flipbook frame of a puff at `t` of its life (`0..1`): the frames run over the whole life, the
/// fraction blends with the next frame.
pub fn frame_of(t: f32, frames: u32) -> f32 {
    t.clamp(0.0, 1.0) * (frames.saturating_sub(1)) as f32
}

/// The card's angle of a puff of `seed` (`0..1`) at `age` seconds: a turn from the seed, drifting.
pub fn angle_of(seed: f32, age: f32, spin_rad_s: f32) -> f32 {
    seed * std::f32::consts::TAU + spin_rad_s * age
}

/// The flipbook: RGBA8 (not sRGB: RGB is a normal, A the density), frames in rows.
#[derive(Clone, Debug)]
pub struct Flipbook {
    pub width: u32,
    pub height: u32,
    /// Frames across and down.
    pub cols: u32,
    pub rows: u32,
    /// Frames in the book (at most `cols * rows`), row by row.
    pub frames: u32,
    /// `width * height * 4` bytes.
    pub rgba: Vec<u8>,
}

#[derive(Deserialize)]
struct FlipbookFile {
    name: String,
    size: (u32, u32),
    frame_px: u32,
    grid: (u32, u32),
    frames: u32,
}

#[derive(Deserialize)]
struct ManifestFile {
    flipbooks: Vec<FlipbookFile>,
}

impl Flipbook {
    /// The size and the grid.
    pub fn shape(&self) -> BookShape {
        BookShape {
            width: self.width,
            height: self.height,
            cols: self.cols,
            rows: self.rows,
            frames: self.frames,
        }
    }

    /// Reads a PNG and the entry `name` of the manifest's `flipbooks` and checks them against each other:
    /// the picture's size is the manifest's and the grid's, and the frames fit in the grid.
    pub fn from_parts(png: &[u8], manifest: &str, name: &str) -> Result<Flipbook, String> {
        let file: ManifestFile = ron::from_str(manifest).map_err(|e| format!("manifest: {e}"))?;
        let entry = file
            .flipbooks
            .into_iter()
            .find(|f| f.name == name)
            .ok_or_else(|| format!("the manifest has no flipbook named {name}"))?;
        let base = BaseTexture::decode(png, Some("image/png")).map_err(|e| format!("png: {e}"))?;
        if (base.width(), base.height()) != entry.size {
            return Err(format!(
                "the picture is {} x {} but the manifest says {} x {}",
                base.width(),
                base.height(),
                entry.size.0,
                entry.size.1
            ));
        }
        let (cols, rows) = entry.grid;
        if cols == 0
            || rows == 0
            || entry.frame_px == 0
            || cols.checked_mul(entry.frame_px) != Some(base.width())
            || rows.checked_mul(entry.frame_px) != Some(base.height())
        {
            return Err(format!(
                "the grid {cols} x {rows} of {} px does not fill {} x {}",
                entry.frame_px,
                base.width(),
                base.height()
            ));
        }
        if entry.frames == 0 || entry.frames > cols * rows {
            return Err(format!(
                "{} frames do not fit a grid of {cols} x {rows}",
                entry.frames
            ));
        }
        let book = Flipbook {
            width: base.width(),
            height: base.height(),
            cols,
            rows,
            frames: entry.frames,
            rgba: base.rgba().to_vec(),
        };
        book.check()?;
        Ok(book)
    }

    /// The checks every flipbook passes, also run on the placeholder by a test.
    pub fn check(&self) -> Result<(), String> {
        if self.cols == 0
            || self.rows == 0
            || self.frames == 0
            || self.frames > self.cols * self.rows
        {
            return Err("the grid and the frames do not agree".to_owned());
        }
        if !self.width.is_multiple_of(self.cols) || !self.height.is_multiple_of(self.rows) {
            return Err("the picture is not a whole number of frames".to_owned());
        }
        if self.rgba.len() != self.width as usize * self.height as usize * 4 {
            return Err("the picture has the wrong number of bytes".to_owned());
        }
        Ok(())
    }

    /// The flipbook `look` names under `assets`, or the placeholder and the reason for it: the look names
    /// none, a file cannot be read, or the files do not agree. (`None` for the reason when the look names
    /// no file.)
    pub fn load(look: &SmokeLook, assets: &Path) -> (Flipbook, Option<String>) {
        let Some(files) = &look.atlas else {
            return (Flipbook::placeholder(&look.placeholder), None);
        };
        let read = || -> Result<Flipbook, String> {
            let png = std::fs::read(assets.join(&files.png))
                .map_err(|e| format!("{}: {e}", files.png))?;
            let manifest = std::fs::read_to_string(assets.join(&files.manifest))
                .map_err(|e| format!("{}: {e}", files.manifest))?;
            Flipbook::from_parts(&png, &manifest, &files.flipbook)
        };
        match read() {
            Ok(book) => (book, None),
            Err(why) => (Flipbook::placeholder(&look.placeholder), Some(why)),
        }
    }

    /// The placeholder: `grid` x `grid` frames of lumpy clouds that grow and thin out over the frames,
    /// with a baked normal and a density, from the numbers of the look. Value noise with its own hash, so
    /// the picture is the same on every machine (the only float functions are `sqrt` and the basic ones).
    pub fn placeholder(p: &Placeholder) -> Flipbook {
        let (grid, px) = (p.grid, p.frame_px);
        let size = grid * px;
        let frames = grid * grid;
        let mut rgba = vec![0u8; size as usize * size as usize * 4];
        for texel in rgba.chunks_exact_mut(4) {
            texel.copy_from_slice(&[128, 128, 255, 0]);
        }
        for f in 0..frames {
            let t = if frames > 1 {
                f as f32 / (frames - 1) as f32
            } else {
                0.0
            };
            let (col, row) = (f % grid, f / grid);
            for y in 0..px {
                for x in 0..px {
                    let u = (x as f32 + 0.5) / px as f32 * 2.0 - 1.0;
                    let v = 1.0 - (y as f32 + 0.5) / px as f32 * 2.0;
                    let step = 2.0 / px as f32;
                    let h = |u: f32, v: f32| puff_height(u, v, t, p.seed);
                    let height = h(u, v);
                    // The normal from the slope of the height: x to the right, y up, z to the camera.
                    let dx = (h(u + step, v) - h(u - step, v)) / (2.0 * step);
                    let dy = (h(u, v + step) - h(u, v - step)) / (2.0 * step);
                    let k = 0.9;
                    let len = ((k * dx) * (k * dx) + (k * dy) * (k * dy) + 1.0).sqrt();
                    let n = [-k * dx / len, -k * dy / len, 1.0 / len];
                    let enc = |c: f32| ((c * 0.5 + 0.5).clamp(0.0, 1.0) * 255.0).round() as u8;
                    // Density: the height itself, so the middle is thick and the rim is thin.
                    let density = (height * 1.6).clamp(0.0, 1.0);
                    let alpha = (density * 255.0).round() as u8;
                    let at = (((row * px + y) * size + col * px + x) * 4) as usize;
                    let (nx, ny, nz) = if alpha == 0 {
                        (128, 128, 255)
                    } else {
                        (enc(n[0]), enc(n[1]), enc(n[2]))
                    };
                    rgba[at..at + 4].copy_from_slice(&[nx, ny, nz, alpha]);
                }
            }
        }
        Flipbook {
            width: size,
            height: size,
            cols: grid,
            rows: grid,
            frames,
            rgba,
        }
    }
}

/// The height of the placeholder cloud at `(u, v)` (`-1..1`) at `t` of the flipbook (`0..1`): a ball with a
/// lumpy edge that grows and frays over time; 0 outside it.
fn puff_height(u: f32, v: f32, t: f32, seed: u32) -> f32 {
    let d = (u * u + v * v).sqrt();
    let lump = fbm(u * 2.2 + t * 1.3, v * 2.2 - t * 0.9, seed);
    let radius = (0.5 + 0.22 * t + (lump - 0.5) * (0.3 + 0.1 * t)).clamp(0.2, 0.82);
    let body = ((radius - d) / radius).clamp(0.0, 1.0);
    // Nothing reaches the frame's edge, so a frame does not bleed into its neighbour.
    let window = ((0.97 - d) / 0.1).clamp(0.0, 1.0);
    // The cloud thins out as it ages.
    body.sqrt() * window * (0.55 + 0.45 * lump) * (1.0 - 0.45 * t)
}

fn lattice(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9e37_79b1)
        ^ (y as u32).wrapping_mul(0x85eb_ca6b)
        ^ seed.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297a_2d39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (ix, iy) = (x0 as i32, y0 as i32);
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sy) = (smooth(fx), smooth(fy));
    let top = lattice(ix, iy, seed) + (lattice(ix + 1, iy, seed) - lattice(ix, iy, seed)) * sx;
    let bottom = lattice(ix, iy + 1, seed)
        + (lattice(ix + 1, iy + 1, seed) - lattice(ix, iy + 1, seed)) * sx;
    top + (bottom - top) * sy
}

/// Three octaves of value noise, `0..1`.
fn fbm(x: f32, y: f32, seed: u32) -> f32 {
    (noise(x, y, seed) * 4.0
        + noise(x * 2.0, y * 2.0, seed + 1) * 2.0
        + noise(x * 4.0, y * 4.0, seed + 2))
        / 7.0
}

const SMOKE_ATTRS: [wgpu::VertexAttribute; 3] =
    wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4];

/// The format of the flipbook on the GPU: not sRGB, RGB is a normal.
pub const FLIPBOOK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The layout of group 1: the parameters, the flipbook and its sampler.
pub(crate) fn book_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    };
    let both = wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT;
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("smoke book layout"),
        entries: &[
            entry(
                0,
                both,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
            ),
            entry(
                1,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                2,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
        ],
    })
}

/// The layout of group 2: the scene's depth, multisampled or not, then the haze (WP11.11k): its uniform, the
/// fog map and the map's sampler.
pub(crate) fn depth_layout(device: &wgpu::Device, multisampled: bool) -> wgpu::BindGroupLayout {
    let [fog_map, fog_sampler] = crate::haze::fog_entries(2, 3);
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("smoke depth layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled,
                },
                count: None,
            },
            crate::ao::uniform_entry(1),
            fog_map,
            fog_sampler,
        ],
    })
}

/// The flipbook on the GPU, with the parameter buffer: returns them and the bind group of group 1.
pub(crate) fn book_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    params: &wgpu::Buffer,
    book: &Flipbook,
) -> Result<wgpu::BindGroup, String> {
    book.check()?;
    let max = device.limits().max_texture_dimension_2d;
    if book.width > max || book.height > max {
        return Err(format!(
            "the flipbook is {} x {} and the GPU takes {max}",
            book.width, book.height
        ));
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("smoke flipbook"),
        size: wgpu::Extent3d {
            width: book.width,
            height: book.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FLIPBOOK_FORMAT,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &book.rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(book.width * 4),
            rows_per_image: Some(book.height),
        },
        wgpu::Extent3d {
            width: book.width,
            height: book.height,
            depth_or_array_layers: 1,
        },
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("smoke flipbook sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        ..Default::default()
    });
    Ok(device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("smoke book bind group"),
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
    }))
}

/// The bind group of group 2 over the scene's depth view and the haze's uniform and fog map.
pub(crate) fn depth_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    depth: &wgpu::TextureView,
    haze: &wgpu::Buffer,
    fog: &crate::haze::HazeFog,
) -> wgpu::BindGroup {
    let [params, map, sampler] = crate::haze::haze_resources(haze, fog, (1, 2, 3));
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("smoke depth bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(depth),
            },
            params,
            map,
            sampler,
        ],
    })
}

/// The smoke pipeline: one instance per puff over a shared quad index list, premultiplied alpha blending
/// into the single-sample HDR target, no depth attachment (the shader reads the depth and fades).
pub(crate) fn build_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    wgsl: &str,
    format: wgpu::TextureFormat,
) -> Result<wgpu::RenderPipeline, String> {
    let scope = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("smoke.wgsl"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("smoke pipeline"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<SmokeInstance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &SMOKE_ATTRS,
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
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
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

#[cfg(test)]
mod tests;
