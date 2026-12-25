use super::*;
use crate::hud_layout::{FrameMode, layout, shipped_look};
use crate::hud_mounts::PlateSizes;
use sf_sim::{Tick, Verdict};
use sf_ui::UiConfig;

const ME: PlayerId = PlayerId(0);
const SIZES: [(u32, u32); 7] = [
    (1280, 720),
    (1366, 768),
    (1536, 864),
    (1920, 1080),
    (2560, 1440),
    (3440, 1440),
    (800, 600),
];
const A: &str = "Establish a base: build a power plant and a barracks.";
const B: &str = "Secure the road junction and hold it against the eastern patrols.";

fn model(rows: &[(&str, State)]) -> Objectives {
    Objectives {
        rows: rows.iter().map(|(t, s)| ((*t).to_owned(), *s)).collect(),
        key: Some("M".to_owned()),
    }
}

fn ui(scale: f32) -> Ui {
    let mut ui = Ui::new(UiConfig {
        scale,
        ..UiConfig::default()
    });
    ui.record_texts();
    ui
}

fn hud_of(size: (u32, u32), scale: f32) -> HudLayout {
    let window = Rect::new(0.0, 0.0, size.0 as f32, size.1 as f32);
    layout(
        window,
        scale,
        shipped_look(),
        4.0,
        FrameMode::default(),
        true,
    )
}

/// One frame of the panel alone at 1920 x 1080, at the clock `ms`.
fn frame(ui: &mut Ui, model: &Objectives, folded: bool, input: UiInput, ms: Option<u64>) -> Drawn {
    let hud = hud_of((1920, 1080), 1.0);
    ui.begin_frame(input, (1920, 1080), 1.0);
    ui.set_motion(ms);
    let drawn = draw(ui, &input, model, &hud, folded, &[]);
    ui.end_frame();
    drawn
}

/// How strong a fill of the colour of `state` lies over a row or the head.
fn lit(ui: &Ui, state: State) -> u8 {
    let c = state.ink();
    let quads = ui.draw_list().vertices.chunks_exact(4);
    quads
        .filter(|q| q[0].color[..3] == [c.0, c.1, c.2] && q[0].color[3] < 200)
        .filter(|q| q[2].pos[0] - q[0].pos[0] > 100.0)
        .map(|q| q[0].color[3])
        .max()
        .unwrap_or(0)
}

