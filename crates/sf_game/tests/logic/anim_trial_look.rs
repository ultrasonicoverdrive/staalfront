//! The skinned looks of the game. The dev look entry of WP11.7e-2 (`--anim-trial`): with it one infantry role is
//! drawn with the skinned trial model, and the definitions the simulation is built from are the same either way.
//! Without it the painted soldiers are skinned and nothing else (WP11.13c, WP11.13b): every skinned file has a stride
//! speed of its own, the rifleman walks at rate one, and one that is killed falls, lies and goes. CPU only.

use std::path::PathBuf;

use sf_data::anim_look::AnimLook;
use sf_data::units::{Faction, UnitDefs};
use sf_game::anim_book::with_trial;
use sf_game::roster::{MODELS_FILE, Roster};
use sf_render::{Instancer, ModelSet, Style};
use sf_sim::Kind;

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// The roster of `defs` and an instancer with its models, built as the game builds them.
fn scene(defs: &UnitDefs) -> (Roster, Instancer) {
    let atlas = sf_render::IconAtlas::load(&assets().join("icons"));
    let models_ron = std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap();
    let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
    let roster = Roster::build(defs, &base, &atlas, &assets(), &models_ron, true).expect("builds");
    assert!(roster.warnings.is_empty(), "{:?}", roster.warnings);
    let placeholders = roster.style(&base);
    let pack = roster.pack().expect("the roles use glTF models");
    let style = pack.style_after(&placeholders).unwrap();
    let set = ModelSet::from_style(&placeholders)
        .concat(&pack.set)
        .unwrap();
    let mut instancer = Instancer::new(placeholders, (256.0, 256.0));
    instancer.set_style_and_models(style, set);
    (roster, instancer)
}

/// The roles of the infantry that move (docs/rules/infantry_v6.md, "Which roles move").
const PAINTED: [&str; 4] = ["rifleman", "rocket_trooper", "engineer", "scout"];

/// And those of one side (WP11.13b-2): one file each, the generic model, so whoever owns them.
const ONE_SIDE: [&str; 8] = [
    "sniper",
    "medic",
    "combat_engineer",
    "demolition_team",
    "heavy_gun_team",
    "civilian",
    "technician",
    // WP12.9-1: drawn with the Meridian engineer's file.
    "demolition_engineer",
];

/// No infantry role is left without clips: the two lists together are the whole category.
#[test]
fn every_soldier_of_the_game_moves() {
    let defs = UnitDefs::embedded();
    let mut infantry: Vec<&str> = defs
        .units()
        .iter()
        .filter(|d| d.category == sf_data::units::Category::Infantry)
        .map(|d| d.id.as_str())
        .collect();
    infantry.sort_unstable();
    let mut moving = [&PAINTED[..], &ONE_SIDE[..]].concat();
    moving.sort_unstable();
    assert_eq!(infantry, moving);
}

#[test]
fn without_the_flag_the_painted_soldiers_are_skinned_and_nothing_else() {
    let defs = UnitDefs::embedded();
    let (roster, instancer) = scene(&defs);
    for def in defs.units() {
        for faction in [None, Some(Faction::Meridian), Some(Faction::Veyran)] {
            let shape = roster
                .shape_for(Kind(def.kind), faction)
                .unwrap_or_else(|| panic!("{} has a look", def.id));
            // The generic look of a role with a file per faction is a primitive.
            assert_eq!(
                instancer.skin_clips_of_shape(shape).is_some(),
                (PAINTED.contains(&def.id.as_str()) && faction.is_some())
                    || ONE_SIDE.contains(&def.id.as_str()),
                "{} ({faction:?})",
                def.id
            );
        }
    }
}

