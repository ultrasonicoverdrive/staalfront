//! The built-in test scene, the placeholder camera and the lighting setup.

use bytemuck::{Pod, Zeroable};
use glam::camera::rh;
use glam::{Mat4, Vec3};
use sf_data::light_look::LightParams;

/// Which placeholder mesh an object uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
pub enum MeshKind {
    Plane,
    Cube,
    Pyramid,
    Cylinder,
    Cone,
}

impl MeshKind {
    pub const ALL: [MeshKind; 5] = [
        MeshKind::Plane,
        MeshKind::Cube,
        MeshKind::Pyramid,
        MeshKind::Cylinder,
        MeshKind::Cone,
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

/// Per-instance GPU data: model matrix (column major) and linear RGB color.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Instance {
    pub model: [[f32; 4]; 4],
    pub color: [f32; 4],
}

/// One object of the scene.
#[derive(Clone, Copy, Debug)]
pub struct SceneObject {
    pub mesh: MeshKind,
    pub transform: Mat4,
    /// Linear RGB.
    pub color: [f32; 3],
}

impl SceneObject {
    pub fn instance(&self) -> Instance {
        Instance {
            model: self.transform.to_cols_array_2d(),
            color: [self.color[0], self.color[1], self.color[2], 1.0],
        }
    }
}

/// Directional light plus hemisphere ambient light (colors are linear RGB).
///
/// The ambient light a surface receives is `ambient_ground + (ambient - ambient_ground) * h` with
/// `h = normal.y * 0.5 + 0.5` ([`Lighting::ambient_for`], the same formula as `scene.wgsl` and
/// `terrain.wgsl`): `ambient` (the sky) for a face looking straight up, `ambient_ground` for one looking
/// straight down. The default has the same colour for both, which is the flat ambient of before WP11.11b.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lighting {
    /// Direction the light travels in (from the light into the scene).
    pub direction: Vec3,
    pub color: Vec3,
    /// The sky: ambient light of a surface facing up.
    pub ambient: Vec3,
    /// The ground: ambient light of a surface facing down.
    pub ambient_ground: Vec3,
    /// Saturation of the team colour in the world, 0..=1 (1 = the player colour as it is).
    pub team_saturation: f32,
    /// Brightness factor of the team colour in the world.
    pub team_value: f32,
    /// The light a lit window pane adds, linear RGB (WP11.11r); zero = dark glass.
    pub window_glow: Vec3,
    /// The share of window panes that are lit, 0..=1.
    pub window_share: f32,
    /// Half width of the dark mullions across an opening without a painted frame, as a share of the pane.
    pub window_bar: f32,
    /// How much of such an opening's light is gone at its foot, 0..=1.
    pub window_falloff: f32,
    /// The factor on the glow in such an opening.
    pub window_opening: f32,
    /// The distance of its uprights from the sides and the height of its crossbar, shares of the pane.
    pub window_upright: f32,
    pub window_transom: f32,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            direction: Vec3::new(0.5, -0.8, 0.4),
            color: Vec3::new(0.85, 0.82, 0.75),
            ambient: Vec3::new(0.22, 0.25, 0.30),
            ambient_ground: Vec3::new(0.22, 0.25, 0.30),
            team_saturation: 1.0,
            team_value: 1.0,
            window_glow: Vec3::ZERO,
            window_share: 0.0,
            window_bar: 0.0,
            window_falloff: 0.0,
            window_opening: 0.0,
            window_upright: 0.0,
            window_transom: 0.0,
        }
    }
}

impl Lighting {
    /// The light of a preset of `light_look.ron`.
    pub fn from_params(p: &LightParams) -> Self {
        Self {
            direction: Vec3::from_array(p.sun_direction),
            color: Vec3::from_array(p.sun_color),
            ambient: Vec3::from_array(p.sky),
            ambient_ground: Vec3::from_array(p.ground),
            team_saturation: p.team_saturation,
            team_value: p.team_value,
            window_glow: p.windows.map_or(Vec3::ZERO, |w| Vec3::from_array(w.glow)),
            window_share: p.windows.map_or(0.0, |w| w.share),
            window_bar: p.windows.map_or(0.0, |w| w.bar),
            window_falloff: p.windows.map_or(0.0, |w| w.falloff),
            window_opening: p.windows.map_or(0.0, |w| w.opening),
            window_upright: p.windows.map_or(0.0, |w| w.upright),
            window_transom: p.windows.map_or(0.0, |w| w.transom),
        }
    }

