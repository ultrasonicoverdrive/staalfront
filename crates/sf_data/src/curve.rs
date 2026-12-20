//! Small piecewise-linear curves (2 to 4 keys) over normalised time `0.0..=1.0`.
//!
//! Presentation only (`f32`): curves never reach `sf_sim`, so no checksum depends on them.

use serde::Deserialize;

/// Maximum number of keys in a [`Curve`].
pub const MAX_KEYS: usize = 4;

/// A piecewise-linear curve with 2 to [`MAX_KEYS`] keys `(t, value)`.
///
/// The first key always sits at `t = 0.0`, the last at `t = 1.0`, and `t` is strictly rising.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(try_from = "Vec<(f32, f32)>")]
pub struct Curve {
    keys: [(f32, f32); MAX_KEYS],
    len: u8,
}

impl TryFrom<Vec<(f32, f32)>> for Curve {
    type Error = String;

    fn try_from(keys: Vec<(f32, f32)>) -> Result<Self, Self::Error> {
        Curve::new(&keys)
    }
}

impl Curve {
    /// Builds a validated curve from 2 to [`MAX_KEYS`] `(t, value)` keys.
    pub fn new(input: &[(f32, f32)]) -> Result<Curve, String> {
        if input.len() < 2 || input.len() > MAX_KEYS {
            return Err(format!(
                "curve must have 2 to {MAX_KEYS} keys, got {}",
                input.len()
            ));
        }
        let mut keys = [(0.0, 0.0); MAX_KEYS];
        let mut prev_t = -1.0_f32;
        for (i, &(t, v)) in input.iter().enumerate() {
            if !t.is_finite() {
                return Err(format!("curve key {i} has non-finite t ({t})"));
            }
            if !v.is_finite() {
                return Err(format!("curve key {i} has non-finite value ({v})"));
            }
            if i == 0 && t != 0.0 {
                return Err(format!("curve first key must have t = 0.0, got {t}"));
            }
            if i == input.len() - 1 && t != 1.0 {
                return Err(format!("curve last key must have t = 1.0, got {t}"));
            }
            if i > 0 && t <= prev_t {
                return Err(format!(
                    "curve key {i} t ({t}) must be strictly greater than previous t ({prev_t})"
                ));
            }
            keys[i] = (t, v);
            prev_t = t;
        }
        Ok(Curve {
            keys,
            len: input.len() as u8,
        })
    }

    /// Evaluates the curve at `t`, clamping `t` to `0.0..=1.0` and interpolating linearly between keys.
    pub fn eval(&self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        let keys = self.keys();
        for w in keys.windows(2) {
            let (t0, v0) = w[0];
            let (t1, v1) = w[1];
            if t <= t1 {
                if t == t0 {
                    return v0;
                }
                if t == t1 {
                    return v1;
                }
                let u = (t - t0) / (t1 - t0);
                return v0 + (v1 - v0) * u;
            }
        }
        keys[keys.len() - 1].1
    }

    /// The active keys in rising `t` order.
    pub fn keys(&self) -> &[(f32, f32)] {
        &self.keys[..self.len as usize]
    }

    /// The smallest key value.
    pub fn min(&self) -> f32 {
        self.keys()
            .iter()
            .map(|&(_, v)| v)
            .fold(f32::INFINITY, f32::min)
    }

    /// The largest key value.
    pub fn max(&self) -> f32 {
        self.keys()
            .iter()
            .map(|&(_, v)| v)
            .fold(f32::NEG_INFINITY, f32::max)
    }

    /// The exact area under the curve over `[0.0, 1.0]` by the trapezoid rule.
    pub fn mean(&self) -> f32 {
        self.keys()
            .windows(2)
            .map(|w| 0.5 * (w[0].1 + w[1].1) * (w[1].0 - w[0].0))
            .sum()
    }

    /// Checks that every key value lies in `lo..=hi`.
    pub fn check_values(&self, what: &str, lo: f32, hi: f32) -> Result<(), String> {
        for (i, &(_, v)) in self.keys().iter().enumerate() {
            if !v.is_finite() || !(lo..=hi).contains(&v) {
                return Err(format!("{what} key {i} is {v}, must be {lo} to {hi}"));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_is_linear_between_its_keys() {
        let c = Curve::new(&[(0.0, 0.0), (0.25, 1.0), (1.0, 0.2)]).unwrap();
        assert_eq!(c.eval(-0.5), 0.0);
        assert_eq!(c.eval(0.0), 0.0);
        assert!((c.eval(0.125) - 0.5).abs() < 1e-6);
        assert_eq!(c.eval(0.25), 1.0);
        assert!((c.eval(0.625) - 0.6).abs() < 1e-6);
        assert_eq!(c.eval(1.0), 0.2);
        assert_eq!(c.eval(1.5), 0.2);
    }

    #[test]
    fn a_broken_curve_is_refused() {
        let cases: &[(&[(f32, f32)], &str)] = &[
            (&[(0.0, 1.0)], "2 to 4"),
            (
                &[(0.0, 0.0), (0.2, 1.0), (0.5, 1.0), (0.8, 0.5), (1.0, 0.0)],
                "2 to 4",
            ),
            (&[(0.1, 0.0), (1.0, 0.0)], "first key"),
            (&[(0.0, 0.0), (0.9, 0.0)], "last key"),
            (
                &[(0.0, 0.0), (0.5, 1.0), (0.5, 0.5), (1.0, 0.0)],
                "strictly",
            ),
            (
                &[(0.0, 0.0), (0.6, 1.0), (0.4, 0.5), (1.0, 0.0)],
                "strictly",
            ),
            (&[(0.0, 0.0), (f32::NAN, 1.0), (1.0, 0.0)], "non-finite t"),
            (&[(0.0, f32::INFINITY), (1.0, 0.0)], "non-finite value"),
        ];
        for (keys, want) in cases {
            let err = Curve::new(keys).unwrap_err();
            assert!(
                err.contains(want),
                "keys {keys:?}: expected {want:?} in {err:?}"
            );
        }
    }

    #[test]
    fn the_mean_is_the_area_under_the_keys() {
        let plateau_a = Curve::new(&[(0.0, 0.0), (0.08, 1.0), (0.6, 1.0), (1.0, 0.0)]).unwrap();
        assert!((plateau_a.mean() - 0.76).abs() < 1e-6);

        let ramp = Curve::new(&[(0.0, 0.0), (1.0, 1.0)]).unwrap();
        assert!((ramp.mean() - 0.5).abs() < 1e-6);
    }
}