#[test]
fn with_the_flag_the_named_role_is_skinned_for_every_faction_and_no_other() {
    let look = AnimLook::embedded();
    let defs = UnitDefs::embedded();
    let trial = with_trial(&defs);
    let (roster, instancer) = scene(&trial);
    let kind = Kind(
        defs.kind_of(&look.trial.role)
            .expect("the trial role exists"),
    );
    for faction in [None, Some(Faction::Meridian), Some(Faction::Veyran)] {
        let shape = roster.shape_for(kind, faction).unwrap();
        let clips = instancer
            .skin_clips_of_shape(shape)
            .unwrap_or_else(|| panic!("the trial role is rigid for {faction:?}"));
        for s in sf_render::AnimState::ALL {
            assert!(clips.table.has(s), "{s:?}");
        }
    }
    for def in defs.units().iter().filter(|d| d.id != look.trial.role) {
        let shape = roster.shape_of(Kind(def.kind)).unwrap();
        assert_eq!(
            instancer.skin_clips_of_shape(shape).is_some(),
            ONE_SIDE.contains(&def.id.as_str()),
            "{}: the flag changed another role",
            def.id
        );
    }
}

#[test]
fn the_flag_changes_only_the_look_not_what_the_simulation_is_built_from() {
    let defs = UnitDefs::embedded();
    let trial = with_trial(&defs);
    assert_eq!(
        format!("{:?}", defs.sim_units()),
        format!("{:?}", trial.sim_units())
    );
    assert_eq!(
        format!("{:?}", defs.sim_weapons()),
        format!("{:?}", trial.sim_weapons())
    );
    let ids = |d: &UnitDefs| -> Vec<(String, u16)> {
        d.units().iter().map(|u| (u.id.clone(), u.kind)).collect()
    };
    assert_eq!(ids(&defs), ids(&trial));
    // And the original is untouched by making the copy.
    assert_ne!(
        format!("{:?}", defs.unit("rifleman").unwrap().model),
        format!("{:?}", trial.unit("rifleman").unwrap().model)
    );
}

#[test]
fn the_trial_shapes_get_the_stride_speed_of_the_rifleman_file() {
    use sf_game::anim_book::model_strides;
    let look = AnimLook::embedded();
    let defs = UnitDefs::embedded();
    let trial = with_trial(&defs);
    let (roster, instancer) = scene(&trial);
    let strides = model_strides(&roster, &look);
    // One skinned shape for the trial role (all factions share the trial model), at the speed of `trial.model`; beside it
    // the six files of the other painted roles of both factions and the seven of the roles of one side.
    assert_eq!(strides.len(), 1 + 6 + 7, "{strides:?}");
    let trial_shape = rifleman(&trial, &roster, Some(Faction::Meridian));
    assert_eq!(
        trial_shape,
        rifleman(&trial, &roster, Some(Faction::Veyran))
    );
    for (shape, v) in &strides {
        assert!(*shape != trial_shape || *v == 2.8, "{v}");
        assert!(instancer.skin_clips_of_shape(*shape).is_some());
    }
    assert_eq!(
        look.stride_speed_of(&look.trial.model),
        2.8,
        "the trial model is the generated rifleman"
    );
    // The book walks those shapes at that speed.
    let mut book = sf_game::anim_book::AnimBook::new(look.clone(), 0.05);
    book.set_strides(strides.clone());
    assert_eq!(book.stride_of(trial_shape), 2.8);
}

/// The kind and the shape of the rifleman of a faction in the shipped look.
fn rifleman(defs: &UnitDefs, roster: &Roster, faction: Option<Faction>) -> u16 {
    shape_of("rifleman", defs, roster, faction)
}

fn shape_of(role: &str, defs: &UnitDefs, roster: &Roster, faction: Option<Faction>) -> u16 {
    let kind = Kind(defs.kind_of(role).expect("the role exists"));
    roster.shape_for(kind, faction).expect("a shape")
}

const FACTIONS: [Faction; 2] = [Faction::Meridian, Faction::Veyran];

