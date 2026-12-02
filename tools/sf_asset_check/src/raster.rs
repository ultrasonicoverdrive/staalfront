//! The top-down view: which share of the visible area is `team` colour.
//!
//! The triangles are projected onto the ground plane (`x`, `z`) and rasterised
//! on a square pixel grid; per pixel the triangle with the highest `y` there
//! is the one a camera looking straight down sees. The share is team pixels
//! over covered pixels. The grid is [`RESOLUTION`] pixels along the longer
//! side of the footprint, so the share is accurate to about a percent for
//! models of this size.

use glam::Vec3;

use crate::geom::{MaskGeom, Tri};

/// Pixels along the longer side of the footprint.
pub const RESOLUTION: usize = 512;

/// Pixels covered by the model and, of those, the team-coloured ones.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct TopDown {
    pub covered: u32,
    pub team: u32,
}

impl TopDown {
    /// Team pixels over covered pixels; `None` if nothing is covered.
    pub fn team_share(&self) -> Option<f64> {
        (self.covered > 0).then(|| f64::from(self.team) / f64::from(self.covered))
    }
}

/// Rasterise `tris` seen from above (`+Y` towards the camera).
pub fn top_down(tris: &[Tri]) -> TopDown {
    visible_from_above(tris.len(), |i| tris[i].v, |i, _| tris[i].team)
}

/// The top-down view of a team mask (WP11.8a): the share of the visible area whose texel in the
/// base-colour texture is a team texel (alpha below 128, the engine's test). A model whose player
/// colour is only a mask has no `team` triangles, so [`top_down`] cannot see it; this looks up the
/// texel under each pixel of the topmost triangle instead. A triangle without a texture, or with
/// zero UVs, is not team.
pub fn top_down_mask(geom: &MaskGeom) -> TopDown {
    visible_from_above(
        geom.tris.len(),
        |i| geom.tris[i].v,
        |i, w| {
            let t = &geom.tris[i];
            let Some(tex) = t.texture.map(|k| &geom.textures[k]) else {
                return false;
            };
            // Wrap the way the coverage count of the checker does: shift by the floor of the
            // triangle's mean UV, so a triangle that sits in another tile of a repeating texture
            // is read from the right texel.
            let shift = [
                ((t.uv[0][0] + t.uv[1][0] + t.uv[2][0]) / 3.0).floor(),
                ((t.uv[0][1] + t.uv[1][1] + t.uv[2][1]) / 3.0).floor(),
            ];
            let at = |k: usize| {
                let u = (0..3).map(|c| w[c] * f64::from(t.uv[c][k] - shift[k])).sum::<f64>();
                u.rem_euclid(1.0)
            };
            let (width, height) = (tex.width(), tex.height());
            let x = ((at(0) * f64::from(width)) as u32).min(width - 1);
            let y = ((at(1) * f64::from(height)) as u32).min(height - 1);
            tex.is_team_texel(x, y)
        },
    )
}