    /// The ambient light of a surface whose unit normal has the up-component `normal_y`.
    pub fn ambient_for(&self, normal_y: f32) -> Vec3 {
        let h = normal_y.clamp(-1.0, 1.0) * 0.5 + 0.5;
        self.ambient_ground + (self.ambient - self.ambient_ground) * h
    }

    /// All the light a surface with this unit normal receives: ambient plus the sun times
    /// `max(n . to_sun, 0)`. The CPU copy of the `lit` of `scene.wgsl` and `terrain.wgsl`.
    pub fn lit(&self, normal: Vec3) -> Vec3 {
        let to_light = (-self.direction).normalize_or_zero();
        self.ambient_for(normal.y) + self.color * normal.dot(to_light).max(0.0)
    }

    /// A team colour as the world shows it: saturation about its luminance, then the brightness
    /// factor. The CPU copy of `mute_team` in `scene.wgsl`; with saturation 1 and value 1 it is the
    /// colour unchanged, bit for bit.
    pub fn mute_team(&self, c: Vec3) -> Vec3 {
        if self.team_saturation == 1.0 && self.team_value == 1.0 {
            return c;
        }
        let l = c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
        (Vec3::splat(l) + (c - Vec3::splat(l)) * self.team_saturation) * self.team_value
    }
}

/// Fixed placeholder view and projection. WP1.5 replaces this with the real
/// camera; until then the view looks north (-Z) at the scene from the south (+Z, +X is east/right),
/// from above at about 45 degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaceholderCamera {
    pub eye: Vec3,
    pub target: Vec3,
    pub fov_y_radians: f32,
}

impl Default for PlaceholderCamera {
    fn default() -> Self {
        Self {
            eye: Vec3::new(0.0, 9.0, 9.5),
            target: Vec3::new(0.0, 0.3, -0.5),
            fov_y_radians: 45_f32.to_radians(),
        }
    }
}

impl PlaceholderCamera {
    /// View-projection matrix with wgpu clip space (depth `0..1`).
    pub fn view_proj(&self, aspect: f32) -> Mat4 {
        let view = rh::view::look_at_mat4(self.eye, self.target, Vec3::Y);
        // wgpu/WebGPU clip space: depth 0..1, Y up.
        let proj = rh::proj::directx::perspective(self.fov_y_radians, aspect.max(1e-3), 0.1, 200.0);
        proj * view
    }
}

/// Ground plane, two cubes and a pyramid, each in its own hue so a wrong
/// color is easy to see in the screenshot test.
pub fn test_scene() -> Vec<SceneObject> {
    let at = |x: f32, z: f32, yaw_deg: f32, scale: Vec3| {
        Mat4::from_translation(Vec3::new(x, 0.0, z))
            * Mat4::from_rotation_y(yaw_deg.to_radians())
            * Mat4::from_scale(scale)
    };
    vec![
        SceneObject {
            mesh: MeshKind::Plane,
            transform: Mat4::from_scale(Vec3::new(14.0, 1.0, 14.0)),
            color: [0.10, 0.28, 0.08],
        },
        SceneObject {
            mesh: MeshKind::Cube,
            transform: at(-2.4, 0.0, 20.0, Vec3::splat(1.6)),
            color: [0.80, 0.08, 0.06],
        },
        SceneObject {
            mesh: MeshKind::Cube,
            transform: at(0.8, -2.2, -15.0, Vec3::splat(1.1)),
            color: [0.06, 0.15, 0.80],
        },
        SceneObject {
            mesh: MeshKind::Pyramid,
            transform: at(2.8, 0.6, 0.0, Vec3::new(1.8, 2.0, 1.8)),
            color: [0.85, 0.65, 0.05],
        },
    ]
}

