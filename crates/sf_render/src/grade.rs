//! A pure colour grade (WP11.11a-0). No GPU, no window, no clock: a function from a linear RGB
//! colour to a linear RGB colour, so a later package can bake it into a 3D LUT. The numbers come
//! from `assets/config/grade_look.ron` through [`sf_data::grade_look::GradeParams`]; how they act
//! is in `docs/rules/grade_look.md`.
//!
//! Order of the steps in [`grade`]: exposure, white balance, curve (slope, toe, shoulder, white
//! point), global saturation, greens band, bleach bypass, split tone. [`vignette`] and [`grain`]
//! are per pixel and separate.

use crate::image::Rgba8;
use sf_data::grade_look::{GradeParams, ToneParams};

/// Rec. 709 luminance weights.
const LUMA: [f32; 3] = [0.2126, 0.7152, 0.0722];
/// Linear mid-grey, the pivot of the slope: what "mid-grey" means, not a tuning number.
const MID_GREY: f32 = 0.18;
/// Stops of red gain (and of blue loss) at `temperature` 1: the unit of that parameter.
const TEMPERATURE_STOPS: f32 = 0.5;
/// Stops of green gain (loss) at `tint` -1: the unit of that parameter.
const TINT_STOPS: f32 = 0.3;

/// sRGB transfer, encoded to linear, `0.0..=1.0`.
pub fn srgb_decode(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// sRGB transfer, linear to encoded, `0.0..=1.0`.
pub fn srgb_encode(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    }
}

/// An 8-bit sRGB byte as a linear value.
pub fn srgb8_to_linear(b: u8) -> f32 {
    srgb_decode(f32::from(b) / 255.0)
}

/// A linear value as an 8-bit sRGB byte (rounded to nearest).
pub fn linear_to_srgb8(x: f32) -> u8 {
    to_byte(srgb_encode(x))
}

fn to_byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    if b <= a {
        return if x < a { 0.0 } else { 1.0 };
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn luma(c: [f32; 3]) -> f32 {
    c[0] * LUMA[0] + c[1] * LUMA[1] + c[2] * LUMA[2]
}

/// Hue in degrees `0..360`, saturation and value `0..=1`, of an RGB colour in `0..=1`.
pub fn rgb_to_hsv(c: [f32; 3]) -> (f32, f32, f32) {
    let max = c[0].max(c[1]).max(c[2]);
    let min = c[0].min(c[1]).min(c[2]);
    let d = max - min;
    let h = if d <= 0.0 {
        0.0
    } else if max == c[0] {
        60.0 * ((c[1] - c[2]) / d).rem_euclid(6.0)
    } else if max == c[1] {
        60.0 * ((c[2] - c[0]) / d + 2.0)
    } else {
        60.0 * ((c[0] - c[1]) / d + 4.0)
    };
    let s = if max <= 0.0 { 0.0 } else { d / max };
    (h, s, max)
}

/// The colour of a hue (degrees), saturation and value.
pub fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h.rem_euclid(2.0) - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r + m, g + m, b + m]
}

/// The curve of one channel, linear in and out: slope about mid-grey, the toe that gives shade
/// back, the shoulder that rolls the highlights off, and the white point that becomes 1.
fn curve(look: &GradeParams, x: f32) -> f32 {
    let x = x.max(0.0);
    let u = x / MID_GREY;
    let powered = if x > 0.0 {
        MID_GREY * u.powf(look.slope)
    } else {
        0.0
    };
    // Weight of the power curve: 1 from mid-grey up, falling toward `1 - toe` at black.
    let w = 1.0 - look.toe * (1.0 - smoothstep(0.0, 1.0, u.min(1.0)));
    let y = x + w * (powered - x);
    let knee = 1.0 - look.shoulder;
    let roll = |y: f32| {
        if look.shoulder > 0.0 && y > knee {
            knee + (1.0 - knee) * (1.0 - (-(y - knee) / (1.0 - knee)).exp())
        } else {
            y
        }
    };
    (roll(y) / roll(look.white_point)).clamp(0.0, 1.0)
}

