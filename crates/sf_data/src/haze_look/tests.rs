use super::*;

#[test]
fn the_shipped_look_is_pinned() {
    let look = HazeLook::embedded();
    assert!(look.enabled);
    assert_eq!(
        look.near,
        Layer {
            start: 1.5,
            reach: 3.0,
            max: 0.04
        }
    );
    assert_eq!(
        look.far,
        Layer {
            start: 2.15,
            reach: 4.0,
            max: 0.5
        }
    );
    assert_eq!(
        look.height,
        Height {
            falloff_m: 60.0,
            share: 0.6
        }
    );
    assert_eq!(
        look.sun_glow,
        SunGlow {
            amount: 0.5,
            power: 4.0
        }
    );
    assert_eq!(look.sky_amount, 0.0);
}

#[test]
fn a_broken_look_is_refused_with_the_name_of_the_number() {
    let good = EMBEDDED_HAZE_LOOK;
    let bad = |from: &str, to: &str| {
        assert!(good.contains(from), "{from}");
        HazeLook::parse(&good.replacen(from, to, 1)).unwrap_err()
    };
    assert!(bad("start: 1.5", "start: 0.2").contains("near.start"));
    assert!(bad("start: 1.5", "start: 5.0").contains("near.start"));
    assert!(bad("start: 2.15", "start: 4.5").contains("far.start"));
    assert!(bad("reach: 3.0", "reach: 0.5").contains("near.reach"));
    assert!(bad("reach: 4.0", "reach: 17.0").contains("far.reach"));
    assert!(bad("max: 0.04", "max: 0.9").contains("near.max"));
    assert!(bad("max: 0.5", "max: -0.1").contains("far.max"));
    assert!(bad("falloff_m: 60.0", "falloff_m: 0.5").contains("height.falloff_m"));
    assert!(bad("falloff_m: 60.0", "falloff_m: 900.0").contains("height.falloff_m"));
    assert!(bad("share: 0.6", "share: 1.5").contains("height.share"));
    assert!(bad("amount: 0.5", "amount: 2.0").contains("sun_glow.amount"));
    assert!(bad("power: 4.0", "power: 0.5").contains("sun_glow.power"));
    assert!(bad("power: 4.0", "power: 40.0").contains("sun_glow.power"));
    assert!(bad("sky_amount: 0.0", "sky_amount: 1.5").contains("sky_amount"));
    // A field that is not there is not a typo that passes.
    assert!(
        HazeLook::parse(&good.replacen("enabled: true,", "enabled: true, extra: 1,", 1)).is_err()
    );
}

#[test]
fn every_number_is_inside_its_range_at_both_ends() {
    let good = EMBEDDED_HAZE_LOOK;
    for (from, to) in [
        ("start: 1.5", "start: 0.5"),
        ("start: 1.5", "start: 4.0"),
        ("reach: 3.0", "reach: 1.0"),
        ("reach: 3.0", "reach: 16.0"),
        ("max: 0.04", "max: 0.0"),
        ("max: 0.5", "max: 0.8"),
        ("falloff_m: 60.0", "falloff_m: 1.0"),
        ("falloff_m: 60.0", "falloff_m: 500.0"),
        ("share: 0.6", "share: 0.0"),
        ("share: 0.6", "share: 1.0"),
        ("amount: 0.5", "amount: 0.0"),
        ("amount: 0.5", "amount: 1.0"),
        ("power: 4.0", "power: 1.0"),
        ("power: 4.0", "power: 32.0"),
        ("sky_amount: 0.0", "sky_amount: 1.0"),
    ] {
        assert!(good.contains(from), "{from}");
        HazeLook::parse(&good.replacen(from, to, 1)).unwrap_or_else(|e| panic!("{to}: {e}"));
    }
}