/// Ground-plane position of the magenta landmark in [`world_scene`] (metres).
pub const WORLD_MARKER: (f32, f32) = (150.0, 90.0);

/// Placeholder world for the camera: a `size` x `size` m ground (checkerboard
/// of 8 m tiles) plus [`world_markers`] on flat ground.
pub fn world_scene(size: u32) -> Vec<SceneObject> {
    let s = size as f32;
    let tile = |x: f32, z: f32, w: f32, h: f32, y: f32, color: [f32; 3]| SceneObject {
        mesh: MeshKind::Plane,
        transform: Mat4::from_translation(Vec3::new(x, y, z))
            * Mat4::from_scale(Vec3::new(w, 1.0, h)),
        color,
    };
    let mut out = vec![tile(s / 2.0, s / 2.0, s, s, 0.0, [0.07, 0.20, 0.06])];
    let tiles = size / 8;
    for tz in 0..tiles {
        for tx in 0..tiles {
            if (tx + tz) % 2 == 0 {
                out.push(tile(
                    tx as f32 * 8.0 + 4.0,
                    tz as f32 * 8.0 + 4.0,
                    8.0,
                    8.0,
                    0.02,
                    [0.10, 0.27, 0.08],
                ));
            }
        }
    }
    out.extend(world_markers(size, |_, _| 0.0));
    out
}

/// The landmarks of [`world_scene`] without the ground: a grid of colored 2 m
/// pillars every 16 m (hue by position, so scale and direction are readable
/// at every zoom) and a few landmarks: a tank-sized block and a pyramid at
/// the centre and a magenta marker at [`WORLD_MARKER`]. `ground(x, z)` gives
/// the terrain height under a point; each object stands on it (sampled at its
/// centre, so on a slope one side may sink in or float a little).
pub fn world_markers(size: u32, ground: impl Fn(f32, f32) -> f32) -> Vec<SceneObject> {
    let s = size as f32;
    let block = |x: f32, z: f32, scale: Vec3, color: [f32; 3]| SceneObject {
        mesh: MeshKind::Cube,
        transform: Mat4::from_translation(Vec3::new(x, ground(x, z), z)) * Mat4::from_scale(scale),
        color,
    };
    let mut out = Vec::new();
    let cells = size / 16;
    for gz in 0..cells {
        for gx in 0..cells {
            let (fx, fz) = (gx as f32 / cells as f32, gz as f32 / cells as f32);
            out.push(block(
                gx as f32 * 16.0 + 8.0,
                gz as f32 * 16.0 + 8.0,
                Vec3::new(2.0, 1.5 + 3.0 * fz, 2.0),
                [
                    0.15 + 0.7 * fx,
                    0.25 + 0.2 * (1.0 - fx) * fz,
                    0.85 - 0.7 * fx,
                ],
            ));
        }
    }
    let c = s / 2.0;
    out.push(block(c, c, Vec3::new(6.0, 2.2, 3.2), [0.80, 0.08, 0.06]));
    let (px, pz) = (c + 10.0, c - 6.0);
    out.push(SceneObject {
        mesh: MeshKind::Pyramid,
        transform: Mat4::from_translation(Vec3::new(px, ground(px, pz), pz))
            * Mat4::from_scale(Vec3::new(5.0, 6.0, 5.0)),
        color: [0.85, 0.65, 0.05],
    });
    out.push(block(
        WORLD_MARKER.0,
        WORLD_MARKER.1,
        Vec3::new(8.0, 5.0, 8.0),
        [0.85, 0.05, 0.85],
    ));
    out
}

