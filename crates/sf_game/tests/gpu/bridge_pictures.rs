//! Pictures of the bridge kit and the lower water on the shipped maps (WP11.19c), as a match draws them: splat, tufts, moving water, sun
//! shadow, occlusion, haze and bloom, the models of the roster. Ignored: they write files and cannot fail on what they see.
//!
//! `SF_SAVE_SHOTS=<dir> cargo test -p sf_game --test gpu bridge_pictures -- --ignored --nocapture --test-threads 1`

use std::path::PathBuf;

use sf_data::map::Map;
use sf_data::units::UnitDefs;
use sf_game::light_state::LightState;
use sf_game::roster::{MODELS_FILE, Roster};
use sf_math::render_bridge::metres_to_cells;
use sf_math::{Facing, Vec2};
use sf_render::camera::DVec2;
use sf_render::image::write_png;
use sf_render::model::EyeView;
use sf_render::terrain_look::TerrainLooks;
use sf_render::{
    Blend, Camera, CameraConfig, FrameView, Frustum, GpuOptions, Ground, Instancer, ModelSet,
    Motion, Renderer, Style, TerrainGround, UnitId,
};
use sf_sim::{Kind, Visibility};

const SIZE: (u32, u32) = (1920, 1080);

fn assets() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

/// A unit in a picture: role, owner, place (metres), facing.
type Put = (&'static str, u8, [f32; 2], u8);

/// A picture: name, map, light, zoom, what the camera looks at (metres), the units, whether the south of it lies in fog.
struct Shot {
    name: &'static str,
    map: &'static str,
    light: &'static str,
    zoom: f64,
    at: [f64; 2],
    units: &'static [Put],
    fog: bool,
}

const COLUMN: &[Put] = &[
    ("heavy_tank", 0, [214.0, 330.0], 0),
    ("heavy_tank", 0, [225.0, 330.5], 0),
    ("light_tank", 0, [235.0, 329.5], 0),
    ("harvester", 0, [203.0, 330.0], 0),
    ("rifleman", 0, [219.5, 334.0], 0),
    ("rifleman", 0, [220.5, 326.0], 0),
    ("rifleman", 0, [229.5, 334.6], 0),
];
const BOAT: &[Put] = &[
    ("gunboat", 1, [219.0, 343.0], 200),
    ("amphibious_transport", 0, [231.0, 319.0], 70),
];

/// A boat halfway into the edge of the bridge, as the simulation lets it: it climbs onto the deck.
const THROUGH: &[Put] = &[("gunboat", 1, [219.0, 337.0], 0)];
/// On the outermost cells of the land: the bank falls away under its side to the water.
const YARD: &[Put] = &[("shipyard", 0, [202.0, 358.0], 0)];

/// Both shipyards side by side on the western shore (WP11.14s1).
const YARDS: &[Put] = &[
    ("shipyard", 0, [217.0, 357.0], 0),
    ("shipyard", 1, [239.0, 357.0], 0),
];

const fn shot(
    name: &'static str,
    map: &'static str,
    light: &'static str,
    zoom: f64,
    at: [f64; 2],
    units: &'static [Put],
) -> Shot {
    Shot {
        name,
        map,
        light,
        zoom,
        at,
        units,
        fog: false,
    }
}

const M2: [f64; 2] = [224.0, 330.0];
const M7: [f64; 2] = [336.0, 516.0];
const SHOTS: &[Shot] = &[
    shot("stairs", "stairs", "clear_day", 0.25, [64.0, 66.0], &[]),
    shot("m2_day_012", "m2", "clear_day", 0.12, M2, &[]),
    shot("m2_day_030", "m2", "clear_day", 0.30, M2, &[]),
    shot("m2_day_060", "m2", "clear_day", 0.60, M2, &[]),
    shot("m2_dusk_012", "m2", "low_dusk", 0.12, M2, &[]),
    shot("m2_dusk_030", "m2", "low_dusk", 0.30, M2, &[]),
    shot("m2_dusk_060", "m2", "low_dusk", 0.60, M2, &[]),
    shot("m2_west_end", "m2", "clear_day", 0.03, [211.0, 334.0], &[]),
    shot("m5_south_end", "m5", "clear_day", 0.10, [224.0, 283.0], &[]),
    shot("m5_030", "m5", "clear_day", 0.30, [224.0, 274.0], &[]),
    shot("column", "m2", "clear_day", 0.12, M2, COLUMN),
    shot("gunboat", "m2", "clear_day", 0.12, [224.0, 334.0], BOAT),
    shot(
        "boat_through",
        "m2",
        "clear_day",
        0.12,
        [222.0, 334.0],
        THROUGH,
    ),
    shot(
        "shipyards_water_view",
        "m2",
        "clear_day",
        0.22,
        [228.0, 355.0],
        YARDS,
    ),
    shot("shipyard", "m2", "clear_day", 0.12, [206.0, 356.0], YARD),
    shot("corner", "m2", "clear_day", 0.12, [210.0, 337.0], &[]),
    shot("bank", "m2", "clear_day", 0.12, [240.0, 366.0], &[]),
    shot(
        "f1_m02_footbridge",
        "f1_m02",
        "clear_day",
        0.06,
        [180.0, 188.0],
        &[],
    ),
    shot(
        "f1_m02_footbridge_far",
        "f1_m02",
        "clear_day",
        0.14,
        [180.0, 188.0],
        &[],
    ),
    shot("m7_ramp", "m7", "clear_day", 0.05, [336.0, 486.0], &[]),
    shot("m7_day_012", "m7", "clear_day", 0.12, M7, &[]),
    shot("m7_day_030", "m7", "clear_day", 0.30, M7, &[]),
    shot("m7_day_060", "m7", "clear_day", 0.60, M7, &[]),
    shot("bank_030", "m1", "clear_day", 0.30, [186.0, 200.0], &[]),
    Shot {
        fog: true,
        ..shot("half_in_fog", "m2", "clear_day", 0.20, M2, &[])
    },
];

fn light(r: &mut Renderer, name: &str) {
    let mut l = LightState::embedded(None).unwrap();
    assert!(l.follow(name) || l.name() == name);
    let mut grade = sf_game::grade_state::GradeState::embedded();
    grade.choose(l.grade_name());
    r.set_grade(*grade.params());
    r.set_lighting(l.lighting());
    r.set_sun_shadow(Some(l.sun_shadow()));
    r.set_haze_light(l.haze_colours());
    r.set_bloom_light(l.bloom_light());
}

fn ground(r: &mut Renderer) {
    r.set_scene(&[]);
    r.set_msaa(4);
    r.set_haze(Some(sf_data::haze_look::HazeLook::embedded()))
        .unwrap();
    r.set_ao(Some(sf_data::ao_look::AoLook::embedded()))
        .unwrap();
    r.set_bloom(Some(sf_data::bloom_look::BloomLook::embedded()))
        .unwrap();
    let looks = TerrainLooks::embedded();
    let splat = &looks.splat().unwrap().manifest;
    let splat = sf_render::terrain_splat::SplatSet::load(&assets(), splat).unwrap();
    r.set_terrain_splat(Some(splat));
    let tufts = &looks.tufts().unwrap().manifest;
    let tufts = sf_render::tufts::TuftSet::load(&assets(), tufts).unwrap();
    r.set_terrain_tufts(Some(tufts));
    r.set_terrain_water(looks.water().cloned());
}

/// A bridge that steps sideways, over a river from edge to edge: outer and inner corners, a cell alone.
fn stairs() -> Map {
    use sf_data::terrain::{TerrainLayer, TerrainTypes};
    let n = 32_u32;
    let types = TerrainTypes::embedded();
    let id = |name| types.id_of(name).unwrap();
    let ids = (0..n * n)
        .map(|i| {
            let (x, y) = (i % n, i / n);
            let step = 14 + (x.clamp(11, 20) - 11) / 3;
            match (x, y) {
                (11..21, _) if (step..step + 3).contains(&y) => id("bridge"),
                (11..21, _) => id("water"),
                (_, 14..17) if x < 11 => id("road"),
                (_, 17..20) if x > 20 => id("road"),
                _ => id("grass"),
            }
        })
        .collect();
    let side = n * 4;
    Map::from_parts(
        side,
        side,
        64.0,
        vec!["grass".into()],
        vec![0; ((side + 1) * (side + 1)) as usize],
        vec![0; (side * side) as usize],
    )
    .unwrap()
    .with_terrain(TerrainLayer::new(n, n, ids).unwrap(), &types)
    .unwrap()
}

fn renderer() -> Renderer {
    let r = Renderer::headless(SIZE.0, SIZE.1, &GpuOptions::test_hardware())
        .or_else(|_| Renderer::headless(SIZE.0, SIZE.1, &GpuOptions::software()))
        .unwrap_or_else(|e| panic!("NO GPU ADAPTER AVAILABLE: {e}"));
    println!("adapter: {}", r.adapter_summary());
    r
}

/// The models of the roles, as the game draws them.
struct Models {
    roster: Roster,
    placeholders: Style,
    style: Style,
    set: ModelSet,
    defs: UnitDefs,
}

impl Models {
    fn new() -> Models {
        let defs = UnitDefs::embedded();
        let icons = sf_render::IconAtlas::load(&assets().join("icons"));
        let models_ron = std::fs::read_to_string(assets().join(MODELS_FILE)).unwrap();
        let base = sf_game::looks::with_wreck_colour(Style::embedded().scaled(3.0));
        let roster = Roster::build(&defs, &base, &icons, &assets(), &models_ron, true).unwrap();
        let placeholders = roster.style(&base);
        let pack = roster.pack().expect("the roles use glTF models");
        let style = pack.style_after(&placeholders).unwrap();
        let set = ModelSet::from_style(&placeholders)
            .concat(&pack.set)
            .unwrap();
        Models {
            roster,
            placeholders,
            style,
            set,
            defs,
        }
    }
}

/// The dry ditches of a map's props file.
fn ditches(name: &str) -> Vec<sf_data::props::Patch> {
    let path = assets().join("maps").join(name).join("props.ron");
    std::fs::read_to_string(path)
        .map(|t| sf_data::props::PropsFile::from_ron(&t).unwrap().ditches)
        .unwrap_or_default()
}

/// The ground as the game hands it to the renderer: level under a dry bridge, the ditch drawn with its mud.
fn lay_ground(r: &mut Renderer, models: &Models, map: &Map, ditches: &[sf_data::props::Patch]) {
    r.set_terrain(&sf_game::wear_feed::picture_map(map, ditches, true));
    if ditches.is_empty() {
        return;
    }
    let cells = map.size_in_cells();
    let config = sf_sim::WorldConfig::new(1).with_map_size(cells.0, cells.1);
    let world = sf_game::playfield::make_world(config, map).unwrap();
    let look = sf_data::decal_look::DecalLook::embedded();
    let mut feed = sf_game::wear_feed::WearFeed::new(&look.wear, &models.defs);
    let dressing = sf_game::matchplay::Dressing {
        ditches: ditches.to_vec(),
        ..Default::default()
    };
    feed.start(map, &dressing);
    // A frame uploads a few tiles only.
    let snap = sf_game::sim_snapshot::SimSnapshot::capture(&world);
    for _ in 0..256 {
        feed.frame(&snap, &mut |rect, wear, ruts| {
            r.write_terrain_use_rect(rect, wear, ruts);
        });
    }
}

/// Puts the units of `s` and, with `kit`, its bridges in the picture, and turns the camera to it.
fn stage(r: &mut Renderer, models: &Models, map: &Map, s: &Shot, kit: bool) {
    let types = sf_data::terrain::TerrainTypes::embedded();
    let looks = TerrainLooks::embedded();
    let bed = sf_render::water_bed::WaterBed::new(map, &types, looks.water().unwrap());
    let ground = std::sync::Arc::new(TerrainGround::with_water(map, bed.as_ref()));
    let mut inst = Instancer::new(
        models.placeholders.clone(),
        (map.width() as f32, map.height() as f32),
    );
    inst.set_style_and_models(models.style.clone(), models.set.clone());
    inst.set_height_range(ground.min_height() as f32, ground.max_height() as f32);
    let mut bridges =
        sf_game::bridge_view::BridgeBook::new(map, looks.water().unwrap(), &ditches(s.map));
    if kit {
        bridges.add_kit(&mut inst, &assets()).unwrap();
        bridges.update_with(&|c| match c.x {
            _ if !s.fog => Visibility::Visible,
            ..56 => Visibility::Visible,
            56..60 => Visibility::Fog,
            _ => Visibility::Shroud,
        });
    }
    let motions: Vec<Motion> = s
        .units
        .iter()
        .enumerate()
        .map(|(i, &(role, owner, at, way))| {
            let kind = Kind(models.defs.kind_of(role).unwrap());
            let faction = sf_game::roster::faction_of_owner(owner);
            let shape = models.roster.shape_for(kind, faction).unwrap();
            let p = Vec2::new(metres_to_cells(at[0]), metres_to_cells(at[1]));
            let way = Facing::new(way);
            Motion::from_fixed(shape, owner, p, p, way, way)
                .with_shadow_class(models.roster.shadow_class(kind).unwrap())
                .with_id(UnitId::from_parts(i as u32, 0))
        })
        .collect();
    inst.update_tick(motions.into_iter().chain(bridges.motions().iter().copied()));
    let (w, h) = map.size_in_cells();
    if s.fog {
        // Seen west of the middle of the bridge, explored to its east end.
        let texels: Vec<u8> = (0..w * h)
            .flat_map(|i| {
                let x = i % w;
                [if x < 60 { 255 } else { 0 }, if x < 56 { 255 } else { 0 }]
            })
            .collect();
        let shading = sf_game::fog_view::shading_of(sf_game::fog_view::shipped_look());
        assert!(r.set_fog((w, h), &texels, shading));
    } else {
        r.clear_fog();
    }
    let cfg = CameraConfig {
        map_size: DVec2::new(f64::from(map.width()), f64::from(map.height())),
        ..CameraConfig::default()
    };
    let mut cam = Camera::new(cfg, SIZE.0, SIZE.1);
    cam.set_ground(ground.clone());
    cam.set_zoom(s.zoom);
    cam.set_focus(DVec2::new(s.at[0], s.at[1]));
    let vp = cam.view_proj();
    r.set_view_proj(vp);
    r.set_water_time(10.0);
    let frustum = Frustum::from_view_proj(vp);
    let eye = EyeView::from_view_proj(vp, SIZE.1 as f32);
    inst.build_frame(
        &FrameView::new(&frustum, 0.0, eye, Blend::MODELS, 1.0),
        |x, z| ground.height(f64::from(x), f64::from(z)) as f32,
    );
    r.upload_units(&inst);
}

#[test]
#[ignore = "writes pictures only; run with SF_SAVE_SHOTS=<dir> and --ignored"]
fn the_bridges_and_the_banks() {
    let dir = PathBuf::from(std::env::var_os("SF_SAVE_SHOTS").expect("SF_SAVE_SHOTS"));
    std::fs::create_dir_all(&dir).unwrap();
    let only = std::env::var("SF_SHOTS_ONLY").unwrap_or_default();
    let mut r = renderer();
    ground(&mut r);
    let models = Models::new();
    let mut on = "";
    let mut map = None;
    for s in SHOTS.iter().filter(|s| s.name.contains(&only)) {
        if s.map != on {
            let m = match s.map {
                "stairs" => stairs(),
                name => Map::load(&assets().join("maps").join(name)).unwrap(),
            };
            let ditches = ditches(s.map);
            let looks = TerrainLooks::embedded();
            let book = |inst: &mut Instancer| {
                sf_game::bridge_view::lay_water(&m, looks.water(), inst, &ditches, &assets()).1
            };
            let mut inst = Instancer::new(models.placeholders.clone(), (64.0, 64.0));
            let m = book(&mut inst).level(m.clone(), &ditches);
            lay_ground(&mut r, &models, &m, &ditches);
            on = s.map;
            map = Some(m);
        }
        light(&mut r, s.light);
        stage(&mut r, &models, map.as_ref().unwrap(), s, true);
        let img = r.render_to_image().expect("render");
        write_png(&dir.join(format!("{}.png", s.name)), &img).unwrap();
        println!("{}", s.name);
    }
}

/// What the low water and the kit cost the GPU: the same views with them and with the water at the height of the land and no kit, turn about.
#[test]
#[ignore = "a measurement, run by hand"]
fn what_the_bridge_costs() {
    let mut r = renderer();
    if !r.enable_gpu_timing() {
        println!("the adapter has no timestamp queries: nothing measured");
        return;
    }
    ground(&mut r);
    let models = Models::new();
    let map = Map::load(&assets().join("maps/m2")).unwrap();
    let low = TerrainLooks::embedded().water().unwrap().clone();
    let mut level = low.clone();
    level.bed.drop_m = 0.0;
    let mut tag = 0_u64;
    for name in ["m2_day_012", "m2_day_030", "m2_day_060", "bank"] {
        let s = SHOTS.iter().find(|s| s.name == name).unwrap();
        let mut times = [Vec::new(), Vec::new(), Vec::new()];
        for _ in 0..5 {
            for (which, (kit, water)) in [(false, &level), (false, &low), (true, &low)]
                .into_iter()
                .enumerate()
            {
                r.set_terrain_water(Some(water.clone()));
                r.set_terrain(&map);
                light(&mut r, s.light);
                stage(&mut r, &models, &map, s, kit);
                let first = tag + 10;
                let mut frames = Vec::new();
                while frames.len() < 60 && tag < first + 600 {
                    r.set_gpu_frame_tag(tag);
                    tag += 1;
                    r.render().unwrap();
                    let wait = sf_render::wgpu::PollType::wait_indefinitely();
                    r.gpu().device.poll(wait).unwrap();
                    let new = r.take_gpu_pass_times().into_iter().filter(|t| t.0 >= first);
                    frames.extend(new.map(|(_, t)| [t.frame_ms, t.shadow_ms, t.scene_ms, t.ao_ms]));
                }
                times[which].push([0, 1, 2, 3].map(|k| {
                    let mut v: Vec<f64> = frames.iter().map(|f| f[k]).collect();
                    v.sort_by(f64::total_cmp);
                    v[v.len() / 2]
                }));
            }
        }
        let [before, water, after] = times.map(|v| {
            [0, 1, 2, 3].map(|k| {
                let mut v: Vec<f64> = v.iter().map(|t| t[k]).collect();
                v.sort_by(f64::total_cmp);
                v[v.len() / 2]
            })
        });
        println!(
            "{name}: frame, shadow, scene, occlusion (ms): {before:.2?} before, {water:.2?} low water, {after:.2?} and the kit"
        );
        println!("{:?}", r.draw_stats());
    }
}

/// A tank and a man in the lane at the near side stand clear of the posts and the rope: these cover at most 3 % of their picture.
#[test]
fn the_near_side_covers_no_body() {
    let mut r = renderer();
    r.set_scene(&[]);
    let models = Models::new();
    let map = Map::load(&assets().join("maps/m2")).unwrap();
    r.set_terrain(&map);
    for unit in ["heavy_tank", "rifleman"] {
        // The middle of the last cell before the near edge (z = 336), at three places along it.
        let units: &'static [Put] = match unit {
            "heavy_tank" => &[
                ("heavy_tank", 0, [214.0, 334.0], 0),
                ("heavy_tank", 0, [226.0, 334.0], 0),
            ],
            _ => &[
                ("rifleman", 0, [214.0, 334.0], 0),
                ("rifleman", 0, [225.0, 334.0], 0),
            ],
        };
        let mut draw = |units, kit| {
            stage(
                &mut r,
                &models,
                &map,
                &shot("", "m2", "", 0.03, [220.0, 334.0], units),
                kit,
            );
            r.render_to_image().unwrap().pixels
        };
        let [bare, body, kit, both] = [
            draw(&[], false),
            draw(units, false),
            draw(&[], true),
            draw(units, true),
        ];
        let px = |v: &[u8], i: usize| [v[i], v[i + 1], v[i + 2]];
        let (mut seen, mut covered) = (0, 0);
        for i in (0..bare.len())
            .step_by(4)
            .filter(|&i| px(&bare, i) != px(&body, i))
        {
            seen += 1;
            covered += u32::from(px(&both, i) == px(&kit, i) && px(&kit, i) != px(&bare, i));
        }
        println!("{unit}: {covered} of {seen}");
        assert!(seen > 500, "{unit}: {seen}");
        assert!(covered * 100 <= seen * 3, "{unit}: {covered} of {seen}");
    }
}
