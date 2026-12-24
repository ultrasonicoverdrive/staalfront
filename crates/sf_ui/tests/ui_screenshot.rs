//! Screenshot tests for the UI: a fixed UI scene rendered on the software
//! adapter (Mesa lavapipe / DX12 WARP) on top of the clear color or the real
//! terrain.
//!
//! No golden image: glyph rasterization and the sRGB/blending path differ a
//! little between the two software drivers, so the checks are about content
//! that survives that (ink coverage inside a text box, the marks and the
//! value order of the button states, the contrast of text on its material, the minimap's cells, marks and field-of-view frame). Set
//! `SF_SAVE_SHOTS=<dir>` to write the images for a look.
//!
//! Adapter rules as in `sf_render`'s screenshot tests: a software adapter is
//! preferred; on CI (`CI` set) a missing one is a failure, locally any
//! adapter is accepted. No adapter at all fails the test.

use sf_data::map::generate::generate;
use sf_render::camera::DVec2;
use sf_render::image::{self, Rgba8};
use sf_render::{Camera, CameraConfig, GpuOptions, Renderer};
use sf_ui::{
    Anchor, BoxLook, Color, Cut, MapShow, Mark, MarkKind, MarkSide, Minimap, MinimapGeometry,
    RadarLook, Rect, Ui, UiConfig, UiInput, UiRenderer, fov_polygon,
};

const W: u32 = 640;
const H: u32 = 360;

fn renderer() -> Renderer {
    let mut r = Renderer::headless(W, H, &GpuOptions::software())
        .or_else(|software_err| {
            if std::env::var_os("CI").is_some() {
                return Err(software_err);
            }
            Renderer::headless(W, H, &GpuOptions::test_hardware())
        })
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    println!("adapter: {}", r.adapter_summary());
    r.set_scene(&[]);
    r
}

fn save(name: &str, img: &Rgba8) {
    if let Some(dir) = std::env::var_os("SF_SAVE_SHOTS") {
        let path = std::path::Path::new(&dir).join(name);
        image::write_png(&path, img).expect("save shot");
    }
}

fn px(img: &Rgba8, x: f32, y: f32) -> [u8; 4] {
    img.pixel(x as u32, y as u32)
}

fn lum(p: [u8; 4]) -> i32 {
    (i32::from(p[0]) * 3 + i32::from(p[1]) * 6 + i32::from(p[2])) / 10
}

fn input(cursor: Option<(f32, f32)>, pressed: bool) -> UiInput {
    let mut i = UiInput {
        cursor,
        ..UiInput::default()
    };
    i.pressed[0] = pressed;
    i.down[0] = pressed;
    i
}

/// Render one UI frame on the clear color.
fn shoot(r: &mut Renderer, ui: &mut Ui) -> Rgba8 {
    let mut ur = UiRenderer::new(&r.gpu().device, r.color_format());
    r.render_to_image_with(|t| ur.render(t, ui))
        .expect("render")
}

/// A panel with one button; returns the panel, the button and the label size.
fn button_scene(
    ui: &mut Ui,
    label: &str,
    enabled: bool,
    cursor: Option<(f32, f32)>,
    pressed: bool,
) -> (Rect, Rect) {
    ui.begin_frame(input(cursor, pressed), (W, H), 1.0);
    let panel = ui.panel(Anchor::Center, (0.0, 0.0), (300.0, 120.0));
    let button = ui.place(panel, Anchor::Center, (0.0, 0.0), (160.0, 36.0));
    ui.button("b", button, label, enabled);
    ui.end_frame();
    (panel, button)
}

/// WP11.17a: each state of a button shows its mark in the rendered pixels (not only its colour):
/// hover the accent bar at the left edge, pressed a wider bar, disabled the hatch strokes at the
/// right end; idle none of them. The plate is lighter on hover and darker when pressed.
#[test]
fn button_states_show_their_marks_in_the_pixels() {
    let mut r = renderer();
    let mut ui = Ui::new(UiConfig::default());
    let theme = sf_ui::Theme::embedded();
    let accent = theme.accents.ochre;
    let mut shot = |ui: &mut Ui, enabled, cursor, pressed| {
        let (_, b) = button_scene(ui, "Build", enabled, cursor, pressed);
        (shoot(&mut r, ui), b)
    };
    let centre = Some((W as f32 / 2.0, H as f32 / 2.0));
    let (idle, b) = shot(&mut ui, true, Some((5.0, 5.0)), false);
    save("button_idle.png", &idle);
    let (hover, _) = shot(&mut ui, true, centre, false);
    save("button_hover.png", &hover);
    let (pressed, _) = shot(&mut ui, true, centre, true);
    save("button_pressed.png", &pressed);
    let (disabled, _) = shot(&mut ui, false, centre, false);
    save("button_disabled.png", &disabled);
    let near = |p: [u8; 4], c: Color, tol: i32| {
        (i32::from(p[0]) - i32::from(c.0)).abs()
            + (i32::from(p[1]) - i32::from(c.1)).abs()
            + (i32::from(p[2]) - i32::from(c.2)).abs()
            <= tol
    };
    let y = b.y + b.h * 0.5;
    // The bar: 4 px wide from the seam on hover, 6 px when pressed, absent at rest and disabled.
    assert!(near(px(&hover, b.x + 2.0, y), accent, 12), "hover bar");
    assert!(
        !near(px(&hover, b.x + 6.0, y), accent, 40),
        "hover bar is 4 px"
    );
    assert!(
        near(px(&pressed, b.x + 6.0, y), accent, 12),
        "pressed bar is 6 px"
    );
    for img in [&idle, &disabled] {
        assert!(!near(px(img, b.x + 2.0, y), accent, 40), "no bar");
    }
    // The hatch: light strokes in the right end of a disabled button only (the plate there is
    // dark; the strokes are the theme's `hatch` colour over it).
    let block = |img: &Rgba8| {
        let mut n = 0;
        for yy in (b.y as u32 + 3)..(b.bottom() as u32 - 3) {
            for xx in (b.right() as u32 - 48)..(b.right() as u32 - 3) {
                if lum(img.pixel(xx, yy)) > 90 {
                    n += 1;
                }
            }
        }
        n
    };
    println!(
        "hatch pixels: disabled {}, idle {}",
        block(&disabled),
        block(&idle)
    );
    assert!(block(&disabled) > 30, "the hatch of a disabled button");
    assert_eq!(block(&idle), 0, "no hatch at rest");
    // The plate's value: hover lighter than idle, pressed darker.
    let face = |img: &Rgba8| {
        let p = px(img, b.x + 24.0, b.y + 6.0);
        i32::from(p[0]) + i32::from(p[1]) + i32::from(p[2])
    };
    println!(
        "face sums: idle {} hover {} pressed {} disabled {}",
        face(&idle),
        face(&hover),
        face(&pressed),
        face(&disabled)
    );
    assert!(face(&hover) > face(&idle), "hover is lighter than idle");
    assert!(
        face(&pressed) + 10 < face(&idle),
        "pressed is darker than idle"
    );
}