#[test]
fn every_skinned_file_of_the_roster_gets_its_own_stride() {
    use sf_game::anim_book::new_book;
    let look = AnimLook::embedded();
    let defs = UnitDefs::embedded();
    let (roster, instancer) = scene(&defs);
    let book = new_book(Some(&roster), 0.05);
    let mut skinned = Vec::new();
    for shape in 0..=255u16 {
        if instancer.skin_clips_of_shape(shape).is_none() {
            // A rigid model does not walk; it has no entry.
            assert_eq!(book.stride_of(shape), look.stride_speed, "shape {shape}");
            continue;
        }
        let file = roster
            .model_file_of(shape)
            .expect("a skinned shape is a file");
        let own = look
            .stride_speeds
            .get(file)
            .unwrap_or_else(|| panic!("{file} has no entry in stride_speeds"));
        assert_eq!(book.stride_of(shape), *own, "{file}");
        skinned.push(file.to_owned());
    }
    skinned.sort();
    skinned.dedup();
    assert_eq!(
        skinned,
        [
            "set_v6/meridian_engineer.glb",
            "set_v6/meridian_rifleman.glb",
            "set_v6/meridian_rocket_trooper.glb",
            "set_v6/meridian_scout.glb",
            "set_v6/meridian_sniper.glb",
            "set_v6/neutral_civilian.glb",
            "set_v6/neutral_technician.glb",
            "set_v6/veyran_combat_engineer.glb",
            "set_v6/veyran_demolition_team.glb",
            "set_v6/veyran_engineer.glb",
            "set_v6/veyran_heavy_gun_team.glb",
            "set_v6/veyran_medic.glb",
            "set_v6/veyran_rifleman.glb",
            "set_v6/veyran_rocket_trooper.glb",
            "set_v6/veyran_scout.glb",
        ]
    );
    // A run without a roster has the default for every shape.
    let none = new_book(None, 0.05);
    let shape = rifleman(&defs, &roster, Some(Faction::Meridian));
    assert_eq!(none.stride_of(shape), look.stride_speed);
}

/// The metres the simulation moves a rifleman by in a tick on open ground.
fn step(defs: &UnitDefs) -> f32 {
    let kind = defs.kind_of("rifleman").unwrap();
    let sim = defs.sim_units();
    let unit = sim.iter().find(|u| u.kind == kind).unwrap();
    sf_math::render_bridge::cells_to_metres(unit.speed_per_tick)
}

/// A rifleman at `x` metres that moved `by` metres in the last tick.
fn man(shape: u16, x: f32, by: f32) -> sf_render::Motion {
    use sf_math::render_bridge::metres_to_cells;
    let at = |m: f32| sf_math::Vec2::new(metres_to_cells(m), metres_to_cells(40.0));
    let face = sf_math::Facing::new(0);
    sf_render::Motion::from_fixed(shape, 0, at(x - by), at(x), face, face)
        .with_id(sf_render::UnitId::from_parts(1, 0))
}

/// WP11.13b-1: every painted role of the infantry walks at the speed the simulation gives it, so its boots do not slide.
#[test]
fn every_painted_role_walks_at_its_own_speed() {
    use sf_game::anim_book::new_book;
    let look = AnimLook::embedded();
    let defs = UnitDefs::embedded();
    let (roster, _) = scene(&defs);
    let book = new_book(Some(&roster), 0.05);
    for role in PAINTED.into_iter().chain(ONE_SIDE) {
        let kind = defs.kind_of(role).expect("the role exists");
        let units = defs.sim_units();
        let unit = units.iter().find(|u| u.kind == kind).unwrap();
        let speed = sf_math::render_bridge::cells_to_metres(unit.speed_per_tick) / 0.05;
        for faction in FACTIONS {
            let shape = roster
                .shape_for(Kind(kind), Some(faction))
                .expect("a shape");
            let rate = look.walk_rate_at(book.stride_of(shape), speed);
            println!("{role} {faction:?}: {speed:.2} m/s, rate {rate:.3}");
            assert!((rate - 1.0).abs() < 0.15, "{role} {faction:?}: rate {rate}");
        }
    }
}

