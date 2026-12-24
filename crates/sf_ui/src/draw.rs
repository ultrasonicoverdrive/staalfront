//! The draw list: everything the UI draws in a frame as one vertex/index
//! buffer, drawn with **one draw call** (WP11.17g).
//!
//! Every primitive is a textured quad; a solid rectangle samples the white
//! texel of the atlas. Quads are appended in painter's order. Everything the UI
//! shows lives in the one atlas (glyphs, skin, cursors, build pictures and the
//! minimap image), and how a quad reads its texels travels with the quad: the
//! vertex carries a mode ([`Texture`]), so no quad starts a new batch and
//! `UiRenderer` draws the whole list (world layer and panels) at once.
//!
//! UV coordinates are in texels; the shader divides by the texture size, so
//! quads recorded before the atlas grew stay valid.

use bytemuck::{Pod, Zeroable};

use crate::color::Color;
use crate::layout::Rect;
use crate::plate::BoxParams;

/// How a quad reads the atlas: its vertices carry it as [`Vertex::mode`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Texture {
    /// Glyphs and skin: coverage and shading, tinted by the vertex colour, never decoded.
    Atlas,
    /// The same atlas, read as **colour pictures** (WP3.5 the cursors, WP11.17h the build
    /// pictures, WP11.17g the minimap image): their texels are sRGB colours, decoded to linear
    /// light by the GPU (through an sRGB view of the atlas, before filtering) when the target is
    /// an sRGB format.
    Sprites,
    /// A box the shader paints itself (WP11.17m-1, [`crate::plate`]); the vertex names its
    /// [`BoxParams`] in the draw list.
    Box,
    /// A layer of the picture array (WP11.17m-1, [`crate::picture`]); the vertex names the layer.
    Picture,
    /// The radar map (WP11.17m-3): its picture in the atlas with the light of the beam over it; the vertex
    /// names the box that says where the beam stands ([`DrawList::radar`]).
    Radar,
    /// The veil over what is still to be built (WP11.17m-4, [`DrawList::sweep`]); the vertex names its box.
    Sweep,
    /// The picture of a map that is not played, in a texture of its own (WP15.1b-2, [`crate::Ui::map_picture`]).
    Map,
    /// The one upright picture of what is selected (WP11.17m-6, [`crate::Ui::set_portrait`]), drawn as
    /// [`Texture::Picture`] from a texture of its own.
    Portrait,
}

/// The beam of the radar map; a light without alpha is no beam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    /// How far it reaches, in parts of half the shorter side.
    pub reach: f32,
    /// Where it stands, in turns from north, clockwise.
    pub turn: f32,
    /// The part of a turn the light trails behind it.
    pub trail: f32,
    /// How much of its light is left where the map was never seen.
    pub unseen: f32,
    pub light: Color,
}

impl Texture {
    /// The value of `mode[0]` in a vertex; the shader reads it (`ui.wgsl`). Pinned by a test.
    pub const fn mode(self) -> u8 {
        match self {
            Texture::Atlas => 0,
            Texture::Sprites => 1,
            Texture::Box => 2,
            Texture::Picture => 3,
            Texture::Radar => 4,
            Texture::Sweep => 5,
            Texture::Map => 6,
            Texture::Portrait => 7,
        }
    }
}

/// One UI vertex: position in window pixels, UV in texels, sRGB color, and
/// how it is drawn (`mode[0]` = [`Texture::mode`]; the other three bytes are the
/// number of the box or of the picture's layer, lowest first, and zero for the rest).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub pos: [f32; 2],
    pub uv: [f32; 2],
    pub color: [u8; 4],
    pub mode: [u8; 4],
}

impl Vertex {
    /// How this vertex reads the atlas.
    pub fn texture(&self) -> Texture {
        match self.mode[0] {
            1 => Texture::Sprites,
            2 => Texture::Box,
            3 => Texture::Picture,
            4 => Texture::Radar,
            5 => Texture::Sweep,
            6 => Texture::Map,
            7 => Texture::Portrait,
            _ => Texture::Atlas,
        }
    }