/// Grades one linear RGB colour (`0.0..=1.0`); the result is linear and in `0.0..=1.0`.
pub fn grade(look: &GradeParams, rgb_linear: [f32; 3]) -> [f32; 3] {
    // 1. Exposure.
    let gain = look.exposure.exp2();
    let mut c = rgb_linear.map(|v| v.max(0.0) * gain);
    // 2. White balance: temperature moves red against blue, tint green.
    c[0] *= (look.temperature * TEMPERATURE_STOPS).exp2();
    c[2] *= (-look.temperature * TEMPERATURE_STOPS).exp2();
    c[1] *= (-look.tint * TINT_STOPS).exp2();
    // 3. Curve, per channel.
    c = c.map(|v| curve(look, v));
    // 4. Global saturation about the luminance.
    let l = luma(c);
    c = c.map(|v| (l + (v - l) * look.saturation).max(0.0));
    // The rest works on the sRGB-encoded value, which is where hue and contrast are judged.
    let mut v = c.map(srgb_encode);
    // 5. Greens band.
    if look.green_width > 0.0 && (look.green_hue_shift != 0.0 || look.green_saturation != 1.0) {
        let (h, s, val) = rgb_to_hsv(v);
        let d = ((h - look.green_centre + 180.0).rem_euclid(360.0) - 180.0).abs();
        let half = look.green_width * 0.5;
        // Full strength in the middle half of the band, falling to nothing at its edge.
        let w = 1.0 - smoothstep(half * 0.5, half, d);
        if w > 0.0 && s > 0.0 {
            let h2 = h + w * look.green_hue_shift;
            let s2 = (s * (1.0 + w * (look.green_saturation - 1.0))).clamp(0.0, 1.0);
            v = hsv_to_rgb(h2, s2, val);
        }
    }
    // 6. Bleach bypass: blend with an overlay of the pixel's own luminance.
    if look.bleach > 0.0 {
        let l = luma(v);
        v = v.map(|c| {
            let ov = if c < 0.5 {
                2.0 * c * l
            } else {
                1.0 - 2.0 * (1.0 - c) * (1.0 - l)
            };
            c + (ov - c) * look.bleach
        });
    }
    // 7. Split tone: shadow and highlight offsets, weighted by luminance around a pivot.
    if look.shadow_tint != [0.0; 3] || look.highlight_tint != [0.0; 3] {
        let pivot = 0.5 + 0.25 * look.split_balance;
        let hi = smoothstep(0.0, 1.0, (luma(v) - pivot + 0.5).clamp(0.0, 1.0));
        for (i, e) in v.iter_mut().enumerate() {
            *e += (1.0 - hi) * look.shadow_tint[i] + hi * look.highlight_tint[i];
        }
    }
    v.map(|e| srgb_decode(e.clamp(0.0, 1.0)))
}

/// The tone curve (WP11.18a): linear light of any brightness to `0.0..1.0`, before the grade.
///
/// With `p` the brightest channel, `k` the knee and `d = 1 - k`: a colour with `p <= k` is returned as it is,
/// bit for bit (at a pre-exposure of 0). Above the knee `p` becomes `p' = k + d * t / (1 + t)` with
/// `t = (p - k) / d` (the Reinhard shoulder, 1 at infinity), the colour is scaled by `p' / p` and then mixed
/// towards white by `1 - 1 / (desat * (p - p') + 1)`: the highlight compression and desaturation of the Khronos
/// PBR Neutral tone mapper, without its black offset. `post.wgsl` has the same formula (`tone_map`).
pub fn tone_map(tone: &ToneParams, rgb_linear: [f32; 3]) -> [f32; 3] {
    let gain = tone.pre_exposure.exp2();
    let c = rgb_linear.map(|v| v.max(0.0) * gain);
    let p = c[0].max(c[1]).max(c[2]);
    if p <= tone.knee {
        return c;
    }
    let d = 1.0 - tone.knee;
    let t = (p - tone.knee) / d;
    let q = tone.knee + d * t / (1.0 + t);
    let pale = 1.0 - 1.0 / (tone.desat * (p - q) + 1.0);
    c.map(|v| {
        let v = v * (q / p);
        v + (q - v) * pale
    })
}

