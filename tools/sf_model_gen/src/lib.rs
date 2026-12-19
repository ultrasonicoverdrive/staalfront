//! `sf_model_gen` (WP11.6a): our own model generator. Geometry is authored in integer millimetres
//! with a fixed sine table, so the bytes are identical on every platform; the outputs are committed
//! in `assets/set_v5` and a test checks that a fresh run writes the same bytes.
//!
//! - [`kit`]: solids (bevelled boxes, lofts, extrusions, lathes), details (plates, panel lines,
//!   bolts, hatches), the node tree and the level-of-detail knob [`kit::Lod`].
//! - [`shade`]: baked per-vertex shading (ambient occlusion, grime toward the ground, facet
//!   variation), written as `COLOR_0`, because the renderer has vertex colour only.
//! - [`glb`]: the GLB writer (one scene, roots `<stem>_LOD0..2`, one primitive per material).
//! - [`models`]: the model recipes of set v5 (WP11.6a, the units).
//! - [`buildings`], [`objects`], [`stages`]: the structures of both factions, the mission
//!   objects and rubble heaps, and the states derived from a finished structure (WP11.6c).
//! - [`set`]: every model of set v5, sorted by file name.
//! - [`paint`] (WP11.12a): the texture painter; one textured proof model, not part of set v5.
//! - [`cutout`]: the restyled cutscene parts (two tones, a soft shade, a thin outline).
//!
//! Floating point appears only in basic operations (`+ - * /` and `sqrt`), which IEEE 754 rounds
//! the same way everywhere; no `sin`, `cos`, `pow` or fused multiply-add is used.

pub mod buildings;
pub mod cutout;
pub mod decor;
pub mod glb;
pub mod kit;
pub mod models;
pub mod objects;
pub mod paint;
pub mod palette;
pub mod set;
pub mod shade;
pub mod stages;
pub mod units;
pub mod units_artillery;
pub mod units_transport;
pub mod units_vessels;
pub mod units_wheeled;
pub mod v6;