/// The contrast (WCAG) of two rendered pixels, times 100.
fn contrast(a: [u8; 4], b: [u8; 4]) -> u32 {
    let l = |p: [u8; 4]| sf_ui::theme::luminance_srgb(Color(p[0], p[1], p[2], 255));
    sf_ui::theme::contrast_x100(l(a), l(b))
}

/// The lightest pixel of `area` (by luminance), skipping `skip`.
fn lightest(img: &Rgba8, area: Rect, skip: Option<Rect>) -> [u8; 4] {
    let mut best = [0, 0, 0, 255];
    let l = |p: [u8; 4]| sf_ui::theme::luminance_srgb(Color(p[0], p[1], p[2], 255));
    for y in area.y as u32..area.bottom() as u32 {
        for x in area.x as u32..area.right() as u32 {
            if skip.is_some_and(|s| s.contains(x as f32 + 0.5, y as f32 + 0.5)) {
                continue;
            }
            let p = img.pixel(x, y);
            if l(p) > l(best) {
                best = p;
            }
        }
    }
    best
}

/// WP11.17a: contrast measured on the rendered frame. A button label (idle and hover) against the
/// lightest pixel of its steel plate outside the label, inside the seam and bevel: at least 7:1. A title in the label colour
/// and body text on a canvas panel against the lightest canvas pixel: 7:1 and 4.5:1.
#[test]
fn rendered_text_meets_its_contrast_on_steel_and_canvas() {
    let mut r = renderer();
    let mut ui = Ui::new(UiConfig::default());
    let theme = sf_ui::Theme::embedded();
    for (cursor, name) in [
        (Some((5.0, 5.0)), "idle"),
        (Some((W as f32 / 2.0, H as f32 / 2.0)), "hover"),
    ] {
        let (_, b) = button_scene(&mut ui, "Settings", true, cursor, false);
        let img = shoot(&mut r, &mut ui);
        let (text, tracking) = ui.fit_label("Settings", ui.text_px(), b.w);
        let (tw, th) = ui.measure_spaced(&text, ui.text_px(), tracking);
        let label = Rect::new(
            (b.x + (b.w - tw) * 0.5).floor() - 1.0,
            (b.y + (b.h - th) * 0.5).floor() - 1.0,
            tw + 3.0,
            th + 3.0,
        );
        let ink = lightest(&img, label, None);
        // The plate outside the label, clear of the bar of the hover mark, inside the seam and the
        // bevel (the theme's `Inner` region: 4 of 12 border texels drawn 10 px wide, under 4 px).
        let plate = Rect::new(b.x + 8.0, b.y + 4.0, b.w - 12.0, b.h - 8.0);
        let back = lightest(&img, plate, Some(label));
        let c = contrast(ink, back);
        println!(
            "{name}: label {ink:?} on steel {back:?}: {}.{:02}:1",
            c / 100,
            c % 100
        );
        assert!(c >= 700, "{name}: {c}");
    }
    ui.begin_frame(UiInput::default(), (W, H), 1.0);
    let panel = ui.panel(Anchor::Center, (0.0, 0.0), (300.0, 120.0));
    let title = ui.text_in(
        panel,
        Anchor::Top,
        (0.0, 18.0),
        "STAALFRONT",
        theme.text.label,
    );
    let body = ui.text_in(
        panel,
        Anchor::Bottom,
        (0.0, 24.0),
        "Frame cap",
        theme.text.body,
    );
    ui.end_frame();
    let img = shoot(&mut r, &mut ui);
    save("text_on_canvas.png", &img);
    let face = Rect::new(
        panel.x + 14.0,
        panel.y + 14.0,
        panel.w - 28.0,
        panel.h - 28.0,
    );
    for (name, rect, min) in [("title", title, 700), ("body", body, 450)] {
        let grown = Rect::new(rect.x - 1.0, rect.y - 1.0, rect.w + 2.0, rect.h + 2.0);
        let ink = lightest(&img, grown, None);
        let back = lightest(
            &img,
            face,
            Some(Rect::new(
                panel.x,
                title.y - 2.0,
                panel.w,
                body.bottom() - title.y + 4.0,
            )),
        );
        let c = contrast(ink, back);
        println!(
            "{name}: {ink:?} on canvas {back:?}: {}.{:02}:1",
            c / 100,
            c % 100
        );
        assert!(c >= min, "{name}: {c}");
    }
}

#[test]
fn text_inks_its_box_and_nothing_around_it() {
    let mut r = renderer();
    let mut ui = Ui::new(UiConfig::default());
    ui.begin_frame(UiInput::default(), (W, H), 1.0);
    let panel = ui.panel(Anchor::Center, (0.0, 0.0), (300.0, 120.0));
    let text = ui.text_in(
        panel,
        Anchor::TopLeft,
        (24.0, 24.0),
        "Staalfront HQ",
        Color(255, 255, 255, 255),
    );
    ui.end_frame();
    let img = shoot(&mut r, &mut ui);
    save("text.png", &img);

    let bg = lum(px(&img, panel.x + 12.0, panel.y + panel.h - 14.0));
    let mut ink = 0;
    let mut brightest = 0;
    for y in text.y as u32..text.bottom() as u32 {
        for x in text.x as u32..text.right() as u32 {
            let l = lum(img.pixel(x, y));
            ink += usize::from(l > bg + 60);
            brightest = brightest.max(l);
        }
    }
    let area = (text.w * text.h) as usize;
    let ratio = ink as f32 / area as f32;
    println!("text box {text:?}: {ink} ink pixels of {area} ({ratio:.2}), brightest {brightest}");
    assert!((0.08..0.6).contains(&ratio), "ink coverage {ratio}");
    assert!(brightest > 200, "full-coverage pixels reach the text color");

    // Around the box (a margin of 5 px, inside the panel) nothing was drawn.
    let ring = Rect::new(text.x - 5.0, text.y - 5.0, text.w + 10.0, text.h + 10.0);
    let mut stray = 0;
    for y in ring.y as u32..ring.bottom() as u32 {
        for x in ring.x as u32..ring.right() as u32 {
            let inside = text.contains(x as f32, y as f32);
            stray += usize::from(!inside && lum(img.pixel(x, y)) > bg + 30);
        }
    }
    assert_eq!(stray, 0, "text stays inside its measured box");
}