/// Linear scene light of any brightness as the look shows it (linear, `0.0..=1.0`): the tone curve when the look
/// has one, then [`grade`]. What `post.wgsl` does to a pixel, without the vignette and the grain.
pub fn display(look: &GradeParams, rgb_linear: [f32; 3]) -> [f32; 3] {
    match &look.tone {
        Some(tone) => grade(look, tone_map(tone, rgb_linear)),
        // Light over 1 is cut off per channel before the LUT.
        None => grade(look, rgb_linear.map(|v| v.min(1.0))),
    }
}

/// The vignette factor for a picture position `uv` (`0..1` both ways): multiply the linear colour
/// by it. 1 up to `vignette_start` (0 in the middle, 1 at the corner), then falling to
/// `1 - vignette` at the corner.
pub fn vignette(look: &GradeParams, uv: [f32; 2]) -> f32 {
    let dx = uv[0] - 0.5;
    let dy = uv[1] - 0.5;
    let r = (dx * dx + dy * dy).sqrt() / std::f32::consts::FRAC_1_SQRT_2;
    1.0 - look.vignette * smoothstep(look.vignette_start, 1.0, r)
}

/// An integer hash of 32 bits (the "lowbias32" mix).
fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

/// Grain for the pixel `(x, y)` of the frame with `frame_seed`: a signed offset in
/// `-grain..=grain` (triangular noise, the same for all three channels), to be added to the
/// sRGB-encoded value. Pure: the same inputs give the same number.
pub fn grain(look: &GradeParams, pixel: [u32; 2], frame_seed: u32) -> f32 {
    if look.grain <= 0.0 {
        return 0.0;
    }
    let h = hash32(pixel[0] ^ hash32(pixel[1] ^ hash32(frame_seed)));
    let h2 = hash32(h ^ 0x9e37_79b9);
    let a = (h >> 8) as f32 / 16_777_216.0;
    let b = (h2 >> 8) as f32 / 16_777_216.0;
    look.grain * (a + b - 1.0)
}

