//! The texture atlas: dynamic shelf packing of glyph bitmaps and the skin.
//!
//! The atlas is a CPU RGBA8 image with a fixed width that grows downwards
//! (the height doubles up to [`MAX_HEIGHT`]; the game reserves 1024 rows up
//! front, [`Atlas::reserve_height`]). Everything the UI draws lives in it
//! (glyphs, skin, cursors, build pictures, and since WP11.17g the minimap
//! image in a slot of its own), so the whole UI is one texture and one draw
//! call. The GPU copy is refreshed by `UiRenderer`: only the rectangles that
//! changed since the revision it holds ([`Atlas::changes_since`]), or the whole
//! image when that log no longer reaches back far enough.
//!
//! Packing is by shelves: a bitmap goes on the first shelf that is tall enough
//! (the tightest fit) and has room; otherwise a new shelf is opened below the
//! last one. Every bitmap is surrounded by a 1 px transparent margin so that
//! bilinear sampling never bleeds a neighbour in.

/// Margin around each packed bitmap, in texels.
pub const PAD: u32 = 1;
/// Atlas width in texels (fixed). An engine constant, not a look: the packer, the CPU image and the
/// GPU texture share it, and a theme cannot change it at run time. 1024 since WP11.17a (two faces of
/// glyphs, four materials and later the build pictures fit side by side); pinned by a test.
pub const WIDTH: u32 = 1024;
/// Height a new atlas starts with.
pub const START_HEIGHT: u32 = 128;
/// Tallest the atlas may grow; beyond that packing fails.
pub const MAX_HEIGHT: u32 = 2048;
/// How many changed rectangles the atlas remembers for the renderers' partial uploads. An engine
/// constant: a renderer that fell further behind uploads the whole image, which is always correct.
pub const CHANGE_LOG: usize = 32;

/// A packed bitmap: position and size in texels (without the margin).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AtlasRect {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Clone, Copy, Debug)]
struct Shelf {
    y: u32,
    height: u32,
    /// Next free x on this shelf.
    used: u32,
}

/// Shelf packer for a `width` x growing-height area. No pixels, so it is
/// testable (and fast) on its own.
#[derive(Clone, Debug)]
pub struct ShelfPacker {
    width: u32,
    height: u32,
    max_height: u32,
    shelves: Vec<Shelf>,
}

impl ShelfPacker {
    pub fn new(width: u32, height: u32, max_height: u32) -> Self {
        Self {
            width,
            height,
            max_height: max_height.max(height),
            shelves: Vec::new(),
        }
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Grow to at least `height` rows now (never past the maximum, never smaller).
    pub fn grow_to(&mut self, height: u32) {
        self.height = self.height.max(height.min(self.max_height));
    }

    /// Reserve room for a `w` x `h` bitmap (margin added here). `None` when
    /// it cannot fit even after growing to the maximum height.
    pub fn alloc(&mut self, w: u32, h: u32) -> Option<AtlasRect> {
        let (pw, ph) = (w + 2 * PAD, h + 2 * PAD);
        if pw > self.width {
            return None;
        }
        loop {
            if let Some(rect) = self.try_alloc(pw, ph) {
                return Some(AtlasRect {
                    x: rect.0 + PAD,
                    y: rect.1 + PAD,
                    w,
                    h,
                });
            }
            if self.height >= self.max_height {
                return None;
            }
            self.height = (self.height * 2).min(self.max_height);
        }
    }

    fn try_alloc(&mut self, pw: u32, ph: u32) -> Option<(u32, u32)> {
        let best = self
            .shelves
            .iter_mut()
            .filter(|s| s.height >= ph && self.width - s.used >= pw)
            .min_by_key(|s| s.height);
        if let Some(shelf) = best {
            let at = (shelf.used, shelf.y);
            shelf.used += pw;
            return Some(at);
        }
        let y = self.shelves.last().map_or(0, |s| s.y + s.height);
        if y + ph > self.height {
            return None;
        }
        self.shelves.push(Shelf {
            y,
            height: ph,
            used: pw,
        });
        Some((0, y))
    }
}

/// The atlas image plus its packer. Every change bumps [`Atlas::revision`];
/// a renderer remembers the revision it uploaded, so any number of renderers
/// (and a renderer created later) stay correct. What changed is logged
/// ([`Atlas::changes_since`]) so a renderer uploads only those rectangles.
#[derive(Clone, Debug)]
pub struct Atlas {
    packer: ShelfPacker,
    /// `WIDTH * packer.height()` RGBA8 texels.
    pixels: Vec<u8>,
    revision: u64,
    /// The last [`CHANGE_LOG`] changes: the revision each one made and the rectangle
    /// [`Atlas::write`] wrote, without the margin (the margin stays transparent from the start,
    /// so it never needs an upload of its own).
    log: std::collections::VecDeque<(u64, AtlasRect)>,
    /// The first revision of the current height: a change from before it (the image grew)
    /// cannot be uploaded in parts.
    grown_at: u64,
}

impl Default for Atlas {
    fn default() -> Self {
        Self::with_limits(START_HEIGHT, MAX_HEIGHT)
    }
}

impl Atlas {
    pub fn with_limits(start_height: u32, max_height: u32) -> Self {
        Self {
            packer: ShelfPacker::new(WIDTH, start_height, max_height),
            pixels: vec![0; (WIDTH * start_height * 4) as usize],
            revision: 0,
            log: std::collections::VecDeque::with_capacity(CHANGE_LOG),
            grown_at: 0,
        }
    }