/// The shared rasteriser: `n` triangles with corners `corners(i)`, seen from above; `is_team(i, w)`
/// says whether the point of triangle `i` with barycentric weights `w` counts as team.
fn visible_from_above(
    n: usize,
    corners: impl Fn(usize) -> [Vec3; 3],
    is_team_at: impl Fn(usize, [f64; 3]) -> bool,
) -> TopDown {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for i in 0..n {
        for p in &corners(i) {
            let q = [f64::from(p.x), f64::from(p.z)];
            for k in 0..2 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
    }
    let longest = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    if n == 0 || longest <= 0.0 {
        return TopDown {
            covered: 0,
            team: 0,
        };
    }
    let pixel = longest / RESOLUTION as f64;
    let width = ((hi[0] - lo[0]) / pixel).ceil() as usize + 1;
    let depth_rows = ((hi[1] - lo[1]) / pixel).ceil() as usize + 1;
    // Highest y seen per pixel, and whether that triangle is team there.
    let mut top = vec![f64::NEG_INFINITY; width * depth_rows];
    let mut is_team = vec![false; width * depth_rows];
    for i in 0..n {
        let v = corners(i);
        let a = [f64::from(v[0].x), f64::from(v[0].z), f64::from(v[0].y)];
        let b = [f64::from(v[1].x), f64::from(v[1].z), f64::from(v[1].y)];
        let c = [f64::from(v[2].x), f64::from(v[2].z), f64::from(v[2].y)];
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() < 1e-12 {
            continue; // seen edge-on from above (a wall)
        }
        let min_x = a[0].min(b[0]).min(c[0]);
        let max_x = a[0].max(b[0]).max(c[0]);
        let min_z = a[1].min(b[1]).min(c[1]);
        let max_z = a[1].max(b[1]).max(c[1]);
        let px0 = (((min_x - lo[0]) / pixel - 0.5).floor().max(0.0)) as usize;
        let px1 = ((((max_x - lo[0]) / pixel - 0.5).ceil()).max(0.0) as usize).min(width - 1);
        let pz0 = (((min_z - lo[1]) / pixel - 0.5).floor().max(0.0)) as usize;
        let pz1 = ((((max_z - lo[1]) / pixel - 0.5).ceil()).max(0.0) as usize).min(depth_rows - 1);
        for pz in pz0..=pz1 {
            for px in px0..=px1 {
                let x = lo[0] + (px as f64 + 0.5) * pixel;
                let z = lo[1] + (pz as f64 + 0.5) * pixel;
                // Barycentric weights of the pixel centre.
                let w0 = ((b[0] - x) * (c[1] - z) - (b[1] - z) * (c[0] - x)) / area;
                let w1 = ((c[0] - x) * (a[1] - z) - (c[1] - z) * (a[0] - x)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-9 || w1 < -1e-9 || w2 < -1e-9 {
                    continue;
                }
                let y = w0 * a[2] + w1 * b[2] + w2 * c[2];
                let at = pz * width + px;
                if y > top[at] {
                    top[at] = y;
                    is_team[at] = is_team_at(i, [w0, w1, w2]);
                }
            }
        }
    }
    let mut out = TopDown {
        covered: 0,
        team: 0,
    };
    for (y, team) in top.iter().zip(&is_team) {
        if *y > f64::NEG_INFINITY {
            out.covered += 1;
            out.team += u32::from(*team);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    /// A rectangle `x0..x1`, `z0..z1` at height `y` as two triangles.
    fn rect(x0: f32, x1: f32, z0: f32, z1: f32, y: f32, team: bool) -> [Tri; 2] {
        let p = |x, z| Vec3::new(x, y, z);
        [
            Tri {
                v: [p(x0, z0), p(x1, z1), p(x1, z0)],
                team,
            },
            Tri {
                v: [p(x0, z0), p(x0, z1), p(x1, z1)],
                team,
            },
        ]
    }

    fn share(tris: &[Tri]) -> f64 {
        top_down(tris).team_share().unwrap()
    }

    #[test]
    fn a_team_strip_over_a_third_of_the_floor_is_a_third() {
        let mut tris = rect(0.0, 3.0, 0.0, 1.0, 0.0, false).to_vec();
        tris.extend(rect(0.0, 1.0, 0.0, 1.0, 0.5, true));
        let s = share(&tris);
        assert!((s - 1.0 / 3.0).abs() < 0.01, "{s}");
    }

    #[test]
    fn only_the_topmost_triangle_counts() {
        // Team floor, hidden by a non-team roof over all of it: 0 %.
        let mut tris = rect(0.0, 2.0, 0.0, 2.0, 0.0, true).to_vec();
        tris.extend(rect(0.0, 2.0, 0.0, 2.0, 1.0, false));
        assert_eq!(share(&tris), 0.0);
        // The other way round: all team.
        let mut tris = rect(0.0, 2.0, 0.0, 2.0, 0.0, false).to_vec();
        tris.extend(rect(0.0, 2.0, 0.0, 2.0, 1.0, true));
        assert_eq!(share(&tris), 1.0);
    }

    #[test]
    fn walls_seen_edge_on_add_no_area() {
        let wall = [Tri {
            v: [
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 0.0),
            ],
            team: true,
        }];
        assert_eq!(top_down(&wall).covered, 0);
        assert_eq!(top_down(&wall).team_share(), None);
        assert_eq!(top_down(&[]).team_share(), None);
    }

    #[test]
    fn the_share_does_not_depend_on_the_size_of_the_model() {
        for scale in [0.1_f32, 1.0, 40.0] {
            let mut tris = rect(0.0, 4.0 * scale, 0.0, scale, 0.0, false).to_vec();
            tris.extend(rect(0.0, scale, 0.0, scale, 0.1, true));
            let s = share(&tris);
            assert!((s - 0.25).abs() < 0.01, "scale {scale}: {s}");
        }
    }

    use std::sync::Arc;

    use crate::geom::UvTri;
    use sf_render::texture::BaseTexture;

    /// An 8 x 8 texture whose top four rows (row 0 is the top of the image) are team texels
    /// (alpha 0) and whose bottom four rows are opaque. The asymmetry tells `v` up from `v` down.
    fn half_mask() -> Arc<BaseTexture> {
        let rgba: Vec<u8> = (0..64)
            .flat_map(|i| {
                let y = i / 8;
                [200, 200, 200, if y < 4 { 0 } else { 255 }]
            })
            .collect();
        Arc::new(BaseTexture::from_rgba(8, 8, rgba).unwrap())
    }

    /// A roof `0..2` x `0..2` at height `y` whose UV runs `u = x / 2`, `v = z / 2` over the whole image.
    fn roof(y: f32, texture: Option<usize>) -> [UvTri; 2] {
        let p = |x: f32, z: f32| Vec3::new(x, y, z);
        let uv = |x: f32, z: f32| [x / 2.0, z / 2.0];
        [
            UvTri {
                v: [p(0.0, 0.0), p(2.0, 2.0), p(2.0, 0.0)],
                uv: [uv(0.0, 0.0), uv(2.0, 2.0), uv(2.0, 0.0)],
                texture,
            },
            UvTri {
                v: [p(0.0, 0.0), p(0.0, 2.0), p(2.0, 2.0)],
                uv: [uv(0.0, 0.0), uv(0.0, 2.0), uv(2.0, 2.0)],
                texture,
            },
        ]
    }

    fn mask_share(tris: Vec<UvTri>, textures: Vec<Arc<BaseTexture>>) -> f64 {
        top_down_mask(&MaskGeom { tris, textures })
            .team_share()
            .unwrap()
    }

    #[test]
    fn the_mask_view_reads_the_texel_under_each_pixel() {
        // The top half of the image is mask and v runs down the image with z: half of the roof.
        let s = mask_share(roof(1.0, Some(0)).to_vec(), vec![half_mask()]);
        assert!((s - 0.5).abs() < 0.01, "{s}");
    }

    #[test]
    fn v_runs_down_the_image_as_the_texture_is_stored() {
        // A strip over the first half of v reads the top rows (all team); a strip over the second
        // half reads the bottom rows (none). A flipped `v` would swap the two.
        let strip = |z0: f32, z1: f32| {
            let p = |x: f32, z: f32| Vec3::new(x, 1.0, z);
            let uv = |x: f32, z: f32| [x / 2.0, z / 2.0];
            [
                UvTri {
                    v: [p(0.0, z0), p(2.0, z1), p(2.0, z0)],
                    uv: [uv(0.0, z0), uv(2.0, z1), uv(2.0, z0)],
                    texture: Some(0),
                },
                UvTri {
                    v: [p(0.0, z0), p(0.0, z1), p(2.0, z1)],
                    uv: [uv(0.0, z0), uv(0.0, z1), uv(2.0, z1)],
                    texture: Some(0),
                },
            ]
        };
        assert_eq!(mask_share(strip(0.0, 0.9).to_vec(), vec![half_mask()]), 1.0);
        assert_eq!(mask_share(strip(1.1, 2.0).to_vec(), vec![half_mask()]), 0.0);
    }

    #[test]
    fn a_mask_under_a_plain_roof_is_not_seen_from_above() {
        let mut tris = roof(0.0, Some(0)).to_vec();
        tris.extend(roof(1.0, None));
        assert_eq!(mask_share(tris, vec![half_mask()]), 0.0);
        // The other way round, the masked surface is the one on top.
        let mut tris = roof(0.0, None).to_vec();
        tris.extend(roof(1.0, Some(0)));
        let s = mask_share(tris, vec![half_mask()]);
        assert!((s - 0.5).abs() < 0.01, "{s}");
    }

    #[test]
    fn a_uv_in_another_tile_reads_the_same_texel() {
        // The same roof with the UVs moved by whole tiles of a repeating texture.
        let mut tris = roof(1.0, Some(0)).to_vec();
        for t in &mut tris {
            for uv in &mut t.uv {
                uv[0] += 3.0;
                uv[1] -= 2.0;
            }
        }
        let s = mask_share(tris, vec![half_mask()]);
        assert!((s - 0.5).abs() < 0.01, "{s}");
    }

    #[test]
    fn a_surface_that_does_not_face_up_adds_no_mask() {
        // A wall seen edge-on covers no pixel, so it adds no mask and no area.
        let wall = UvTri {
            v: [
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                Vec3::new(1.0, 1.0, 0.0),
            ],
            uv: [[0.0; 2]; 3],
            texture: Some(0),
        };
        let t = top_down_mask(&MaskGeom {
            tris: vec![wall],
            textures: vec![half_mask()],
        });
        assert_eq!((t.covered, t.team_share()), (0, None));
    }
}