/// Grades a whole 8-bit picture: [`display`], then [`vignette`] on the linear colour, then
/// [`grain`] on the encoded one. Alpha is kept.
pub fn grade_image(look: &GradeParams, image: &Rgba8, frame_seed: u32) -> Rgba8 {
    let mut out = image.pixels.clone();
    let (w, h) = (image.width, image.height);
    for y in 0..h {
        for x in 0..w {
            let i = (y as usize * w as usize + x as usize) * 4;
            let lin = [
                srgb8_to_linear(out[i]),
                srgb8_to_linear(out[i + 1]),
                srgb8_to_linear(out[i + 2]),
            ];
            let vig = vignette(
                look,
                [(x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32],
            );
            let g = grain(look, [x, y], frame_seed);
            let graded = display(look, lin);
            for k in 0..3 {
                out[i + k] = to_byte(srgb_encode(graded[k] * vig) + g);
            }
        }
    }
    Rgba8::new(w, h, out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sf_data::grade_look::GradeLook;

    fn presets() -> Vec<(String, GradeParams)> {
        GradeLook::embedded()
            .presets
            .into_iter()
            .map(|p| (p.name, p.look))
            .collect()
    }

    fn neutral() -> GradeParams {
        *GradeLook::embedded().preset("neutral").unwrap()
    }

    /// Grades an 8-bit sRGB colour through the production function, back to encoded floats.
    fn run8(look: &GradeParams, c: [u8; 3]) -> [f32; 3] {
        grade(look, c.map(srgb8_to_linear)).map(srgb_encode)
    }

    fn hsv8(c: [u8; 3]) -> (f32, f32, f32) {
        rgb_to_hsv(c.map(|b| f32::from(b) / 255.0))
    }

    fn hue_diff(a: f32, b: f32) -> f32 {
        (a - b + 180.0).rem_euclid(360.0) - 180.0
    }

    #[test]
    fn neutral_is_the_identity_on_a_grid_of_8_bit_colours() {
        let n = neutral();
        let steps: Vec<u8> = (0..=255u16)
            .step_by(15)
            .map(|v| v as u8)
            .chain([1, 2, 254])
            .collect();
        let mut worst = 0i32;
        for &r in &steps {
            for &g in &steps {
                for &b in &steps {
                    let out = grade(&n, [r, g, b].map(srgb8_to_linear)).map(linear_to_srgb8);
                    for (o, i) in out.iter().zip([r, g, b]) {
                        worst = worst.max((i32::from(*o) - i32::from(i)).abs());
                    }
                }
            }
        }
        assert!(worst <= 1, "worst error {worst}/255");
    }

    const TONE: ToneParams = ToneParams {
        pre_exposure: 0.0,
        knee: 0.76,
        desat: 0.15,
    };

    #[test]
    fn the_tone_curve_is_the_identity_up_to_the_knee_bit_for_bit() {
        for c in [
            [0.0, 0.0, 0.0],
            [0.1, 0.5, 0.3],
            [0.76, 0.2, 0.0],
            [0.0, 0.759_999_9, 0.76],
        ] {
            assert_eq!(tone_map(&TONE, c), c);
        }
        // And it leaves the knee without a step.
        let just_over = tone_map(&TONE, [0.7601, 0.2, 0.0]);
        assert!((just_over[0] - 0.7601).abs() < 1e-4, "{just_over:?}");
        assert!(just_over[0] < 0.7601 && just_over[0] > 0.76);
    }

    #[test]
    fn the_tone_curve_keeps_the_bright_apart_and_never_reaches_white() {
        let at = |v: f32| tone_map(&TONE, [v; 3])[0];
        // 1 - d^2 / (p + d - k): the numbers of the formula.
        for (p, want) in [(1.0, 0.880), (2.0, 0.961), (4.0, 0.9834), (8.0, 0.9923)] {
            assert!((at(p) - want).abs() < 1e-3, "{p}: {}", at(p));
        }
        let mut last = 0.0;
        for i in 0..=6400 {
            let v = at(i as f32 * 0.01);
            assert!(v >= last && v < 1.0, "{i}: {v} after {last}");
            last = v;
        }
        // The pre-exposure comes before the curve: one stop up is the curve of twice the light.
        let up = ToneParams {
            pre_exposure: 1.0,
            ..TONE
        };
        assert_eq!(
            tone_map(&up, [1.0, 0.5, 0.25]),
            tone_map(&TONE, [2.0, 1.0, 0.5])
        );
    }

    #[test]
    fn a_hot_flame_keeps_its_hue_and_pales_as_it_gets_brighter() {
        let hue = [1.0_f32, 0.4, 0.08];
        let mut last = 0.0;
        for gain in [1.0_f32, 2.0, 4.0, 8.0, 16.0] {
            let c = tone_map(&TONE, hue.map(|v| v * gain));
            assert!(c[0] > c[1] && c[1] > c[2], "{gain}: {c:?}");
            // Paler: the weakest channel over the strongest grows.
            assert!(c[2] / c[0] > last + 0.01, "{gain}: {c:?}");
            last = c[2] / c[0];
        }
        let flame = tone_map(&TONE, [4.0, 1.6, 0.32]);
        for (got, want) in flame.iter().zip([0.983, 0.581, 0.363]) {
            assert!((got - want).abs() < 5e-3, "{flame:?}");
        }
    }

    #[test]
    fn a_look_without_a_tone_curve_cuts_light_over_one_off() {
        for (name, look) in presets() {
            let hot = [4.0, 1.6, 0.32];
            if look.tone.is_none() {
                assert_eq!(
                    display(&look, hot),
                    grade(&look, [1.0, 1.0, 0.32]),
                    "{name}"
                );
            } else {
                assert_eq!(
                    display(&look, hot),
                    grade(&look, tone_map(&TONE, hot)),
                    "{name}"
                );
            }
        }
    }

    #[test]
    fn neutral_leaves_a_whole_picture_alone() {
        let n = neutral();
        let px: Vec<u8> = (0..64 * 64 * 4)
            .map(|i| if i % 4 == 3 { 255 } else { (i * 7 % 256) as u8 })
            .collect();
        let img = Rgba8::new(64, 64, px);
        assert_eq!(grade_image(&n, &img, 5), img);
    }

    #[test]
    fn grey_stays_monotone_in_every_preset() {
        for (name, look) in presets() {
            let mut last = -1.0f32;
            for g in 0..=255u8 {
                let out = grade(&look, [srgb8_to_linear(g); 3]);
                let l = luma(out.map(srgb_encode));
                assert!(l >= last - 1e-6, "{name}: grey {g} gives {l}, after {last}");
                last = l;
            }
        }
    }

    #[test]
    fn white_and_black_stay_put_without_tints() {
        for (name, look) in presets() {
            let black = grade(&look, [0.0; 3]);
            assert!(black.iter().all(|v| *v < 0.02), "{name}: black {black:?}");
            if look.shadow_tint == [0.0; 3] && look.highlight_tint == [0.0; 3] {
                let white = grade(&look, [1.0; 3]);
                // Warm or cool balance moves white a little; nothing else may.
                assert!(white.iter().all(|v| *v > 0.9), "{name}: white {white:?}");
            }
        }
    }

    // The saturation of the greens band alone: the shipped band numbers on an otherwise neutral
    // grade, a green in the middle of the band. The factor must be met within 0.03, the hue
    // must move by the configured shift within 1.5 degrees.
    #[test]
    fn the_greens_band_scales_saturation_and_shifts_hue_by_the_configured_numbers() {
        let green = [70u8, 160, 60];
        let (h0, s0, _) = hsv8(green);
        assert!((h0 - 115.0).abs() < 10.0, "test green is at hue {h0}");
        for (name, look) in presets() {
            if name == "neutral" {
                continue;
            }
            let mut band = neutral();
            band.green_centre = look.green_centre;
            band.green_width = look.green_width;
            band.green_hue_shift = look.green_hue_shift;
            band.green_saturation = look.green_saturation;
            let out = run8(&band, green);
            let (h1, s1, _) = rgb_to_hsv(out);
            let w = 1.0
                - smoothstep(
                    look.green_width * 0.25,
                    look.green_width * 0.5,
                    hue_diff(h0, look.green_centre).abs(),
                );
            assert!(
                w > 0.99,
                "{name}: test green is not in the full-strength core"
            );
            assert!(
                (s1 / s0 - look.green_saturation).abs() < 0.03,
                "{name}: saturation ratio {}",
                s1 / s0
            );
            assert!(
                (hue_diff(h1, h0) - look.green_hue_shift).abs() < 1.5,
                "{name}: hue moved {}",
                hue_diff(h1, h0)
            );
        }
    }

    // The whole grade: a saturated green ends up clearly less saturated and moved toward ochre
    // (a lower hue), a red and a blue team colour keep their hue within 12 degrees.
    #[test]
    fn the_shipped_grades_mute_greens_toward_ochre_and_keep_team_colours() {
        let green = [70u8, 160, 60];
        let red = [200u8, 40, 40];
        let blue = [40u8, 70, 200];
        for (name, look) in presets() {
            if name == "neutral" {
                continue;
            }
            let (hg, sg, _) = hsv8(green);
            let (hg2, sg2, _) = rgb_to_hsv(run8(&look, green));
            // The looks of WP11.18a keep more of the green (their depth comes from the light, not from grey).
            let at_most = if look.tone.is_some() { 0.9 } else { 0.75 };
            assert!(sg2 < sg * at_most, "{name}: green saturation {sg} -> {sg2}");
            let moved = hue_diff(hg2, hg);
            assert!(
                (-30.0..=-2.0).contains(&moved),
                "{name}: green hue moved {moved}"
            );
            for team in [red, blue] {
                let (h, _, _) = hsv8(team);
                let (h2, s2, _) = rgb_to_hsv(run8(&look, team));
                assert!(s2 > 0.3, "{name}: team colour {team:?} went grey ({s2})");
                assert!(
                    hue_diff(h2, h).abs() <= 12.0,
                    "{name}: team colour {team:?} hue {h} -> {h2}"
                );
            }
        }
    }

    // A pixel at 35 % of the linear luminance of a sunlit grass colour must stay above
    // 45/255 encoded luma after every preset (the input is about 75/255): shade is not crushed.
    #[test]
    fn shade_is_not_crushed() {
        let ground = [96u8, 128, 40].map(srgb8_to_linear);
        let shade = ground.map(|v| v * 0.35);
        for (name, look) in presets() {
            let out = grade(&look, shade).map(srgb_encode);
            let l = luma(out) * 255.0;
            assert!(l >= 45.0, "{name}: shade luma {l}/255");
        }
    }

    #[test]
    fn vignette_and_grain_are_deterministic_and_bounded() {
        let mut look = neutral();
        look.vignette = 0.15;
        look.vignette_start = 0.5;
        look.grain = 0.025;
        assert_eq!(vignette(&look, [0.5, 0.5]), 1.0);
        assert!((vignette(&look, [0.0, 0.0]) - 0.85).abs() < 1e-5);
        assert_eq!(vignette(&look, [0.1, 0.3]), vignette(&look, [0.1, 0.3]));
        let mut sum = 0.0f64;
        let mut seen = std::collections::BTreeSet::new();
        for y in 0..64 {
            for x in 0..64 {
                let a = grain(&look, [x, y], 7);
                assert_eq!(a, grain(&look, [x, y], 7));
                assert!(a.abs() <= 0.025);
                sum += f64::from(a);
                seen.insert(a.to_bits());
            }
        }
        assert!(sum.abs() / 4096.0 < 0.002, "grain mean {}", sum / 4096.0);
        assert!(
            seen.len() > 1000,
            "grain has {} distinct values",
            seen.len()
        );
        assert_ne!(grain(&look, [3, 4], 7), grain(&look, [3, 4], 8));
        look.grain = 0.0;
        assert_eq!(grain(&look, [3, 4], 7), 0.0);
    }

    #[test]
    fn a_graded_picture_is_the_same_bytes_every_time() {
        let look = *GradeLook::embedded().preset("bleach").unwrap();
        let px: Vec<u8> = (0..32 * 24 * 4).map(|i| (i * 13 % 251) as u8).collect();
        let img = Rgba8::new(32, 24, px);
        assert_eq!(grade_image(&look, &img, 1), grade_image(&look, &img, 1));
        assert_ne!(grade_image(&look, &img, 1), grade_image(&look, &img, 2));
    }

    #[test]
    fn toe_gives_shade_back_and_warm_balance_raises_red_over_blue() {
        let shade = [0.04f32; 3];
        let mut p = neutral();
        p.slope = 1.3;
        p.white_point = 1.0;
        p.toe = 0.0;
        let crushed = grade(&p, shade)[1];
        p.toe = 1.0;
        let kept = grade(&p, shade)[1];
        assert!(crushed < 0.04 * 0.85, "slope alone: {crushed}");
        assert!(kept > crushed * 1.1 && kept <= 0.04 + 1e-6, "toe: {kept}");
        let mut warm = neutral();
        warm.temperature = 0.5;
        let g = grade(&warm, [0.3; 3]);
        assert!(g[0] > 0.3 && g[2] < 0.3 && g[0] > g[2] * 1.2, "{g:?}");
    }

    #[test]
    fn hsv_round_trips() {
        for c in [
            [0.2, 0.5, 0.1],
            [0.9, 0.1, 0.4],
            [0.3, 0.3, 0.3],
            [0.1, 0.2, 0.9],
        ] {
            let (h, s, v) = rgb_to_hsv(c);
            let back = hsv_to_rgb(h, s, v);
            for i in 0..3 {
                assert!((back[i] - c[i]).abs() < 1e-5, "{c:?} -> {back:?}");
            }
        }
    }
}
