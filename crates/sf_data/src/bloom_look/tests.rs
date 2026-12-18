use super::*;

#[test]
fn the_shipped_look_is_pinned() {
    let look = BloomLook::embedded();
    assert!(look.enabled);
    assert_eq!(look.levels, 4);
    assert_eq!(look.scatter, 0.6);
    assert_eq!(look.karis_knee, 4.0);
    assert_eq!(look.min_px, 3.0);
    assert_eq!(
        look.shares,
        Shares {
            particles: 1.0,
            tracers: 0.5,
            flames: 1.0,
            lamps: 1.0,
            cones: 0.5
        }
    );
}

#[test]
fn a_broken_look_is_refused_with_the_name_of_the_number() {
    let good = EMBEDDED_BLOOM_LOOK;
    let bad = |from: &str, to: &str| {
        assert!(good.contains(from), "{from}");
        BloomLook::parse(&good.replacen(from, to, 1)).unwrap_err()
    };
    assert!(bad("levels: 4", "levels: 1").contains("levels"));
    assert!(bad("levels: 4", "levels: 7").contains("levels"));
    assert!(bad("scatter: 0.6", "scatter: 1.5").contains("scatter"));
    assert!(bad("scatter: 0.6", "scatter: -0.1").contains("scatter"));
    assert!(bad("karis_knee: 4.0", "karis_knee: 0.1").contains("karis_knee"));
    assert!(bad("karis_knee: 4.0", "karis_knee: 100.0").contains("karis_knee"));
    assert!(bad("min_px: 3.0", "min_px: 0.2").contains("min_px"));
    assert!(bad("min_px: 3.0", "min_px: 5.0").contains("min_px"));
    for name in ["particles", "tracers", "flames", "lamps", "cones"] {
        let from = format!("{name}: ");
        let at = good.find(&from).unwrap() + from.len();
        let end = at + good[at..].find(',').unwrap();
        let broken = format!("{}2.0{}", &good[..at], &good[end..]);
        let e = BloomLook::parse(&broken).unwrap_err();
        assert!(e.contains(&format!("shares.{name}")), "{e}");
    }
}

#[test]
fn every_number_is_inside_its_range_at_both_ends() {
    let good = EMBEDDED_BLOOM_LOOK;
    let ok = |from: &str, to: &str| {
        BloomLook::parse(&good.replacen(from, to, 1)).unwrap();
    };
    ok("levels: 4", "levels: 2");
    ok("levels: 4", "levels: 6");
    ok("scatter: 0.6", "scatter: 0.0");
    ok("scatter: 0.6", "scatter: 1.0");
    ok("karis_knee: 4.0", "karis_knee: 0.5");
    ok("karis_knee: 4.0", "karis_knee: 64.0");
    ok("min_px: 3.0", "min_px: 0.5");
    ok("min_px: 3.0", "min_px: 4.0");
}

#[test]
fn an_unknown_field_is_refused() {
    let text = EMBEDDED_BLOOM_LOOK.replacen("levels: 4,", "levels: 4, blur: 3,", 1);
    assert!(BloomLook::parse(&text).is_err());
}