/// WP11.13b-1: the book hands each man the tone of his id, so a squad has light and dark men.
#[test]
fn the_book_gives_each_man_his_tone() {
    use sf_game::anim_book::new_book;
    use sf_render::AnimSource;
    let look = AnimLook::embedded();
    let defs = UnitDefs::embedded();
    let (roster, mut instancer) = scene(&defs);
    let shape = rifleman(&defs, &roster, Some(Faction::Meridian));
    let id = |n: u32| sf_render::UnitId::from_parts(n, 0);
    let mut book = new_book(Some(&roster), 0.05);
    book.feed(
        &mut instancer,
        (0..12).map(|n| man(shape, 40.0, 0.0).with_id(id(n))),
        &[],
        0.05,
    );
    let tones: Vec<f32> = (0..12)
        .map(|n| book.pose(id(n)).expect("tracked").tone)
        .collect();
    let want: Vec<f32> = (0..12).map(|n| look.tone_of(id(n).index())).collect();
    assert_eq!(tones, want);
    for tone in look.tones {
        assert!(tones.contains(&tone), "{tone} in {tones:?}");
    }
}

#[test]
fn a_rifleman_on_open_ground_walks_at_rate_one() {
    use sf_game::anim_book::new_book;
    use sf_render::{AnimSource, AnimState};
    let look = AnimLook::embedded();
    let defs = UnitDefs::embedded();
    let (roster, mut instancer) = scene(&defs);
    let by = step(&defs);
    for faction in FACTIONS {
        let shape = rifleman(&defs, &roster, Some(faction));
        let mut book = new_book(Some(&roster), 0.05);
        // The rule the book uses, at the speed the simulation gives him.
        let rate = look.walk_rate_at(book.stride_of(shape), by / 0.05);
        assert!((rate - 1.0).abs() < 0.01, "{faction:?}: rate {rate}");
        for tick in 1..=4u32 {
            let x = 40.0 + tick as f32 * by;
            book.feed(
                &mut instancer,
                [man(shape, x, by)],
                &[],
                f64::from(tick) * 0.05,
            );
        }
        let pose = book
            .pose(sf_render::UnitId::from_parts(1, 0))
            .expect("he is tracked");
        assert_eq!(pose.base, AnimState::Walk, "{faction:?}");
    }
}

#[test]
fn a_killed_rifleman_lies_for_the_clip_and_the_hold_then_goes() {
    use sf_game::anim_book::{DeathNote, new_book};
    let look = AnimLook::embedded();
    let defs = UnitDefs::embedded();
    let (roster, mut instancer) = scene(&defs);
    // He leaves no wreck: his size is under the least size of one, so the simulation says `wreck: false`.
    let note = DeathNote {
        index: 1,
        generation: 0,
        wreck: false,
        structure: false,
    };
    for faction in FACTIONS {
        let shape = rifleman(&defs, &roster, Some(faction));
        let mut book = new_book(Some(&roster), 0.05);
        book.feed(&mut instancer, [man(shape, 40.0, 0.0)], &[], 1.0);
        book.feed(&mut instancer, [], &[note], 1.05);
        assert_eq!((book.dying_count(), instancer.len()), (1, 1), "{faction:?}");
        // The clip is 1.2 s, the hold of the file after it.
        let gone = 1.05 + 1.2 + f64::from(look.die_hold_seconds);
        book.feed(&mut instancer, [], &[], gone - 0.1);
        assert_eq!(
            (book.dying_count(), instancer.len()),
            (1, 1),
            "{faction:?} lies"
        );
        book.feed(&mut instancer, [], &[], gone + 0.1);
        assert_eq!(
            (book.dying_count(), instancer.len()),
            (0, 0),
            "{faction:?} goes"
        );
    }
}

