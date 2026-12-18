//! The build pictures' GPU part (WP11.17h) on the engine's own renderer: one shipped model drawn the
//! way `sf_icon_gen --pictures` draws it, on the software adapter (CI's), and checked for what the
//! post step relies on. The pixels are not compared with the committed file byte for byte: adapters
//! do not draw the same bytes (WARP against the laptop's GPU: 3.4 to 3.9 % of the pixels differ, by up
//! to 109 in a channel; `docs/pipeline/hud_pictures.md`). The model's place in the picture is
//! compared, within a pixel: it is the same model from the same camera on any adapter.

use std::path::PathBuf;

use sf_data::pictures::{Manifest, PICTURE_DIR, Recipe};
use sf_icon_gen::pictures::{Picture, alpha_box, generate};
use sf_render::GpuOptions;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn committed(stem: &str, size: (u16, u16)) -> Picture {
    let e = Manifest::embedded()
        .pictures
        .into_iter()
        .find(|e| e.file == stem)
        .unwrap();
    let img =
        sf_render::image::read_png(&assets().join(PICTURE_DIR).join(e.file_of(size))).unwrap();
    Picture::from_stacked(img.width, img.height, &img.pixels).unwrap()
}

/// A tank and an infantry figure: transparent round the model, a team area on it, and in the
/// committed file at the same place within a pixel (so the committed file is this role's).
#[test]
fn a_model_is_drawn_on_a_transparent_background_where_the_committed_picture_has_it() {
    let recipe = Recipe::embedded();
    for stem in ["light_tank_meridian", "rocket_trooper_veyran"] {
        let made = generate(&assets(), &GpuOptions::software(), Some(stem))
            .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE or a broken model: {e}"));
        assert_eq!(made.len(), 1, "{stem}");
        for (i, &size) in recipe.sizes.iter().enumerate() {
            let p = &made[0].files[i].2;
            let (w, h) = (u32::from(size.0), u32::from(size.1));
            for (x, y) in [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)] {
                let a = p.color[((y * w + x) * 4 + 3) as usize];
                // An infantry figure stands on the lower edge; the upper corners are free.
                if stem.starts_with("rocket") && y == h - 1 {
                    continue;
                }
                assert_eq!(a, 0, "{stem} {size:?}: corner {x},{y} is not transparent");
            }
            assert!(
                alpha_box(w, h, &p.mask).is_some(),
                "{stem} {size:?}: no team area"
            );
            let drawn = alpha_box(w, h, &p.color).unwrap();
            let shipped = alpha_box(w, h, &committed(stem, size).color).unwrap();
            let off = [
                drawn.0.abs_diff(shipped.0),
                drawn.1.abs_diff(shipped.1),
                drawn.2.abs_diff(shipped.2),
                drawn.3.abs_diff(shipped.3),
            ];
            let tol = 1 + w / 60;
            assert!(
                off.iter().all(|&d| d <= tol),
                "{stem} {size:?}: drawn box {drawn:?}, committed {shipped:?}"
            );
        }
    }
}
