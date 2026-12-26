use super::*;

fn assets() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

#[test]
fn the_shipped_recipe_is_pinned() {
    let r = Recipe::embedded();
    assert_eq!(r.version, 9);
    assert_eq!(r.light, "day");
    assert_eq!(r.sun_direction_pct, (-80, -66, -14));
    assert_eq!((r.exposure_pct, r.ambient_pct), (190, 62));
    assert_eq!(r.infantry_top_pct, 50);
    assert_eq!((r.yaw_deg, r.pitch_deg, r.supersample), (-40, 22, 4));
    assert_eq!(r.sizes, vec![(240, 176)]);
    assert_eq!(r.largest(), (240, 176));
    assert_eq!(r.whole, vec!["heavy_gun_team", "demolition_team"]);
    assert_eq!((r.glyph_pct, r.glyph_up_pct), (26, 30));
    assert_eq!((r.fill_pct, r.raise_pct), (92, 5));
    assert_eq!(r.team_neutral, (128, 128, 120));
    assert_eq!(r.mask_threshold, 6);
    assert_eq!(r.saturation_pct, 76);
    assert_eq!(
        r.rim,
        Rim {
            color: (14, 14, 12),
            alpha_pct: 55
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
    assert_eq!(r.badge.disc, (20, 23, 18));
    assert_eq!(r.badge.sign, (224, 217, 194));
    assert_eq!(
        (r.back_light.direction_pct, r.back_light.color_pct),
        ((80, -40, 50), (70, 90, 120))
    );
    let air = |a: &Air| {
        let sky = [a.top, a.low, a.glow, a.far, a.near];
        (sky, [a.earth, a.foot, a.sea, a.deep], a.gain_pct)
    };
    let s = &r.scene;
    assert_eq!(
        air(s.air(Faction::Meridian)),
        (
            [
                (74, 84, 90),
                (204, 172, 124),
                (70, 48, 18),
                (118, 110, 92),
                (70, 68, 52)
            ],
            [(146, 124, 86), (76, 62, 42), (112, 122, 112), (34, 50, 52)],
            (126, 115, 97)
        )
    );
    assert_eq!(
        air(s.air(Faction::Veyran)),
        (
            [
                (62, 78, 94),
                (182, 184, 174),
                (60, 50, 32),
                (98, 108, 114),
                (52, 60, 60)
            ],
            [(124, 122, 106), (62, 62, 54), (106, 122, 126), (28, 46, 58)],
            (114, 115, 114)
        )
    );
    assert_eq!(
        (s.horizons_pct, s.suns_pct, s.glow_radius_pct),
        ([37, 43, 48], [(6, 6), (22, 6), (36, 8)], (30, 24))
    );
    assert_eq!(s.clouds, ((70, 14, 14), (24, 6, 8)));
    let hills = |h: &Hills| (h.over_pct, h.rise_pct, h.cell_px);
    assert_eq!((hills(&s.far), hills(&s.near)), ((1, 24, 86), (0, 12, 70)));
    assert_eq!((s.trees_px, s.mist_pct), ((8, 15), 45));
    assert_eq!((s.grain, s.tracks), (((26, 16), (7, 12)), 26));
    let afloat: Vec<_> = s.afloat.iter().map(|(r, d)| (r.as_str(), *d)).collect();
    assert_eq!(
        afloat,
        [
            ("gunboat", 4),
            ("light_transport", 18),
            ("amphibious_transport", 18)
        ]
    );
    assert_eq!(
        (s.draft_of("light_transport"), s.draft_of("light_tank")),
        (Some(18), None)
    );
    let k = s.hull;
    assert_eq!(
        (s.waves, k.foam_px, k.foam_pct, k.mirror_px, k.mirror_pct),
        (34, 7, 64, 34, 88)
    );
    assert_eq!(k.tuft_px, (7, 3));
    assert_eq!((s.pool_at_pct, s.pool_radius_pct), ((46, 70), (44, 28)));
    assert_eq!((s.pool_low_pct, s.pool_high_pct), (84, 145));
    assert_eq!((s.vignette_pct, s.seed), (40, 1911));
    let t = r.thrown;
    assert_eq!(
        (t.blur_px, t.flat_pct, t.lean_pct, t.alpha_pct),
        (2, 34, 60, 62)
    );
    assert_eq!((t.contact_px, t.contact_pct), (12, 80));
    let g = r.grade;
    assert_eq!(
        (g.key_pct, g.key_far_pct, g.sharpen_pct, g.grain),
        (112, 82, 60, 0)
    );
    assert_eq!(
        (r.self_shadow_pct, r.smooth_deg, r.foot_pct, r.crew_top_pct),
        (0, 0, 0, 100)
    );
    let portrait = Portrait {
        size: (225, 303),
        yaw_deg: -28,
        pitch_deg: 8,
        turned: vec![
            ("radar_meridian".into(), 100),
            ("refinery_meridian".into(), 145),
        ],
        fill_pct: 94,
        infantry_top_pct: 73,
        crew_top_pct: 84,
        foot_pct: 88,
        wider_pct: 30,
        structure_wider_pct: 35,
        crown_pct: 15,
        horizons_pct: [52, 57, 61],
        draft_pct: 120,
        front_focus_pct: 34,
        sun_direction_pct: (-45, -55, -72),
        exposure_pct: 300,
        ambient_pct: 32,
        back_light: BackLight {
            direction_pct: (85, -35, 20),
            color_pct: (110, 140, 190),
        },
        self_shadow_pct: 95,
        smooth_deg: 60,
        grain: 2,
    };
    assert_eq!(r.portrait, portrait);
    // What is turned is a picture that is made.
    let made = wanted(&UnitDefs::embedded());
    for (file, _) in &r.portrait.turned {
        assert!(made.iter().any(|w| w.file == *file), "{file}");
    }
    assert_eq!(r.portrait.turn_of("radar_meridian"), 100);
    assert_eq!(r.portrait.turn_of("radar_veyran"), 0);
}

/// The portraits have the recipe of the cards but for the size, the camera, the framing, the light and the horizon; and what
/// may be cut off is a rule over the category: no role is named but the crew that is shown whole.
#[test]
fn the_portraits_have_a_recipe_of_their_own() {
    let r = Recipe::embedded();
    let p = r.for_portrait();
    assert_eq!(r.all_sizes().collect::<Vec<_>>(), [(240, 176), (225, 303)]);
    assert_eq!(p.largest(), (225, 303));
    assert!(p.pitch_deg < r.pitch_deg && p.yaw_deg.abs() < r.yaw_deg.abs());
    assert_eq!((p.glyph_pct, p.raise_pct, p.infantry_top_pct), (0, 0, 73));
    assert_eq!(p.crop_pct("heavy_gun_team", Category::Infantry), 84);
    assert_eq!(r.crop_pct("heavy_gun_team", Category::Infantry), 100);
    assert_eq!(p.crop_pct("barracks", Category::Structure), 100);
    assert_eq!(p.scene.horizons_pct, [52, 57, 61]);
    assert_eq!(p.scene.draft_of("light_transport"), Some(21));
    let mut same = p.clone();
    same.sizes.clone_from(&r.sizes);
    (same.yaw_deg, same.pitch_deg) = (r.yaw_deg, r.pitch_deg);
    (same.fill_pct, same.raise_pct) = (r.fill_pct, r.raise_pct);
    (same.glyph_pct, same.glyph_up_pct) = (r.glyph_pct, r.glyph_up_pct);
    (same.infantry_top_pct, same.crew_top_pct) = (r.infantry_top_pct, r.crew_top_pct);
    same.foot_pct = r.foot_pct;
    same.sun_direction_pct = r.sun_direction_pct;
    (same.exposure_pct, same.ambient_pct) = (r.exposure_pct, r.ambient_pct);
    same.back_light = r.back_light;
    (same.self_shadow_pct, same.smooth_deg) = (r.self_shadow_pct, r.smooth_deg);
    same.grade.grain = r.grade.grain;
    same.scene.horizons_pct = r.scene.horizons_pct;
    same.scene.afloat.clone_from(&r.scene.afloat);
    assert_eq!(same, r, "nothing else is different");
    for d in UnitDefs::embedded().units() {
        let want = match d.category {
            Category::Infantry
                if ["heavy_gun_team", "demolition_team"].contains(&d.id.as_str()) =>
            {
                Cut::Nothing
            }
            Category::Infantry => Cut::BesideTheCrown {
                wider_pct: 30,
                crown_pct: 15,
            },
            Category::Structure => Cut::Rear { wider_pct: 35 },
            _ => Cut::Rear { wider_pct: 30 },
        };
        assert_eq!(r.portrait_cut(&d.id, d.category), want, "{}", d.id);
    }
}

/// Every role that lies on the sea has a picture, and every vessel with a picture lies on it.
#[test]
fn the_roles_on_the_sea_are_the_ones_that_float() {
    let defs = UnitDefs::embedded();
    let r = Recipe::embedded();
    for (role, _) in &r.scene.afloat {
        assert!(defs.units().iter().any(|d| d.id == *role), "{role}");
    }
    for w in wanted(&defs) {
        let vessel = w.category == Category::Vessel;
        assert!(!vessel || r.scene.draft_of(&w.role).is_some(), "{}", w.role);
    }
}

#[test]
fn a_broken_recipe_is_refused() {
    let good = EMBEDDED_RECIPE;
    for (from, to, word) in [
        ("pitch_deg: 22", "pitch_deg: 0", "pitch_deg"),
        ("pitch_deg: 22", "pitch_deg: 90", "pitch_deg"),
        ("yaw_deg: -40", "yaw_deg: 200", "yaw_deg"),
        ("supersample: 4", "supersample: 0", "supersample"),
        ("[(240, 176)]", "[(240, 176), (240, 176)]", "twice"),
        ("(240, 176)", "(4, 44)", "size"),
        ("fill_pct: 92", "fill_pct: 101", "fill_pct"),
        (
            "saturation_pct: 76",
            "saturation_pct: 101",
            "saturation_pct",
        ),
        ("light: \"day\"", "light: \"\"", "light"),
        ("height_pct: 10", "height_pct: 0", "shadow"),
        ("(-80, -66, -14)", "(-80, -5, -14)", "sun_direction_pct"),
        ("exposure_pct: 190", "exposure_pct: 20", "exposure_pct"),
        (
            "infantry_top_pct: 50",
            "infantry_top_pct: 10",
            "infantry_top_pct",
        ),
        ("glyph_pct: 26", "glyph_pct: 51", "glyph_pct"),
        (
            "whole: [\"heavy_gun_team\", ",
            "whole: [\"demolition_team\", ",
            "whole",
        ),
        ("glyph_up_pct: 30", "glyph_up_pct: 70", "glyph_up_pct"),
        ("raise_pct: 5", "raise_pct: 21", "raise_pct"),
        ("horizons_pct: (37,", "horizons_pct: (81,", "horizons_pct"),
        ("suns_pct: ((6,", "suns_pct: ((60,", "suns_pct"),
        ("tuft_px: (7,", "tuft_px: (0,", "tuft_px"),
        ("glow_radius_pct: (30,", "glow_radius_pct: (0,", "radius"),
        ("cell_px: 86", "cell_px: 0", "hills"),
        ("foam_px: 7", "foam_px: 0", "hull"),
        ("flat_pct: 34", "flat_pct: 0", "thrown"),
        ("(80, -40, 50)", "(0, 0, 0)", "back_light"),
        ("pool_low_pct: 84", "pool_low_pct: 146", "pool_low_pct"),
        ("blur_px: 2", "blur_px: 0", "thrown"),
        ("key_far_pct: 82", "key_far_pct: 113", "grade"),
        ("size: (225, 303)", "size: (303, 225)", "portrait.size"),
        ("size: (225, 303)", "size: (225, 803)", "portrait.size"),
        ("pitch_deg: 8", "pitch_deg: 0", "portrait"),
        (
            "(\"radar_meridian\", 100)",
            "(\"radar_meridian\", 190)",
            "portrait.turned",
        ),
        ("fill_pct: 94", "fill_pct: 40", "portrait"),
        ("wider_pct: 30", "wider_pct: 101", "wider_pct"),
        ("crown_pct: 15", "crown_pct: 4", "crown_pct"),
        ("horizons_pct: (52,", "horizons_pct: (81,", "horizons_pct"),
        ("draft_pct: 120", "draft_pct: 40", "draft_pct"),
        ("crew_top_pct: 84", "crew_top_pct: 60", "crew_top_pct"),
        ("foot_pct: 88", "foot_pct: 40", "foot_pct"),
        (
            "structure_wider_pct: 35",
            "structure_wider_pct: 20",
            "structure_wider_pct",
        ),
        ("(-45, -55, -72)", "(-45, 55, -72)", "sun_direction_pct"),
        ("exposure_pct: 300", "exposure_pct: 30", "exposure_pct"),
        ("self_shadow_pct: 95", "self_shadow_pct: 101", "portrait"),
        ("smooth_deg: 60", "smooth_deg: 90", "portrait"),
        ("grain: 2,", "grain: 17,", "portrait"),
    ] {
        let bad = good.replacen(from, to, 1);
        assert_ne!(bad, good, "{from} is in the shipped recipe");
        let e = Recipe::parse(&bad).unwrap_err();
        assert!(e.contains(word), "{from} -> {to}: {e}");
    }
}

fn entry(role: &str, file: &str, inputs: &str) -> String {
    format!(
        "(role: \"{role}\", faction: Meridian, model: \"m.glb\", file: \"{file}\", inputs: \"{inputs}\", pngs: [\"{inputs}\"], focus_pct: 50)"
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
    let bad_png =
        wrap(&[entry("a", "a", h).replace("pngs: [\"0123456789abcdef\"]", "pngs: [\"x\"]")]);
    assert!(Manifest::parse(&bad_png).unwrap_err().contains("png hash"));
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
    let base = input_hash("recipe", "light", 100, "set/m.glb", b"glb", &img);
    assert_eq!(hash_text(base), "5794f11bc6da3d44", "{base:016x}");
    assert_eq!(
        input_hash("recipe", "light", 100, "set/m.glb", b"glb", &img),
        base
    );
    // The recipe's line ends do not count (a Windows checkout).
    assert_eq!(
        input_hash("a\nb", "light", 100, "m", b"g", &[]),
        input_hash("a\r\nb", "light", 100, "m", b"g", &[])
    );
    let moved = [
        input_hash("recipe2", "light", 100, "set/m.glb", b"glb", &img),
        input_hash("recipe", "light2", 100, "set/m.glb", b"glb", &img),
        input_hash("recipe", "light", 100, "set/n.glb", b"glb", &img),
        input_hash("recipe", "light", 100, "set/m.glb", b"glb2", &img),
        input_hash("recipe", "light", 100, "set/m.glb", b"glb", &[]),
        input_hash(
            "recipe",
            "light",
            100,
            "set/m.glb",
            b"glb",
            &[("t.png".to_owned(), vec![1, 2, 4])],
        ),
        input_hash(
            "recipe",
            "light",
            100,
            "set/m.glb",
            b"glb",
            &[("u.png".to_owned(), vec![1, 2, 3])],
        ),
        // The crop: a role that changes category, or joins `whole`, is drawn differently.
        input_hash("recipe", "light", 58, "set/m.glb", b"glb", &img),
        // Parts do not run together: moving a byte from one part to the next changes the hash.
        input_hash("recip", "elight", 100, "set/m.glb", b"glb", &img),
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
    assert_eq!(pp.model, "set_v6/veyran_power_plant.glb");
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
    let recipe = EMBEDDED_RECIPE.replacen("pitch_deg: 22", "pitch_deg: 23", 1);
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
    // Its entry is missing, and its files lie in the folder without one (one per size).
    let sizes = Recipe::embedded().all_sizes().count();
    assert_eq!(p.len(), 1 + sizes, "{p:#?}");
    assert!(p[0].contains("no picture") && p[0].contains(&lost.role));
    assert!(
        p[1..]
            .iter()
            .all(|l| l.contains("no picture of pictures.ron") && l.contains(&lost.file)),
        "{p:#?}"
    );

    let mut wrong = manifest.clone();
    wrong.pictures[0].file = "something_else".into();
    let p = stale_pictures(&assets(), &defs, &wrong, EMBEDDED_RECIPE, &lights());
    assert!(
        p.iter().any(|l| l.contains("the definitions want")),
        "{p:#?}"
    );
}

/// A role listed in `whole` keeps its whole model although it is infantry; the other infantry roles
/// are cut, every other category is whole. Each listed role is an infantry role of the definitions.
#[test]
fn a_role_listed_whole_is_not_cropped() {
    let r = Recipe::embedded();
    let defs = UnitDefs::embedded();
    assert_eq!(r.crop_pct("heavy_gun_team", Category::Infantry), 100);
    assert_eq!(
        r.crop_pct("rifleman", Category::Infantry),
        r.infantry_top_pct
    );
    assert_eq!(r.crop_pct("light_tank", Category::Vehicle), 100);
    for role in &r.whole {
        let d = defs.units().iter().find(|d| &d.id == role).unwrap();
        assert_eq!(d.category, Category::Infantry, "{role}");
    }
    // The crop is part of each picture's hash: listing a role whole makes its pictures stale.
    let more =
        EMBEDDED_RECIPE.replacen("whole: [\"heavy_gun_team\", ", "whole: [\"rifleman\", ", 1);
    let r2 = Recipe::parse(&more).unwrap();
    assert_eq!(r2.crop_pct("rifleman", Category::Infantry), 100);
}

/// A picture file whose bytes changed after the generator wrote it is found (an edit by hand, a copy
/// over it), and so is a missing hash.
#[test]
fn a_changed_png_is_found() {
    let defs = UnitDefs::embedded();
    let mut one = Manifest::embedded();
    one.pictures[5].pngs[0] = "0000000000000000".into();
    let p = stale_pictures(&assets(), &defs, &one, EMBEDDED_RECIPE, &lights());
    assert_eq!(p.len(), 1, "{p:#?}");
    assert!(
        p[0].contains("changed after it was made") && p[0].contains(&one.pictures[5].file),
        "{p:#?}"
    );
    let mut short = Manifest::embedded();
    short.pictures[0].pngs.pop();
    let p = stale_pictures(&assets(), &defs, &short, EMBEDDED_RECIPE, &lights());
    assert!(p.iter().any(|l| l.contains("png hashes")), "{p:#?}");
}

/// A file in the pictures' folder that no entry at a size of the recipe names is found: a size the
/// recipe dropped, a role that went.
#[test]
fn an_orphan_file_is_found() {
    let dir = std::env::temp_dir().join(format!("sf_data_orphans_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let recipe = Recipe::embedded();
    let m = Manifest::parse(
        "(pictures: [(role: \"a\", faction: Meridian, model: \"m.glb\", file: \"a_meridian\", \
         inputs: \"0123456789abcdef\", pngs: [], focus_pct: 50)])",
    )
    .unwrap();
    for name in ["recipe.ron", "pictures.ron"] {
        std::fs::write(dir.join(name), b"x").unwrap();
    }
    for size in recipe.all_sizes() {
        std::fs::write(dir.join(m.pictures[0].file_of(size)), b"x").unwrap();
    }
    assert!(orphans(&dir, &m, &recipe).is_empty());
    std::fs::write(dir.join("a_meridian_192x144.png"), b"x").unwrap();
    std::fs::write(dir.join("gone_veyran_60x44.png"), b"x").unwrap();
    let o = orphans(&dir, &m, &recipe);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.len(), 2, "{o:#?}");
    assert!(o[0].contains("a_meridian_192x144.png"), "{o:#?}");
    assert!(o[1].contains("gone_veyran_60x44.png"), "{o:#?}");
}

/// WP11.17i: the filter the game uses for the exact well size (moved here from the generator).
#[test]
fn the_box_filter_averages_every_source_pixel() {
    use super::filter::box_filter;
    // The same size is the same bytes.
    let img: Vec<u8> = (0..16u8).flat_map(|i| [i, i, i, 255]).collect();
    assert_eq!(box_filter(&img, 4, 4, 4, 4), img);
    // 4 x 4 into 2 x 2: each output is the mean of its four.
    let out = box_filter(&img, 4, 4, 2, 2);
    // Pixels 0 1 4 5 -> mean 2.5 -> 3 (rounded half up); then 2 3 6 7 -> 4.5 -> 5; 8 9 12 13 -> 10.5 -> 11; 10 11 14 15 -> 12.5 -> 13.
    assert_eq!(
        out.chunks_exact(4).map(|p| p[0]).collect::<Vec<_>>(),
        vec![3, 5, 11, 13]
    );
    // Transparent pixels do not darken the colour of the rest (premultiplied): half the pixels are
    // red and opaque, half are transparent black; the result is red at half alpha.
    let half: Vec<u8> = [[255u8, 0, 0, 255], [0, 0, 0, 0]].concat();
    assert_eq!(box_filter(&half, 2, 1, 1, 1), vec![255, 0, 0, 128]);
    // The master of the recipe into the tile size: a flat colour stays that colour.
    let (mw, mh) = Recipe::embedded().largest();
    let flat: Vec<u8> = (0..mw as usize * mh as usize)
        .flat_map(|_| [40u8, 90, 160, 255])
        .collect();
    for (w, h) in [(60u32, 44u32), (52, 38), (45, 33), (120, 88)] {
        let out = box_filter(&flat, u32::from(mw), u32::from(mh), w, h);
        assert_eq!(out.len(), (w * h * 4) as usize);
        assert!(
            out.chunks_exact(4).all(|p| p == [40, 90, 160, 255]),
            "{w}x{h}"
        );
    }
}