/// What the game draws round a rifleman is the size of a standing man (WP11.13c): the box that the click, the selection
/// ring, the health bar and the contact shadow go by is that of his stance, 1.27 x 0.69 m, and not the 1.92 x 1.27 m of
/// all his poses. So the rings of men on the march in formation, 1.81 m apart, stay clear of each other. The culling
/// keeps the farthest point of every pose.
#[test]
fn the_drawn_box_of_a_rifleman_is_that_of_his_stance() {
    use sf_game::selection_view::{GroundShape, mark_shape};
    use sf_render::camera::DVec2;
    use sf_render::{Camera, CameraConfig, FrameView, Frustum};
    let defs = UnitDefs::embedded();
    let (roster, mut instancer) = scene(&defs);
    let mut cam = Camera::new(CameraConfig::default(), 1280, 720);
    cam.set_focus(DVec2::new(40.0, 40.0));
    let frustum = Frustum::from_view_proj(cam.view_proj());
    for faction in FACTIONS {
        let shape = rifleman(&defs, &roster, Some(faction));
        instancer.update_tick([man(shape, 40.0, 0.0)]);
        instancer.build_frame(&FrameView::models_only(&frustum, 1.0), |_, _| 0.0);
        let mut seen = Vec::new();
        instancer.visit_drawn(|_| true, |d| seen.push(d));
        assert_eq!(seen.len(), 1, "{faction:?}");
        let bounds = *instancer.models().model(shape).bounds().expect("bounds");
        let ([along, high, across], centre) = (seen[0].size, seen[0].centre);
        println!("{faction:?}: {along:.3} x {across:.3} m, {high:.3} m high, centre {centre:?}");
        assert!((along - 1.27).abs() < 0.03, "{faction:?}: {along}");
        assert!((across - 0.69).abs() < 0.03, "{faction:?}: {across}");
        assert!(
            (high - bounds.rest_max.y).abs() < 1e-5,
            "{faction:?}: {high}"
        );
        // He faces +x, so the middle of his box is that far ahead of his place.
        let ahead = 0.5 * (bounds.rest_min.x + bounds.rest_max.x);
        assert!((centre[0] - 40.0 - ahead).abs() < 0.01, "{centre:?}");
        let GroundShape::Circle(radius) =
            mark_shape(Some(sf_data::units::Category::Infantry), seen[0].size)
        else {
            panic!("a man has a round ring");
        };
        assert!(
            2.0 * radius < 1.81,
            "{faction:?}: ring {:.2} m",
            2.0 * radius
        );
        // The box of all poses is larger, and the culling margin reaches round it.
        let far = bounds.min.abs().max(bounds.max.abs());
        assert!(bounds.max.x - bounds.min.x > along + 0.5, "{bounds:?}");
        assert!(bounds.reach >= far.max_element(), "{bounds:?}");
    }
}