    /// The number of the box ([`DrawList::boxes`]) or of the picture's layer.
    pub fn index(&self) -> usize {
        u32::from_le_bytes([self.mode[1], self.mode[2], self.mode[3], 0]) as usize
    }
}

/// The corners of `r`, clockwise from the top left.
fn corners(r: Rect) -> [(f32, f32); 4] {
    [
        (r.x, r.y),
        (r.right(), r.y),
        (r.right(), r.bottom()),
        (r.x, r.bottom()),
    ]
}

/// UV rectangle in texels: `[u0, v0, u1, v1]`.
pub type Uv = [f32; 4];

#[derive(Clone, Debug, Default)]
pub struct DrawList {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    /// The boxes of the list, in drawing order ([`Texture::Box`]).
    pub boxes: Vec<BoxParams>,
}

impl DrawList {
    pub fn clear(&mut self) {
        self.vertices.clear();
        self.indices.clear();
        self.boxes.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Number of quads recorded.
    pub fn quad_count(&self) -> usize {
        self.indices.len() / 6
    }

    /// The vertices of quad `i` (top-left, top-right, bottom-right, bottom-left), in drawing order.
    pub fn quad_vertices(&self, i: usize) -> &[Vertex] {
        &self.vertices[i * 4..i * 4 + 4]
    }

    /// The texture mode of every quad, in drawing order.
    pub fn quad_textures(&self) -> impl Iterator<Item = Texture> + '_ {
        self.vertices.chunks_exact(4).map(|q| q[0].texture())
    }

    /// Quads drawn with `texture`.
    pub fn quads_with(&self, texture: Texture) -> usize {
        self.quad_textures().filter(|t| *t == texture).count()
    }

    /// An axis-aligned quad.
    pub fn quad(&mut self, texture: Texture, rect: Rect, uv: Uv, color: Color) {
        if rect.w <= 0.0 || rect.h <= 0.0 || color.3 == 0 {
            return;
        }
        self.quad_points(texture, corners(rect), uv, color);
    }

    /// A quad with arbitrary corners (clockwise from top-left), same UVs.
    pub fn quad_points(&mut self, texture: Texture, p: [(f32, f32); 4], uv: Uv, color: Color) {
        self.push(texture, 0, p, uv, color);
    }

    /// A box ([`crate::plate`]): one quad, its shadow included. `alpha` fades the whole.
    pub fn painted(&mut self, params: BoxParams, alpha: u8) {
        let r = params.rect();
        if r.w <= 0.0 || r.h <= 0.0 || alpha == 0 {
            return;
        }
        let index = self.boxes.len() as u32;
        self.boxes.push(params);
        let shade = Color::WHITE.with_alpha(alpha);
        self.push(
            Texture::Box,
            index,
            corners(params.bounds()),
            [0.0; 4],
            shade,
        );
    }

    /// Layer `layer` of the picture array over `rect`: the texels `uv` of it, `tint` over its team area.
    pub fn picture(&mut self, rect: Rect, layer: u8, uv: Uv, tint: Color) {
        if rect.w <= 0.0 || rect.h <= 0.0 || tint.3 == 0 {
            return;
        }
        self.push(Texture::Picture, u32::from(layer), corners(rect), uv, tint);
    }

    /// The portrait over `rect`: the texels `uv` of it, `tint` over its team area.
    pub fn portrait(&mut self, rect: Rect, uv: Uv, tint: Color) {
        if rect.w <= 0.0 || rect.h <= 0.0 || tint.3 == 0 {
            return;
        }
        self.push(Texture::Portrait, 0, corners(rect), uv, tint);
    }

