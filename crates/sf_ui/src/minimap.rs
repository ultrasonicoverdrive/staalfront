//! The minimap: the picture of the map ([`crate::radar`]), what the player knows of it, the marks on it
//! ([`crate::radar_marks`]), the camera's field of view, and click/drag to move the camera.
//!
//! # The picture
//! It is painted on the CPU at the size it is shown at, one texel a pixel (at most [`MOST_SIDE`], a larger
//! map on the screen enlarges it), into a slot of the UI atlas. A new size, scale or look paints it anew; a
//! change of fog or ore paints and uploads the texels round the cells that changed. Everything that moves
//! is drawn over it as quads every frame. A top-down pass of the real terrain was rejected: it would tie the
//! minimap to the terrain's chunks and LOD and cost a depth buffer and a second scene pass.
//!
//! # Coordinates
//! The map is `map_w x map_h` metres with `x` east and `z` south; north is
//! up on the minimap, like on screen. The map is centred in the panel with
//! its aspect ratio kept ([`MinimapGeometry`]).
//!
//! A map side that is not a multiple of the 4 m cell ends in a partial cell:
//! the picture holds whole cells (`Map::size_in_cells` rounds up), so it covers
//! a little more than the map. The panel shows the map in metres and only the
//! part of the picture that lies on it ([`Minimap::uv`]), so every cell is drawn
//! where its metres are and the marks, the field of view and the clicks agree.

use sf_data::map::Map;
use sf_data::terrain::TerrainTypes;
use sf_math::CELL_METRES;
use sf_render::Camera;
use sf_render::camera::DVec2;

use crate::layout::Rect;
use crate::radar::{Fog, Ground, Painter, Part, RadarLook};
use crate::radar_marks::Mark;
use crate::ui::Ui;

/// The longest side of the picture in texels. An engine constant: the atlas has room for one of this size.
pub const MOST_SIDE: u32 = 416;

/// The changed cells of one update are painted in at most this many groups each way. An engine constant.
const GROUPS: u32 = 6;

/// The picture: sRGB RGBA8, row-major, top row = north. Alpha is how much the player knows of the place (0 =
/// never seen); the beam is weaker there, the picture is drawn opaque.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MinimapImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// What the local player knows of a cell, for the minimap's colouring (WP8.4).
pub const SHROUD: u8 = 0;
/// Seen before, not now.
pub const FOG: u8 = 1;
/// Seen now.
pub const VISIBLE: u8 = 2;

/// The state of each of the `width` by `height` cells from the two bitsets of the snapshot (bit
/// `y * width + x`): visible wins over explored, neither is shroud.
pub fn fog_states(width: u32, height: u32, visible: &[u64], explored: &[u64]) -> Vec<u8> {
    let bit = |words: &[u64], i: usize| words.get(i / 64).is_some_and(|w| w >> (i % 64) & 1 == 1);
    (0..(width as usize * height as usize))
        .map(|i| {
            if bit(visible, i) {
                VISIBLE
            } else if bit(explored, i) {
                FOG
            } else {
                SHROUD
            }
        })
        .collect()
}

/// The minimap of one map.
#[derive(Clone, Debug)]
pub struct Minimap {
    painter: Painter,
    image: MinimapImage,
    /// The look and the scale the picture was painted with; `None` before the first.
    painted: Option<(&'static RadarLook, f32)>,
    /// The state of each cell and the same, softened; `None` = no fog.
    fog: Option<(Vec<u8>, Fog)>,
    /// What was painted since the last upload.
    fresh: Option<Part>,
    cells: (u32, u32),
    map_size: (f32, f32),
}

impl Minimap {
    /// The minimap of `map`, not painted yet ([`Minimap::fit`]).
    pub fn new(map: &Map, look: &RadarLook) -> Self {
        let (cw, ch) = map.size_in_cells();
        let cells = (cw.max(1), ch.max(1));
        let mut by_id = [Ground::Open; 256];
        for t in TerrainTypes::embedded().iter() {
            by_id[usize::from(t.id)] = look.ground_of(&t.name);
        }
        let ground = |i: u32| {
            let id = map.terrain().and_then(|t| t.get(i % cells.0, i / cells.0));
            id.map_or(Ground::Open, |id| by_id[usize::from(id)])
        };
        let grounds = (0..cells.0 * cells.1).map(ground).collect();
        Self {
            painter: Painter::new(grounds, (cells.0 as usize, cells.1 as usize)),
            image: MinimapImage::default(),
            painted: None,
            fog: None,
            fresh: None,
            cells,
            map_size: (map.width() as f32, map.height() as f32),
        }
    }

    /// Paints the picture for a map of `shown` pixels at `scale` pixels a logical one, unless it is that
    /// already. Returns whether it painted.
    pub fn fit(&mut self, look: &'static RadarLook, shown: (f32, f32), scale: f32) -> bool {
        // The picture spans whole cells, the map ends inside the last one.
        let cell = CELL_METRES as f32;
        let w = shown.0 * self.cells.0 as f32 * cell / self.map_size.0.max(1e-3);
        let h = shown.1 * self.cells.1 as f32 * cell / self.map_size.1.max(1e-3);
        let less = (MOST_SIDE as f32 / w.max(h).max(1.0)).min(1.0);
        let size = [w, h].map(|v| ((v * less).round() as u32).clamp(2, MOST_SIDE));
        let size = (size[0], size[1]);
        let scale = scale * less;
        let same = |(l, s): (&RadarLook, f32)| std::ptr::eq(l, look) && s == scale;
        if self.painter.size() == size && self.painted.is_some_and(same) {
            return false;
        }
        self.painter.lay_ground(look, size, scale);
        self.painted = Some((look, scale));
        (self.image.width, self.image.height) = size;
        self.image.rgba = vec![0; (size.0 * size.1 * 4) as usize];
        self.paint(&[self.painter.whole()]);
        true
    }

    /// Paints round the cells `changed`: those near each other as one part, so that two units in opposite
    /// corners do not paint what lies between them. Returns how many cells there were.
    fn paint_cells(&mut self, changed: impl Iterator<Item = (u32, u32)>) -> usize {
        let mut parts = [None::<Part>; (GROUPS * GROUPS) as usize];
        let (cw, ch) = self.cells;
        let mut cells = 0;
        for (x, y) in changed {
            let p = self.painter.part_of(x, y);
            let group = &mut parts[(y * GROUPS / ch * GROUPS + x * GROUPS / cw) as usize];
            *group = Some(group.map_or(p, |g| g.with(p)));
            cells += 1;
        }
        let parts: Vec<Part> = parts.into_iter().flatten().collect();
        self.paint(&parts);
        cells
    }

    fn paint(&mut self, parts: &[Part]) {
        let Some((look, _)) = self.painted else {
            return;
        };
        let parts: Vec<Part> = parts.iter().copied().filter(|p| !p.is_empty()).collect();
        let fog = self.fog.as_ref().map(|f| &f.1);
        self.painter.paint(look, fog, &parts, &mut self.image.rgba);
        self.fresh = parts.into_iter().chain(self.fresh).reduce(Part::with);
    }

    /// Lays the fog of war over the picture (WP8.4): `states` is one of [`SHROUD`], [`FOG`], [`VISIBLE`]
    /// per gameplay cell, row-major (`map.size_in_cells()`); `None` takes the fog off. Returns whether
    /// anything changed; a `states` of the wrong length is refused (false, nothing changed).
    pub fn set_fog(&mut self, states: Option<&[u8]>) -> bool {
        let (cw, ch) = self.cells;
        if states.is_some_and(|s| s.len() != (cw * ch) as usize) {
            return false;
        }
        let old = match (states, self.fog.take()) {
            (None, None) => return false,
            (Some(new), Some(old)) if new == old.0 => {
                self.fog = Some(old);
                return false;
            }
            (_, old) => old,
        };
        let cells = (cw as usize, ch as usize);
        self.fog = states.map(|s| (s.to_vec(), Fog::new(cells, s)));
        match (states, old) {
            (Some(new), Some((old, _))) => {
                let changed = (0..cw * ch).filter(|&i| new[i as usize] != old[i as usize]);
                self.paint_cells(changed.map(|i| (i % cw, i / cw)));
            }
            _ => self.paint(&[self.painter.whole()]),
        }
        true
    }