#[test]
fn diacritics_add_ink_above_the_letter() {
    let mut r = renderer();
    let mut ink_of = |s: &str| {
        let mut ui = Ui::new(UiConfig::default());
        ui.begin_frame(UiInput::default(), (W, H), 1.0);
        let panel = ui.panel(Anchor::Center, (0.0, 0.0), (300.0, 120.0));
        ui.text_in(
            panel,
            Anchor::Center,
            (0.0, 0.0),
            s,
            Color(255, 255, 255, 255),
        );
        ui.end_frame();
        let img = shoot(&mut r, &mut ui);
        let bg = lum(px(&img, panel.x + 12.0, panel.y + panel.h - 14.0));
        let mut n = 0;
        for y in panel.y as u32 + 10..panel.bottom() as u32 - 10 {
            for x in panel.x as u32 + 10..panel.right() as u32 - 10 {
                n += usize::from(lum(img.pixel(x, y)) > bg + 60);
            }
        }
        n
    };
    let plain = ink_of("eee");
    let accent = ink_of("\u{e9}\u{e9}\u{e9}");
    let diaeresis = ink_of("\u{eb}\u{eb}\u{eb}");
    let plain_i = ink_of("iii");
    let ij = ink_of("\u{ef}\u{ef}\u{ef}");
    println!(
        "ink: e {plain}, acute {accent}, diaeresis {diaeresis}, i {plain_i}, i-diaeresis {ij}"
    );
    assert!(plain > 50);
    assert!(accent > plain + 10, "the acute adds ink");
    assert!(diaeresis > plain + 10, "the diaeresis adds ink");
    assert!(plain_i > 20);
    assert!(
        ij > plain_i + 3,
        "the second dot of the diaeresis adds ink to the i (which has a dot already)"
    );
}

/// How far two points of the canvas's tiled middle may differ per channel (the mottle), and the
/// small panel's middle from the big one's. Measured once in WP11.17g on WARP: 1 and 2 levels
/// (the test prints both, so a lavapipe run shows its own); the bounds are those plus 2. They were
/// 10 and 12 before, not measured.
const MOTTLE_ALONG_X: u8 = 3;
const MOTTLE_SMALL_BIG: u8 = 4;

#[test]
fn nine_slice_panel_stretches_without_distorting_the_corners() {
    let mut r = renderer();
    let mut ui = Ui::new(UiConfig::default());
    ui.begin_frame(UiInput::default(), (W, H), 1.0);
    let big = ui.panel(Anchor::TopLeft, (20.0, 20.0), (400.0, 200.0));
    let small = ui.panel(Anchor::BottomRight, (20.0, 20.0), (60.0, 40.0));
    ui.end_frame();
    let img = shoot(&mut r, &mut ui);
    save("panels.png", &img);

    // The corner keeps its size: the dark seam of the canvas (WP11.17a) at the very corner.
    let clear = px(&img, 2.0, 2.0);
    let corner = px(&img, big.x, big.y);
    assert!(lum(corner) < 40, "the seam at the corner {corner:?}");
    assert_ne!(corner, clear);
    // The stretched middle is near uniform along x at a fixed y (the canvas mottles a little).
    let y = big.y + 100.0;
    let a = px(&img, big.x + 40.0, y);
    let b = px(&img, big.x + 360.0, y);
    let m = px(&img, small.x + small.w / 2.0, small.y + small.h / 2.0);
    let most = |p: [u8; 4], q: [u8; 4]| (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap_or(0);
    println!(
        "nine-slice middles: along x {} levels, small against big {} levels",
        most(a, b),
        most(m, a)
    );
    for c in 0..3 {
        assert!(a[c].abs_diff(b[c]) <= MOTTLE_ALONG_X, "{a:?} vs {b:?}");
    }
    assert_ne!(a, clear, "the panel covers the clear color");
    // The small panel is made of the same pieces: its middle matches the big one's.
    for c in 0..3 {
        assert!(m[c].abs_diff(a[c]) <= MOTTLE_SMALL_BIG, "{m:?} vs {a:?}");
    }
}

#[test]
fn ui_scale_doubles_the_button() {
    let mut r = renderer();
    let mut ui = Ui::new(UiConfig::default());
    let size = |ui: &mut Ui, dpi: f64| {
        ui.begin_frame(UiInput::default(), (W, H), dpi);
        let panel = ui.panel(Anchor::Center, (0.0, 0.0), (300.0, 120.0));
        let button = ui.place(panel, Anchor::Center, (0.0, 0.0), (160.0, 36.0));
        ui.button("b", button, "Scale", true);
        ui.end_frame();
        button
    };
    let one = size(&mut ui, 1.0);
    let two = size(&mut ui, 2.0);
    assert_eq!((one.w, one.h), (160.0, 36.0));
    assert_eq!((two.w, two.h), (320.0, 72.0));
    let img = shoot(&mut r, &mut ui);
    save("scale2.png", &img);
    // The pixels follow: the 2x button face exists where the 1x one would not reach.
    assert_ne!(
        px(&img, two.x + 4.0, two.y + two.h / 2.0),
        px(&img, 2.0, 2.0)
    );
}

/// The terrain, the minimap bottom-right, dots and the field-of-view frame.
struct MinimapScene {
    img: Rgba8,
    geom: MinimapGeometry,
    quad: Vec<(f32, f32)>,
    minimap: Minimap,
}

fn radar_look() -> &'static RadarLook {
    static LOOK: std::sync::LazyLock<RadarLook> = std::sync::LazyLock::new(RadarLook::embedded);
    &LOOK
}

/// The map in its bed on `frame`, as the HUD draws it.
fn draw_map(ui: &mut Ui, minimap: &mut Minimap, frame: Rect, show: MapShow<'_, Vec<Mark>>) {
    ui.fill(frame, Color(10, 12, 12, 255));
    ui.minimap_in(
        minimap,
        radar_look(),
        "minimap",
        frame,
        frame.inset(2.0),
        show,
    );
}

fn red_marks() -> Vec<Mark> {
    let mark = |at| Mark {
        at,
        kind: MarkKind::Structure,
        side: MarkSide::Own,
        color: Color(255, 0, 0, 255),
    };
    [(30.0, 30.0), (100.0, 90.0)].map(mark).to_vec()
}