    /// The quads from number `first` on moved by `(dx, dy)` pixels and faded to `alpha` (0 to 1) of what they
    /// are, their boxes with them: a part of the HUD that is on its way (WP11.17m-6). Hit tests are the caller's
    /// and stay where the part comes to rest.
    pub fn carry(&mut self, first: usize, (dx, dy): (f32, f32), alpha: f32) {
        let mut moved = usize::MAX;
        for v in &mut self.vertices[4 * first..] {
            v.pos = [v.pos[0] + dx, v.pos[1] + dy];
            v.color[3] = (f32::from(v.color[3]) * alpha.clamp(0.0, 1.0)).round() as u8;
            let boxed = matches!(v.texture(), Texture::Box | Texture::Radar | Texture::Sweep);
            // The four corners of a quad name the same box.
            if boxed && v.index() != moved {
                moved = v.index();
                let rect = &mut self.boxes[moved].rect;
                (rect[0], rect[1]) = (rect[0] + dx, rect[1] + dy);
            }
        }
    }

    /// The quads of `other` from number `first` on after these, with their boxes.
    pub fn append(&mut self, other: &DrawList, first: usize) {
        for q in other.vertices[4 * first..].chunks_exact(4) {
            let mut mode = q[0].mode;
            if matches!(
                q[0].texture(),
                Texture::Box | Texture::Radar | Texture::Sweep
            ) {
                let [low, middle, high, _] = (self.boxes.len() as u32).to_le_bytes();
                self.boxes.push(other.boxes[q[0].index()]);
                mode = [mode[0], low, middle, high];
            }
            let base = self.vertices.len() as u32;
            self.vertices
                .extend(q.iter().map(|v| Vertex { mode, ..*v }));
            self.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    /// The quads from number `first` on once more, `dy` pixels lower, in `color`.
    pub fn repeat(&mut self, first: usize, dy: f32, color: Color) {
        for q in first..self.quad_count() {
            let mut corners = [self.vertices[4 * q]; 4];
            corners.copy_from_slice(&self.vertices[4 * q..4 * q + 4]);
            let base = self.vertices.len() as u32;
            for v in corners {
                self.vertices.push(Vertex {
                    pos: [v.pos[0], v.pos[1] + dy],
                    color: color.to_array(),
                    ..v
                });
            }
            self.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    }

    fn push(&mut self, texture: Texture, index: u32, p: [(f32, f32); 4], uv: Uv, color: Color) {
        let base = self.vertices.len() as u32;
        let c = color.to_array();
        let corners = [
            (p[0], [uv[0], uv[1]]),
            (p[1], [uv[2], uv[1]]),
            (p[2], [uv[2], uv[3]]),
            (p[3], [uv[0], uv[3]]),
        ];
        let [low, middle, high, _] = index.to_le_bytes();
        let mode = [texture.mode(), low, middle, high];
        for ((x, y), uv) in corners {
            self.vertices.push(Vertex {
                pos: [x, y],
                uv,
                color: c,
                mode,
            });
        }
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// The radar map on `rect`: `uv` is its picture in the atlas, `beam` the light that goes round over it.
    pub fn radar(&mut self, rect: Rect, uv: [f32; 4], beam: &Beam) {
        let index = self.boxes.len() as u32;
        self.boxes.push(BoxParams {
            rect: [rect.x, rect.y, rect.w, rect.h],
            shape: [
                rect.w.min(rect.h) * 0.5 * beam.reach,
                beam.turn,
                beam.trail,
                beam.unseen,
            ],
            ..bytemuck::Zeroable::zeroed()
        });
        self.push(Texture::Radar, index, corners(rect), uv, beam.light);
    }

    /// A veil in the colour `veil` over the part of `rect` a hand has not passed yet, which turns from the
    /// top clockwise and stands at `done` (0 to 1). `hand` is the glow that fades
    /// behind that edge, over what is done, `wide` pixels far.
    pub fn sweep(&mut self, rect: Rect, done: f32, veil: Color, hand: Color, wide: f32) {
        if rect.w <= 0.0 || rect.h <= 0.0 || done >= 1.0 {
            return;
        }
        let index = self.boxes.len() as u32;
        self.boxes.push(BoxParams {
            rect: [rect.x, rect.y, rect.w, rect.h],
            shape: [done.max(0.0), wide, 0.0, 0.0],
            c_edge: [u32::from_le_bytes(hand.to_array()), 0, 0, 0],
            ..bytemuck::Zeroable::zeroed()
        });
        self.push(Texture::Sweep, index, corners(rect), [0.0; 4], veil);
    }

    /// A solid rectangle (samples the white texel at `white`).
    pub fn rect(&mut self, white: (f32, f32), rect: Rect, color: Color) {
        let uv = [white.0, white.1, white.0, white.1];
        self.quad(Texture::Atlas, rect, uv, color);
    }

    /// A rectangle outline of `thickness` pixels, drawn inside `rect`.
    pub fn outline(&mut self, white: (f32, f32), rect: Rect, thickness: f32, color: Color) {
        let t = thickness.min(rect.w * 0.5).min(rect.h * 0.5);
        self.rect(white, Rect::new(rect.x, rect.y, rect.w, t), color);
        self.rect(
            white,
            Rect::new(rect.x, rect.bottom() - t, rect.w, t),
            color,
        );
        self.rect(
            white,
            Rect::new(rect.x, rect.y + t, t, rect.h - 2.0 * t),
            color,
        );
        self.rect(
            white,
            Rect::new(rect.right() - t, rect.y + t, t, rect.h - 2.0 * t),
            color,
        );
    }

    /// A line segment of `thickness` pixels (a rotated quad).
    pub fn line(
        &mut self,
        white: (f32, f32),
        a: (f32, f32),
        b: (f32, f32),
        thickness: f32,
        color: Color,
    ) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-3 || color.3 == 0 {
            return;
        }
        let (nx, ny) = (-dy / len * thickness * 0.5, dx / len * thickness * 0.5);
        let uv = [white.0, white.1, white.0, white.1];
        self.quad_points(
            Texture::Atlas,
            [
                (a.0 + nx, a.1 + ny),
                (b.0 + nx, b.1 + ny),
                (b.0 - nx, b.1 - ny),
                (a.0 - nx, a.1 - ny),
            ],
            uv,
            color,
        );
    }
}

/// A drawing handle on a [`DrawList`] for the game's own overlays: solid
/// rectangles, outlines and lines in window pixels, none of which blocks
/// input. [`Ui::world_layer`](crate::Ui::world_layer) hands out the one that
/// is drawn **under** the panels (selection rings, health bars and the drag
/// rectangle of WP3.3 live there), so a panel never has a ring painted over
/// it.
pub struct Layer<'a> {
    list: &'a mut DrawList,
    white: (f32, f32),
    rings: Option<crate::signs::Rings>,
}

impl<'a> Layer<'a> {
    pub(crate) fn new(
        list: &'a mut DrawList,
        white: (f32, f32),
        rings: Option<crate::signs::Rings>,
    ) -> Self {
        Self { list, white, rings }
    }

    /// The ring of a selected unit as it lies on the ground: `centre` and the points `across` (at its
    /// right) and `down` (at its front) of a circle in perspective, `opposite` the two beyond the centre.
    /// Four quads, one for each quarter; none before [`crate::Ui::set_rings`]. The line is as wide as the
    /// ring's look says times `scale` (the UI scale): a larger scale takes a smaller quarter and enlarges it.
    pub fn ring(&mut self, centre: [f32; 2], axes: [[f32; 2]; 4], scale: f32, color: Color) {
        let Some(rings) = self.rings else {
            return;
        };
        let long = |p: [f32; 2]| (p[0] - centre[0]).hypot(p[1] - centre[1]);
        let radius = axes.into_iter().map(long).fold(0.0, f32::max);
        let near = |(r, _): &&(f32, crate::atlas::AtlasRect)| *r * scale >= radius * 0.75;
        let (r, at) = *rings.0.iter().find(near).unwrap_or(&rings.0[4]);
        // The quarter reaches a little beyond the ring's own radius.
        let k = (at.w as f32 - 0.5) / r;
        let (x, y, end) = (at.x as f32, at.y as f32, at.w as f32);
        let uv = [x + 0.5, y + 0.5, x + end, y + end];
        for i in 0..4 {
            let (a, b) = (axes[i], axes[(i + 1) % 4]);
            let to = |u: f32, v: f32| {
                let of =
                    |c: usize| centre[c] + (a[c] - centre[c]) * k * u + (b[c] - centre[c]) * k * v;
                (of(0), of(1))
            };
            let quad = [to(0.0, 0.0), to(1.0, 0.0), to(1.0, 1.0), to(0.0, 1.0)];
            self.list.quad_points(Texture::Sprites, quad, uv, color);
        }
    }

    /// A solid rectangle.
    pub fn fill(&mut self, rect: Rect, color: Color) {
        self.list.rect(self.white, rect, color);
    }

    /// A rectangle outline of `thickness` pixels, drawn inside `rect`.
    pub fn outline(&mut self, rect: Rect, thickness: f32, color: Color) {
        self.list.outline(self.white, rect, thickness, color);
    }

    /// A solid quad with arbitrary corners, clockwise from the top-left on the
    /// screen: a cell of the ground seen in perspective (WP6.2).
    pub fn fill_quad(&mut self, corners: [(f32, f32); 4], color: Color) {
        if color.3 == 0 {
            return;
        }
        let uv = [self.white.0, self.white.1, self.white.0, self.white.1];
        self.list.quad_points(Texture::Atlas, corners, uv, color);
    }

    /// A line segment of `thickness` pixels.
    pub fn line(&mut self, a: (f32, f32), b: (f32, f32), thickness: f32, color: Color) {
        self.list.line(self.white, a, b, thickness, color);
    }

    /// Segments through `points`; with `closed` the last point joins the
    /// first.
    pub fn polyline(&mut self, points: &[[f32; 2]], closed: bool, thickness: f32, color: Color) {
        for pair in points.windows(2) {
            self.line(
                (pair[0][0], pair[0][1]),
                (pair[1][0], pair[1][1]),
                thickness,
                color,
            );
        }
        if closed && points.len() > 2 {
            let (a, b) = (points[points.len() - 1], points[0]);
            self.line((a[0], a[1]), (b[0], b[1]), thickness, color);
        }
    }

    /// Quads recorded in the whole list so far.
    pub fn quad_count(&self) -> usize {
        self.list.quad_count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: (f32, f32) = (1.0, 1.0);

    #[test]
    fn fill_quad_is_one_solid_quad_with_the_given_corners() {
        let mut d = DrawList::default();
        let corners = [(10.0, 10.0), (50.0, 12.0), (60.0, 40.0), (5.0, 38.0)];
        Layer::new(&mut d, WHITE, None).fill_quad(corners, Color(1, 2, 3, 200));
        assert_eq!(
            (d.vertices.len(), d.indices.len(), d.quad_count()),
            (4, 6, 1)
        );
        let got: Vec<(f32, f32)> = d.vertices.iter().map(|v| (v.pos[0], v.pos[1])).collect();
        assert_eq!(got, corners.to_vec());
        // Every corner samples the white texel.
        assert!(d.vertices.iter().all(|v| v.uv == [WHITE.0, WHITE.1]));
        // A fully transparent quad is not drawn.
        Layer::new(&mut d, WHITE, None).fill_quad(corners, Color(1, 2, 3, 0));
        assert_eq!(d.quad_count(), 1);
    }

    #[test]
    fn rect_makes_one_quad() {
        let mut d = DrawList::default();
        d.rect(WHITE, Rect::new(0.0, 0.0, 10.0, 10.0), Color::WHITE);
        d.rect(WHITE, Rect::new(20.0, 0.0, 10.0, 10.0), Color::WHITE);
        assert_eq!(
            (d.vertices.len(), d.indices.len(), d.quad_count()),
            (8, 12, 2)
        );
        assert_eq!(d.quads_with(Texture::Atlas), 2);
    }

    /// WP11.17g: the mode travels with the quad, so coverage and colour quads share one list (one
    /// draw call) in painter's order. The mode values are what `ui.wgsl` compares with.
    #[test]
    fn coverage_and_colour_quads_share_one_batch() {
        assert_eq!((Texture::Atlas.mode(), Texture::Sprites.mode()), (0, 1));
        assert_eq!(std::mem::size_of::<Vertex>(), 24);
        let mut d = DrawList::default();
        let r = Rect::new(0.0, 0.0, 4.0, 4.0);
        d.rect(WHITE, r, Color::WHITE);
        d.quad(Texture::Sprites, r, [0.0, 0.0, 8.0, 8.0], Color::WHITE);
        d.rect(WHITE, r, Color::WHITE);
        let kinds: Vec<_> = d.quad_textures().collect();
        assert_eq!(
            kinds,
            vec![Texture::Atlas, Texture::Sprites, Texture::Atlas]
        );
        let modes: Vec<[u8; 4]> = d.vertices.iter().map(|v| v.mode).collect();
        assert_eq!(modes[0..4], [[0, 0, 0, 0]; 4]);
        assert_eq!(modes[4..8], [[1, 0, 0, 0]; 4]);
        assert_eq!(modes[8..12], [[0, 0, 0, 0]; 4]);
        // One run of indices covers them all, in order.
        assert_eq!(
            d.indices,
            vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7, 8, 9, 10, 8, 10, 11]
        );
    }

    #[test]
    fn empty_and_transparent_quads_are_skipped() {
        let mut d = DrawList::default();
        d.rect(WHITE, Rect::new(0.0, 0.0, 0.0, 10.0), Color::WHITE);
        d.rect(WHITE, Rect::new(0.0, 0.0, 10.0, 10.0), Color::TRANSPARENT);
        assert!(d.is_empty());
    }

    #[test]
    fn line_is_a_quad_of_the_right_thickness() {
        let mut d = DrawList::default();
        d.line(WHITE, (0.0, 0.0), (10.0, 0.0), 2.0, Color::WHITE);
        assert_eq!(d.quad_count(), 1);
        let ys: Vec<f32> = d.vertices.iter().map(|v| v.pos[1]).collect();
        assert!(ys.contains(&1.0) && ys.contains(&-1.0));
        d.line(WHITE, (3.0, 3.0), (3.0, 3.0), 2.0, Color::WHITE);
        assert_eq!(d.quad_count(), 1, "a zero-length line draws nothing");
    }

    #[test]
    fn outline_has_four_sides_that_stay_inside() {
        let mut d = DrawList::default();
        let r = Rect::new(5.0, 5.0, 20.0, 10.0);
        d.outline(WHITE, r, 2.0, Color::WHITE);
        assert_eq!(d.quad_count(), 4);
        for v in &d.vertices {
            assert!(v.pos[0] >= r.x && v.pos[0] <= r.right());
            assert!(v.pos[1] >= r.y && v.pos[1] <= r.bottom());
        }
    }

    /// A box and a picture are one quad each, named in the vertex, in the painter's order.
    #[test]
    fn a_box_and_a_picture_name_themselves_in_the_vertex() {
        use crate::plate::{BoxLook, Cut};
        assert_eq!((Texture::Box.mode(), Texture::Picture.mode()), (2, 3));
        assert_eq!((Texture::Map.mode(), Texture::Portrait.mode()), (6, 7));
        let mut d = DrawList::default();
        let r = Rect::new(10.0, 10.0, 40.0, 20.0);
        let look = BoxLook::flat(Color(1, 2, 3, 255));
        let on = |r: Rect| BoxParams::new(&look, r, Cut::None, 0.0, 1.0, None);
        for _ in 0..300 {
            d.painted(on(r), 255);
        }
        d.picture(r, 46, [0.0, 0.0, 240.0, 176.0], Color(134, 52, 44, 255));
        assert_eq!((d.quad_count(), d.boxes.len()), (301, 300));
        let last = d.quad_vertices(299)[0];
        assert_eq!((last.texture(), last.index()), (Texture::Box, 299));
        assert_eq!(last.mode, [2, 43, 1, 0]);
        let picture = d.quad_vertices(300)[2];
        assert_eq!((picture.texture(), picture.index()), (Texture::Picture, 46));
        assert_eq!((picture.pos, picture.uv), ([50.0, 30.0], [240.0, 176.0]));
        d.clear();
        assert!(d.boxes.is_empty() && d.is_empty());
        // Nothing to see, nothing drawn.
        d.painted(on(Rect::new(0.0, 0.0, 0.0, 5.0)), 255);
        d.painted(on(r), 0);
        d.picture(r, 0, [0.0; 4], Color::TRANSPARENT);
        d.portrait(r, [0.0; 4], Color::TRANSPARENT);
        assert!(d.is_empty() && d.boxes.is_empty());
        d.portrait(r, [0.0, 0.0, 9.0, 12.0], Color(1, 2, 3, 255));
        assert_eq!(d.quad_vertices(0)[0].texture(), Texture::Portrait);
        assert_eq!(d.quad_vertices(0)[2].uv, [9.0, 12.0]);
    }

    /// What is carried moves with its boxes and fades; what was drawn before it stays.
    #[test]
    fn a_part_that_is_carried_moves_with_its_boxes_and_fades() {
        use crate::plate::{BoxLook, Cut};
        let look = BoxLook::flat(Color(1, 2, 3, 255));
        let r = Rect::new(10.0, 10.0, 40.0, 20.0);
        let on = |r: Rect| BoxParams::new(&look, r, Cut::None, 0.0, 1.0, None);
        let mut d = DrawList::default();
        d.painted(on(r), 255);
        let first = d.quad_count();
        d.painted(on(r), 200);
        d.painted(on(r), 255);
        d.rect(WHITE, r, Color(9, 9, 9, 100));
        let still = d.clone();
        d.carry(first, (3.0, -4.0), 0.5);
        assert_eq!(d.boxes[0], still.boxes[0]);
        assert_eq!(d.vertices[..4], still.vertices[..4]);
        for i in [1, 2] {
            assert_eq!(d.boxes[i].rect, [13.0, 6.0, 40.0, 20.0], "moved once");
        }
        let alpha = |q: usize| d.quad_vertices(q)[2].color[3];
        assert_eq!([alpha(1), alpha(2), alpha(3)], [100, 128, 50]);
        assert_eq!(d.quad_vertices(3)[0].pos, [13.0, 6.0]);
        assert_eq!(d.indices, still.indices);
        // Taken over into another list each keeps its own box.
        let mut e = DrawList::default();
        e.painted(on(Rect::new(0.0, 0.0, 5.0, 5.0)), 255);
        e.append(&d, first);
        assert_eq!((e.quad_count(), e.boxes.len()), (4, 3));
        assert_eq!(e.quad_vertices(2)[3].index(), 2);
        assert_eq!(e.boxes[1..], d.boxes[1..]);
        assert_eq!(e.quad_vertices(3)[0].pos, [13.0, 6.0]);
        assert_eq!(e.indices[18..], [12, 13, 14, 12, 14, 15]);
    }
}