fn overlap(a: Rect, b: Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// The value of the variable is the state; what is no state stays off the panel. Each mark is a shape of its own.
#[test]
fn a_variable_is_the_state_of_an_objective() {
    use State::*;
    let states = [-1, 0, 1, 2, 3, 4].map(State::of);
    assert_eq!(states, [Hidden, Hidden, Open, Done, Failed, Hidden]);
    let signs = [Open, Done, Failed].map(State::sign);
    assert_eq!(signs, [Sign::Open, Sign::Done, Sign::Cancel]);

    let list = ObjectiveList(vec![("a".into(), 2), ("b".into(), 0), ("c".into(), 9)]);
    let now = |result| {
        let rows = list.now(&[1, 7, 2], result, ME).unwrap().rows;
        rows.iter().map(|r| r.1).collect::<Vec<_>>()
    };
    let by = |verdict| {
        Some(MatchResult {
            tick: Tick(5),
            verdict,
        })
    };
    assert_eq!(now(None), [Done, Open, Hidden], "by place, not in order");
    let won = now(by(Verdict::Won(ME)));
    assert_eq!(won, [Done, Open, Hidden], "a win changes no state");
    // Lost, whichever way: what was open has failed, what was done stays done.
    let lost = now(by(Verdict::Won(PlayerId(1))));
    assert_eq!(lost, [Done, Failed, Hidden]);
    assert_eq!(ObjectiveList::default().now(&[1], None, ME), None);
}

/// Nothing is drawn, and nothing takes the pointer, while no objective is shown.
#[test]
fn without_a_shown_objective_there_is_no_panel() {
    let mut ui = ui(1.0);
    let hidden = model(&[(A, State::Hidden)]);
    let drawn = frame(&mut ui, &hidden, false, UiInput::default(), Some(0));
    assert_eq!(
        (drawn, ui.draw_list().vertices.len()),
        (Drawn::default(), 0)
    );
}

/// The panel at every window and every UI scale on offer: inside the frame, clear of every other block, of the plate
/// in the middle, of the mission text and of the notices, its texts at least 12 pixels and inside it.
#[test]
fn the_panel_stands_clear_of_everything_at_every_size() {
    let rows = model(&[(A, State::Done), (B, State::Open)]);
    let mut full = 0;
    for size in SIZES {
        for &scale in &crate::menu_look::MenuLook::embedded().ui_scales {
            let mut ui = ui(scale);
            let hud = hud_of(size, scale);
            let input = UiInput::default();
            ui.begin_frame(input, size, 1.0);
            ui.set_frame_scale(hud.scale);
            // A full board of messages and the widest usual notice stand there too.
            let sizes = PlateSizes::of(&hud.metrics.mission, hud.scale);
            let wide = hud.mission;
            let board = Rect::new(wide.x, wide.y, wide.w, 4.0 * sizes.height(2));
            let above = [hud.centre, board, hud.notice];
            let drawn = draw(&mut ui, &input, &rows, &hud, false, &above);
            ui.end_frame();
            let what = format!("{size:?} x{scale}: {drawn:?} in {hud:?}");
            let at = drawn.at.expect("a panel");
            assert!(at.x >= hud.frame.x && at.y >= hud.frame.y, "{what}");
            assert!(at.right() <= hud.frame.right(), "{what}");
            let map = hud.minimap.unwrap();
            let slot = hud.selection_slot.into_iter();
            let blocks = [hud.deck, hud.credits, map.block, map.groups];
            for block in blocks.into_iter().chain(slot) {
                // Where there is no room at all for a list the head alone stays.
                assert!(!overlap(at, block) || at.h == drawn.head.h, "{what}");
            }
            for r in above {
                assert!(!overlap(at, r), "{what}: over {r:?}");
            }
            assert!(ui.texts().count() >= 3, "{what}");
            for t in ui.texts() {
                assert!(t.1.x >= at.x && t.1.right() <= at.right(), "{what}: {t:?}");
                assert!(
                    t.1.y >= at.y - 1.0 && t.1.bottom() <= at.bottom() + 1.0,
                    "{what}: {t:?}"
                );
            }
            let pen = Pen::of(&hud);
            assert!(pen.text >= 12.0 && pen.small >= 12.0, "{what}");
            full += u32::from(ui.texts().any(|t| t.0.starts_with("Secure the road")));
        }
    }
    assert!(
        full >= 25,
        "the open objective is read in nearly all: {full}"
    );
}

/// The place at the two sizes of the plan, by literal, and the parts of the head and of the rows.
#[test]
fn the_panel_at_1080p_and_720p() {
    let rows = model(&[(A, State::Done), (B, State::Open)]);
    for (size, at) in [
        ((1920, 1080), (1568.0, 12.0, 340.0)),
        ((1280, 720), (1002.0, 8.0, 270.0)),
    ] {
        let mut ui = ui(1.0);
        let hud = hud_of(size, 1.0);
        ui.begin_frame(UiInput::default(), size, 1.0);
        let drawn = draw(&mut ui, &UiInput::default(), &rows, &hud, false, &[]);
        ui.end_frame();
        let r = drawn.at.unwrap();
        assert_eq!((r.x, r.y, r.w), at);
        assert!(r.h < size.1 as f32 * 0.17, "small: {r:?}");
        let texts: Vec<String> = ui.texts().map(|t| t.0.to_string()).collect();
        assert_eq!(texts[..3], ["OBJECTIVES", "M", "1/2"]);
        assert_eq!(texts[3..].join(" "), format!("{A} {B}"));
    }
}

/// One that appears, is done or has failed is lit in the colour of its state and dies down; what was there in the
/// first frame is not, and without a clock ("reduce motion") nothing is.
#[test]
fn news_is_lit_for_a_while() {
    let look = look();
    let first = model(&[(A, State::Open), (B, State::Hidden)]);
    let then = model(&[(A, State::Done), (B, State::Open)]);
    let mut ui = ui(1.0);
    let none = UiInput::default();
    frame(&mut ui, &first, false, none, Some(100));
    frame(&mut ui, &first, false, none, Some(200));
    assert_eq!(lit(&ui, State::Open), 0, "there from the start");
    frame(&mut ui, &then, false, none, Some(1000));
    frame(
        &mut ui,
        &then,
        false,
        none,
        Some(1000 + u64::from(look.fold_ms)),
    );
    let strong = look.emphasis_alpha;
    assert_eq!([lit(&ui, State::Done), lit(&ui, State::Open)], [strong; 2]);
    let late = 1000 + u64::from(look.emphasis_ms) * 3 / 4;
    frame(&mut ui, &then, false, none, Some(late));
    assert_eq!(lit(&ui, State::Done), strong / 2);
    frame(
        &mut ui,
        &then,
        false,
        none,
        Some(1000 + u64::from(look.emphasis_ms)),
    );
    assert_eq!([lit(&ui, State::Done), lit(&ui, State::Open)], [0; 2]);
    // Folded, the head says it.
    let failed = model(&[(A, State::Done), (B, State::Failed)]);
    frame(&mut ui, &failed, true, none, Some(9000));
    assert_eq!(lit(&ui, State::Failed), strong);
    let mut still = self::ui(1.0);
    frame(&mut still, &first, false, none, None);
    frame(&mut still, &then, false, none, None);
    assert_eq!(lit(&still, State::Done), 0);
}

/// The list grows and folds over `fold_ms`, its rows with it; what takes the pointer is where it comes to rest.
#[test]
fn the_list_folds_in_its_time() {
    let look = look();
    let rows = model(&[(A, State::Done), (B, State::Open)]);
    let none = UiInput::default();
    let mut ui = ui(1.0);
    let plate = |ui: &Ui| ui.boxes_of(&material().text_plate)[0];
    let open = frame(&mut ui, &rows, false, none, Some(0)).at.unwrap();
    assert_eq!(plate(&ui).h, open.h);
    let folded = frame(&mut ui, &rows, true, none, Some(1000));
    let rest = folded.at.unwrap();
    assert_eq!((rest, rest.right()), (folded.head, open.right()));
    assert!(rest.w < open.w && rest.h == f32::from(look.full.head_px));
    assert_eq!(plate(&ui).h, open.h, "it starts from where it was");
    frame(
        &mut ui,
        &rows,
        true,
        none,
        Some(1000 + u64::from(look.fold_ms) / 3),
    );
    let half = plate(&ui);
    assert!(rest.h < half.h && half.h < open.h, "{half:?}");
    assert_eq!(half.w, open.w, "it narrows after the list has gone");
    assert!(ui.texts().count() > 3, "the rows go with it");
    let gone = 1000 + u64::from(look.fold_ms);
    frame(&mut ui, &rows, true, none, Some(gone));
    assert_eq!((plate(&ui).h, ui.texts().count()), (rest.h, 3));
    frame(
        &mut ui,
        &rows,
        true,
        none,
        Some(gone + u64::from(look.fold_ms)),
    );
    assert_eq!(plate(&ui).w, rest.w);
    // Open again: wide at once, and the list grows.
    frame(&mut ui, &rows, false, none, Some(5000));
    assert_eq!((plate(&ui).w, plate(&ui).h), (open.w, rest.h));
    frame(
        &mut ui,
        &rows,
        false,
        none,
        Some(5000 + u64::from(look.fold_ms)),
    );
    assert_eq!(plate(&ui), open);
}

/// A click that goes down and up on the head folds; one that is let go beside it, or on a row, does not.
#[test]
fn a_click_on_the_head_folds() {
    let rows = model(&[(A, State::Open)]);
    let at = frame(&mut ui(1.0), &rows, false, UiInput::default(), None);
    let (head, whole) = (at.head.center(), at.at.unwrap());
    let row = (whole.center().0, whole.bottom() - 12.0);
    for (down, up, folds) in [(head, head, true), (head, row, false), (row, row, false)] {
        let mut ui = ui(1.0);
        let mut press = UiInput {
            cursor: Some(down),
            ..UiInput::default()
        };
        (press.down[0], press.pressed[0]) = (true, true);
        assert!(!frame(&mut ui, &rows, false, press, None).clicked);
        assert!(ui.pointer_over_ui(), "the field under it gets nothing");
        let mut release = UiInput {
            cursor: Some(up),
            ..UiInput::default()
        };
        release.released[0] = true;
        assert_eq!(frame(&mut ui, &rows, false, release, None).clicked, folds);
    }
}

/// Short of room the done ones lose their lines first, then the open ones, then the done ones go; the head stays.
#[test]
fn a_list_that_is_short_of_room_keeps_what_is_open() {
    let mut ui = ui(1.0);
    ui.begin_frame(UiInput::default(), (1920, 1080), 1.0);
    let hud = hud_of((1920, 1080), 1.0);
    let pen = Pen::of(&hud);
    let rows = model(&[(A, State::Done), (B, State::Open)]);
    let of = |room: f32| -> Vec<(usize, usize)> {
        let rows = fit(&ui, &rows, &pen, 290.0, room);
        rows.iter().map(|r| (r.index, r.lines.len())).collect()
    };
    let (gap, step) = (pen.px(pen.s.row_px), pen.step());
    assert_eq!(of(3.0 * gap + 4.0 * step), [(0, 2), (1, 2)]);
    assert_eq!(of(3.0 * gap + 4.0 * step - 1.0), [(0, 1), (1, 2)]);
    assert_eq!(of(3.0 * gap + 3.0 * step - 1.0), [(0, 1), (1, 1)]);
    assert_eq!(of(3.0 * gap + 2.0 * step - 1.0), [(1, 1)]);
    assert_eq!(of(2.0 * gap + step - 1.0), []);
    assert_eq!(of(-50.0), []);
}