/// A rifleman in a fight stays on his target (WP11.13c): from one shot to the next he fires or holds his aim and never
/// goes back to `idle`, where he looks around. Holds `fire_hold_seconds` of the look file over the reload of his weapon.
#[test]
fn a_rifleman_keeps_his_aim_from_shot_to_shot() {
    use sf_game::anim_book::new_book;
    use sf_game::fx_events::{FxEvent, FxKind};
    use sf_render::{AnimSource, AnimState, UnitId};
    let defs = UnitDefs::embedded();
    let (roster, mut instancer) = scene(&defs);
    let kind = defs.kind_of("rifleman").unwrap();
    let unit = defs.sim_units().iter().find(|u| u.kind == kind).unwrap();
    let weapon = defs.sim_weapon(unit.weapons[0]).expect("he is armed");
    let reload = f64::from(weapon.reload_ticks) * 0.05;
    for faction in FACTIONS {
        let shape = rifleman(&defs, &roster, Some(faction));
        let clip = instancer
            .skin_clips_of_shape(shape)
            .expect("skinned")
            .table
            .seconds(AnimState::Fire);
        assert!(
            f64::from(clip) < reload,
            "the clip ends before the next shot"
        );
        let mut book = new_book(Some(&roster), 0.05);
        book.feed(&mut instancer, [man(shape, 40.0, 0.0)], &[], 1.0);
        let shot = FxEvent {
            kind: FxKind::Fire { slot: 0 },
            shooter: 1,
            pos: [40.0, 40.0],
            ..FxEvent::default()
        };
        book.on_fire(&[shot], 1.0);
        let state = |after: f64| {
            let pose = book.pose(UnitId::from_parts(1, 0)).expect("tracked");
            pose.resolve(1.0 + after, clip).0
        };
        for i in 0..=20 {
            let after = reload * f64::from(i) / 20.0;
            assert_eq!(state(after), AnimState::Fire, "{faction:?}: {after} s");
        }
        assert_eq!(
            state(1.25),
            AnimState::Idle,
            "{faction:?}: the fight is over"
        );
    }
}

/// The level of detail goes by the stance and not by the box of all poses (WP11.13c): the lying man of the fall makes
/// that box 2.98 m, and with it the lower part of the screen drew every soldier with the 1300 triangles of the close
/// level. From the game's start zoom a rifleman who comes into view is at level 1 from the middle to the bottom edge of
/// a 1280 x 720 window (54 px there; one that was close before keeps level 0 above 51 px, as a figure without clips does).
/// On 1920 x 1080 he has half as many pixels again and is at level 0 from the middle down, with or without clips.
/// A file of two men is a third larger across (WP11.13b-2), so it is at level 0 near the bottom edge of the small window too.
#[test]
fn the_level_of_detail_goes_by_the_stance_to_the_bottom_edge() {
    use sf_render::camera::DVec2;
    use sf_render::glam::{Vec3, Vec4};
    use sf_render::{Camera, CameraConfig, EyeView};
    let defs = UnitDefs::embedded();
    let (roster, instancer) = scene(&defs);
    let [meridian, veyran] = FACTIONS;
    let (man, two) = ([[2, 1, 1], [1, 0, 0]], [[1, 1, 0], [1, 0, 0]]);
    for (role, faction, levels) in [
        ("rifleman", meridian, man),
        ("rifleman", veyran, man),
        ("demolition_team", veyran, two),
        ("heavy_gun_team", veyran, two),
    ] {
        let shape = shape_of(role, &defs, &roster, Some(faction));
        let chain = instancer.models().model(shape);
        let bounds = chain.bounds().expect("a model with bounds");
        for ((w, h), want) in [(1280, 720), (1920, 1080)].into_iter().zip(levels) {
            let mut cam = Camera::new(CameraConfig::default(), w, h);
            cam.set_focus(DVec2::new(128.0, 128.0));
            let vp = cam.view_proj();
            let eye = EyeView::from_view_proj(vp, h as f32);
            let back = vp.inverse();
            // Where the ground is at the top edge, in the middle and at the bottom edge of the window.
            let got = [1.0, 0.0, -1.0].map(|y| {
                let far = back * Vec4::new(0.0, y, 0.5, 1.0);
                let ray = far.truncate() / far.w - eye.eye;
                let ground = eye.eye - ray * (eye.eye.y / ray.y);
                let px = |size: f32| {
                    eye.projected_px(size, (ground + Vec3::Y * 0.88 - eye.eye).length())
                };
                let (stance, all) = (px(bounds.rest_diameter()), px(bounds.diameter()));
                let level = chain.ideal(stance);
                println!("{role} {faction:?} {w}x{h} y {y}: {stance:.1} px, all poses {all:.1} px, level {level}");
                level
            });
            assert_eq!(got, want, "{role} {faction:?} {w}x{h}");
        }
    }
}
