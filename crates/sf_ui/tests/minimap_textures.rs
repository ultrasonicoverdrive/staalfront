//! The minimap's upload (WP1.16a, WP11.17g): the fog changes the picture about 20 times a second in
//! play. WP1.16a stopped making a texture per update; since WP11.17g the image has no texture of its
//! own at all: it lives in one slot of the UI atlas, taken once, and an update uploads only that slot.

use sf_data::map::generate::generate_cells;
use sf_render::{GpuOptions, Renderer};
use sf_ui::{FOG, Minimap, MinimapFog, Ui, UiConfig, UiInput, UiRenderer, VISIBLE};

const LOOK: MinimapFog = MinimapFog {
    shroud: [4, 8, 12],
    fog_dim: 0.5,
};

fn renderer() -> Renderer {
    Renderer::headless(64, 64, &GpuOptions::software())
        .or_else(|e| {
            if std::env::var_os("CI").is_some() {
                return Err(e);
            }
            Renderer::headless(64, 64, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"))
}

#[test]
fn many_fog_updates_allocate_nothing_and_upload_only_the_slot() {
    let mut r = renderer();
    let mut ur = UiRenderer::new(&r.gpu().device, r.color_format());
    let mut ui = Ui::new(UiConfig::default());
    ui.reserve_atlas_height(1024);
    assert!(ui.reserve_minimap(256));
    let slot = ui.minimap_slot();
    let map = generate_cells(16, 16, 1);
    let mut minimap = Minimap::bake(&map, 256);
    let (w, h) = (minimap.image().width, minimap.image().height);
    assert_eq!((w, h), (256, 256));
    let slot_texels = u64::from((w + 2) * (h + 2));
    let mut frame = |ui: &mut Ui, ur: &mut UiRenderer| {
        ui.begin_frame(UiInput::default(), (64, 64), 1.0);
        ui.end_frame();
        r.render_to_image_with(|t| ur.render(t, ui))
            .expect("render");
        ur.uploaded_texels()
    };
    assert!(ui.set_minimap_image(minimap.image()));
    assert_eq!(
        frame(&mut ui, &mut ur),
        1024 * 1024,
        "the first frame uploads the whole atlas"
    );
    let height = ui.atlas().height();
    let started = std::time::Instant::now();
    let mut upload = std::time::Duration::ZERO;
    let mut most = 0;
    for step in 0..200u32 {
        let states: Vec<u8> = (0..16 * 16)
            .map(|i| if (i + step) % 7 < 3 { FOG } else { VISIBLE })
            .collect();
        assert!(minimap.set_fog(&map, Some((&states, LOOK))));
        let t = std::time::Instant::now();
        assert!(ui.set_minimap_image(minimap.image()));
        upload += t.elapsed();
        let texels = frame(&mut ui, &mut ur);
        assert_eq!(
            texels, slot_texels,
            "update {step}: only the slot is uploaded"
        );
        most = most.max(texels);
    }
    println!(
        "200 fog updates: at most {most} texels uploaded each (the slot, 258 x 258), \
         set_minimap_image {:.3} ms each, with the fog and the frame {:.3} ms each",
        upload.as_secs_f64() * 1e3 / 200.0,
        started.elapsed().as_secs_f64() * 1e3 / 200.0
    );
    assert!(most <= 258 * 258);
    assert_eq!(ui.atlas().height(), height, "the atlas did not grow");
    // Another map, a smaller picture: the same slot, still only the slot's texels.
    let other = Minimap::bake(&generate_cells(16, 16, 2), 64);
    assert!(ui.set_minimap_image(other.image()));
    let (ow, oh) = (other.image().width, other.image().height);
    assert_eq!(frame(&mut ui, &mut ur), u64::from((ow + 2) * (oh + 2)));
    assert_eq!(ui.atlas().height(), height);
    assert_eq!(ui.minimap_slot(), slot, "no second slot");
}
