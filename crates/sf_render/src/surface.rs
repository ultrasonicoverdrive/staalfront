//! The surface shading of painted models (WP11.11h), CPU side: the numbers `Globals` carries to
//! the shader, the eye position, and a CPU copy of the sun highlight that the GPU tests compare the
//! picture with. The shader is `scene.wgsl` (`sun_specular`, `env_specular`, `surface_light`); keep
//! the two in step. The rules are in `docs/rules/surface_look.md`.

use glam::{Mat4, Vec3};
use sf_data::surface_look::SurfaceLook;

/// The `Globals` fields of the surface look: `surface` = (normal strength, sun specular, ambient
/// specular, roughness floor), `surface2` = (specular anti-aliasing, 0, 0, 0). `enabled` goes in the
/// `w` of `eye` ([`eye_field`]).
pub fn surface_fields(look: &SurfaceLook) -> ([f32; 4], [f32; 4]) {
    (
        [
            look.normal_strength,
            look.specular,
            look.ambient_specular,
            look.min_roughness,
        ],
        [look.specular_aa, 0.0, 0.0, 0.0],
    )
}

/// The `eye` field of `Globals`: the camera's position in the world, and in `w` 1 when the surface
/// shading is on, 0 when it is off (the shader then keeps the Lambert line for every mesh).
pub fn eye_field(view_proj: Mat4, look: &SurfaceLook) -> [f32; 4] {
    let eye = eye_from_view_proj(view_proj);
    [eye.x, eye.y, eye.z, if look.enabled { 1.0 } else { 0.0 }]
}

/// The camera position of a perspective `view_proj`: the point whose clip x, y and w are all 0 is
/// the eye, and `inverse(view_proj) * (0, 0, 1, 0)` is its homogeneous form. A projection without
/// an eye (orthographic, singular) gives the origin.
pub fn eye_from_view_proj(view_proj: Mat4) -> Vec3 {
    let h = view_proj.inverse() * glam::Vec4::new(0.0, 0.0, 1.0, 0.0);
    if h.w.abs() < 1e-12 || !h.is_finite() {
        return Vec3::ZERO;
    }
    Vec3::new(h.x / h.w, h.y / h.w, h.z / h.w)
}

/// The sun's GGX highlight on one surface point, RGB-free (the sun colour and the shadow factor are
/// the caller's): `D * V * F * (n . l)` for unit `n`, `v` (to the eye) and `l` (to the sun) with the
/// roughness raised to `min_roughness`, `F0 = mix(0.04, albedo, metal)` as the grey `f0`. The
/// shader's `sun_specular` is this line.
pub fn sun_specular(n: Vec3, v: Vec3, l: Vec3, roughness: f32, f0: f32, min_roughness: f32) -> f32 {
    let nl = n.dot(l);
    if nl <= 0.0 {
        return 0.0;
    }
    let nv = n.dot(v).max(1e-4);
    let h = (l + v).normalize_or_zero();
    let nh = n.dot(h).clamp(0.0, 1.0);
    let vh = v.dot(h).clamp(0.0, 1.0);
    let r = roughness.max(min_roughness);
    let alpha = r * r;
    let a2 = alpha * alpha;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    let ndf = a2 / (std::f32::consts::PI * d * d);
    // Smith height-correlated visibility, the Hammon approximation.
    let vis = 0.5 / (2.0 * nl * nv * (1.0 - alpha) + (nl + nv) * alpha);
    let fresnel = f0 + (1.0 - f0) * (1.0 - vh).powi(5);
    ndf * vis * fresnel * nl
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_eye_comes_back_from_the_matrix() {
        let cam = crate::camera::Camera::new(crate::camera::CameraConfig::default(), 1280, 720);
        let want = cam.eye();
        let got = eye_from_view_proj(cam.view_proj());
        let want = Vec3::new(want.x as f32, want.y as f32, want.z as f32);
        assert!(
            (got - want).length() < 0.05 * want.length().max(1.0),
            "{got:?} vs {want:?}"
        );
        assert_eq!(eye_from_view_proj(Mat4::ZERO), Vec3::ZERO);
    }

    #[test]
    fn the_fields_carry_the_shipped_numbers_in_a_fixed_order() {
        let look = SurfaceLook::embedded();
        let (s, s2) = surface_fields(&look);
        assert_eq!(s, [1.0, 1.0, 0.5, 0.25]);
        assert_eq!(s2, [0.5, 0.0, 0.0, 0.0]);
        assert_eq!(eye_field(Mat4::IDENTITY, &look)[3], 1.0);
        let off = SurfaceLook {
            enabled: false,
            ..look
        };
        assert_eq!(eye_field(Mat4::IDENTITY, &off)[3], 0.0);
    }

    #[test]
    fn the_highlight_peaks_at_the_mirror_direction_and_dims_with_roughness() {
        let n = Vec3::Y;
        let l = Vec3::new(0.5, 0.8, 0.0).normalize();
        let mirror = Vec3::new(-l.x, l.y, 0.0);
        let off = Vec3::new(-l.x, l.y, 0.0) * 0.5 + Vec3::new(0.0, 0.5, 0.8);
        let at = sun_specular(n, mirror, l, 0.3, 0.04, 0.05);
        let away = sun_specular(n, off.normalize(), l, 0.3, 0.04, 0.05);
        assert!(at > 10.0 * away, "{at} vs {away}");
        // Rougher = lower and wider.
        assert!(sun_specular(n, mirror, l, 0.8, 0.04, 0.05) < at);
        // The floor: asking for 0.1 with a floor of 0.4 is the 0.4 highlight.
        assert_eq!(
            sun_specular(n, mirror, l, 0.1, 0.04, 0.4),
            sun_specular(n, mirror, l, 0.4, 0.04, 0.05)
        );
        // Metal (F0 up) is brighter than paint at the same angle.
        assert!(sun_specular(n, mirror, l, 0.3, 0.9, 0.05) > at);
        // Below the horizon: nothing.
        assert_eq!(sun_specular(n, mirror, -l, 0.3, 0.04, 0.05), 0.0);
    }
}