/// `known` = the state of every cell (`None` = no fog), `sweep` = where the beam stands.
fn minimap_scene_of(
    map: sf_data::map::Map,
    with_overlays: bool,
    panel: f32,
    known: Option<u8>,
    sweep: Option<f32>,
) -> MinimapScene {
    let mut r = renderer();
    let (mw, mh) = (map.width() as f32, map.height() as f32);
    r.set_terrain(&map);
    let mut cam = Camera::new(
        CameraConfig {
            map_size: DVec2::new(f64::from(mw), f64::from(mh)),
            ..CameraConfig::default()
        },
        W,
        H,
    );
    cam.set_zoom(0.3);
    cam.set_focus(DVec2::new(f64::from(mw) * 0.5, f64::from(mh) * 0.5));
    r.set_view_proj(cam.view_proj());

    let mut minimap = Minimap::new(&map, radar_look());
    let cells = map.size_in_cells();
    let states = known.map(|s| vec![s; (cells.0 * cells.1) as usize]);
    minimap.set_fog(states.as_deref());
    let mut ur = UiRenderer::new(&r.gpu().device, r.color_format());

    let mut ui = Ui::new(UiConfig::default());
    ui.begin_frame(UiInput::default(), (W, H), 1.0);
    let frame = ui.place(
        ui.screen(),
        Anchor::BottomRight,
        (10.0, 10.0),
        (panel, panel),
    );
    let quad = fov_polygon(&cam, (W as f32, H as f32), (mw, mh));
    let show = MapShow {
        fov: if with_overlays { &quad } else { &[] },
        marks: if with_overlays { red_marks() } else { vec![] },
        sweep,
        compact: false,
    };
    draw_map(&mut ui, &mut minimap, frame, show);
    ui.end_frame();
    let img = r
        .render_to_image_with(|t| ur.render(t, &mut ui))
        .expect("render");
    assert_eq!(
        ur.draw_calls(),
        1,
        "frame, minimap image, dots and lines in one draw (WP11.17g)"
    );
    let geom = MinimapGeometry::new(frame.inset(2.0), (mw, mh));
    MinimapScene {
        img,
        geom,
        quad,
        minimap,
    }
}

/// WP2.3 review: every cell is drawn where it is, on a map of whole cells
/// and on one whose sides end in a partial cell (130 x 126 m). The map is a
/// flat checkerboard of water and grass, 2 x 2 cells each. Along the south and east
/// edges (where a stretched image is furthest off) each cell is looked up on screen
/// at its `world_to_screen` position: water is blue there and grass is not.
#[test]
fn minimap_draws_every_cell_where_it_is() {
    use sf_data::terrain::{TerrainLayer, TerrainTypes};
    for (w, h) in [(128_u32, 128_u32), (130, 126)] {
        let types = TerrainTypes::embedded();
        let (water, grass) = (types.id_of("water").unwrap(), types.id_of("grass").unwrap());
        let (cw, ch) = (w.div_ceil(4), h.div_ceil(4));
        let ids: Vec<u8> = (0..ch)
            .flat_map(|z| {
                (0..cw).map(move |x| {
                    if (x / 2 + z / 2) % 2 == 0 {
                        water
                    } else {
                        grass
                    }
                })
            })
            .collect();
        let map = sf_data::map::Map::from_parts(
            w,
            h,
            8.0,
            vec!["grass".into()],
            vec![0; ((w + 1) * (h + 1)) as usize],
            vec![0; (w * h) as usize],
        )
        .unwrap()
        .with_terrain(TerrainLayer::new(cw, ch, ids.clone()).unwrap(), &types)
        .unwrap();
        // A big panel: about 2.6 px per metre, so a 2 m partial cell is 5 px.
        let s = minimap_scene_of(map, false, 340.0, None, None);
        save(&format!("minimap_cells_{w}x{h}.png"), &s.img);
        // The cells along the last two rows and the last two columns.
        let cells: Vec<(u32, u32)> = (0..cw)
            .flat_map(|x| [(x, ch - 2), (x, ch - 1)])
            .chain((0..ch).flat_map(|z| [(cw - 2, z), (cw - 1, z)]))
            .collect();
        let at = |c: u32, size: u32, f: f32| {
            let (a, b) = ((c * 4) as f32, ((c + 1) * 4).min(size) as f32);
            a + (b - a) * f
        };
        let mut checked_water = false;
        for (cx, cz) in cells {
            let (sx, sy) = s.geom.world_to_screen(at(cx, w, 0.5), at(cz, h, 0.5));
            let shown = px(&s.img, sx, sy);
            let blue = shown[2] > shown[0] + 60 && shown[2] > shown[1] + 20;
            let is_water = ids[(cz * cw + cx) as usize] == water;
            assert_eq!(blue, is_water, "{w}x{h}: cell ({cx}, {cz}) shows {shown:?}");
            checked_water |= blue;
        }
        assert!(checked_water);
    }
}

/// The veil of a tile that is being built, a quarter along over a light ground: from the top clockwise what is
/// done is as light as before or lighter, the rest has lost 48 % of its level; the glow lies behind the edge only,
/// fades from it, and is no line: no pixel is much lighter than the next.
#[test]
fn the_sweep_veils_what_is_left_and_glows_behind_its_edge() {
    let mut r = renderer();
    let shot = |r: &mut Renderer, done: Option<f32>| {
        let mut ui = Ui::new(UiConfig::default());
        ui.begin_frame(input(None, false), (W, H), 1.0);
        let at = Rect::new(20.0, 20.0, 160.0, 120.0);
        ui.fill(at, Color(120, 120, 120, 255));
        if let Some(done) = done {
            let (veil, glow) = (Color(0, 0, 0, 122), Color(255, 226, 170, 92));
            ui.sweep(at, done, veil, glow, 14.0);
        }
        ui.end_frame();
        shoot(r, &mut ui)
    };
    let bare = shot(&mut r, None);
    let quarter = shot(&mut r, Some(0.25));
    save("sweep.png", &quarter);
    let ground = lum(px(&bare, 100.0, 80.0));
    // The middle is (100, 80): the edge at a quarter lies flat to the right.
    let at = |x: f32, y: f32| lum(px(&quarter, x, y));
    assert_eq!(at(130.0, 40.0), ground, "done, away from the edge");
    for (x, y) in [(130.0, 110.0), (60.0, 110.0), (60.0, 40.0)] {
        let left = at(x, y) * 100 / ground;
        assert!((48..=56).contains(&left), "({x}, {y}): {left} % left");
    }
    let glow: Vec<i32> = (0..18).map(|d| at(160.0, 79.0 - d as f32)).collect();
    println!("{ground}: {glow:?}");
    assert!(glow[1] > ground + 15, "the glow at the edge");
    assert!(glow.windows(2).skip(1).all(|p| p[1] <= p[0]), "it fades");
    assert!(glow[1..].windows(2).all(|p| p[0] - p[1] < 25), "no line");
    assert_eq!(glow[17], ground, "it ends");
    // Nothing at the very top, where what is done begins.
    assert!(at(101.0, 30.0) <= ground + 4, "{}", at(101.0, 30.0));
    assert_eq!(shot(&mut r, Some(1.0)), bare, "all done: no veil");
}