/// GPU uniform block, mirrors `Globals` in `scene.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Globals {
    pub view_proj: [[f32; 4]; 4],
    /// Unit vector from the surface towards the light.
    pub light_dir: [f32; 4],
    pub light_color: [f32; 4],
    /// The sky ambient (a surface facing up).
    pub ambient: [f32; 4],
    /// The ground ambient (a surface facing down), WP11.11b.
    pub ambient_ground: [f32; 4],
    /// x: team colour saturation, y: team colour brightness factor (WP11.11b).
    pub team: [f32; 4],
    /// World to the sun shadow map's clip space (WP11.11c); unused while `shadow[0]` is 0.
    pub shadow_view_proj: [[f32; 4]; 4],
    /// The sun shadow (WP11.11c): x strength (0 = off, the shaders then skip the map), y filter tap
    /// spacing in texels, z one texel in map units (1 / size), w normal offset in metres.
    pub shadow: [f32; 4],
    /// The wind of the frame (WP11.11g, [`crate::foliage::WindFrame`]): all zero = calm.
    pub wind: [f32; 4],
    pub wind2: [f32; 4],
    pub wind3: [f32; 4],
    /// The camera position in the world (xyz) and 1 in `w` when the surface shading is on (WP11.11h,
    /// [`crate::surface::eye_field`]); all zero = off.
    pub eye: [f32; 4],
    /// The surface look (WP11.11h, [`crate::surface::surface_fields`]): normal strength, sun specular,
    /// ambient specular, roughness floor.
    pub surface: [f32; 4],
    /// x: the specular anti-aliasing share; y, z, w: the glow factor, upright and crossbar of a window
    /// opening without a painted frame (WP11.11r).
    pub surface2: [f32; 4],
    /// The sun shadow on the ground (WP11.18a): x strength, y radius of the disc filter in texels, z 1 when the
    /// ground has numbers of its own (0 = the shaders take `shadow` for it), w 0.
    pub shadow2: [f32; 4],
}