    /// Sets how much ore single cells hold (WP7.1), each `(x, y, amount)` with 0 = none and 1 = full.
    /// Returns how many of them held something else before.
    pub fn set_ore(&mut self, cells: &[(u32, u32, f32)]) -> usize {
        let mut changed = Vec::new();
        for &(x, y, amount) in cells {
            if self.painter.set_ore(x, y, amount) {
                changed.push((x, y));
            }
        }
        self.paint_cells(changed.into_iter())
    }

    pub fn image(&self) -> &MinimapImage {
        &self.image
    }

    /// The part of the picture that lies on the map, in its texels
    /// (`[u0, v0, u1, v1]`): the whole picture when the map is a whole number of
    /// cells, less when it ends in a partial cell.
    pub fn uv(&self) -> [f32; 4] {
        let cell = CELL_METRES as f32;
        [
            0.0,
            0.0,
            self.image.width as f32 * self.map_size.0 / (self.cells.0 as f32 * cell),
            self.image.height as f32 * self.map_size.1 / (self.cells.1 as f32 * cell),
        ]
    }

    pub fn map_size(&self) -> (f32, f32) {
        self.map_size
    }

    /// The map's size in cells.
    pub fn cells(&self) -> (u32, u32) {
        self.cells
    }

    /// Whether this is the minimap of the same ground as `other`, whatever was painted, seen or mined.
    pub fn same_ground(&self, other: &Minimap) -> bool {
        self.map_size == other.map_size
            && self.cells == other.cells
            && self.painter.grounds() == other.painter.grounds()
    }
}

/// What the map shows besides its ground.
pub struct MapShow<'a, M> {
    /// The camera's field of view on the map from [`fov_polygon`]; fewer than 3 points draw nothing.
    pub fov: &'a [(f32, f32)],
    pub marks: M,
    /// Where the beam stands, in turns from north; `None` = no beam.
    pub sweep: Option<f32>,
    /// The marks of the compact HUD.
    pub compact: bool,
}

/// The map-to-panel mapping: the map centred in `frame`, aspect kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinimapGeometry {
    content: Rect,
    map: (f32, f32),
}

impl MinimapGeometry {
    pub fn new(frame: Rect, map: (f32, f32)) -> Self {
        let (mw, mh) = (map.0.max(1e-3), map.1.max(1e-3));
        let k = (frame.w / mw).min(frame.h / mh).max(0.0);
        let (w, h) = (mw * k, mh * k);
        let content = Rect::new(
            frame.x + (frame.w - w) * 0.5,
            frame.y + (frame.h - h) * 0.5,
            w,
            h,
        );
        Self {
            content,
            map: (mw, mh),
        }
    }

    /// Where the map is drawn.
    pub fn content(&self) -> Rect {
        self.content
    }

    /// Screen position of a world position (`x` east, `z` south, metres).
    pub fn world_to_screen(&self, x: f32, z: f32) -> (f32, f32) {
        (
            self.content.x + x / self.map.0 * self.content.w,
            self.content.y + z / self.map.1 * self.content.h,
        )
    }

    /// World position under a screen position (not clamped).
    pub fn screen_to_world(&self, px: f32, py: f32) -> (f32, f32) {
        (
            (px - self.content.x) / self.content.w.max(1e-3) * self.map.0,
            (py - self.content.y) / self.content.h.max(1e-3) * self.map.1,
        )
    }

    /// Like [`MinimapGeometry::screen_to_world`], clamped to the map.
    pub fn screen_to_world_clamped(&self, px: f32, py: f32) -> (f32, f32) {
        let (x, z) = self.screen_to_world(px, py);
        (x.clamp(0.0, self.map.0), z.clamp(0.0, self.map.1))
    }
}

/// The four ground points under the corners of the screen, in world metres,
/// clockwise from the top-left, **not** limited to the map: they can lie
/// outside it when the view reaches past an edge. [`fov_polygon`] is what the
/// minimap draws.
///
/// `viewport` is the window size in pixels (the size the camera was given).
/// A corner whose ray misses the ground (at or above the horizon, only
/// possible with a very flat camera) is pulled toward the screen centre until
/// it hits, so the frame stays a finite quadrilateral.
pub fn fov_quad(camera: &Camera, viewport: (f32, f32)) -> [(f32, f32); 4] {
    let (w, h) = (f64::from(viewport.0), f64::from(viewport.1));
    let centre = DVec2::new(w * 0.5, h * 0.5);
    let corners = [
        DVec2::new(0.0, 0.0),
        DVec2::new(w, 0.0),
        DVec2::new(w, h),
        DVec2::new(0.0, h),
    ];
    corners.map(|c| {
        let p = camera.ground_point(c).unwrap_or_else(|| {
            // Bisect along corner -> centre for the farthest visible point.
            let (mut miss, mut hit) = (0.0f64, 1.0f64);
            for _ in 0..32 {
                let t = (miss + hit) * 0.5;
                if camera.ground_point(c + (centre - c) * t).is_some() {
                    hit = t;
                } else {
                    miss = t;
                }
            }
            camera
                .ground_point(c + (centre - c) * hit)
                .unwrap_or_else(|| camera.focus())
        });
        (p.x as f32, p.y as f32)
    })
}

/// The camera's field of view on the minimap: the part of the ground
/// quadrilateral ([`fov_quad`]) that lies on the map, clockwise from the
/// top-left, in world metres.
///
/// The quadrilateral is clipped against the map rectangle as a polygon
/// (Sutherland-Hodgman, [`clip_to_rect`]), so a view that reaches past an edge
/// is cut straight along that edge and keeps its true shape on the map, and
/// one that reaches past a corner gets the corner of the map as a vertex. The
/// result has 3 to 8 points; it is empty when the view does not touch the map
/// at all (the minimap then draws no frame).
pub fn fov_polygon(camera: &Camera, viewport: (f32, f32), map: (f32, f32)) -> Vec<(f32, f32)> {
    clip_to_rect(&fov_quad(camera, viewport), map)
}

/// Clip a polygon against the rectangle `(0, 0)` to `size` (Sutherland-Hodgman,
/// one rectangle edge after the other). The order of the points is kept; a
/// polygon wholly inside comes back unchanged and one wholly outside comes
/// back empty. Intersections are computed in `f64` and lie exactly on the
/// rectangle's edge.
pub fn clip_to_rect(polygon: &[(f32, f32)], size: (f32, f32)) -> Vec<(f32, f32)> {
    type P = (f64, f64);
    // Keep the points with `coordinate(p) * sign <= limit * sign`.
    fn clip_edge(input: &[P], axis: usize, limit: f64, keep_below: bool) -> Vec<P> {
        let value = |p: P| if axis == 0 { p.0 } else { p.1 };
        let inside = |p: P| {
            if keep_below {
                value(p) <= limit
            } else {
                value(p) >= limit
            }
        };
        let cut = |a: P, b: P| -> P {
            let t = (limit - value(a)) / (value(b) - value(a));
            if axis == 0 {
                (limit, a.1 + t * (b.1 - a.1))
            } else {
                (a.0 + t * (b.0 - a.0), limit)
            }
        };
        let mut out = Vec::with_capacity(input.len() + 2);
        for (i, &cur) in input.iter().enumerate() {
            let prev = input[(i + input.len() - 1) % input.len()];
            match (inside(prev), inside(cur)) {
                (true, true) => out.push(cur),
                (false, true) => {
                    out.push(cut(prev, cur));
                    out.push(cur);
                }
                (true, false) => out.push(cut(prev, cur)),
                (false, false) => {}
            }
        }
        out
    }
    let mut poly: Vec<P> = polygon
        .iter()
        .map(|&(x, z)| (f64::from(x), f64::from(z)))
        .collect();
    let (w, h) = (f64::from(size.0), f64::from(size.1));
    for (axis, limit, keep_below) in [(0, 0.0, false), (0, w, true), (1, 0.0, false), (1, h, true)]
    {
        if poly.is_empty() {
            break;
        }
        poly = clip_edge(&poly, axis, limit, keep_below);
    }
    // A corner of the polygon on the edge, or a polygon touching the map
    // only along an edge or at a point, leaves repeated points: drop them.
    poly.dedup();
    while poly.len() > 1 && poly.first() == poly.last() {
        poly.pop();
    }
    if poly.len() < 3 {
        return Vec::new();
    }
    poly.into_iter()
        .map(|(x, z)| (x as f32, z as f32))
        .collect()
}