    pub fn width(&self) -> u32 {
        WIDTH
    }

    pub fn height(&self) -> u32 {
        self.packer.height()
    }

    /// What is in the image now, for [`Atlas::back_to`].
    pub(crate) fn kept(&self) -> ShelfPacker {
        self.packer.clone()
    }

    /// Everything packed since `kept` goes, and its texels are transparent again; what was there before stays
    /// in its place. The next upload is a whole one.
    pub(crate) fn back_to(&mut self, kept: &ShelfPacker) {
        let height = self.packer.height();
        self.packer = kept.clone();
        self.packer.grow_to(height);
        let mut clear = |x: u32, y: u32, h: u32| {
            for row in y..y + h {
                let from = ((row * WIDTH + x) * 4) as usize;
                self.pixels[from..((row + 1) * WIDTH * 4) as usize].fill(0);
            }
        };
        for s in &kept.shelves {
            clear(s.used, s.y, s.height);
        }
        let end = kept.shelves.last().map_or(0, |s| s.y + s.height);
        clear(0, end, height - end);
        self.revision += 1;
        self.grown_at = self.revision;
        self.log.clear();
    }

    /// The rows taken by its shelves: what is left of [`Atlas::height`] is free for new ones.
    pub fn used_rows(&self) -> u32 {
        self.packer.shelves.last().map_or(0, |s| s.y + s.height)
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// Changes whenever the pixels or the height do.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Bring the image up to the packer's height; a growth bumps the revision and starts a new
    /// span of partial uploads.
    fn fit_height(&mut self) {
        let needed = (WIDTH * self.packer.height() * 4) as usize;
        if needed > self.pixels.len() {
            self.pixels.resize(needed, 0);
            self.revision += 1;
            self.grown_at = self.revision;
            self.log.clear();
        }
    }

    fn record(&mut self, rect: AtlasRect) {
        self.revision += 1;
        if self.log.len() == CHANGE_LOG {
            self.log.pop_front();
        }
        self.log.push_back((self.revision, rect));
    }

    /// Make the atlas `height` rows high now (WP11.17g: the game reserves 1024 so it never grows
    /// during a match; the texture then never has to be made again). Never past the maximum,
    /// never smaller.
    pub fn reserve_height(&mut self, height: u32) {
        self.packer.grow_to(height);
        self.fit_height();
    }

    /// The rectangles changed after revision `since`, oldest first, or `None` when the log does
    /// not reach back that far or the image grew since then (upload the whole image).
    pub fn changes_since(&self, since: u64) -> Option<impl Iterator<Item = AtlasRect> + '_> {
        if since > self.revision || since < self.grown_at {
            return None;
        }
        // The log holds every change after `oldest - 1`.
        let oldest = self.log.front().map_or(self.revision + 1, |c| c.0);
        if since + 1 < oldest {
            return None;
        }
        Some(self.log.iter().filter(move |c| c.0 > since).map(|c| c.1))
    }