impl Globals {
    pub fn new(view_proj: Mat4, lighting: &Lighting) -> Self {
        let to_light = (-lighting.direction).normalize_or_zero();
        Self {
            view_proj: view_proj.to_cols_array_2d(),
            light_dir: to_light.extend(lighting.window_falloff).to_array(),
            light_color: lighting.color.extend(lighting.window_glow.x).to_array(),
            ambient: lighting.ambient.extend(lighting.window_glow.y).to_array(),
            ambient_ground: lighting
                .ambient_ground
                .extend(lighting.window_glow.z)
                .to_array(),
            team: [
                lighting.team_saturation,
                lighting.team_value,
                lighting.window_share,
                lighting.window_bar,
            ],
            shadow_view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            shadow: [0.0; 4],
            wind: [0.0; 4],
            wind2: [0.0; 4],
            wind3: [0.0; 4],
            eye: [0.0; 4],
            surface: [0.0; 4],
            surface2: [
                0.0,
                lighting.window_opening,
                lighting.window_upright,
                lighting.window_transom,
            ],
            shadow2: [0.0; 4],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_center_projects_inside_clip_volume() {
        let cam = PlaceholderCamera::default();
        let clip = cam.view_proj(1.0) * Vec3::new(0.0, 0.5, 0.0).extend(1.0);
        let ndc = clip.truncate() / clip.w;
        assert!(ndc.x.abs() < 1.0 && ndc.y.abs() < 1.0);
        assert!((0.0..1.0).contains(&ndc.z));
    }

    #[test]
    fn the_window_glow_of_the_dusk_preset_reaches_the_globals() {
        let look = sf_data::light_look::LightLook::embedded();
        let dusk = look.preset("dusk").expect("dusk");
        let g = Globals::new(Mat4::IDENTITY, &Lighting::from_params(&dusk.light));
        let glow = [g.light_color[3], g.ambient[3], g.ambient_ground[3]];
        assert_eq!(glow, [0.72, 0.38, 0.10]);
        assert_eq!(g.team[2..], [0.65, 0.03]);
        assert_eq!(g.light_dir[3], 0.7);
        assert_eq!(g.surface2[1..], [0.17, 0.33, 0.68]);
    }

    #[test]
    fn globals_light_points_towards_the_light() {
        let g = Globals::new(Mat4::IDENTITY, &Lighting::default());
        // The light travels downwards, so towards-light has positive y.
        assert!(g.light_dir[1] > 0.0);
        let len = (g.light_dir[0].powi(2) + g.light_dir[1].powi(2) + g.light_dir[2].powi(2)).sqrt();
        assert!((len - 1.0).abs() < 1e-5);
    }

    // A light with a sun of zero strength, so that only the ambient shows.
    fn ambient_only() -> Lighting {
        Lighting {
            color: Vec3::ZERO,
            ambient: Vec3::new(0.8, 0.4, 0.2),
            ambient_ground: Vec3::new(0.2, 0.4, 0.8),
            ..Lighting::default()
        }
    }

    #[test]
    fn a_face_looking_up_gets_the_sky_and_one_looking_down_the_ground() {
        let l = ambient_only();
        let near = |got: [f32; 3], want: [f32; 3]| {
            for (g, w) in got.iter().zip(want) {
                assert!((g - w).abs() < 1e-6, "{got:?} is not {want:?}");
            }
        };
        near(l.lit(Vec3::Y).to_array(), [0.8, 0.4, 0.2]);
        near(l.lit(Vec3::NEG_Y).to_array(), [0.2, 0.4, 0.8]);
        // Sideways: half and half.
        let side = l.lit(Vec3::X).to_array();
        for (got, want) in side.iter().zip([0.5, 0.4, 0.5]) {
            assert!((got - want).abs() < 1e-6, "{side:?}");
        }
        // Between: the blend by the up-component, 0.75 of the way to the sky at n.y = 0.5.
        let tilted = l.lit(Vec3::new(0.866_025_4, 0.5, 0.0)).to_array();
        for (got, want) in tilted.iter().zip([0.65, 0.4, 0.35]) {
            assert!((got - want).abs() < 1e-5, "{tilted:?}");
        }
    }

    #[test]
    fn the_default_light_has_the_flat_ambient_of_before_the_hemisphere() {
        let l = Lighting::default();
        assert_eq!(l.ambient, l.ambient_ground);
        for n in [
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::X,
            Vec3::new(0.3, 0.5, 0.8).normalize(),
        ] {
            assert_eq!(l.ambient_for(n.y), Vec3::new(0.22, 0.25, 0.30), "{n:?}");
        }
        assert_eq!((l.team_saturation, l.team_value), (1.0, 1.0));
        let g = Globals::new(Mat4::IDENTITY, &l);
        assert_eq!(g.ambient, g.ambient_ground);
        assert_eq!(g.team[..2], [1.0, 1.0]);
    }

    #[test]
    fn the_sun_adds_to_the_ambient_by_the_cosine_and_not_below_the_horizon_of_the_face() {
        let l = Lighting::default();
        let to_sun = (-l.direction).normalize();
        let up = l.lit(Vec3::Y);
        assert!((up - (l.ambient + l.color * to_sun.y)).abs().max_element() < 1e-6);
        // A face turned away from the sun gets the ambient alone.
        let away = l.lit(-to_sun);
        assert!((away - l.ambient_for(-to_sun.y)).abs().max_element() < 1e-6);
    }

    #[test]
    fn the_team_colour_is_muted_about_its_luminance_and_untouched_at_full_strength() {
        let c = Vec3::new(0.8, 0.1, 0.1);
        assert_eq!(Lighting::default().mute_team(c), c, "bit for bit");
        let l = Lighting {
            team_saturation: 0.5,
            team_value: 0.8,
            ..Lighting::default()
        };
        let lum = 0.8 * 0.2126 + 0.1 * 0.7152 + 0.1 * 0.0722;
        let want = (Vec3::splat(lum) + (c - Vec3::splat(lum)) * 0.5) * 0.8;
        assert!((l.mute_team(c) - want).abs().max_element() < 1e-6);
        // Saturation 0 is the grey of the colour, scaled.
        let grey = Lighting {
            team_saturation: 0.0,
            ..Lighting::default()
        };
        let g = grey.mute_team(c);
        assert!((g.x - g.y).abs() < 1e-6 && (g.y - g.z).abs() < 1e-6);
    }

    #[test]
    fn a_light_preset_becomes_the_lighting_the_game_uses() {
        let look = sf_data::light_look::LightLook::embedded();
        let n = Lighting::from_params(&look.preset("neutral").unwrap().light);
        assert_eq!(n, Lighting::default(), "neutral is the renderer default");
        let day = Lighting::from_params(&look.preset("day").unwrap().light);
        assert_eq!(day.ambient_ground, Vec3::new(0.12, 0.11, 0.10));
        assert_eq!(day.ambient, Vec3::new(0.22, 0.25, 0.30));
        assert_eq!((day.team_saturation, day.team_value), (0.9, 0.95));
        assert_eq!(day.direction, Vec3::new(0.5, -0.8, 0.4));
    }

    /// The members of `Globals`, in order, with the bytes of their WGSL types: what the Rust struct
    /// holds (WP11.11h pins it so that a new member cannot reach one shader copy and miss another).
    const GLOBALS: [(&str, u32); 15] = [
        ("view_proj", 64),
        ("light_dir", 16),
        ("light_color", 16),
        ("ambient", 16),
        ("ambient_ground", 16),
        ("team", 16),
        ("shadow_view_proj", 64),
        ("shadow", 16),
        ("wind", 16),
        ("wind2", 16),
        ("wind3", 16),
        ("eye", 16),
        ("surface", 16),
        ("surface2", 16),
        ("shadow2", 16),
    ];

    /// `(name, bytes)` of the members of the `Globals` struct of a shader text.
    fn shader_globals(wgsl: &str) -> Vec<(String, u32)> {
        let at = wgsl.find("struct Globals {").expect("struct Globals") + "struct Globals {".len();
        let end = wgsl[at..].find("};").unwrap();
        wgsl[at..at + end]
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//"))
            .map(|l| {
                let (name, ty) = l.trim_end_matches(',').split_once(':').expect("member");
                let bytes = match ty.trim() {
                    "mat4x4<f32>" => 64,
                    "vec4<f32>" => 16,
                    other => panic!("a Globals member of type {other}"),
                };
                (name.trim().to_owned(), bytes)
            })
            .collect()
    }

    #[test]
    fn every_shader_copy_of_globals_is_the_rust_struct_or_a_prefix_of_it() {
        let rust: Vec<(String, u32)> = GLOBALS.iter().map(|(n, b)| ((*n).to_owned(), *b)).collect();
        assert_eq!(
            rust.iter().map(|(_, b)| *b as usize).sum::<usize>(),
            std::mem::size_of::<Globals>(),
            "the member list is the Rust struct"
        );
        // The six shaders that read the sun shadow, the wind or the eye carry the whole struct; the
        // six that read only the first four members (the light) carry that prefix, which a bigger
        // uniform buffer satisfies. Every one of the twelve is listed, so a thirteenth shader with a copy
        // has to be added here.
        let full = [
            ("scene", include_str!("../../../assets/shaders/scene.wgsl")),
            (
                "terrain",
                include_str!("../../../assets/shaders/terrain.wgsl"),
            ),
            ("decal", include_str!("../../../assets/shaders/decal.wgsl")),
            ("smoke", include_str!("../../../assets/shaders/smoke.wgsl")),
            (
                "sprite",
                include_str!("../../../assets/shaders/sprite.wgsl"),
            ),
            ("tufts", include_str!("../../../assets/shaders/tufts.wgsl")),
            ("water", include_str!("../../../assets/shaders/water.wgsl")),
        ];
        let prefix = [
            (
                "cell_overlay",
                include_str!("../../../assets/shaders/cell_overlay.wgsl"),
            ),
            (
                "effect",
                include_str!("../../../assets/shaders/effect.wgsl"),
            ),
            ("icon", include_str!("../../../assets/shaders/icon.wgsl")),
            (
                "shadow",
                include_str!("../../../assets/shaders/shadow.wgsl"),
            ),
            (
                "haze_island",
                include_str!("../../../assets/shaders/haze_island.wgsl"),
            ),
            ("gizmo", include_str!("../../../assets/shaders/gizmo.wgsl")),
        ];
        for (name, text) in full {
            assert_eq!(
                shader_globals(&text.replace("\r\n", "\n")),
                rust,
                "{name}.wgsl"
            );
        }
        for (name, text) in prefix {
            let got = shader_globals(&text.replace("\r\n", "\n"));
            assert_eq!(got[..], rust[..got.len()], "{name}.wgsl is a prefix");
            assert_eq!(got.len(), 4, "{name}.wgsl reads the light only");
        }
        // Every shader file that declares `Globals` is in one of the two lists.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/shaders");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            if text.contains("struct Globals {") {
                let stem = path.file_stem().unwrap().to_str().unwrap().to_owned();
                assert!(
                    full.iter().chain(prefix.iter()).any(|(n, _)| *n == stem),
                    "{stem}.wgsl has a Globals copy that no test lists"
                );
            }
        }
    }