/// The picture on the screen is the painted one, texel for pixel; the beam only adds light, inside its reach,
/// and a quarter of it where nothing was ever seen; what lies under the shroud makes no difference.
#[test]
fn the_beam_adds_light_and_shows_nothing_of_the_shroud() {
    let shoot =
        |seed, known, sweep| minimap_scene_of(generate(128, 128, seed), false, 170.0, known, sweep);
    let mut most = Vec::new();
    for known in [None, Some(sf_ui::SHROUD)] {
        let off = shoot(1, known, None);
        let on = shoot(1, known, Some(0.125));
        save(&format!("minimap_beam_{known:?}.png"), &on.img);
        let c = off.geom.content();
        let image = off.minimap.image();
        let mut gain = 0;
        for y in 0..H {
            for x in 0..W {
                let (a, b) = (off.img.pixel(x, y), on.img.pixel(x, y));
                let (dx, dy) = (x as f32 + 0.5 - c.x, y as f32 + 0.5 - c.y);
                let r = (dx - c.w * 0.5).hypot(dy - c.h * 0.5);
                if r > c.w * 0.5 {
                    assert_eq!(a, b, "outside its reach ({x}, {y})");
                    continue;
                }
                for i in 0..3 {
                    assert!(b[i] >= a[i], "({x}, {y}) got darker: {a:?} {b:?}");
                    let at = ((dy as u32 * image.width + dx as u32) * 4) as usize + i;
                    assert!(a[i].abs_diff(image.rgba[at]) <= 1, "({x}, {y})");
                }
                // The trail alone: behind the beam, away from its line.
                let turn = (dx - c.w * 0.5).atan2(c.h * 0.5 - dy) / std::f32::consts::TAU;
                if (0.09..0.11).contains(&turn) && r < c.w * 0.4 {
                    gain = gain.max(b[1] - a[1]);
                }
            }
        }
        most.push(gain);
        if known.is_some() {
            let other = shoot(2, known, Some(0.125));
            assert!(other.minimap.image().rgba.chunks(4).all(|t| t[3] == 0));
            for y in c.y as u32..c.bottom() as u32 {
                for x in c.x as u32..c.right() as u32 {
                    assert_eq!(other.img.pixel(x, y), on.img.pixel(x, y), "({x}, {y})");
                }
            }
        }
    }
    println!(
        "most light of the trail: {} seen, {} never seen",
        most[0], most[1]
    );
    assert!(most[0] > 4 && most[1] > 0, "{most:?}");
}

