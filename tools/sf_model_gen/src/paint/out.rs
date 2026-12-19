//! The two files the painter writes: the base-colour PNG and the GLB with `TEXCOORD_0` and the
//! embedded image, one texture shared by the three levels.

use std::fmt::Write as _;

use super::charts::{Atlas, FlatLevel, FlatTri};
use crate::kit::{Mat, Tri};
use crate::shade::{CREASE_COS, corner_normals_crease};

/// An 8-bit RGBA PNG. The colour under alpha 0 is kept exactly (the team mask needs it). The
/// encoder is the `png` crate's deflate in pure Rust, so the bytes depend on the pixels only.
///
/// # Panics
/// When `rgba` is not `side * side * 4` bytes.
pub fn png_bytes(side: u32, rgba: &[u8]) -> Vec<u8> {
    assert_eq!(rgba.len(), side as usize * side as usize * 4);
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, side, side);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::High);
        let mut w = enc.write_header().expect("PNG header");
        w.write_image_data(rgba).expect("PNG data");
        w.finish().expect("PNG end");
    }
    bytes
}

fn list<T: std::fmt::Display>(v: impl IntoIterator<Item = T>) -> String {
    v.into_iter()
        .map(|x| x.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn metres(mm: i32) -> f32 {
    mm as f32 / 1000.0
}

/// The model as GLB bytes: the node tree of every level in the order of [`FlatLevel`], one
/// primitive per node with `POSITION`, `NORMAL` and `TEXCOORD_0`, one material with the image.
pub fn glb_bytes(stem: &str, levels: &[FlatLevel], atlas: &Atlas, png: &[u8]) -> Vec<u8> {
    glb_bytes_crease(stem, levels, atlas, png, CREASE_COS)
}

/// [`glb_bytes`] with the detail image (WP11.11h) as a second image: the material's `normalTexture` names it
/// (the engine reads it as the packed normal x y, roughness, metal image, `docs/rules/surface_look.md`), the
/// image's name is `sf_detail_<stem>` (the engine reads a `normalTexture` only if the name starts with
/// `sf_detail`). `None` writes exactly the bytes [`glb_bytes`] always wrote.
pub fn glb_bytes_with_detail(
    stem: &str,
    levels: &[FlatLevel],
    atlas: &Atlas,
    png: &[u8],
    detail: Option<&[u8]>,
) -> Vec<u8> {
    let uv = |lod: usize, ti: usize, t: &FlatTri| atlas.corner_uv(lod, ti, &t.v);
    glb_bytes_with(
        stem,
        levels,
        &uv,
        None,
        "\"alphaMode\":\"OPAQUE\"",
        ImageSrc::Embed(png),
        CREASE_COS,
        detail,
    )
}

/// [`glb_bytes`] with the crease cosine of the smooth normals (lathed triangles within it are averaged).
pub fn glb_bytes_crease(
    stem: &str,
    levels: &[FlatLevel],
    atlas: &Atlas,
    png: &[u8],
    crease_cos: f32,
) -> Vec<u8> {
    let uv = |lod: usize, ti: usize, t: &FlatTri| atlas.corner_uv(lod, ti, &t.v);
    glb_bytes_with(
        stem,
        levels,
        &uv,
        None,
        "\"alphaMode\":\"OPAQUE\"",
        ImageSrc::Embed(png),
        crease_cos,
        None,
    )
}

/// Where the base-colour image of a written GLB lives.
#[derive(Clone, Copy, Debug)]
pub enum ImageSrc<'a> {
    /// The PNG bytes, in the BIN chunk.
    Embed(&'a [u8]),
    /// A bare `.png` file name beside the GLB (`{"uri": name}`, WP11.12l-3): several files share one image file.
    Sibling(&'a str),
}

/// Per level, triangle and corner: a value written per vertex.
pub type CornerFn<'a, T> = &'a dyn Fn(usize, usize, &FlatTri) -> [T; 3];

/// The writer behind [`glb_bytes_crease`] and [`glb_bytes_with_detail`]: the texture coordinates of every corner
/// from `uv`, an optional `COLOR_0` (`VEC4`, float) from `colour`, `alpha` the alpha fields of the one material
/// (`"alphaMode":"OPAQUE"` or `"alphaMode":"MASK","alphaCutoff":0.5`; WP11.12o round 3 writes the second for the
/// leaf cards), and an optional detail image written as texture slot 1 (`normalTexture`).
#[allow(clippy::too_many_arguments)]
pub fn glb_bytes_with(
    stem: &str,
    levels: &[FlatLevel],
    uv_of: CornerFn<[f32; 2]>,
    colour: Option<CornerFn<[f32; 4]>>,
    alpha: &str,
    image: ImageSrc<'_>,
    crease_cos: f32,
    detail: Option<&[u8]>,
) -> Vec<u8> {
    let mut bin: Vec<u8> = Vec::new();
    let mut views: Vec<String> = Vec::new();
    let mut accessors: Vec<String> = Vec::new();
    let mut nodes: Vec<String> = Vec::new();
    let mut meshes: Vec<String> = Vec::new();
    let mut roots = Vec::new();
    let mut view = |bin: &mut Vec<u8>, bytes: &[u8], target: Option<u32>| -> usize {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let t = target.map_or(String::new(), |t| format!(",\"target\":{t}"));
        views.push(format!(
            "{{\"buffer\":0,\"byteOffset\":{},\"byteLength\":{}{t}}}",
            bin.len(),
            bytes.len()
        ));
        bin.extend_from_slice(bytes);
        views.len() - 1
    };
    for (lod, level) in levels.iter().enumerate() {
        let world: Vec<Tri> = level
            .tris
            .iter()
            .map(|t| Tri {
                v: t.v,
                mat: Mat(0),
                tone: t.tone,
                lathed: t.lathed,
            })
            .collect();
        let normals = corner_normals_crease(&world, crease_cos);
        let base = nodes.len();
        let mut mesh_of: Vec<Option<usize>> = vec![None; level.nodes.len()];
        for (ni, node) in level.nodes.iter().enumerate() {
            if node.tris == 0 {
                continue;
            }
            let mut pos: Vec<[f32; 3]> = Vec::new();
            let mut nrm: Vec<[f32; 3]> = Vec::new();
            let mut uvs: Vec<[f32; 2]> = Vec::new();
            let mut cols: Vec<[f32; 4]> = Vec::new();
            for (ti, t) in level.tris.iter().enumerate().filter(|(_, t)| t.node == ni) {
                let uv = uv_of(lod, ti, t);
                let col = colour.map(|f| f(lod, ti, t));
                for c in 0..3 {
                    pos.push([0, 1, 2].map(|k| metres(t.v[c][k] - node.origin[k])));
                    nrm.push(normals[ti][c]);
                    uvs.push(uv[c]);
                    if let Some(col) = col {
                        cols.push(col[c]);
                    }
                }
            }
            let count = pos.len();
            let mut attrs = Vec::new();
            let mut streams = vec![
                (
                    "POSITION",
                    "VEC3",
                    pos.iter().flatten().copied().collect::<Vec<f32>>(),
                ),
                ("NORMAL", "VEC3", nrm.iter().flatten().copied().collect()),
                (
                    "TEXCOORD_0",
                    "VEC2",
                    uvs.iter().flatten().copied().collect(),
                ),
            ];
            if colour.is_some() {
                streams.push(("COLOR_0", "VEC4", cols.iter().flatten().copied().collect()));
            }
            for (name, kind, data) in streams {
                let bytes: Vec<u8> = data.iter().flat_map(|f| f.to_le_bytes()).collect();
                let bv = view(&mut bin, &bytes, Some(34962));
                let bounds = if name == "POSITION" {
                    let lo = (0..3).map(|k| pos.iter().map(|p| p[k]).fold(f32::INFINITY, f32::min));
                    let hi =
                        (0..3).map(|k| pos.iter().map(|p| p[k]).fold(f32::NEG_INFINITY, f32::max));
                    format!(",\"min\":[{}],\"max\":[{}]", list(lo), list(hi))
                } else {
                    String::new()
                };
                accessors.push(format!(
                    "{{\"bufferView\":{bv},\"componentType\":5126,\"count\":{count},\"type\":\"{kind}\"{bounds}}}"
                ));
                attrs.push(format!("\"{name}\":{}", accessors.len() - 1));
            }
            let (bytes, kind): (Vec<u8>, u32) = if count <= usize::from(u16::MAX) {
                ((0..count as u16).flat_map(u16::to_le_bytes).collect(), 5123)
            } else {
                ((0..count as u32).flat_map(u32::to_le_bytes).collect(), 5125)
            };
            let bv = view(&mut bin, &bytes, Some(34963));
            accessors.push(format!(
                "{{\"bufferView\":{bv},\"componentType\":{kind},\"count\":{count},\"type\":\"SCALAR\"}}"
            ));
            meshes.push(format!(
                "{{\"primitives\":[{{\"attributes\":{{{}}},\"indices\":{},\"material\":0}}]}}",
                attrs.join(","),
                accessors.len() - 1
            ));
            mesh_of[ni] = Some(meshes.len() - 1);
        }
        for (ni, node) in level.nodes.iter().enumerate() {
            // The root is named after the file (`<stem>_LOD<n>`), the rest as in the kit.
            let name = if node.parent.is_none() {
                format!("{stem}_LOD{lod}")
            } else {
                node.name.clone()
            };
            let mut s = format!("{{\"name\":\"{name}\"");
            let local = match node.parent {
                Some(p) => [0, 1, 2].map(|k| node.origin[k] - level.nodes[p].origin[k]),
                None => node.origin,
            };
            if local != [0, 0, 0] {
                let _ = write!(s, ",\"translation\":[{}]", list(local.map(metres)));
            }
            if let Some(m) = mesh_of[ni] {
                let _ = write!(s, ",\"mesh\":{m}");
            }
            let kids: Vec<usize> = level
                .nodes
                .iter()
                .enumerate()
                .filter(|(_, c)| c.parent == Some(ni))
                .map(|(i, _)| base + i)
                .collect();
            if !kids.is_empty() {
                let _ = write!(s, ",\"children\":[{}]", list(kids));
            }
            s.push('}');
            nodes.push(s);
        }
        roots.push(base);
    }
    let image = match image {
        ImageSrc::Embed(png) => format!(
            "\"mimeType\":\"image/png\",\"bufferView\":{}",
            view(&mut bin, png, None)
        ),
        ImageSrc::Sibling(name) => format!("\"uri\":\"{name}\""),
    };
    let detail_view = detail.map(|d| view(&mut bin, d, None));
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let (normal, texture2, image2) = match detail_view {
        Some(v) => (
            ",\"normalTexture\":{\"index\":1}".to_owned(),
            ",{\"source\":1}".to_owned(),
            format!(
                ",{{\"name\":\"sf_detail_{stem}\",\"mimeType\":\"image/png\",\"bufferView\":{v}}}"
            ),
        ),
        None => (String::new(), String::new(), String::new()),
    };
    let json = format!(
        "{{\"asset\":{{\"version\":\"2.0\",\"generator\":\"sf_model_gen paint\"}},\"scene\":0,\"scenes\":[{{\"nodes\":[{}]}}],\"nodes\":[{}],\"meshes\":[{}],\"materials\":[{{\"name\":\"{stem}_painted\",{alpha},\"pbrMetallicRoughness\":{{\"baseColorTexture\":{{\"index\":0}},\"metallicFactor\":0,\"roughnessFactor\":1}}{normal}}}],\"textures\":[{{\"source\":0}}{texture2}],\"images\":[{{\"name\":\"{stem}_basecolor\",{image}}}{image2}],\"accessors\":[{}],\"bufferViews\":[{}],\"buffers\":[{{\"byteLength\":{}}}]}}",
        list(roots.iter()),
        nodes.join(","),
        meshes.join(","),
        accessors.join(","),
        views.join(","),
        bin.len()
    );
    let mut json = json.into_bytes();
    while !json.len().is_multiple_of(4) {
        json.push(b' ');
    }
    let total = 12 + 8 + json.len() + 8 + bin.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(json.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&json);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}