    #[test]
    fn the_sun_visibility_is_one_text_in_every_shader_that_has_it() {
        let texts = [
            include_str!("../../../assets/shaders/scene.wgsl"),
            include_str!("../../../assets/shaders/terrain.wgsl"),
            include_str!("../../../assets/shaders/decal.wgsl"),
            include_str!("../../../assets/shaders/smoke.wgsl"),
            include_str!("../../../assets/shaders/tufts.wgsl"),
            include_str!("../../../assets/shaders/water.wgsl"),
        ];
        let body = |wgsl: &str| -> String {
            let wgsl = wgsl.replace("\r\n", "\n");
            let at = wgsl.find("fn sun_visibility(").expect("sun_visibility");
            let end = wgsl[at..].find("\n}").unwrap();
            wgsl[at..at + end + 2].to_owned()
        };
        for t in &texts[1..] {
            assert_eq!(body(t), body(texts[0]));
        }
        // And no other shader has a copy that the list misses.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/shaders");
        let with = std::fs::read_dir(dir)
            .unwrap()
            .filter(|e| {
                std::fs::read_to_string(e.as_ref().unwrap().path())
                    .unwrap()
                    .contains("fn sun_visibility(")
            })
            .count();
        assert_eq!(
            with,
            texts.len(),
            "a shader has a sun_visibility the test does not compare"
        );
    }

