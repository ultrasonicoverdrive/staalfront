//! The minimap's upload (WP1.16a, WP11.17g, WP11.17m-3): the fog changes the picture about 20 times a second
//! in play. The picture lives in one slot of the UI atlas, taken once, and an update uploads only the texels
//! round the cells that changed.

use sf_data::map::generate::generate_cells;
use sf_render::{GpuOptions, Renderer};
use sf_ui::{
    FOG, MOST_SIDE, MapShow, Minimap, RadarLook, Rect, Ui, UiConfig, UiInput, UiRenderer, VISIBLE,
};

fn renderer() -> Renderer {
    Renderer::headless(320, 320, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(320, 320, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

#[test]
fn many_fog_updates_allocate_nothing_and_upload_only_what_changed() {
    let mut r = renderer();
    let mut ur = UiRenderer::new(&r.gpu().device, r.color_format());
    let mut ui = Ui::new(UiConfig::default());
    ui.reserve_atlas_height(1024);
    assert!(ui.reserve_minimap(MOST_SIDE) && ui.reserve_marks());
    let slot = ui.minimap_slot();
    let look: &'static RadarLook = Box::leak(Box::new(RadarLook::embedded()));
    let mut minimap = Minimap::new(&generate_cells(64, 64, 1), look);
    let mut frame = |ui: &mut Ui, minimap: &mut Minimap, side: f32| {
        ui.begin_frame(UiInput::default(), (320, 320), 1.0);
        let at = Rect::new(10.0, 10.0, side, side);
        let show = MapShow {
            fov: &[],
            marks: [],
            sweep: Some(0.1),
            compact: false,
        };
        ui.minimap_in(minimap, look, "m", at, at, show);
        ui.end_frame();
        r.render_to_image_with(|t| ur.render(t, ui))
            .expect("render");
        ur.uploaded_texels()
    };
    assert_eq!(
        frame(&mut ui, &mut minimap, 256.0),
        1024 * 1024,
        "the first frame uploads the whole atlas"
    );
    assert_eq!(
        frame(&mut ui, &mut minimap, 256.0),
        0,
        "a beam uploads nothing"
    );
    // A scout of sight 5 walks over the map.
    let states = |step: i32| -> Vec<u8> {
        let near = |i: i32| (i % 64 - 8 - step).pow(2) + (i / 64 - 30).pow(2) <= 25;
        (0..64 * 64)
            .map(|i| if near(i) { VISIBLE } else { FOG })
            .collect()
    };
    assert!(minimap.set_fog(Some(&states(0))));
    assert_eq!(frame(&mut ui, &mut minimap, 256.0), 258 * 258);
    let mut most = 0;
    for step in 1..48 {
        assert!(minimap.set_fog(Some(&states(step))));
        assert!(
            !minimap.set_fog(Some(&states(step))),
            "the same again: no change"
        );
        most = most.max(frame(&mut ui, &mut minimap, 256.0));
    }
    // 12 cells across and 11 down, 1 more on each side, 4 texels a cell.
    println!(
        "a step of the scout uploads at most {most} texels of {}",
        258 * 258
    );
    assert!(most > 0 && most <= 14 * 4 * 13 * 4, "{most}");
    assert!(
        !minimap.set_fog(Some(&[VISIBLE; 10])),
        "the wrong size is refused"
    );
    // Ore of one cell; the same amount again and a cell off the map change nothing.
    assert_eq!(minimap.set_ore(&[(5, 5, 0.5), (64, 0, 1.0)]), 1);
    assert_eq!(minimap.set_ore(&[(5, 5, 0.5)]), 0);
    assert!(frame(&mut ui, &mut minimap, 256.0) <= 21 * 21);
    // A smaller window: the same slot, the whole of the smaller picture.
    assert_eq!(frame(&mut ui, &mut minimap, 128.0), 130 * 130);
    assert_eq!(ui.minimap_slot(), slot, "no second slot");
    assert_eq!(ui.atlas().height(), 1024, "the atlas did not grow");
}