#[test]
fn minimap_draws_unit_dots_and_the_field_of_view_frame() {
    let s = minimap_scene_of(generate(128, 128, 1), true, 170.0, None, None);
    save("minimap_overlays.png", &s.img);
    for (x, z) in [(30.0, 30.0), (100.0, 90.0)] {
        let (sx, sy) = s.geom.world_to_screen(x, z);
        let red = (-1i32..=1)
            .flat_map(|dy| (-1i32..=1).map(move |dx| (dx, dy)))
            .any(|(dx, dy)| {
                let p = s
                    .img
                    .pixel((sx as i32 + dx) as u32, (sy as i32 + dy) as u32);
                p[0] > 200 && p[1] < 80 && p[2] < 80
            });
        assert!(red, "red unit dot at ({x}, {z}) -> ({sx}, {sy})");
    }
    for &(x, z) in &s.quad {
        assert!(
            x > 1.0 && x < 127.0 && z > 1.0 && z < 127.0,
            "frame not clamped: ({x}, {z})"
        );
    }
    // The midpoint of each side of the frame is a white line.
    for i in 0..s.quad.len() {
        let (a, b) = (s.quad[i], s.quad[(i + 1) % s.quad.len()]);
        let (sx, sy) = s.geom.world_to_screen((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        let white = (-1i32..=1)
            .flat_map(|dy| (-1i32..=1).map(move |dx| (dx, dy)))
            .any(|(dx, dy)| {
                let p = s
                    .img
                    .pixel((sx as i32 + dx) as u32, (sy as i32 + dy) as u32);
                p[0] > 200 && p[1] > 200 && p[2] > 200
            });
        assert!(white, "side {i} of the field-of-view frame at ({sx}, {sy})");
    }
}

/// The world layer (WP3.3: the game's selection rings, bars and drag
/// rectangle) is drawn under the panels: a solid fill that runs under a
/// panel is hidden by it, outside the panel it shows in its own colour, and
/// both together are one draw call (WP11.17g; two before).
#[test]
fn the_world_layer_is_drawn_under_the_panels() {
    let mut r = renderer();
    let mut ui = Ui::new(UiConfig::default());
    ui.begin_frame(UiInput::default(), (W, H), 1.0);
    let panel = ui.panel(Anchor::Center, (0.0, 0.0), (300.0, 120.0));
    // The panels' last quad, a mark of its own: drawn where it is only when the panels' indices
    // are moved past the world layer's vertices (WP11.17g, one range).
    let mark = Rect::new(10.0, 10.0, 20.0, 20.0);
    ui.fill(mark, Color(20, 250, 20, 255));
    ui.end_frame();
    // The fill is built after the panel, as the game does, and covers both
    // the panel and the clear color beside it.
    let fill = Color(250, 20, 20, 255);
    let (outside, inside) = (
        (panel.x - 30.0, panel.y + 60.0),
        (panel.x + 40.0, panel.y + 60.0),
    );
    ui.world_layer()
        .fill(Rect::new(panel.x - 60.0, panel.y + 20.0, 140.0, 80.0), fill);
    let mut ur = UiRenderer::new(&r.gpu().device, r.color_format());
    let img = r
        .render_to_image_with(|t| ur.render(t, &mut ui))
        .expect("render");
    save("world_layer_under_panel.png", &img);
    let (o, i) = (px(&img, outside.0, outside.1), px(&img, inside.0, inside.1));
    assert!(
        o[0] > 200 && o[1] < 80,
        "the fill shows beside the panel: {o:?}"
    );
    assert!(
        !(i[0] > 200 && i[1] < 80),
        "the panel hides the fill under it: {i:?}"
    );
    let m = px(&img, mark.x + 10.0, mark.y + 10.0);
    assert!(
        m[1] > 200 && m[0] < 80,
        "the panels' last quad is drawn: {m:?}"
    );
    assert_eq!(
        ur.draw_calls(),
        1,
        "the world layer and the panels in one range"
    );
    // With only a world layer there is one call.
    ui.begin_frame(UiInput::default(), (W, H), 1.0);
    ui.end_frame();
    ui.world_layer()
        .fill(Rect::new(10.0, 10.0, 50.0, 50.0), fill);
    let _ = r
        .render_to_image_with(|t| ur.render(t, &mut ui))
        .expect("render");
    assert_eq!(ur.draw_calls(), 1);
}

/// WP11.17a: the draw calls of a frame like the game's (world layer, a top bar with text and a
/// button, buttons in every state the widget makes, a panel column, the minimap with dots and its
/// frame, then a menu panel with buttons over everything). 4 before WP11.17g (world layer, panels
/// before the minimap, the minimap picture, everything after it); 1 since: one atlas, the mode per
/// vertex, one range.
#[test]
fn the_ui_draw_calls_of_a_game_frame_are_pinned() {
    let mut r = renderer();
    let map = generate(128, 128, 1);
    r.set_terrain(&map);
    let mut minimap = Minimap::new(&map, radar_look());
    let mut ur = UiRenderer::new(&r.gpu().device, r.color_format());
    let mut ui = Ui::new(UiConfig::default());
    let centre = Some((W as f32 * 0.5, 60.0));
    ui.begin_frame(input(centre, false), (W, H), 1.0);
    let bar = ui.panel(Anchor::Top, (0.0, 6.0), (400.0, 32.0));
    ui.text_in(
        bar,
        Anchor::Left,
        (12.0, 0.0),
        "12 fps  65 units",
        Color::WHITE,
    );
    let b = ui.place(bar, Anchor::Right, (6.0, 0.0), (110.0, 22.0));
    ui.button("dots", b, "Dots: on", true);
    let column = ui.panel(Anchor::TopRight, (6.0, 6.0), (150.0, 160.0));
    for (i, enabled) in [true, false, true].into_iter().enumerate() {
        let r = ui.place(
            column,
            Anchor::Top,
            (0.0, 8.0 + 40.0 * i as f32),
            (130.0, 32.0),
        );
        ui.button(&format!("b{i}"), r, "Build", enabled);
    }
    let frame = ui.place(ui.screen(), Anchor::BottomRight, (6.0, 6.0), (150.0, 150.0));
    let show = MapShow {
        fov: &[(10.0, 10.0), (60.0, 10.0), (60.0, 40.0), (10.0, 40.0)],
        marks: red_marks(),
        sweep: Some(0.2),
        compact: false,
    };
    draw_map(&mut ui, &mut minimap, frame, show);
    let menu = ui.panel(Anchor::Center, (0.0, 0.0), (240.0, 200.0));
    for i in 0..4 {
        let r = ui.place(
            menu,
            Anchor::Top,
            (0.0, 50.0 + 36.0 * i as f32),
            (200.0, 30.0),
        );
        ui.button(&format!("m{i}"), r, "Resume", i != 2);
    }
    ui.end_frame();
    ui.world_layer()
        .fill(Rect::new(20.0, 200.0, 40.0, 40.0), Color(250, 20, 20, 255));
    let img = r
        .render_to_image_with(|t| ur.render(t, &mut ui))
        .expect("render");
    save("draw_calls_game_frame.png", &img);
    println!(
        "UI draw calls: {}, atlas {} x {}",
        ur.draw_calls(),
        ui.atlas().width(),
        ui.atlas().height()
    );
    // The minimap's slot (148 x 148 with its edge) and the sheet of the marks grows a fresh atlas from 128 to 256 rows; the
    // game reserves 1024 up front (`Hud::new`). Before WP11.17g: 1024 x 128 and a texture of its own.
    assert_eq!(
        (ui.atlas().width(), ui.atlas().height()),
        (1024, 256),
        "1024 x 256 x 4 B = 1 MiB of VRAM"
    );
    assert_eq!(ur.draw_calls(), 1, "the whole frame in one draw");
}

/// WP11.17g: the renderer uploads only the rectangles that changed since the revision it holds;
/// a second renderer on the same `Ui` (made later, or behind) still sees every change, and one
/// that fell off the change log uploads the whole atlas. The pixels prove the upload.
#[test]
fn a_small_change_uploads_only_its_rectangle() {
    let mut r = renderer();
    let mut ui = Ui::new(UiConfig::default());
    let spot = ui.atlas_mut().alloc(8, 8).expect("room");
    let whole = u64::from(ui.atlas().width() * ui.atlas().height());
    let paint = |ui: &mut Ui, rgba: [u8; 4]| ui.atlas_mut().write(spot, &rgba.repeat(64));
    let at = Rect::new(100.0, 100.0, 40.0, 40.0);
    let frame = |r: &mut Renderer, ui: &mut Ui, ur: &mut UiRenderer| {
        ui.begin_frame(UiInput::default(), (W, H), 1.0);
        ui.sprite(at, spot, Color::WHITE);
        ui.end_frame();
        let img = r
            .render_to_image_with(|t| ur.render(t, ui))
            .expect("render");
        (ur.uploaded_texels(), px(&img, 120.0, 120.0))
    };
    let mut a = UiRenderer::new(&r.gpu().device, r.color_format());
    paint(&mut ui, [255, 0, 0, 255]);
    let (texels, p) = frame(&mut r, &mut ui, &mut a);
    assert_eq!(texels, whole, "a new renderer uploads the whole atlas");
    assert!(p[0] > 200 && p[1] < 40, "red: {p:?}");
    let (texels, _) = frame(&mut r, &mut ui, &mut a);
    assert_eq!(texels, 0, "nothing changed");
    paint(&mut ui, [0, 255, 0, 255]);
    let (texels, p) = frame(&mut r, &mut ui, &mut a);
    assert_eq!(texels, 64, "only the 8 x 8 rectangle");
    assert!(p[1] > 200 && p[0] < 40, "green: {p:?}");
    // A second renderer made now uploads everything once, then follows the log like the first.
    let mut b = UiRenderer::new(&r.gpu().device, r.color_format());
    assert_eq!(frame(&mut r, &mut ui, &mut b).0, whole);
    paint(&mut ui, [0, 0, 255, 255]);
    let (ta, pa) = frame(&mut r, &mut ui, &mut a);
    let (tb, pb) = frame(&mut r, &mut ui, &mut b);
    assert_eq!(
        (ta, tb),
        (64, 64),
        "each renderer uploads the change it has not seen"
    );
    assert!(pa[2] > 200 && pb[2] > 200, "blue in both: {pa:?} {pb:?}");
    // Renderer b falls behind by more than the log holds: it uploads the whole atlas.
    for i in 0..=sf_ui::atlas::CHANGE_LOG as u8 {
        paint(&mut ui, [i, 255 - i, 9, 255]);
        let _ = frame(&mut r, &mut ui, &mut a);
    }
    let (tb, _) = frame(&mut r, &mut ui, &mut b);
    assert_eq!(tb, whole, "behind the log: the whole atlas");
}

/// WP11.17m-1: the parts of a painted box in the rendered pixels: its paint from top to bottom, the outer
/// line, a cut corner that shows the field, the soft shadow under it and none over it, and the gaps of a
/// bar in segments.
#[test]
fn a_painted_box_has_its_paint_line_cut_shadow_and_segments() {
    let mut r = renderer();
    let mut ui = Ui::new(UiConfig::default());
    let (red, blue) = (Color(200, 20, 20, 255), Color(20, 20, 200, 255));
    let white = Color(255, 255, 255, 255);
    let look = BoxLook {
        cut_px: 30,
        paint: [(0, red), (500, red), (500, blue), (1000, blue)],
        line_px: 3,
        line: white,
        shadow_blur_px: 8,
        shadow_down_px: 6,
        shadow: Color(0, 0, 0, 255),
        ..BoxLook::default()
    };
    let bar = BoxLook {
        paint: [(0, white); 4],
        gap_px: 4,
        gap: Color(0, 0, 0, 255),
        ..BoxLook::default()
    };
    ui.begin_frame(UiInput::default(), (W, H), 1.0);
    // The field: light, so that a shadow shows.
    ui.fill(
        Rect::new(0.0, 0.0, W as f32, H as f32),
        Color(180, 180, 180, 255),
    );
    let b = Rect::new(100.0, 100.0, 200.0, 100.0);
    ui.painted(b, &look, Cut::TopRight);
    let s = Rect::new(400.0, 100.0, 100.0, 20.0);
    ui.painted_ex(s, &bar, Cut::None, 25.0, 255);
    ui.end_frame();
    let img = shoot(&mut r, &mut ui);
    save("painted_box.png", &img);
    let close = |p: [u8; 4], c: Color| {
        let want = [c.0, c.1, c.2];
        (0..3).all(|i| p[i].abs_diff(want[i]) <= 6)
    };
    let field = px(&img, 20.0, 20.0);
    assert!(close(px(&img, 200.0, 120.0), red), "paint, upper half");
    assert!(close(px(&img, 200.0, 180.0), blue), "paint, lower half");
    for (x, y) in [
        (101.0, 150.0),
        (298.0, 150.0),
        (200.0, 101.0),
        (200.0, 198.0),
    ] {
        assert!(close(px(&img, x, y), white), "the line at {x},{y}");
    }
    // The upper right corner is cut, the upper left one is not.
    assert!(!close(px(&img, 294.0, 105.0), red) && !close(px(&img, 294.0, 105.0), white));
    assert!(close(px(&img, 105.0, 105.0), red), "no cut at the left");
    // Shadow under the box, darkest beside it; none over it.
    let under = |d: f32| lum(px(&img, 200.0, 200.0 + d));
    assert!(under(3.0) + 60 < lum(field), "{} {field:?}", under(3.0));
    // Three pixels inside the shadow's own edge it covers 77 % of the field (180): 42 is left.
    assert!(
        (lum(px(&img, 200.0, 203.0)) - 42).abs() <= 12,
        "{}",
        under(3.0)
    );
    assert!(under(3.0) < under(9.0) && under(9.0) < under(40.0));
    assert!((lum(px(&img, 200.0, 85.0)) - lum(field)).abs() <= 2);
    // Four segments of 25 with a gap of 4 at the end of each.
    for n in 0..4 {
        let x = 400.0 + 25.0 * n as f32;
        assert!(close(px(&img, x + 10.0, 110.0), white), "segment {n}");
        let dark = (0..25).filter(|i| lum(px(&img, x + *i as f32, 110.0)) < 60);
        let want = if n < 3 { 3..=5 } else { 0..=5 };
        assert!(want.contains(&dark.count()), "gap {n}");
    }
}

/// WP11.17m-1: a picture of the array shows its own colours, with the player's colour over the team area
/// (alpha) alone; the layer is the one asked for.
#[test]
fn a_picture_takes_the_players_colour_on_its_team_area_only() {
    let mut r = renderer();
    let mut ui = Ui::new(UiConfig::default());
    let (w, h) = (64usize, 32usize);
    let layer = |left: [u8; 4], right: [u8; 4]| -> Vec<u8> {
        (0..w * h)
            .flat_map(|i| if i % w < w / 2 { left } else { right })
            .collect()
    };
    let layers = vec![
        layer([10, 10, 10, 0], [10, 10, 10, 0]),
        layer([40, 160, 40, 0], [255, 255, 255, 255]),
    ];
    ui.set_pictures((64, 32), layers).unwrap();
    ui.begin_frame(UiInput::default(), (W, H), 1.0);
    let at = Rect::new(100.0, 100.0, 128.0, 64.0);
    ui.picture(at, 1, Color(134, 52, 44, 255), 1.0, (0.5, 0.5));
    ui.end_frame();
    let img = shoot(&mut r, &mut ui);
    save("picture_layer.png", &img);
    let off = |p: [u8; 4], c: [u8; 3]| (0..3).map(|i| p[i].abs_diff(c[i])).max().unwrap();
    let (own, team) = (px(&img, 130.0, 130.0), px(&img, 200.0, 130.0));
    assert!(off(own, [40, 160, 40]) <= 3, "its own colour: {own:?}");
    assert!(off(team, [134, 52, 44]) <= 3, "the player's: {team:?}");
}

/// WP11.17m-6: the portrait is drawn from its own texture, beside a picture of the array in the same draw call, with
/// the player's colour on its team area; another one takes its place in the same texture, and the one asked for
/// again is not written again. Carried half faded it is a mix with what is under it.
#[test]
fn a_portrait_has_a_texture_of_its_own() {
    let mut r = renderer();
    let mut ui = Ui::new(UiConfig::default());
    let flat = |c: [u8; 4], n: usize| -> Vec<u8> { (0..n).flat_map(|_| c).collect() };
    ui.set_pictures((8, 4), vec![flat([40, 160, 40, 0], 32)])
        .unwrap();
    assert!(ui.set_portrait(0, (12, 16), &[0; 5]).is_err());
    let off = |p: [u8; 4], c: [u8; 3]| (0..3).map(|i| p[i].abs_diff(c[i])).max().unwrap();
    let tint = Color(134, 52, 44, 255);
    let kinds = [
        (3, [200, 180, 60, 0], [200, 180, 60]),
        (5, [255, 255, 255, 255], [134, 52, 44]),
    ];
    for (n, (which, texel, want)) in (1u64..).zip(kinds) {
        ui.begin_frame(UiInput::default(), (W, H), 1.0);
        for _ in 0..2 {
            ui.set_portrait(which, (12, 16), &flat(texel, 192)).unwrap();
        }
        assert_eq!(ui.portrait_texture().revision(), n);
        ui.fill(Rect::new(80.0, 80.0, 400.0, 200.0), Color(0, 0, 0, 255));
        ui.picture(
            Rect::new(100.0, 100.0, 64.0, 32.0),
            0,
            tint,
            1.0,
            (0.5, 0.5),
        );
        ui.portrait(Rect::new(200.0, 100.0, 60.0, 80.0), tint, 1.0, (0.5, 0.5));
        let mark = ui.mark();
        ui.portrait(Rect::new(300.0, 100.0, 60.0, 80.0), tint, 1.0, (0.5, 0.5));
        ui.carry(mark, (0.0, 40.0), 0.5);
        ui.end_frame();
        let img = shoot(&mut r, &mut ui);
        save(&format!("portrait_{which}.png"), &img);
        let (picture, portrait) = (px(&img, 130.0, 116.0), px(&img, 230.0, 140.0));
        assert!(off(picture, [40, 160, 40]) <= 3, "{picture:?}");
        assert!(off(portrait, want) <= 3, "{portrait:?} for {want:?}");
        assert_eq!(px(&img, 330.0, 120.0)[..3], [0, 0, 0], "it moved away");
        let half = px(&img, 330.0, 200.0);
        assert!(half[0] > want[0] / 3 && half[0] < want[0], "{half:?}");
    }
}

/// WP11.17m-1: a picture drawn at three quarters of its size keeps its finest lines: the sampler reads half
/// a mip level sharper. Without that the second level, in which these lines are gone, greys them.
#[test]
fn a_smaller_picture_keeps_its_fine_lines() {
    let mut r = renderer();
    let mut ui = Ui::new(UiConfig::default());
    let (w, h) = (64usize, 32usize);
    let lines: Vec<u8> = (0..w * h)
        .flat_map(|i| {
            if i % 2 == 0 {
                [255, 255, 255, 0]
            } else {
                [0, 0, 0, 0]
            }
        })
        .collect();
    ui.set_pictures((64, 32), vec![lines]).unwrap();
    ui.begin_frame(UiInput::default(), (W, H), 1.0);
    let at = Rect::new(100.0, 100.0, 48.0, 24.0);
    ui.picture(at, 0, Color(255, 255, 255, 255), 1.0, (0.5, 0.5));
    ui.end_frame();
    let img = shoot(&mut r, &mut ui);
    let row: Vec<_> = (4..44)
        .map(|x| lum(px(&img, 100.0 + x as f32, 112.0)))
        .collect();
    let range = row.iter().max().unwrap() - row.iter().min().unwrap();
    // 122 with the half level, 68 without.
    assert!(range > 95, "{range} {row:?}");
}

/// WP11.17m-2: a box without a rim is drawn as it was before the frames: a set of looks drawn by
/// `Ui::framed` with a side set is the picture of `Ui::painted` pixel for pixel, and the parts of the frame
/// term that a look without one could leak (the rivets, the wear, the rust) change nothing. A look with a
/// frame differs, so the comparison can fail.
#[test]
fn a_box_without_a_rim_is_unchanged_pixel_for_pixel() {
    let mut r = renderer();
    let plain = BoxLook {
        radius_px: 3,
        cut_px: 12,
        paint: [
            (0, Color(92, 93, 83, 255)),
            (480, Color(67, 68, 60, 255)),
            (520, Color(51, 52, 46, 255)),
            (1000, Color(43, 44, 39, 255)),
        ],
        line_px: 1,
        line: Color(9, 10, 8, 255),
        lip_px: 1,
        lip: Color(255, 246, 220, 87),
        shadow_blur_px: 8,
        shadow_down_px: 3,
        shadow: Color(0, 0, 0, 125),
        ..BoxLook::default()
    };
    // Every number of a frame but its width: it must stay off.
    let dormant = BoxLook {
        frame: sf_ui::Frame {
            gusset_px: 23,
            strap_px: 13,
            rivet_tenths: 27,
            rivet_light_pct: 160,
            side: true,
            grime_pct: 34,
            rust_pct: 85,
            rust_from: -300,
            shade_tenths: 34,
            shade_pct: 60,
            primer_from: 1100,
            bare_from: (1350, 1600),
            ..sf_ui::Frame::default()
        },
        ..plain
    };
    let mut steel = dormant;
    steel.frame.width_px = 8;
    let fitting = sf_ui::Fitting {
        straps: (300, 700),
        side_strap: 500,
        seam: 500,
    };
    let mut shot = |look: Option<&BoxLook>| {
        let mut ui = Ui::new(UiConfig::default());
        ui.set_side(Color(112, 40, 32, 255));
        ui.begin_frame(input(None, false), (W, H), 1.0);
        for (i, cut) in [Cut::None, Cut::Diagonal, Cut::TopRight]
            .into_iter()
            .enumerate()
        {
            let rect = Rect::new(20.0 + 200.0 * i as f32, 60.0, 180.0, 200.0);
            match look {
                Some(look) => ui.framed(rect, look, cut, &fitting, 1.0),
                None => ui.painted(rect, &plain, cut),
            }
        }
        ui.end_frame();
        shoot(&mut r, &mut ui)
    };
    let before = shot(None);
    save("boxes_without_a_rim.png", &before);
    println!(
        "the boxes without a rim: {:016x}",
        sf_data::pictures::file_hash(&before.pixels)
    );
    // The outermost column is the line itself and the next one the paint under the lip's height: the frame
    // term takes no pixel of either.
    for (x, want) in [
        (20.5, [9, 10, 8]),
        (21.5, [67, 68, 60]),
        (110.0, [67, 68, 60]),
    ] {
        // Just above the middle of the box, where the paint is its second stop.
        let p = px(&before, x, 60.0 + 0.48 * 200.0);
        let near = (0..3).all(|k| (i32::from(p[k]) - want[k]).abs() <= 2);
        assert!(near, "{x}: {p:?} for {want:?}");
    }
    assert!(before == shot(Some(&plain)), "a look without a frame");
    assert!(before == shot(Some(&dormant)), "a frame of no width");
    assert!(before != shot(Some(&steel)), "the frame shows");
}