/// Every file of set v5: `(file name, bytes)`, sorted by file name ([`set::all`]). The files are
/// written on a few threads (the baked shade is most of the time); each file is the same bytes
/// whichever thread writes it, and the list keeps its order.
pub fn files() -> Vec<(String, Vec<u8>)> {
    let models = set::all();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    // Thread `k` writes models k, k + threads, ... (the big ones are spread out), then the files
    // go back into the sorted order.
    let mut parts: Vec<Vec<(usize, String, Vec<u8>)>> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|k| {
                let models = &models;
                s.spawn(move || {
                    (k..models.len())
                        .step_by(threads)
                        .map(|i| (i, format!("{}.glb", models[i].stem), glb::write(&models[i])))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a writer thread panicked"))
            .collect()
    });
    let mut out: Vec<(usize, String, Vec<u8>)> = parts.drain(..).flatten().collect();
    out.sort_by_key(|f| f.0);
    out.into_iter()
        .map(|(_, name, bytes)| (name, bytes))
        .collect()
}

/// The scene whose rigs are restyled, relative to `assets/`.
pub const CUTOUT_SCENE: &str = "scenes/f1_m01_briefing.ron";
/// Where the restyled parts go, relative to `assets/`: one folder per character. The shipped
/// scene is not switched over to them (that is the Phase 12 work package).
pub const CUTOUT_DIR: &str = "scenes/restyle_v5";

/// The restyled cutscene parts: `(path under assets/, PNG bytes)`, per character in scene order,
/// per part in rig order, then its mouth shapes (`<part>_<letter>.png`).
///
/// # Panics
/// When the shipped scene does not load.
pub fn cutout_files() -> Vec<(String, Vec<u8>)> {
    use sf_cutscene::Art;
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let scene = sf_cutscene::load_file(&assets.join(CUTOUT_SCENE), None)
        .expect("the shipped briefing loads")
        .scene;
    let pal = palette::Palette::shipped();
    let m = &pal.factions["meridian"];
    let swatches = [
        m.paint,
        m.paint_light,
        m.paint2,
        m.paint2_shade,
        m.metal,
        m.accent,
    ];
    let shape = |art: &Art| -> Option<(cutout::Shape, [u8; 3])> {
        match art {
            Art::Image(_) => None,
            Art::Rect { w, h, color } => Some((
                cutout::Shape::Rect { w: *w, h: *h },
                [color.r, color.g, color.b],
            )),
            Art::RoundRect {
                w,
                h,
                radius,
                color,
            } => Some((
                cutout::Shape::RoundRect {
                    w: *w,
                    h: *h,
                    radius: *radius,
                },
                [color.r, color.g, color.b],
            )),
            Art::Circle { radius, color } => Some((
                cutout::Shape::Circle { radius: *radius },
                [color.r, color.g, color.b],
            )),
        }
    };
    let mut out = Vec::new();
    let mut add = |path: String, art: &Art| {
        if let Some((s, c)) = shape(art) {
            let (w, h, px) = cutout::draw(s, cutout::snap(c, &swatches));
            out.push((path, cutout::png(w, h, &px)));
        }
    };
    for ch in &scene.characters {
        for part in &ch.parts {
            add(
                format!("{CUTOUT_DIR}/{}/{}.png", ch.id, part.name),
                &part.art,
            );
            for (shape_id, art) in &part.mouth_shapes {
                add(
                    format!(
                        "{CUTOUT_DIR}/{}/{}_{}.png",
                        ch.id,
                        part.name,
                        shape_id.letter()
                    ),
                    art,
                );
            }
        }
    }
    out
}

/// Where the painted proof model goes, relative to the repository root (not part of set v5: nothing
/// in the game loads it).
pub const PAINTED_DIR: &str = "assets/source/vehicles_rust";

/// The painted proof model (WP11.12a): the Meridian heavy tank of set v5 geometry with a texture,
/// `(file name, bytes)`: the GLB and its base-colour atlas as a PNG.
pub fn painted_files() -> Vec<(String, Vec<u8>)> {
    let (model, p) = painted();
    vec![
        (format!("{}_painted.glb", model.stem), p.glb),
        (format!("{}_painted.png", model.stem), p.png),
    ]
}

/// The proof model and its painting, with the measured facts ([`paint::Stats`]).
pub fn painted() -> (kit::Model, paint::Painted) {
    let model = units::meridian_heavy_tank();
    let p = paint::paint(
        &model,
        &paint::Config::shipped().for_model("meridian_heavy_tank"),
    );
    (model, p)
}

/// Where the painted vehicles go (WP11.12b): a second art set beside set v5, holding only the
/// vehicles and vessels, with the file names of set v5. `unit_defs.ron` draws the roles with it.
pub const VEHICLES_DIR: &str = "assets/set_v6";

/// The models of set v5 that set v6 paints: every vehicle and vessel (the kit's wheeled, tracked,
/// hover and vessel recipes), sorted by stem. The heavy gun team (infantry) and the wrecks are not.
pub const VEHICLE_STEMS: [&str; 16] = [
    "meridian_amphibious_transport",
    "meridian_harvester",
    "meridian_heavy_tank",
    "meridian_light_tank",
    "meridian_light_transport",
    "meridian_repair_truck",
    "meridian_siege_artillery",
    "neutral_ferry",
    "neutral_supply_truck",
    "veyran_gunboat",
    "veyran_harvester",
    "veyran_heavy_tank",
    "veyran_light_tank",
    "veyran_repair_truck",
    "veyran_siege_artillery",
    "veyran_transport_truck",
];

/// One painted vehicle of set v6: the model of set v5 and its painting, named like the set v5 file.
pub struct Vehicle {
    pub model: kit::Model,
    pub painted: paint::Painted,
}

/// Every vehicle of [`VEHICLE_STEMS`] painted with [`paint::Config::for_model`]. The vehicles are
/// painted on a few threads (each uses threads of its own for the texels, which is fine), and
/// come back in stem order whichever thread finished first.
///
/// # Panics
/// When a stem is not a model of set v5.
pub fn vehicles() -> Vec<Vehicle> {
    let cfg = paint::Config::shipped();
    let mut all: Vec<kit::Model> = set::all()
        .into_iter()
        .filter(|m| VEHICLE_STEMS.contains(&m.stem.as_str()))
        .collect();
    assert_eq!(all.len(), VEHICLE_STEMS.len(), "every stem is a model");
    all.sort_by(|a, b| a.stem.cmp(&b.stem));
    // WP11.12h: the heavy tanks come from the vehicle kit (`v6::heavy_tank`), painted with its layers.
    all.into_iter()
        .map(|model| match v6::heavy_tank::style_of(&model.stem) {
            Some(style) => v6::heavy_tank::vehicle(style),
            // WP11.12j2: the light tanks, the siege artillery and the harvesters come from the kit as well.
            None => match v6::tracked::parts_of(&model.stem) {
                Some((kind, style)) => v6::tracked::vehicle(kind, style),
                // WP11.12k: the wheeled vehicles and the vessels come from the kit as well.
                None if v6::wheeled::parts_of(&model.stem).is_some() => {
                    v6::wheeled::vehicle(&model.stem)
                }
                None if v6::vessels::STEMS.contains(&model.stem.as_str()) => {
                    v6::vessels::vehicle(&model.stem)
                }
                None => {
                    let painted =
                        paint::paint_named(&model, &cfg.for_model(&model.stem), &model.stem);
                    Vehicle { model, painted }
                }
            },
        })
        .collect()
}
