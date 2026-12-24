//! `m3`: not drawn yet (all grass).

use super::{Canvas, Layout, Rect, Symmetry};

pub fn layout() -> Layout {
    Layout {
        name: "m3",
        w: 112,
        h: 112,
        symmetry: Symmetry::Rot,
        base_a: Rect::new(4, 4, 33, 33),
        centre_a: (12, 12),
        centre_b: Layout::centre_image(Symmetry::Rot, 112, 112, (12, 12)),
        own_ore: Vec::new(),
        contested_ore: Vec::new(),
        crossings: Vec::new(),
    }
}

pub fn paint(_canvas: &mut Canvas, _layout: &Layout) {}