    #[test]
    fn the_ground_visibility_is_one_text_and_only_the_ground_calls_it() {
        let texts = [
            include_str!("../../../assets/shaders/terrain.wgsl"),
            include_str!("../../../assets/shaders/tufts.wgsl"),
            include_str!("../../../assets/shaders/decal.wgsl"),
            include_str!("../../../assets/shaders/water.wgsl"),
        ]
        .map(|t| t.replace("\r\n", "\n"));
        let body = |wgsl: &str| -> String {
            let at = wgsl
                .find("fn ground_visibility(")
                .expect("ground_visibility");
            let end = wgsl[at..].find("\n}").unwrap();
            wgsl[at..at + end + 2].to_owned()
        };
        for t in &texts {
            assert_eq!(body(t), body(&texts[0]));
            // The one call of `sun_visibility` left is the one inside `ground_visibility`.
            assert_eq!(t.matches("sun_visibility(world, n)").count(), 1);
            assert_eq!(t.matches("ground_visibility(").count(), 2);
        }
        for t in [
            include_str!("../../../assets/shaders/scene.wgsl"),
            include_str!("../../../assets/shaders/smoke.wgsl"),
        ] {
            assert!(!t.contains("ground_visibility("));
        }
    }

    #[test]
    fn globals_size_matches_shader_layout() {
        // mat4x4 (64) + 5 x vec4 (80), since WP11.11c the shadow mat4x4 (64) + vec4 (16), and since
        // WP11.11g the wind: 3 x vec4 (48). WP11.18a: the ground's own shadow, a vec4 (16).
        assert_eq!(std::mem::size_of::<Globals>(), 336);
        assert_eq!(std::mem::size_of::<Instance>(), 80);
    }
}