impl Ui {
    /// The ground of `minimap`, centred in `frame` with its shape kept: the picture of a map that is not the one
    /// played (WP15.1b-2, the map choice). It is the radar's own picture, a texel a pixel, in a texture of its own,
    /// so the radar's slot in the atlas stays as it is. Painted and uploaded when the map, its size, the scale or
    /// the look is another one than in the last frame; the first frame that does not draw it frees it. One map a
    /// frame. No beam, no marks, no pointer. Returns where the map lies.
    pub fn map_picture(
        &mut self,
        minimap: &Minimap,
        look: &'static RadarLook,
        frame: Rect,
    ) -> MinimapGeometry {
        let geom = MinimapGeometry::new(frame, minimap.map_size);
        let content = geom.content();
        let same = self.map_held.take().filter(|h| h.same_ground(minimap));
        let another = same.is_none();
        let mut held = same.unwrap_or_else(|| minimap.clone());
        if held.fit(look, (content.w, content.h), self.scale()) || another {
            let image = held.image();
            let size = (image.width, image.height);
            let set = self.map_texels.set(size, vec![image.rgba.clone()]);
            debug_assert!(set.is_ok(), "a painted picture has its own size: {set:?}");
        }
        // On whole pixels, so that a texel is a pixel.
        let at = Rect::new(content.x.round(), content.y.round(), content.w, content.h);
        self.image(
            crate::draw::Texture::Map,
            at,
            held.uv(),
            crate::Color::WHITE,
        );
        self.map_held = Some(held);
        self.map_drawn = true;
        geom
    }

    /// Room in the atlas for a minimap image of at most `side` x `side` texels (WP11.17g), taken
    /// once: every later image that fits reuses it (the packer cannot free). The slot has a
    /// one-texel edge on every side, which [`Ui::write_minimap`] fills with the image's own
    /// edge texels, so bilinear sampling at the image's border gives what clamp-to-edge gave on
    /// the texture of its own. Returns `false` when the atlas has no room.
    pub fn reserve_minimap(&mut self, side: u32) -> bool {
        if self
            .minimap_slot
            .is_some_and(|s| s.w >= side + 2 && s.h >= side + 2)
        {
            return true;
        }
        match self.atlas.alloc(side + 2, side + 2) {
            Some(slot) => {
                self.minimap_slot = Some(slot);
                self.minimap_size = None;
                true
            }
            None => false,
        }
    }

    /// The minimap's atlas slot (with its one-texel edge), once reserved.
    pub fn minimap_slot(&self) -> Option<crate::atlas::AtlasRect> {
        self.minimap_slot
    }

    /// Writes what was painted of `minimap` since the last time into its atlas slot (reserving one first if
    /// there is none, or it is too small), the edge texels repeated one texel outwards. Only that part is
    /// uploaded by the renderer. Returns `false` when the atlas has no room.
    pub fn write_minimap(&mut self, minimap: &mut Minimap) -> bool {
        let image = &minimap.image;
        let (w, h) = (image.width, image.height);
        if !self.reserve_minimap(w.max(h)) {
            return false;
        }
        let Some(slot) = self.minimap_slot else {
            return false;
        };
        let part = match self.minimap_size == Some((w, h)) {
            true => minimap.fresh,
            false => Some(minimap.painter.whole()),
        };
        minimap.fresh = None;
        let Some(p) = part.filter(|p| !p.is_empty()) else {
            return true;
        };
        // In the slot the picture begins one texel in; a part at its border takes the border along.
        let (x0, y0) = (p.x0 + u32::from(p.x0 > 0), p.y0 + u32::from(p.y0 > 0));
        let (x1, y1) = (
            p.x1 + 1 + u32::from(p.x1 == w),
            p.y1 + 1 + u32::from(p.y1 == h),
        );
        let mut buf = std::mem::take(&mut self.minimap_scratch);
        buf.clear();
        for y in y0..y1 {
            let sy = y.saturating_sub(1).min(h - 1);
            for x in x0..x1 {
                let at = ((sy * w + x.saturating_sub(1).min(w - 1)) * 4) as usize;
                buf.extend_from_slice(&image.rgba[at..at + 4]);
            }
        }
        let rect = crate::atlas::AtlasRect {
            x: slot.x + x0,
            y: slot.y + y0,
            w: x1 - x0,
            h: y1 - y0,
        };
        self.atlas.write(rect, &buf);
        self.minimap_scratch = buf;
        self.minimap_size = Some((w, h));
        true
    }

