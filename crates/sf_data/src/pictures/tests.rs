use super::*;

fn assets() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

#[test]
fn the_shipped_recipe_is_pinned() {
    let r = Recipe::embedded();
    assert_eq!(r.version, 1);
    assert_eq!(r.light, "day");
    assert_eq!(r.sun_direction_pct, (-30, -80, 60));
    assert_eq!(r.exposure_pct, 180);
    assert_eq!(r.infantry_top_pct, 58);
    assert_eq!((r.yaw_deg, r.pitch_deg, r.supersample), (-40, 32, 4));
    assert_eq!(r.sizes, vec![(60, 44), (120, 88), (192, 144)]);
    assert_eq!(r.tile_size(), (60, 44));
    assert_eq!(r.largest(), (192, 144));
    assert_eq!(r.fill_pct, 86);
    assert_eq!(r.team_neutral, (128, 128, 120));
    assert_eq!(r.mask_threshold, 6);
    assert_eq!(r.saturation_pct, 88);
    assert_eq!(
        r.rim,
        Rim {
            color: (14, 14, 12),
            alpha_pct: 80
        }
    );
    assert_eq!(
        r.shadow,
        GroundShadow {
            color: (0, 0, 0),
            alpha_pct: 40,
            width_pct: 90,
            height_pct: 10
        }
    );
}

#[test]
fn a_broken_recipe_is_refused() {
    let good = EMBEDDED_RECIPE;
    for (from, to, word) in [
        ("pitch_deg: 32", "pitch_deg: 0", "pitch_deg"),
        ("pitch_deg: 32", "pitch_deg: 90", "pitch_deg"),
        ("yaw_deg: -40", "yaw_deg: 200", "yaw_deg"),
        ("supersample: 4", "supersample: 0", "supersample"),
        ("(60, 44), (120, 88)", "(60, 44), (60, 44)", "twice"),
        ("(60, 44), ", "(4, 44), ", "size"),
        ("fill_pct: 86", "fill_pct: 101", "fill_pct"),
        (
            "saturation_pct: 88",
            "saturation_pct: 101",
            "saturation_pct",
        ),
        ("light: \"day\"", "light: \"\"", "light"),
        ("height_pct: 10", "height_pct: 0", "shadow"),
        ("(-30, -80, 60)", "(-30, -5, 60)", "sun_direction_pct"),
        ("exposure_pct: 180", "exposure_pct: 20", "exposure_pct"),
        (
            "infantry_top_pct: 58",
            "infantry_top_pct: 10",
            "infantry_top_pct",
        ),
    ] {
        let bad = good.replacen(from, to, 1);
        assert_ne!(bad, good, "{from} is in the shipped recipe");
        let e = Recipe::parse(&bad).unwrap_err();
        assert!(e.contains(word), "{from} -> {to}: {e}");
    }
}

fn entry(role: &str, file: &str, inputs: &str) -> String {
    format!(
        "(role: \"{role}\", faction: Meridian, model: \"m.glb\", file: \"{file}\", inputs: \"{inputs}\")"
    )
}

#[test]
fn a_broken_manifest_is_refused() {
    let wrap = |entries: &[String]| format!("(pictures: [{}])", entries.join(", "));
    let h = "0123456789abcdef";
    assert!(Manifest::parse(&wrap(&[entry("a", "a_meridian", h)])).is_ok());
    let twice = wrap(&[entry("a", "a_one", h), entry("a", "a_two", h)]);
    assert!(Manifest::parse(&twice).unwrap_err().contains("twice"));
    let same_file = wrap(&[entry("a", "x", h), entry("b", "x", h)]);
    assert!(
        Manifest::parse(&same_file)
            .unwrap_err()
            .contains("used twice")
    );
    let bad_hash = wrap(&[entry("a", "a", "0123")]);
    assert!(Manifest::parse(&bad_hash).unwrap_err().contains("hex"));
    let upper = wrap(&[entry("a", "a", "0123456789ABCDEF")]);
    assert!(Manifest::parse(&upper).unwrap_err().contains("hex"));
    let path = wrap(&[entry("a", "../a", h)]);
    assert!(Manifest::parse(&path).unwrap_err().contains("stem"));
}

