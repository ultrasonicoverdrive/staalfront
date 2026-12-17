use super::*;

fn look() -> FoliageLook {
    FoliageLook::embedded()
}

fn xz(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

#[test]
fn the_frame_is_the_looks_numbers() {
    let f = WindFrame::new(&look(), 0.0, 0.0);
    // 25 degrees: cos, sin; the amplitude is the strength at zoom 0; wavelength 18 m.
    assert!((f.wind[0] - 25f32.to_radians().cos()).abs() < 1e-6);
    assert!((f.wind[1] - 25f32.to_radians().sin()).abs() < 1e-6);
    assert_eq!(f.wind[2], 0.14);
    assert_eq!(f.wind[3], 0.0);
    assert!((f.wind2[0] - std::f32::consts::TAU / 18.0).abs() < 1e-6);
    assert_eq!((f.wind2[2], f.wind2[3], f.wind3[0]), (0.5, 0.3, 0.25));
}

#[test]
fn the_phases_run_with_the_time_and_wrap_to_one_turn() {
    let l = look();
    // A quarter of a sway period (0.35 Hz) is a quarter turn.
    let q = WindFrame::new(&l, 0.25 / f64::from(l.wind.sway_hz), 0.0);
    assert!(
        (q.wind[3] - std::f32::consts::FRAC_PI_2).abs() < 1e-4,
        "{}",
        q.wind[3]
    );
    // A day later (a whole number of periods of 1/0.35 s is not a day, so compare with the wrap).
    let late = WindFrame::new(&l, 100_000.0, 0.0);
    assert!((0.0..std::f32::consts::TAU).contains(&late.wind[3]));
    assert!((0.0..std::f32::consts::TAU).contains(&late.wind2[1]));
}

#[test]
fn zoomed_out_the_wind_is_weaker_and_off_is_calm() {
    let l = look();
    let near = WindFrame::new(&l, 1.0, 0.0).wind[2];
    let mid = WindFrame::new(&l, 1.0, 0.6).wind[2];
    let far = WindFrame::new(&l, 1.0, 1.0).wind[2];
    assert_eq!(near, 0.14);
    assert!(mid < near && mid > far, "{near} {mid} {far}");
    assert!((far - 0.014).abs() < 1e-6, "{far}");
    let mut off = l;
    off.wind.enabled = false;
    assert_eq!(WindFrame::new(&off, 1.0, 0.0), WindFrame::CALM);
    let mut gone = l;
    gone.zoom.far_share = 0.0;
    assert_eq!(WindFrame::new(&gone, 1.0, 1.0), WindFrame::CALM);
}

#[test]
fn a_rigid_vertex_does_not_move_and_a_tip_moves_downwind_within_the_strength() {
    let l = look();
    let dir = Vec2::new(25f32.to_radians().cos(), 25f32.to_radians().sin());
    let mut most = 0.0f32;
    for i in 0..400 {
        let f = WindFrame::new(&l, i as f64 * 0.05, 0.0);
        for p in [
            Vec3::ZERO,
            Vec3::new(7.0, 3.0, -4.0),
            Vec3::new(-30.0, 0.0, 21.0),
        ] {
            assert_eq!(sway_offset(&f, p, 0.0), Vec3::ZERO);
            let o = sway_offset(&f, p, 1.0);
            // Downwind, never upwind (the lean is 0..1); the flutter is across and bounded.
            assert!(xz(o).dot(dir) >= -1e-6);
            assert!(o.y <= 1e-6, "a tip sinks, it never rises");
            most = most.max(xz(o).length());
            // Half the weight, half the move.
            let h = sway_offset(&f, p, 0.5);
            assert!((h - o * 0.5).abs().max_element() < 1e-6);
        }
    }
    // The strongest push is near the strength (the lean reaches 1 somewhere), and never beyond
    // strength x sqrt(1 + flutter^2).
    assert!(most > 0.14 * 0.9, "{most}");
    assert!(most <= 0.14 * (1.0f32 + 0.3 * 0.3).sqrt() + 1e-5, "{most}");
}

#[test]
fn the_sway_travels_downwind() {
    // No gusts: only the travelling wave is left. A quarter period in, the origin leans fully
    // (phase pi/2); a quarter period later the same full lean has reached the point a quarter
    // wavelength downwind, and the point a quarter wavelength upwind has none.
    let mut l = look();
    l.wind.gust_share = 0.0;
    let quarter = 0.25 / f64::from(l.wind.sway_hz);
    let f0 = WindFrame::new(&l, quarter, 0.0);
    let f1 = WindFrame::new(&l, 2.0 * quarter, 0.0);
    let dir = Vec3::new(f0.wind[0], 0.0, f0.wind[1]);
    let a = sway_offset(&f0, Vec3::ZERO, 1.0);
    let down = sway_offset(&f1, dir * (18.0 / 4.0), 1.0);
    let up = sway_offset(&f1, -dir * (18.0 / 4.0), 1.0);
    assert!((a.dot(dir) - 0.14).abs() < 1e-4, "full lean: {a:?}");
    assert!((down.dot(dir) - 0.14).abs() < 1e-4, "downwind: {down:?}");
    assert!(up.dot(dir).abs() < 1e-4, "upwind: {up:?}");
}