    /// Room for a `w` x `h` bitmap without writing it (it stays transparent until
    /// [`Atlas::write`]). `None` when the atlas is full.
    pub fn alloc(&mut self, w: u32, h: u32) -> Option<AtlasRect> {
        let rect = self.packer.alloc(w, h)?;
        self.fit_height();
        Some(rect)
    }

    /// Pack an RGBA8 bitmap (`w * h * 4` bytes). `None` when the atlas is full.
    pub fn add(&mut self, w: u32, h: u32, rgba: &[u8]) -> Option<AtlasRect> {
        assert_eq!(rgba.len(), (w * h * 4) as usize, "bitmap size mismatch");
        let rect = self.alloc(w, h)?;
        self.write(rect, rgba);
        Some(rect)
    }

    /// Overwrite `rect` (inside the image) with an RGBA8 bitmap of its size, and log it so a
    /// renderer uploads only this rectangle (WP11.17g: the minimap's fog and ore repaint).
    pub fn write(&mut self, rect: AtlasRect, rgba: &[u8]) {
        let (w, h) = (rect.w, rect.h);
        assert_eq!(rgba.len(), (w * h * 4) as usize, "bitmap size mismatch");
        assert!(
            rect.x + w <= WIDTH && rect.y + h <= self.height(),
            "{rect:?} lies outside the atlas"
        );
        for row in 0..h {
            let dst = (((rect.y + row) * WIDTH + rect.x) * 4) as usize;
            let src = (row * w * 4) as usize;
            self.pixels[dst..dst + (w * 4) as usize]
                .copy_from_slice(&rgba[src..src + (w * 4) as usize]);
        }
        self.record(rect);
    }