/// The hash: pinned on a fixed input (a change of the function makes every picture stale, so it is
/// not changed by accident), and every part of the input moves it.
#[test]
fn the_input_hash_is_pinned_and_sees_every_input() {
    let img = vec![("t.png".to_owned(), vec![1u8, 2, 3])];
    let base = input_hash("recipe", "light", "set/m.glb", b"glb", &img);
    assert_eq!(hash_text(base), "00d380d2b9ecdd0f", "{base:016x}");
    assert_eq!(
        input_hash("recipe", "light", "set/m.glb", b"glb", &img),
        base
    );
    // The recipe's line ends do not count (a Windows checkout).
    assert_eq!(
        input_hash("a\nb", "light", "m", b"g", &[]),
        input_hash("a\r\nb", "light", "m", b"g", &[])
    );
    let moved = [
        input_hash("recipe2", "light", "set/m.glb", b"glb", &img),
        input_hash("recipe", "light2", "set/m.glb", b"glb", &img),
        input_hash("recipe", "light", "set/n.glb", b"glb", &img),
        input_hash("recipe", "light", "set/m.glb", b"glb2", &img),
        input_hash("recipe", "light", "set/m.glb", b"glb", &[]),
        input_hash(
            "recipe",
            "light",
            "set/m.glb",
            b"glb",
            &[("t.png".to_owned(), vec![1, 2, 4])],
        ),
        input_hash(
            "recipe",
            "light",
            "set/m.glb",
            b"glb",
            &[("u.png".to_owned(), vec![1, 2, 3])],
        ),
        // Parts do not run together: moving a byte from one part to the next changes the hash.
        input_hash("recip", "elight", "set/m.glb", b"glb", &img),
    ];
    for (i, h) in moved.iter().enumerate() {
        assert_ne!(*h, base, "change {i} left the hash alone");
    }
}

#[test]
fn the_image_uris_of_a_model_are_read_from_its_json() {
    let a = assets();
    let v6 = std::fs::read(a.join("set_v6/meridian_power_plant.glb")).unwrap();
    assert_eq!(
        glb_image_uris(&v6),
        vec!["meridian_power_plant_basecolor.png".to_owned()]
    );
    // A model whose images are inside it names none.
    let v5 = std::fs::read(a.join("set_v5/veyran_power_plant.glb")).unwrap();
    assert!(glb_image_uris(&v5).is_empty());
    assert!(glb_image_uris(b"not a glb").is_empty());
}

/// Every priced role, for each of its factions, whose model for that faction is a glTF file: 47 in
/// the shipped definitions. A role drawn as a placeholder shape is not asked for (none today).
#[test]
fn the_definitions_ask_for_a_picture_of_every_priced_role_with_a_model() {
    let defs = UnitDefs::embedded();
    let wanted = wanted(&defs);
    assert_eq!(wanted.len(), 47);
    let pp = wanted
        .iter()
        .find(|w| w.role == "power_plant" && w.faction == Faction::Veyran)
        .unwrap();
    assert_eq!(pp.model, "set_v5/veyran_power_plant.glb");
    assert_eq!(pp.file, "power_plant_veyran");
    // Every priced role of each faction is there, or draws as a shape.
    for d in defs.units() {
        if d.cost.is_none() {
            continue;
        }
        for &f in &d.factions {
            let has = wanted.iter().any(|w| w.role == d.id && w.faction == f);
            let glb = matches!(d.model_for(Some(f)), Model::Glb(_));
            assert_eq!(has, glb && f != Faction::Neutral, "{} {f:?}", d.id);
        }
    }
    assert!(wanted.iter().all(|w| w.faction != Faction::Neutral));
}

fn lights() -> LightLook {
    LightLook::embedded()
}

/// The committed pictures are all there and fresh: the generator was run after the last change of a
/// model, an image, the recipe or the light.
#[test]
fn the_committed_pictures_are_fresh() {
    let problems = stale_pictures(
        &assets(),
        &UnitDefs::embedded(),
        &Manifest::embedded(),
        EMBEDDED_RECIPE,
        &lights(),
    );
    assert!(problems.is_empty(), "{problems:#?}");
}

/// A stale picture is found: a changed recipe makes every picture stale, a changed hash in the
/// manifest one, a missing entry one.
#[test]
fn a_stale_or_missing_picture_is_found() {
    let defs = UnitDefs::embedded();
    let manifest = Manifest::embedded();
    let n = manifest.pictures.len();
    let recipe = EMBEDDED_RECIPE.replacen("pitch_deg: 32", "pitch_deg: 33", 1);
    let p = stale_pictures(&assets(), &defs, &manifest, &recipe, &lights());
    assert_eq!(p.len(), n, "{p:#?}");
    assert!(p.iter().all(|l| l.contains("stale")));

    let mut one = manifest.clone();
    one.pictures[3].inputs = "0000000000000000".into();
    let p = stale_pictures(&assets(), &defs, &one, EMBEDDED_RECIPE, &lights());
    assert_eq!(p.len(), 1, "{p:#?}");
    assert!(p[0].contains("stale") && p[0].contains(&one.pictures[3].role));

    let mut gone = manifest.clone();
    let lost = gone.pictures.remove(0);
    let p = stale_pictures(&assets(), &defs, &gone, EMBEDDED_RECIPE, &lights());
    assert_eq!(p.len(), 1, "{p:#?}");
    assert!(p[0].contains("no picture") && p[0].contains(&lost.role));

    let mut wrong = manifest.clone();
    wrong.pictures[0].file = "something_else".into();
    let p = stale_pictures(&assets(), &defs, &wrong, EMBEDDED_RECIPE, &lights());
    assert!(
        p.iter().any(|l| l.contains("the definitions want")),
        "{p:#?}"
    );
}
