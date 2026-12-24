//! What the skirmish maps share: the layout record, and a canvas that writes every cell together with its
//! image under the map's symmetry, so that a map is symmetric by construction.

// Not every map uses every drawing function.
#![allow(dead_code)]

use sf_data::map::Map;
use sf_data::terrain::{TerrainLayer, TerrainTypes};

/// The side of the construction centre's footprint in cells.
const CENTRE_SIZE: u32 = 4;

/// How the two halves of a map are images of each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symmetry {
    /// Half turn: (x, y) and (w-1-x, h-1-y).
    Rot,
    /// Mirror north to south: (x, y) and (x, h-1-y).
    MirrorY,
    /// Mirror west to east: (x, y) and (w-1-x, y).
    MirrorX,
}

impl Symmetry {
    /// The image of the cell (x, y) on a map of `w` x `h` cells.
    pub fn image(self, w: u32, h: u32, (x, y): (u32, u32)) -> (u32, u32) {
        match self {
            Symmetry::Rot => (w - 1 - x, h - 1 - y),
            Symmetry::MirrorY => (x, h - 1 - y),
            Symmetry::MirrorX => (w - 1 - x, y),
        }
    }
}

/// A rectangle of cells, both corners included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl Rect {
    pub const fn new(x0: u32, y0: u32, x1: u32, y1: u32) -> Self {
        Rect { x0, y0, x1, y1 }
    }

    pub fn contains(&self, x: u32, y: u32) -> bool {
        (self.x0..=self.x1).contains(&x) && (self.y0..=self.y1).contains(&y)
    }

    /// The image of the rectangle under `symmetry` on a map of `w` x `h` cells.
    pub fn image(&self, symmetry: Symmetry, w: u32, h: u32) -> Rect {
        let (ax, ay) = symmetry.image(w, h, (self.x0, self.y0));
        let (bx, by) = symmetry.image(w, h, (self.x1, self.y1));
        Rect::new(ax.min(bx), ay.min(by), ax.max(bx), ay.max(by))
    }
}

/// A round ore field: the cells with `dx*dx + dy*dy <= r*r` round (x, y).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disc {
    pub x: u32,
    pub y: u32,
    pub r: u32,
}

impl Disc {
    pub const fn new(x: u32, y: u32, r: u32) -> Self {
        Disc { x, y, r }
    }

    pub fn contains(&self, x: u32, y: u32) -> bool {
        let (dx, dy) = (x.abs_diff(self.x), y.abs_diff(self.y));
        dx * dx + dy * dy <= self.r * self.r
    }

    /// The image of the disc under `symmetry` on a map of `w` x `h` cells.
    pub fn image(&self, symmetry: Symmetry, w: u32, h: u32) -> Disc {
        let (x, y) = symmetry.image(w, h, (self.x, self.y));
        Disc::new(x, y, self.r)
    }
}

/// A named passage between the two halves: closing `rect` (making its cells impassable) closes that one route.
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    pub name: &'static str,
    pub rect: Rect,
}

/// The layout of a map, as data: what the drawing uses and what the tests check.
#[derive(Clone, Debug)]
pub struct Layout {
    pub name: &'static str,
    pub w: u32,
    pub h: u32,
    pub symmetry: Symmetry,
    /// The ground of base A, free of rock and water; base B is its image.
    pub base_a: Rect,
    /// The construction centres: the cell of the 4 x 4 footprint with the lowest x and y.
    pub centre_a: (u32, u32),
    pub centre_b: (u32, u32),
    /// The ore fields of base A; base B's are their images.
    pub own_ore: Vec<Disc>,
    /// Every contested ore field (images included).
    pub contested_ore: Vec<Disc>,
    /// Every route between the halves (images included). Empty on a map that is open ground.
    pub crossings: Vec<Crossing>,
}

impl Layout {
    /// The anchor of the construction centre whose footprint is the image of the one anchored on `a`.
    pub fn centre_image(symmetry: Symmetry, w: u32, h: u32, a: (u32, u32)) -> (u32, u32) {
        let far = (a.0 + CENTRE_SIZE - 1, a.1 + CENTRE_SIZE - 1);
        let (p, q) = (symmetry.image(w, h, a), symmetry.image(w, h, far));
        (p.0.min(q.0), p.1.min(q.1))
    }
}

/// The terrain layer being drawn.
pub struct Canvas {
    w: u32,
    h: u32,
    symmetry: Symmetry,
    types: TerrainTypes,
    ids: Vec<u8>,
    pub grass: u8,
    pub road: u8,
    pub water: u8,
    pub rock: u8,
    pub ore: u8,
    pub bridge: u8,
}

impl Canvas {
    /// All grass.
    pub fn new(w: u32, h: u32, symmetry: Symmetry) -> Self {
        let types = TerrainTypes::embedded();
        let id = |name: &str| types.id_of(name).expect("a shipped terrain type");
        let (grass, road, water) = (id("grass"), id("road"), id("water"));
        let (rock, ore, bridge) = (id("rock"), id("ore"), id("bridge"));
        Canvas {
            w,
            h,
            symmetry,
            ids: vec![grass; (w * h) as usize],
            types,
            grass,
            road,
            water,
            rock,
            ore,
            bridge,
        }
    }

    pub fn get(&self, x: u32, y: u32) -> u8 {
        self.ids[(y * self.w + x) as usize]
    }

    /// One cell and its image. Cells off the map are ignored.
    pub fn put(&mut self, x: u32, y: u32, terrain: u8) {
        if x >= self.w || y >= self.h {
            return;
        }
        let (mx, my) = self.symmetry.image(self.w, self.h, (x, y));
        self.ids[(y * self.w + x) as usize] = terrain;
        self.ids[(my * self.w + mx) as usize] = terrain;
    }

    pub fn rect(&mut self, r: Rect, terrain: u8) {
        for y in r.y0..=r.y1 {
            for x in r.x0..=r.x1 {
                self.put(x, y, terrain);
            }
        }
    }

    pub fn disc(&mut self, d: Disc, terrain: u8) {
        for y in 0..self.h {
            for x in 0..self.w {
                if d.contains(x, y) {
                    self.put(x, y, terrain);
                }
            }
        }
    }

    /// An ore field: ore on the grass cells of the disc only.
    pub fn ore_field(&mut self, d: Disc) {
        for y in 0..self.h {
            for x in 0..self.w {
                if d.contains(x, y) && self.get(x, y) == self.grass {
                    self.put(x, y, self.ore);
                }
            }
        }
    }

    /// A road over the rectangle; where it crosses water it is a bridge.
    pub fn road(&mut self, r: Rect) {
        for y in r.y0..=r.y1 {
            for x in r.x0..=r.x1 {
                if x >= self.w || y >= self.h {
                    continue;
                }
                let over = self.get(x, y);
                if over == self.water || over == self.bridge {
                    self.put(x, y, self.bridge);
                } else {
                    self.put(x, y, self.road);
                }
            }
        }
    }

    /// The finished map: flat, one material, one sample per metre (four per cell side).
    pub fn into_map(self) -> Map {
        let (mw, mh) = (self.w * 4, self.h * 4);
        let layer = TerrainLayer::new(self.w, self.h, self.ids).expect("w x h ids");
        Map::from_parts(
            mw,
            mh,
            0.0,
            vec!["grass".to_string()],
            vec![0; ((mw + 1) * (mh + 1)) as usize],
            vec![0; (mw * mh) as usize],
        )
        .expect("a valid flat map")
        .with_terrain(layer, &self.types)
        .expect("a valid layer")
    }
}