    /// The map in `inner`, on whatever the caller painted there; it answers the pointer over the whole of
    /// `frame`. Paints and uploads the picture first when it is not of this size, scale and look.
    ///
    /// Returns the world point to move the camera to while the left button is
    /// pressed or dragged on the minimap (clamped to the map), else `None`.
    pub fn minimap_in(
        &mut self,
        minimap: &mut Minimap,
        look: &'static RadarLook,
        id: &str,
        frame: Rect,
        inner: Rect,
        show: MapShow<'_, impl IntoIterator<Item = Mark>>,
    ) -> Option<(f32, f32)> {
        let resp = self.area(id, frame);
        let geom = MinimapGeometry::new(inner, minimap.map_size);
        let content = geom.content();
        minimap.fit(look, (content.w, content.h), self.scale());
        if self.write_minimap(minimap)
            && let Some(slot) = self.minimap_slot
        {
            let (ox, oy) = ((slot.x + 1) as f32, (slot.y + 1) as f32);
            let uv = minimap.uv();
            let uv = [uv[0] + ox, uv[1] + oy, uv[2] + ox, uv[3] + oy];
            // On whole pixels, so that a texel is a pixel.
            let at = Rect::new(content.x.round(), content.y.round(), content.w, content.h);
            let beam = look.sweep.beam(show.sweep);
            self.list.radar(at, uv, &beam);
        }
        let place = |(x, z): (f32, f32)| geom.world_to_screen(x, z);
        let points: Vec<(f32, f32)> = show.fov.iter().map(|&p| place(p)).collect();
        self.camera_light(&look.frame, &points);
        self.marks(
            (&look.marks, &look.frame),
            show.compact,
            content,
            place,
            show.marks,
        );
        self.camera_frame(&look.frame, &points);

        if resp.pressed || resp.dragging {
            let (cx, cy) = resp.cursor?;
            return Some(geom.screen_to_world_clamped(cx, cy));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{DVec3, DVec4};
    use sf_data::map::generate::{generate, generate_cells};
    use sf_render::CameraConfig;

    use crate::color::{Color, UiConfig};
    use crate::draw::Texture as Tex;
    use crate::radar_marks::{MarkKind, MarkSide};
    use crate::ui::UiInput;

    fn look() -> &'static RadarLook {
        Box::leak(Box::new(RadarLook::embedded()))
    }

    fn close(a: f32, b: f32, eps: f32) -> bool {
        (a - b).abs() <= eps
    }

    /// Two cells in opposite corners change: only what lies round each is painted, not what lies between.
    #[test]
    fn cells_far_apart_are_painted_on_their_own() {
        let look = look();
        let mut m = Minimap::new(&generate(256, 256, 1), look);
        m.fit(look, (202.0, 202.0), 1.0);
        let mut states = vec![VISIBLE; 64 * 64];
        m.set_fog(Some(&states));
        // A mark in every texel that no paint leaves there.
        m.image.rgba.fill(1);
        (states[2 * 64 + 2], states[61 * 64 + 61]) = (FOG, FOG);
        m.set_fog(Some(&states));
        let painted = m.image.rgba.chunks_exact(4).filter(|t| t[3] == 255).count();
        assert!((2 * 81..=2 * 144).contains(&painted), "{painted} texels");
    }

    /// Fog that changes all over the map, more texels than one thread paints: the bands across the groups leave the
    /// picture a fresh minimap paints.
    #[test]
    fn fog_that_changes_all_over_is_painted_in_bands_without_a_seam() {
        let look = look();
        let mut m = Minimap::new(&generate(256, 256, 1), look);
        let mut fresh = m.clone();
        m.fit(look, (202.0, 202.0), 1.0);
        let mut states = vec![VISIBLE; 64 * 64];
        m.set_fog(Some(&states));
        for i in (0..64 * 64).step_by(7) {
            states[i] = [FOG, SHROUD][i / 7 % 2];
        }
        // Nothing of the old picture may be left either.
        m.image.rgba.fill(1);
        m.set_fog(Some(&states));
        fresh.set_fog(Some(&states));
        fresh.fit(look, (202.0, 202.0), 1.0);
        assert!(m.image == fresh.image);
    }

    /// A map with more cells than texels (256 cells at 202 pixels) and one with fewer: whatever fog and ore
    /// change in whatever order, the picture is the one a fresh minimap paints. So no texel is stale, ore that
    /// changed under the shroud is there once its cell is seen, a state nobody knows hides, and taking the fog
    /// off gives the clear picture back.
    #[test]
    fn a_picture_painted_in_parts_is_the_picture_painted_whole() {
        let look = look();
        for (cells, shown) in [(256, 202.0), (256, 148.0), (64, 202.0)] {
            let map = sf_data::map::generate::generate_cells(cells, cells, 3);
            let ground = Minimap::new(&map, look);
            let ore: Vec<u32> = (0..cells * cells)
                .filter(|&i| ground.painter.is_ore(i % cells, i / cells))
                .collect();
            assert!(!ore.is_empty());
            let mut seed = 77_u32;
            let mut random = move |n: u32| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) % n
            };
            let mut map_now = ground.clone();
            map_now.fit(look, (shown, shown), 1.0);
            let clear = map_now.image.rgba.clone();
            let mut states = vec![SHROUD; (cells * cells) as usize];
            let mut held: Vec<(u32, u32, f32)> = Vec::new();
            let fresh = |states: Option<&[u8]>, held: &[(u32, u32, f32)]| {
                let mut m = ground.clone();
                m.set_ore(held);
                m.set_fog(states);
                m.fit(look, (shown, shown), 1.0);
                m.image.rgba
            };
            for step in 0..12 {
                // A few discs of sight somewhere, some of a state that does not exist, and a few ore cells.
                for _ in 0..1 + random(3) {
                    let (x, y, r) = (random(cells), random(cells), 1 + random(9));
                    let state = [VISIBLE, FOG, SHROUD, 7][random(4) as usize];
                    for i in 0..cells * cells {
                        let (dx, dy) = (x.abs_diff(i % cells), y.abs_diff(i / cells));
                        if dx * dx + dy * dy <= r * r {
                            states[i as usize] = state;
                        }
                    }
                }
                for _ in 0..random(4) {
                    let i = ore[random(ore.len() as u32) as usize];
                    let cell = (i % cells, i / cells, random(5) as f32 / 4.0);
                    held.push(cell);
                    map_now.set_ore(&[cell]);
                }
                map_now.set_fog(Some(&states));
                let want = fresh(Some(&states), &held);
                assert!(map_now.image.rgba == want, "{cells} cells, step {step}");
            }
            // A state that does not exist is the shroud.
            let known = |s: &u8| if *s == 7 { SHROUD } else { *s };
            let known: Vec<u8> = states.iter().map(known).collect();
            assert!(map_now.image.rgba == fresh(Some(&known), &held));
            // Ore taken away under the shroud shows when its cell is seen.
            map_now.set_fog(Some(&vec![SHROUD; states.len()]));
            let gone: Vec<_> = ore.iter().map(|i| (i % cells, i / cells, 0.0)).collect();
            assert!(map_now.set_ore(&gone) > 0);
            let hidden = map_now.image.rgba.clone();
            assert!(hidden.chunks_exact(4).all(|t| t[3] == 0));
            let all = vec![VISIBLE; states.len()];
            map_now.set_fog(Some(&all));
            assert!(map_now.image.rgba == fresh(None, &gone));
            assert!(map_now.image.rgba != clear, "the empty ore is seen");
            // Without fog and with the ore back it is the picture it began with.
            map_now.set_fog(None);
            let full: Vec<_> = ore.iter().map(|i| (i % cells, i / cells, 1.0)).collect();
            map_now.set_ore(&full);
            assert!(map_now.image.rgba == clear);
        }
    }

    #[test]
    fn world_screen_round_trip_square_and_letterboxed() {
        for (frame, map) in [
            (Rect::new(10.0, 20.0, 200.0, 200.0), (256.0, 256.0)),
            (Rect::new(0.0, 0.0, 300.0, 150.0), (128.0, 128.0)),
            (Rect::new(5.0, 5.0, 150.0, 300.0), (400.0, 100.0)),
        ] {
            let g = MinimapGeometry::new(frame, map);
            for i in 0..=10 {
                for j in 0..=10 {
                    let (x, z) = (map.0 * i as f32 / 10.0, map.1 * j as f32 / 10.0);
                    let (sx, sy) = g.world_to_screen(x, z);
                    let (rx, rz) = g.screen_to_world(sx, sy);
                    assert!(
                        close(rx, x, 1e-3) && close(rz, z, 1e-3),
                        "{x},{z} -> {rx},{rz}"
                    );
                }
            }
            let c = g.content();
            assert!(c.x >= frame.x - 1e-3 && c.right() <= frame.right() + 1e-3);
            assert!(c.y >= frame.y - 1e-3 && c.bottom() <= frame.bottom() + 1e-3);
            let a = map.0 / map.1;
            assert!(close(c.w / c.h, a, a * 1e-4), "aspect kept");
        }
    }

    #[test]
    fn map_corners_land_on_content_corners_north_up() {
        let g = MinimapGeometry::new(Rect::new(100.0, 100.0, 200.0, 200.0), (256.0, 256.0));
        assert_eq!(
            g.world_to_screen(0.0, 0.0),
            (100.0, 100.0),
            "north-west is top-left"
        );
        assert_eq!(g.world_to_screen(256.0, 256.0), (300.0, 300.0));
        let (_, north) = g.world_to_screen(128.0, 10.0);
        let (_, south) = g.world_to_screen(128.0, 200.0);
        assert!(north < south, "smaller z = further up");
    }

    #[test]
    fn clicks_outside_the_content_clamp_to_the_map() {
        let g = MinimapGeometry::new(Rect::new(0.0, 0.0, 100.0, 100.0), (200.0, 100.0));
        assert_eq!(g.screen_to_world_clamped(-50.0, -50.0), (0.0, 0.0));
        assert_eq!(g.screen_to_world_clamped(500.0, 500.0), (200.0, 100.0));
        let (x, z) = g.screen_to_world_clamped(50.0, 50.0);
        assert!(
            close(x, 100.0, 1e-3) && close(z, 50.0, 1e-3),
            "centre of the letterboxed content"
        );
    }

    fn camera(map: f64, zoom: f64, focus: (f64, f64), size: (u32, u32)) -> Camera {
        let cfg = CameraConfig {
            map_size: DVec2::new(map, map),
            margin: 1000.0,
            ..CameraConfig::default()
        };
        let mut cam = Camera::new(cfg, size.0, size.1);
        cam.set_zoom(zoom);
        cam.set_focus(DVec2::new(focus.0, focus.1));
        cam
    }

    /// NDC of a ground point `(x, 0, z)` through the camera's f64 matrix.
    fn project(cam: &Camera, p: (f32, f32)) -> (f64, f64) {
        let m = cam.view_proj_f64();
        let clip = m * DVec4::new(f64::from(p.0), 0.0, f64::from(p.1), 1.0);
        let v = DVec3::new(clip.x, clip.y, clip.z) / clip.w;
        (v.x, v.y)
    }

    #[test]
    fn fov_quad_corners_are_the_projected_screen_corners() {
        // A big map and a generous margin so nothing is clamped.
        for (zoom, focus, size) in [
            (0.0, (20000.0, 20000.0), (1280, 720)),
            (0.3, (18000.0, 21000.0), (1280, 720)),
            (0.6, (20000.0, 19000.0), (800, 800)),
            (0.9, (21000.0, 20000.0), (1920, 1080)),
        ] {
            let cam = camera(40000.0, zoom, focus, size);
            let quad = fov_quad(&cam, (size.0 as f32, size.1 as f32));
            let expect = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)]; // TL TR BR BL in NDC
            for (corner, want) in quad.iter().zip(expect) {
                let (nx, ny) = project(&cam, *corner);
                assert!(
                    (nx - want.0).abs() < 1e-3 && (ny - want.1).abs() < 1e-3,
                    "zoom {zoom}: {corner:?} projects to ({nx}, {ny}), want {want:?}"
                );
            }
            // And they are what the camera's own picking says.
            let direct = cam.ground_point(DVec2::new(0.0, 0.0)).unwrap();
            assert!(
                close(quad[0].0, direct.x as f32, 1e-2) && close(quad[0].1, direct.y as f32, 1e-2)
            );
        }
    }

    #[test]
    fn fov_quad_is_a_trapezoid_wider_at_the_far_edge_and_follows_the_focus() {
        let cam = camera(40000.0, 0.2, (20000.0, 20000.0), (1280, 720));
        let q = fov_quad(&cam, (1280.0, 720.0));
        assert!(
            q[0].1 < q[3].1,
            "top corners are further north than the bottom ones"
        );
        assert!(
            q[1].0 - q[0].0 > q[2].0 - q[3].0,
            "the far edge is wider (perspective)"
        );
        let panned = camera(40000.0, 0.2, (21000.0, 20000.0), (1280, 720));
        let q2 = fov_quad(&panned, (1280.0, 720.0));
        assert!(close(q2[0].0 - q[0].0, 1000.0, 0.1));
        assert!(close(q2[0].1, q[0].1, 0.1));
    }

    /// With the terrain as the camera's ground (WP1.8), the corners of the
    /// frame are the terrain points under the screen corners: they project
    /// back to the corners at the terrain's height, and they differ from the
    /// y = 0 plane's.
    #[test]
    fn fov_quad_on_relief_is_the_terrain_under_the_screen_corners() {
        use sf_render::{Ground, TerrainGround};
        let map = generate(256, 256, 1);
        let ground = TerrainGround::new(&map);
        let size = (1280_u32, 720_u32);
        let mut cam = camera(256.0, 0.45, (128.0, 128.0), size);
        cam.set_ground(std::sync::Arc::new(TerrainGround::new(&map)));
        let q = fov_quad(&cam, (size.0 as f32, size.1 as f32));
        let m = cam.view_proj_f64();
        let want = [(-1.0, 1.0), (1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)];
        for (corner, want) in q.iter().zip(want) {
            let (x, z) = (f64::from(corner.0), f64::from(corner.1));
            let clip = m * DVec4::new(x, ground.height(x, z), z, 1.0);
            let (nx, ny) = (clip.x / clip.w, clip.y / clip.w);
            assert!(
                (nx - want.0).abs() < 1e-2 && (ny - want.1).abs() < 1e-2,
                "{corner:?} projects to ({nx}, {ny}), want {want:?}"
            );
        }
        let flat = camera(256.0, 0.45, (128.0, 128.0), size);
        let qf = fov_quad(&flat, (size.0 as f32, size.1 as f32));
        let apart = q
            .iter()
            .zip(&qf)
            .map(|(a, b)| ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt())
            .fold(0.0_f32, f32::max);
        println!("largest corner difference to the flat-plane frame: {apart:.2} m");
        assert!(apart > 0.5, "relief should move the frame: {apart}");
    }

    // --- the frame is clipped against the map as a polygon ---

    /// Signed-area-free area of a polygon (shoelace).
    fn area(poly: &[(f32, f32)]) -> f64 {
        let n = poly.len();
        let twice: f64 = (0..n)
            .map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % n]);
                f64::from(a.0) * f64::from(b.1) - f64::from(b.0) * f64::from(a.1)
            })
            .sum();
        twice.abs() / 2.0
    }

    /// Even-odd test: is the point inside the polygon?
    fn inside(poly: &[(f32, f32)], x: f64, z: f64) -> bool {
        let n = poly.len();
        let mut odd = false;
        for i in 0..n {
            let (a, b) = (poly[i], poly[(i + 1) % n]);
            let (ax, az, bx, bz) = (
                f64::from(a.0),
                f64::from(a.1),
                f64::from(b.0),
                f64::from(b.1),
            );
            if (az > z) != (bz > z) && x < ax + (z - az) / (bz - az) * (bx - ax) {
                odd = !odd;
            }
        }
        odd
    }

    /// The area of (quad intersect map), counted independently of the
    /// clipper: one sample per square metre of the map.
    fn sampled_overlap(quad: &[(f32, f32)], map: (u32, u32)) -> f64 {
        let mut count = 0_u32;
        for z in 0..map.1 {
            for x in 0..map.0 {
                if inside(quad, f64::from(x) + 0.5, f64::from(z) + 0.5) {
                    count += 1;
                }
            }
        }
        f64::from(count)
    }

    #[test]
    fn clip_to_rect_keeps_a_polygon_inside_and_drops_one_outside() {
        let inner = [(2.0, 2.0), (8.0, 3.0), (7.0, 9.0), (1.0, 6.0)];
        assert_eq!(clip_to_rect(&inner, (10.0, 10.0)), inner);
        let far = [(20.0, 20.0), (30.0, 20.0), (30.0, 30.0)];
        assert!(clip_to_rect(&far, (10.0, 10.0)).is_empty());
        // Touching only at a corner or along an edge leaves no area.
        let corner = [(10.0, 10.0), (20.0, 10.0), (20.0, 20.0)];
        assert!(clip_to_rect(&corner, (10.0, 10.0)).is_empty());
        // A square beside the map that shares part of one edge with it: east,
        // west, south and north edge.
        for (x, z) in [(10.0, 2.0), (-6.0, 2.0), (2.0, 10.0), (2.0, -6.0)] {
            let beside = [(x, z), (x + 6.0, z), (x + 6.0, z + 6.0), (x, z + 6.0)];
            let clipped = clip_to_rect(&beside, (10.0, 10.0));
            assert!(
                clipped.is_empty(),
                "beside the map at ({x}, {z}): {clipped:?}"
            );
        }
        assert!(clip_to_rect(&[], (10.0, 10.0)).is_empty());
    }

    /// A square pushed over each edge and each corner of a 10 x 10 map is cut
    /// to the part on the map, with its vertices exactly on the map's edges.
    #[test]
    fn clip_to_rect_cuts_at_every_edge_and_corner() {
        let square = |x: f32, z: f32| [(x, z), (x + 6.0, z), (x + 6.0, z + 6.0), (x, z + 6.0)];
        // (square corner, expected area on the map)
        let cases = [
            ((-3.0, 2.0), 3.0 * 6.0),  // past the west edge
            ((7.0, 2.0), 3.0 * 6.0),   // past the east edge
            ((2.0, -3.0), 6.0 * 3.0),  // past the north edge
            ((2.0, 7.0), 6.0 * 3.0),   // past the south edge
            ((-3.0, -3.0), 3.0 * 3.0), // past the north-west corner
            ((7.0, -3.0), 3.0 * 3.0),  // north-east
            ((7.0, 7.0), 3.0 * 3.0),   // south-east
            ((-3.0, 7.0), 3.0 * 3.0),  // south-west
            ((-3.0, -3.0), 9.0),       // (again: a corner case is a rectangle)
        ];
        for ((x, z), want) in cases {
            let poly = clip_to_rect(&square(x, z), (10.0, 10.0));
            assert!((area(&poly) - want).abs() < 1e-9, "{x},{z}: {poly:?}");
            for &(px, pz) in &poly {
                assert!((0.0..=10.0).contains(&px) && (0.0..=10.0).contains(&pz));
            }
            assert_eq!(poly.len(), 4, "{x},{z}: {poly:?}");
        }
        // A frame wider than the map on both sides keeps both cuts and the
        // corner of the map between them: 8 points at most.
        let wide = [(-5.0, 4.0), (15.0, 4.0), (15.0, 12.0), (-5.0, 12.0)];
        let poly = clip_to_rect(&wide, (10.0, 10.0));
        assert!((area(&poly) - 60.0).abs() < 1e-9, "{poly:?}");
        // A diamond whose points stick out of all four edges and whose sides
        // cut all four corners of the map off: an octagon (the maximum of 8).
        let diamond = [(5.0, -3.0), (13.0, 5.0), (5.0, 13.0), (-3.0, 5.0)];
        let poly = clip_to_rect(&diamond, (10.0, 10.0));
        assert_eq!(poly.len(), 8, "{poly:?}");
        assert!((area(&poly) - 92.0).abs() < 1e-9, "{poly:?}");
        // The diamond through the corners covers the whole map: its square.
        let through = [(5.0, -5.0), (15.0, 5.0), (5.0, 15.0), (-5.0, 5.0)];
        assert_eq!(
            clip_to_rect(&through, (10.0, 10.0)),
            [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
        );
    }

    /// The camera over each edge and each corner of a map: the polygon is
    /// the quad's overlap with the map (area counted independently), lies on
    /// the map, and its vertices on the cut are exactly on the map's edge.
    #[test]
    fn fov_polygon_is_the_overlap_of_the_view_and_the_map() {
        let map = 256.0_f32;
        let size = (1280_u32, 720_u32);
        let m = f64::from(map);
        // (focus, side(s) that must be crossed: west, east, north, south)
        let cases = [
            ((0.0, 128.0), "west"),
            ((m, 128.0), "east"),
            ((128.0, 0.0), "north"),
            ((128.0, m), "south"),
            ((0.0, 0.0), "north-west"),
            ((m, 0.0), "north-east"),
            ((m, m), "south-east"),
            ((0.0, m), "south-west"),
        ];
        for (focus, name) in cases {
            for zoom in [0.3, 0.5] {
                let cam = camera(m, zoom, focus, size);
                let quad = fov_quad(&cam, (size.0 as f32, size.1 as f32));
                let past = |f: fn(f32) -> bool, axis: usize| {
                    quad.iter().any(|p| f(if axis == 0 { p.0 } else { p.1 }))
                };
                let crossed = [
                    ("west", past(|v| v < 0.0, 0)),
                    ("east", past(|v| v > 256.0, 0)),
                    ("north", past(|v| v < 0.0, 1)),
                    ("south", past(|v| v > 256.0, 1)),
                ];
                for part in name.split('-') {
                    assert!(
                        crossed.iter().any(|&(side, c)| side == part && c),
                        "{name} zoom {zoom}: the view must reach past the {part} edge: {quad:?}"
                    );
                }
                let poly = fov_polygon(&cam, (size.0 as f32, size.1 as f32), (map, map));
                assert!(poly.len() >= 3 && poly.len() <= 8, "{name}: {poly:?}");
                for &(x, z) in &poly {
                    assert!(
                        (0.0..=map).contains(&x) && (0.0..=map).contains(&z),
                        "{name}: ({x}, {z}) is off the map"
                    );
                }
                let want = sampled_overlap(&quad, (256, 256));
                let got = area(&poly);
                assert!(
                    (got - want).abs() <= want * 0.01 + 20.0,
                    "{name} zoom {zoom}: polygon area {got} vs the overlap counted {want}"
                );
                // Per-corner clamping would not do this: the clamped quad
                // differs from the overlap.
                let clamped = quad.map(|(x, z)| (x.clamp(0.0, map), z.clamp(0.0, map)));
                assert!(
                    (area(&clamped) - want).abs() > 1.0,
                    "{name} zoom {zoom}: the view is cut by an edge, so the clamp must be wrong"
                );
                // The cut runs along the map's edge: some vertices lie on it.
                let on_edge = poly
                    .iter()
                    .filter(|&&(x, z)| x == 0.0 || x == map || z == 0.0 || z == map)
                    .count();
                assert!(on_edge >= 2, "{name} zoom {zoom}: {poly:?}");
            }
        }
    }

    /// A view wholly on the map is the quad itself; a view of the whole map
    /// from far away covers the map and is the map's corners; a view that
    /// does not touch the map gives no frame.
    #[test]
    fn fov_polygon_is_the_quad_inside_the_map_and_empty_outside_it() {
        let size = (1280_u32, 720_u32);
        let cam = camera(40000.0, 0.2, (20000.0, 20000.0), size);
        let quad = fov_quad(&cam, (1280.0, 720.0));
        assert_eq!(
            fov_polygon(&cam, (1280.0, 720.0), (40000.0, 40000.0)),
            quad.to_vec()
        );
        // The camera's focus is limited to the map plus a margin; a map that
        // is far smaller than the view still gets a frame that covers it.
        let small = camera(256.0, 1.0, (128.0, 128.0), size);
        let poly = fov_polygon(&small, (1280.0, 720.0), (256.0, 256.0));
        assert!(
            poly.len() >= 4 && area(&poly) > 0.5 * 256.0 * 256.0,
            "{poly:?}"
        );
        // Panned far off the map the frame stays on the map or is empty.
        let off = camera(256.0, 0.0, (-500.0, -500.0), size);
        for (x, z) in fov_polygon(&off, (1280.0, 720.0), (256.0, 256.0)) {
            assert!((0.0..=256.0).contains(&x) && (0.0..=256.0).contains(&z));
        }
        // A frame somewhere else entirely: nothing to draw.
        let elsewhere = camera(40000.0, 0.2, (30000.0, 30000.0), size);
        assert!(fov_polygon(&elsewhere, (1280.0, 720.0), (256.0, 256.0)).is_empty());
    }

    #[test]
    fn a_flat_camera_still_gives_a_finite_quad() {
        let cfg = CameraConfig {
            map_size: DVec2::new(512.0, 512.0),
            pitch_near: 12_f64.to_radians(),
            pitch_far: 12_f64.to_radians(),
            fov_y: 60_f64.to_radians(),
            margin: 1000.0,
            ..CameraConfig::default()
        };
        let mut cam = Camera::new(cfg, 1280, 720);
        cam.set_zoom(0.5);
        cam.set_focus(DVec2::new(256.0, 256.0));
        assert!(
            cam.ground_point(DVec2::new(640.0, 0.0)).is_none(),
            "the top edge is above the horizon"
        );
        let q = fov_quad(&cam, (1280.0, 720.0));
        for (x, z) in q {
            assert!(x.is_finite() && z.is_finite());
        }
        assert!(q[0].1 < q[3].1, "still further north at the top");
        for (x, z) in fov_polygon(&cam, (1280.0, 720.0), (512.0, 512.0)) {
            assert!((0.0..=512.0).contains(&x) && (0.0..=512.0).contains(&z));
        }
    }

    /// Review WP2.3 round 1: a map side that is not a multiple of 4 m ends in
    /// a partial cell, and the image (whole cells) is wider than the map. Every
    /// cell must still be drawn where its metres are, and the unit dots, the
    /// field-of-view frame and a click must land on the same cell as the image.
    /// With the whole image stretched over the map (the round-0 bug) cells near
    /// the far edges show their neighbour. (What a cell looks like is `radar::tests`.)
    #[test]
    fn a_map_with_partial_cells_draws_every_cell_in_its_own_place() {
        const SCREEN: (u32, u32) = (1200, 1200);
        for (w, h, panel) in [
            (66_u32, 50_u32, 256.0_f32),
            (66, 50, 90.0),
            (130, 62, 256.0),
            (1022, 1022, 1100.0),
        ] {
            let (cw, ch) = (w.div_ceil(CELL_METRES), h.div_ceil(CELL_METRES));
            let map = Map::from_parts(
                w,
                h,
                8.0,
                vec!["grass".into()],
                vec![0; ((w + 1) * (h + 1)) as usize],
                vec![0; (w * h) as usize],
            )
            .unwrap();
            assert_eq!(map.size_in_cells(), (cw, ch));
            let look = look();
            let mut minimap = Minimap::new(&map, look);
            let frame = Rect::new(20.0, 20.0, panel, panel);
            let step = (cw / 24).max(1);
            let cells: Vec<(u32, u32)> = (0..ch)
                .step_by(step as usize)
                .chain([ch - 1])
                .flat_map(|z| {
                    (0..cw)
                        .step_by(step as usize)
                        .chain([cw - 1])
                        .map(move |x| (x, z))
                })
                .collect();
            // The part of cell (cx, cz) that lies on the map, in metres.
            let span = |c: u32, size: u32| {
                let a = (c * CELL_METRES) as f32;
                (a, ((c + 1) * CELL_METRES).min(size) as f32)
            };
            // Three points across every sampled cell, each a dot of its own colour.
            let fractions = [0.15_f32, 0.5, 0.85];
            let mut dots = Vec::new();
            for &(cx, cz) in &cells {
                let ((x0, x1), (z0, z1)) = (span(cx, w), span(cz, h));
                for fx in fractions {
                    for fz in fractions {
                        let i = dots.len() as u32;
                        let colour = Color((i & 0xff) as u8, ((i >> 8) & 0xff) as u8, 7, 255);
                        let p = (x0 + (x1 - x0) * fx, z0 + (z1 - z0) * fz);
                        dots.push(((cx, cz), p, colour));
                    }
                }
            }
            // The field of view: exactly the last (partial) cell.
            let (lx, lz) = (span(cw - 1, w), span(ch - 1, h));
            let fov = [(lx.0, lz.0), (lx.1, lz.0), (lx.1, lz.1), (lx.0, lz.1)];
            // Click in the middle of the last cell.
            let click_world = ((lx.0 + lx.1) * 0.5, (lz.0 + lz.1) * 0.5);
            let mut ui = Ui::new(UiConfig::default());
            let show = |fov: &'static [(f32, f32)], marks: Vec<Mark>| MapShow {
                fov,
                marks,
                sweep: None,
                compact: false,
            };
            // Where would the click be: draw once to learn the quad.
            ui.begin_frame(UiInput::default(), SCREEN, 1.0);
            ui.minimap_in(&mut minimap, look, "m", frame, frame, show(&[], vec![]));
            ui.end_frame();
            let quad = minimap_quad(&ui);
            let click = quad.world_to_screen(click_world, (w as f32, h as f32));
            let mut input = UiInput {
                cursor: Some(click),
                ..UiInput::default()
            };
            input.pressed[0] = true;
            input.down[0] = true;
            ui.begin_frame(input, SCREEN, 1.0);
            let marks = dots.iter().map(|&(_, at, color)| Mark {
                at,
                kind: MarkKind::Structure,
                side: MarkSide::Own,
                color,
            });
            let fov: &'static [(f32, f32)] = Box::leak(Box::new(fov));
            let show = show(fov, marks.collect());
            let target = ui.minimap_in(&mut minimap, look, "m", frame, frame, show);
            let img = minimap.image();
            ui.end_frame();
            let quad = minimap_quad(&ui);
            let list = ui.draw_list();
            // The image under every dot is the colour of the dot's cell.
            let mut wrong = Vec::new();
            for &((cx, cz), p, colour) in &dots {
                let c = colour.to_array();
                let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
                for v in list.vertices.iter().filter(|v| v.color == c) {
                    x0 = x0.min(v.pos[0]);
                    y0 = y0.min(v.pos[1]);
                    x1 = x1.max(v.pos[0]);
                    y1 = y1.max(v.pos[1]);
                }
                assert!(
                    x0 <= x1,
                    "{w}x{h}: dot of cell ({cx}, {cz}) at {p:?} is not drawn"
                );
                let centre = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
                // The mark and the picture each stand on whole pixels; less than a pixel off.
                let exact = quad.world_to_screen(p, (w as f32, h as f32));
                assert!(
                    (centre.0 - exact.0).abs() < 1.0 && (centre.1 - exact.1).abs() < 1.0,
                    "{w}x{h}: dot of cell ({cx}, {cz}) at {centre:?}, the image has it at {exact:?}"
                );
                // The picture has as many pixels as it is shown on, so a cell is hardly more than one: the place
                // in the picture is compared, not a whole texel.
                let (u, v) = quad.texel_f(exact);
                let cell = |t: f32, cells: u32, side: u32| (t * cells as f32 / side as f32) as u32;
                if (cell(u, cw, img.width), cell(v, ch, img.height)) != (cx, cz) {
                    wrong.push((cx, cz));
                }
            }
            wrong.sort_unstable();
            wrong.dedup();
            assert!(
                wrong.is_empty(),
                "{w}x{h} at {panel} px: {} cells show another cell, e.g. {:?}",
                wrong.len(),
                &wrong[..wrong.len().min(5)]
            );
            // The frame of the field of view sits on the borders of the last
            // cell in the image: its edges map to that cell's first texel and
            // to the end of the image.
            let fov_colour = look.frame.line_colour.to_array();
            let frame_pts: Vec<(f32, f32)> = list
                .vertices
                .iter()
                .filter(|v| v.color == fov_colour)
                .map(|v| (v.pos[0], v.pos[1]))
                .collect();
            assert!(!frame_pts.is_empty(), "{w}x{h}: no field-of-view frame");
            let left = frame_pts.iter().map(|p| p.0).fold(f32::MAX, f32::min);
            let right = frame_pts.iter().map(|p| p.0).fold(f32::MIN, f32::max);
            let top = frame_pts.iter().map(|p| p.1).fold(f32::MAX, f32::min);
            let bottom = frame_pts.iter().map(|p| p.1).fold(f32::MIN, f32::max);
            // The line's quads reach half their width past the exact edge.
            let half = (f32::from(look.frame.line) / 10.0 + 1.0) * 0.5;
            let (ul, vt) = quad.texel_f((left + half, top + half));
            let (ur, vb) = quad.texel_f((right - half, bottom - half));
            let (px_x, px_y) = (img.width as f32 / cw as f32, img.height as f32 / ch as f32);
            // (The picture stands on whole pixels, the frame does not.)
            let tol = 1.5 * quad.texels_per_pixel() + 0.01;
            for (got, want, what) in [
                (ul, (cw - 1) as f32 * px_x, "left"),
                (vt, (ch - 1) as f32 * px_y, "top"),
                (ur, minimap.uv()[2], "right"),
                (vb, minimap.uv()[3], "bottom"),
            ] {
                assert!(
                    (got - want).abs() <= tol,
                    "{w}x{h}: the {what} edge of the frame is at texel {got}, the cell's at {want}"
                );
            }
            // The click in the last cell moves the camera into it.
            let (tx, tz) = target.expect("a click on the minimap");
            assert_eq!(
                (
                    (tx / CELL_METRES as f32) as u32,
                    (tz / CELL_METRES as f32) as u32
                ),
                (cw - 1, ch - 1),
                "{w}x{h}: click at {click:?} went to ({tx}, {tz})"
            );
        }
    }

    /// The minimap image as drawn: its screen rectangle and texel rectangle.
    struct DrawnQuad {
        pos: [f32; 4],
        uv: [f32; 4],
    }

    impl DrawnQuad {
        /// The screen point of a world point, assuming the quad shows the
        /// whole map (what the dots and the frame use).
        fn world_to_screen(&self, p: (f32, f32), map: (f32, f32)) -> (f32, f32) {
            (
                self.pos[0] + p.0 / map.0 * (self.pos[2] - self.pos[0]),
                self.pos[1] + p.1 / map.1 * (self.pos[3] - self.pos[1]),
            )
        }

        /// The (continuous) texel coordinate the GPU samples at a screen point.
        fn texel_f(&self, s: (f32, f32)) -> (f32, f32) {
            (
                self.uv[0]
                    + (s.0 - self.pos[0]) / (self.pos[2] - self.pos[0]) * (self.uv[2] - self.uv[0]),
                self.uv[1]
                    + (s.1 - self.pos[1]) / (self.pos[3] - self.pos[1]) * (self.uv[3] - self.uv[1]),
            )
        }

        fn texels_per_pixel(&self) -> f32 {
            (self.uv[2] - self.uv[0]) / (self.pos[2] - self.pos[0])
        }
    }

    /// The image's quad (the only quad of its kind), its UV taken back to the image's own
    /// texels (the slot's origin and edge subtracted).
    fn minimap_quad(ui: &Ui) -> DrawnQuad {
        let list = ui.draw_list();
        let quads: Vec<usize> = (0..list.quad_count())
            .filter(|&i| list.quad_vertices(i)[0].texture() == Tex::Radar)
            .collect();
        assert_eq!(quads.len(), 1, "the minimap image is drawn once");
        let vs = list.quad_vertices(quads[0]);
        let slot = ui.minimap_slot.expect("a slot");
        let (ox, oy) = ((slot.x + 1) as f32, (slot.y + 1) as f32);
        let min = |f: fn(&crate::draw::Vertex) -> f32| vs.iter().map(f).fold(f32::MAX, f32::min);
        let max = |f: fn(&crate::draw::Vertex) -> f32| vs.iter().map(f).fold(f32::MIN, f32::max);
        DrawnQuad {
            pos: [
                min(|v| v.pos[0]),
                min(|v| v.pos[1]),
                max(|v| v.pos[0]),
                max(|v| v.pos[1]),
            ],
            uv: [
                min(|v| v.uv[0]) - ox,
                min(|v| v.uv[1]) - oy,
                max(|v| v.uv[0]) - ox,
                max(|v| v.uv[1]) - oy,
            ],
        }
    }

    /// WP11.17g: the minimap image lives in an atlas slot with its edge texels repeated one texel outwards
    /// (what clamp-to-edge gave on a texture of its own); after a change of one cell only the texels round it
    /// are written, and the slot is what a whole write would have made it.
    #[test]
    fn the_slot_repeats_the_image_edge() {
        let map = generate(64, 48, 1);
        let look = look();
        let mut minimap = Minimap::new(&map, look);
        assert!(minimap.fit(look, (160.0, 120.0), 1.0));
        let mut ui = Ui::new(UiConfig::default());
        assert!(ui.reserve_minimap(MOST_SIDE));
        let slot = ui.minimap_slot.unwrap();
        assert_eq!((slot.w, slot.h), (MOST_SIDE + 2, MOST_SIDE + 2));
        let same = |ui: &Ui, minimap: &Minimap| {
            let i = minimap.image();
            for y in 0..i.height + 2 {
                for x in 0..i.width + 2 {
                    let cx = x.saturating_sub(1).min(i.width - 1);
                    let cy = y.saturating_sub(1).min(i.height - 1);
                    let at = ((cy * i.width + cx) * 4) as usize;
                    let got = ui.atlas().texel(slot.x + x, slot.y + y);
                    assert_eq!(got, i.rgba[at..at + 4], "({x}, {y})");
                }
            }
        };
        let held = ui.atlas().revision();
        assert!(ui.write_minimap(&mut minimap));
        same(&ui, &minimap);
        let written = |ui: &Ui, held| -> Vec<_> {
            let rects = ui.atlas().changes_since(held).unwrap();
            rects.map(|r| (r.w, r.h)).collect()
        };
        assert_eq!(written(&ui, held), [(162, 122)]);
        // Nothing new: nothing written.
        let held = ui.atlas().revision();
        assert!(ui.write_minimap(&mut minimap));
        assert!(written(&ui, held).is_empty());
        // The fog moves over one cell in the middle, then over the four corners one by one.
        let mut states = vec![VISIBLE; 16 * 12];
        assert!(minimap.set_fog(Some(&states)));
        assert!(ui.write_minimap(&mut minimap));
        for (x, y, most) in [
            (8, 6, 51),
            (0, 0, 31),
            (15, 0, 31),
            (0, 11, 31),
            (15, 11, 31),
        ] {
            let held = ui.atlas().revision();
            states[y * 16 + x] = SHROUD;
            assert!(minimap.set_fog(Some(&states)));
            assert!(ui.write_minimap(&mut minimap));
            same(&ui, &minimap);
            let [(w, h)] = written(&ui, held)[..] else {
                panic!("one write");
            };
            assert!(w <= most && h <= most, "cell ({x}, {y}): {w} x {h}");
        }
        // Another size, up to the largest, takes the same slot.
        assert!(minimap.fit(look, (2000.0, 1500.0), 1.0));
        assert_eq!((minimap.image().width, minimap.image().height), (416, 312));
        assert!(ui.write_minimap(&mut minimap));
        same(&ui, &minimap);
        assert_eq!(ui.minimap_slot, Some(slot));
    }

    /// WP15.1b-2: the picture of a map that is not played is one quad with the radar's own texels. It is painted
    /// again only for another map, size or scale, leaves the atlas alone, and the first frame without it frees it.
    #[test]
    fn a_map_picture_is_painted_once_and_freed_when_it_is_not_drawn() {
        let look = look();
        let one = Minimap::new(&generate_cells(64, 48, 1), look);
        let two = Minimap::new(&generate_cells(64, 48, 2), look);
        assert!(one.same_ground(&one.clone()) && !one.same_ground(&two));
        let mut ui = Ui::new(UiConfig::default());
        let atlas = ui.atlas().revision();
        let frame = |ui: &mut Ui, map: Option<&Minimap>, side: f32| {
            ui.begin_frame(UiInput::default(), (400, 400), 1.0);
            if let Some(map) = map {
                let geom = ui.map_picture(map, look, Rect::new(10.0, 20.0, side, side));
                // 64 x 48 cells in a square: the whole width, centred in height.
                let high = side * 0.75;
                let at = Rect::new(10.0, 20.0 + (side - high) * 0.5, side, high);
                assert_eq!(geom.content(), at);
            }
            ui.end_frame();
            let quads = ui.draw_list().quads_with(Tex::Map);
            assert_eq!(quads, usize::from(map.is_some()));
            (ui.map_texels().revision(), ui.map_texels().len())
        };
        assert_eq!(frame(&mut ui, None, 160.0), (0, 0));
        assert_eq!(frame(&mut ui, Some(&one), 160.0), (1, 1));
        let mut own = one.clone();
        own.fit(look, (160.0, 120.0), 1.0);
        assert_eq!(ui.map_texels().size(), (160, 120));
        assert_eq!(ui.map_texels().layer(0), Some(&own.image().rgba[..]));
        assert_eq!(frame(&mut ui, Some(&one), 160.0), (1, 1), "the same again");
        assert_eq!(frame(&mut ui, Some(&one.clone()), 160.0), (1, 1));
        assert_eq!(frame(&mut ui, Some(&two), 160.0), (2, 1), "another map");
        // A map that was painted at this size before it came here is taken over as well.
        assert_eq!(frame(&mut ui, Some(&own), 160.0), (3, 1));
        assert_eq!(frame(&mut ui, Some(&own), 200.0), (4, 1), "another size");
        assert_eq!(ui.map_texels().size(), (200, 150));
        assert_eq!(frame(&mut ui, None, 200.0), (5, 0), "freed");
        assert_eq!(frame(&mut ui, None, 200.0), (5, 0));
        assert_eq!(ui.atlas().revision(), atlas, "the atlas is not touched");
    }

    /// The beam changes the light of one quad and nothing else of the frame: not the picture, not the marks.
    /// Off, the frame has the same quads and no light.
    #[test]
    fn the_beam_is_light_on_one_quad() {
        let look = look();
        let mut minimap = Minimap::new(&generate(64, 64, 1), look);
        let mut ui = Ui::new(UiConfig::default());
        let frame = Rect::new(20.0, 20.0, 200.0, 200.0);
        let marks = || {
            [(10.0, 10.0), (50.0, 30.0)].map(|at| Mark {
                at,
                kind: MarkKind::Vehicle,
                side: MarkSide::Foe,
                color: Color(1, 2, 3, 255),
            })
        };
        let fov = [(5.0, 5.0), (30.0, 5.0), (30.0, 30.0), (5.0, 30.0)];
        let mut shot = |sweep: Option<f32>| {
            ui.begin_frame(UiInput::default(), (400, 400), 1.0);
            let show = MapShow {
                fov: &fov,
                marks: marks(),
                sweep,
                compact: false,
            };
            ui.minimap_in(&mut minimap, look, "m", frame, frame, show);
            ui.end_frame();
            let list = ui.draw_list();
            let of = |radar: bool| {
                let quads = (0..list.quad_count()).map(|q| list.quad_vertices(q));
                let mine = quads.filter(move |q| (q[0].texture() == Tex::Radar) == radar);
                mine.flatten().copied().collect::<Vec<_>>()
            };
            (
                of(true),
                of(false),
                list.boxes.clone(),
                minimap.image().clone(),
            )
        };
        let off = shot(None);
        let (a, b) = (shot(Some(0.0)), shot(Some(0.25)));
        assert_eq!((off.0.len(), a.0.len()), (4, 4), "one quad");
        assert!(off.0.iter().all(|v| v.color[3] == 0), "no light");
        assert!(a.0.iter().all(|v| v.color == look.sweep.light.to_array()));
        assert_eq!(a.0, b.0);
        assert_eq!((a.2[0].shape[1], b.2[0].shape[1]), (0.0, 0.25));
        for on in [&a, &b] {
            assert_eq!(on.1, off.1, "the marks and the frame");
            assert_eq!(on.3, off.3, "the picture");
        }
    }
}