    /// The texel at `(x, y)`.
    pub fn texel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * WIDTH + x) * 4) as usize;
        [
            self.pixels[i],
            self.pixels[i + 1],
            self.pixels[i + 2],
            self.pixels[i + 3],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn overlaps(a: &AtlasRect, b: &AtlasRect) -> bool {
        let pad = PAD;
        a.x < b.x + b.w + pad
            && b.x < a.x + a.w + pad
            && a.y < b.y + b.h + pad
            && b.y < a.y + a.h + pad
    }

    #[test]
    fn packs_without_overlap_and_inside_bounds() {
        let mut p = ShelfPacker::new(256, 64, 1024);
        let mut rects = Vec::new();
        for i in 0..300u32 {
            let (w, h) = (6 + i % 11, 8 + (i * 7) % 13);
            let r = p.alloc(w, h).expect("room");
            assert!(r.x >= PAD && r.x + r.w + PAD <= 256);
            assert!(r.y + r.h + PAD <= p.height());
            rects.push(r);
        }
        for (i, a) in rects.iter().enumerate() {
            for b in &rects[i + 1..] {
                assert!(!overlaps(a, b), "{a:?} overlaps {b:?}");
            }
        }
        assert!(p.height() > 64, "the atlas grew");
    }

    #[test]
    fn same_height_bitmaps_share_a_shelf() {
        let mut p = ShelfPacker::new(100, 64, 64);
        let a = p.alloc(10, 10).unwrap();
        let b = p.alloc(10, 10).unwrap();
        assert_eq!(a.y, b.y);
        assert_eq!(b.x, a.x + a.w + 2 * PAD);
    }

    #[test]
    fn a_full_atlas_returns_none_without_panicking() {
        let mut p = ShelfPacker::new(64, 32, 64);
        let mut got = 0;
        while p.alloc(20, 20).is_some() {
            got += 1;
            assert!(got < 100, "must run out");
        }
        assert!(got >= 2);
        assert!(p.alloc(200, 10).is_none(), "wider than the atlas");
        assert_eq!(p.height(), 64);
    }

    #[test]
    fn atlas_copies_pixels_and_bumps_the_revision() {
        let mut a = Atlas::with_limits(32, 256);
        assert_eq!(a.revision(), 0);
        let bitmap = [9, 8, 7, 6].repeat(4 * 3);
        let r = a.add(4, 3, &bitmap).unwrap();
        assert_eq!(a.revision(), 1);
        assert_eq!(a.texel(r.x, r.y), [9, 8, 7, 6]);
        assert_eq!(a.texel(r.x + 3, r.y + 2), [9, 8, 7, 6]);
        assert_eq!(
            a.texel(r.x - 1, r.y),
            [0, 0, 0, 0],
            "margin stays transparent"
        );
    }

    #[test]
    fn growing_keeps_old_pixels_and_resizes_the_image() {
        let mut a = Atlas::with_limits(16, 128);
        let first = a.add(8, 8, &[1, 2, 3, 4].repeat(64)).unwrap();
        a.add(8, 12, &[5, 5, 5, 5].repeat(96)).unwrap();
        a.add(8, 12, &[5, 5, 5, 5].repeat(96)).unwrap();
        assert!(a.height() > 16);
        assert_eq!(a.pixels().len(), (a.width() * a.height() * 4) as usize);
        assert_eq!(a.texel(first.x, first.y), [1, 2, 3, 4]);
    }

    #[test]
    fn write_changes_only_its_rectangle() {
        let mut a = Atlas::with_limits(32, 256);
        let r = a.alloc(4, 3).unwrap();
        assert_eq!(a.revision(), 0, "a bare room changes no pixel");
        let before = a.pixels().to_vec();
        a.write(r, &[7, 7, 7, 255].repeat(12));
        assert_eq!(a.revision(), 1);
        for y in 0..a.height() {
            for x in 0..WIDTH {
                let i = ((y * WIDTH + x) * 4) as usize;
                let inside = x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
                let want = if inside {
                    [7, 7, 7, 255]
                } else {
                    [before[i], before[i + 1], before[i + 2], before[i + 3]]
                };
                assert_eq!(a.texel(x, y), want, "({x}, {y})");
            }
        }
        let got: Vec<AtlasRect> = a.changes_since(0).unwrap().collect();
        assert_eq!(got, vec![r]);
    }

    #[test]
    fn the_log_lists_changes_since_a_revision_and_gives_up_when_it_is_too_old() {
        assert_eq!(CHANGE_LOG, 32, "the length of the change log is pinned");
        let mut a = Atlas::with_limits(256, 256);
        let r = a.alloc(2, 2).unwrap();
        let px = [1, 2, 3, 4].repeat(4);
        assert_eq!(
            a.changes_since(0).unwrap().count(),
            0,
            "nothing changed yet"
        );
        a.write(r, &px);
        a.write(r, &px);
        assert_eq!(a.changes_since(1).unwrap().count(), 1);
        assert_eq!(a.changes_since(2).unwrap().count(), 0);
        assert!(a.changes_since(3).is_none(), "a revision from the future");
        for _ in 0..CHANGE_LOG {
            a.write(r, &px);
        }
        let now = a.revision();
        assert_eq!(now, 2 + CHANGE_LOG as u64);
        assert_eq!(
            a.changes_since(now - CHANGE_LOG as u64).unwrap().count(),
            CHANGE_LOG
        );
        assert!(
            a.changes_since(now - CHANGE_LOG as u64 - 1).is_none(),
            "fell off the log"
        );
        // A growth makes every older revision a whole upload.
        let mut g = Atlas::with_limits(16, 128);
        g.add(8, 8, &[9; 256]).unwrap();
        let held = g.revision();
        g.reserve_height(64);
        assert_eq!(g.height(), 64);
        assert!(g.changes_since(held).is_none(), "the image grew");
        assert_eq!(g.changes_since(g.revision()).unwrap().count(), 0);
    }

    #[test]
    fn reserving_height_never_shrinks_and_stops_at_the_maximum() {
        let mut a = Atlas::with_limits(128, 2048);
        a.reserve_height(1024);
        assert_eq!(a.height(), 1024);
        assert_eq!(a.pixels().len(), (WIDTH * 1024 * 4) as usize);
        a.reserve_height(512);
        assert_eq!(a.height(), 1024);
        a.reserve_height(9999);
        assert_eq!(a.height(), 2048);
    }
}
