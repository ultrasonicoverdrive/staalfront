//! Set v6, category `structures` (WP11.12l-0): the harness the concept structures are rebuilt on
//! (`docs/rules/structures_v6.md`). A structure is a **recipe** ([`Structure::build`]): a function of the level of
//! detail and the **wear** (0 whole, 1 damaged, 2 heavily damaged) that returns its body, its team candidates in the
//! order they are switched on, its anchors (`fx_*`, `light_*`) and its scars. The harness ([`states`]) makes every
//! state of it by fixed rules: finished, foundation (slab or earthwork), scaffolding, damaged, heavily damaged, and
//! the ruin ([`remains`], 11.14l-5); [`paint`] paints the finished model and its four states into one shared image.
//!
//! The records, their footprints and team aims and every rule of the states are `assets/design/structures_v6.ron`
//! ([`config`]). [`SET`] holds the structures built so far (the Meridian construction center, 11.12l-2; 11.12l-3..4 add the
//! rest); [`probe`] is the harness's own test structure.

pub mod advanced_defences;
pub mod barracks;
pub mod cloth;
pub mod config;
pub mod construction_center;
pub mod defence_tower;
pub mod geom;
pub mod ore_silo;
pub mod paint;
pub mod pieces;
pub mod power_plant;
pub mod probe;
pub mod radar;
pub mod refinery;
pub mod remains;
pub mod rubble_paint;
pub mod ruin;
pub mod shipyard;
pub mod states;
pub mod vehicle_factory;
pub mod veyran;
pub mod veyran_barracks;
pub mod veyran_bunker;
pub mod veyran_center;
pub mod veyran_factory;
pub mod veyran_power;
pub mod veyran_probe;
pub mod veyran_radar;
pub mod veyran_refinery;
pub mod veyran_shipyard;
pub mod veyran_silo;
pub mod yard;

use crate::kit::{Lod, Mat, Material, Mesh, P};
use crate::v6::kit::arch_config::ArchConfig;

pub use config::Config;

/// A faction of the structures (Meridian warm and rounded, Veyran cool and angular).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Faction {
    Meridian,
    Veyran,
}

impl Faction {
    /// The prefix of its file stems.
    pub fn name(self) -> &'static str {
        match self {
            Faction::Meridian => "meridian",
            Faction::Veyran => "veyran",
        }
    }
}

/// The palette of every structure: the kit's materials (`model_paint_arch.ron`) and then the structures' own
/// (`structures_v6.ron`), in that order.
pub struct Palette {
    pub materials: Vec<Material>,
    kit_len: usize,
    extra: Vec<String>,
}

impl Palette {
    /// The palette of the kit and the config.
    pub fn new(k: &ArchConfig, c: &Config) -> Self {
        let mut materials: Vec<Material> = k
            .materials
            .iter()
            .map(|m| Material {
                name: m.name.clone(),
                srgb: m.srgb,
            })
            .collect();
        let kit_len = materials.len();
        // The rubble's own materials last (a broken state lies in the pieces of `ruin.rs`).
        let extra = || c.materials.iter().chain(&c.ruin.materials);
        materials.extend(extra().map(|m| Material {
            name: m.name.clone(),
            srgb: m.srgb,
        }));
        Self {
            materials,
            kit_len,
            extra: extra().map(|m| m.name.clone()).collect(),
        }
    }

    /// The slot of `name` (a kit material or one of the config's).
    ///
    /// # Panics
    /// When there is none.
    pub fn mat(&self, name: &str) -> Mat {
        let i = self
            .materials
            .iter()
            .position(|m| m.name == name)
            .unwrap_or_else(|| panic!("structures: no material `{name}`"));
        Mat(i as u8)
    }

    /// The player colour.
    pub fn team(&self) -> Mat {
        self.mat(crate::kit::TEAM)
    }

    /// The config's materials (after the kit's).
    pub fn extra(&self) -> impl Iterator<Item = (Mat, &str)> {
        self.extra
            .iter()
            .enumerate()
            .map(|(i, n)| (Mat((self.kit_len + i) as u8), n.as_str()))
    }
}

/// What a recipe is given.
pub struct Ctx<'a> {
    pub k: &'a ArchConfig,
    pub c: &'a Config,
    pub pal: &'a Palette,
    pub lod: Lod,
    /// 0 whole, 1 damaged, 2 heavily damaged: the recipe opens its roofs (`RoofSpec.holes`) and breaks its fittings.
    pub wear: u8,
    /// Under construction (the scaffolding): the fittings are not in yet (shutters, glass, lamps, chimney pots) and a
    /// roof is bare rafters; the harness cuts the walls lower down.
    pub bare: bool,
}

/// A turning turret: `body > turret > barrel > muzzle`; meshes are in their node's own frame, the barrels rest
/// along `+x`.
#[derive(Clone, Debug, Default)]
pub struct Mount {
    /// The turret's foot in model space.
    pub at: P,
    pub turret: Mesh,
    /// The barrel joint from the turret's foot.
    pub barrel_at: P,
    pub barrel: Mesh,
    /// The muzzle from the barrel joint.
    pub muzzle_at: P,
}

/// What a recipe returns.
#[derive(Clone, Debug, Default)]
pub struct Built {
    /// The body in model space, no team colour.
    pub body: Mesh,
    /// Team candidates in the order the harness switches them on (all `team`); each is one panel.
    pub team: Vec<Mesh>,
    /// Anchors: `fx_*` (smoke, fire) and `light_*` (lamps; dropped by the heavily damaged state and the ruin).
    pub anchors: Vec<(String, P)>,
    /// Where the wear hit: centre and radius of every hole the recipe opened (soot and debris go there).
    pub scars: Vec<(P, i32)>,
    /// The middle of every volume of the body (a hut, a wing) on the ground: a cut wall's outside looks away from the
    /// nearest one. Empty: the middle of the body's hull.
    pub hearts: Vec<P>,
    /// The roof level the scaffolding and the breaks are cut from (mm); `None`: measured on the finished body
    /// ([`geom::roof_level`], the median height of its upward faces), which lands low when a yard of low things lies round
    /// the house.
    pub roof_level: Option<i32>,
    /// The ground boxes (low and high corner) of the volumes of the body, a house, a wing: the debris of a damaged
    /// state lies beside them and the rubble of a broken one inside them, never in a yard between. Empty: the hull of
    /// the body is the one volume.
    pub volumes: Vec<(P, P)>,
    /// The height of the ground the structure stands on (an apron): chunks of debris and rubble rest on it.
    pub ground: i32,
    /// What stands full height while the walls go up (the scaffolding only, never cut: the steel ribs of a vault, a
    /// stud frame and its rafters; WP11.12l-3). Empty for a recipe without.
    pub standing: Mesh,
    /// The materials of the rubble and debris chunks, in turn (the walls' own: brick, planks, sheet; WP11.12l-3).
    /// Empty: plaster, stone and tile.
    pub rubble: Vec<Mat>,
    /// The timber frame under each gable roof (WP11.14l-4): the damaged states show it where the roof is gone.
    pub frames: Vec<Frame>,
    /// What stands on a roof or before a wall as one thing (a dish, a radome, a flag pole): its foot and where its
    /// triangles lie in `body`. The blown-out corner of the damaged state never slices one: it stands whole, or it is
    /// gone where its foot is.
    pub fixtures: Vec<(P, std::ops::Range<usize>)>,
    /// The turret of a defence (the finished, damaged and heavily damaged states carry it); `None` for the rest.
    pub mount: Option<Mount>,
}

/// The timber frame of a gable roof.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The volume it stands on (`Built::volumes`).
    pub vol: usize,
    /// The ridge runs along x (0) or z (2).
    pub axis: usize,
    /// The heights of the wall tops, of the ridge and of the floor inside the walls.
    pub eave: i32,
    pub ridge: i32,
    pub floor: i32,
    /// How thick the walls are: the width of the top a break gives them.
    pub wall: i32,
    /// A barrel vault on steel ribs, not a gable on rafters.
    pub vault: bool,
    /// Whether a plank floor lies on the wall tops (a house with a loft).
    pub loft: bool,
}

/// One structure: faction, record id of `structures_v6.ron` and the recipe.
#[derive(Clone, Copy)]
pub struct Structure {
    pub faction: Faction,
    pub record: &'static str,
    pub build: fn(&Ctx) -> Built,
}

impl Structure {
    /// The file stem of the finished model.
    pub fn stem(&self) -> String {
        format!("{}_{}", self.faction.name(), self.record)
    }
}

/// The structures of the set, in file order: the Meridian construction center (11.12l-2), the vehicle factory and the
/// barracks (11.12l-3), the refinery (11.12l-4), the power plant, the radar and the ore silo (11.12l-5), and the Veyran
/// power plant (11.14v1), barracks (11.14v2), refinery (11.14v3), construction center (11.14v5), vehicle factory
/// (11.14v4) and radar (11.14v6), the ore silos and the two shipyards (11.14s1), the
/// Veyran bunker (11.14b1) and the two defence towers with the decoy (11.14t1) and
/// the two advanced defences (11.14t2).
pub const SET: [Structure; 22] = [
    construction_center::CONSTRUCTION_CENTER,
    vehicle_factory::VEHICLE_FACTORY,
    barracks::BARRACKS,
    refinery::REFINERY,
    power_plant::POWER_PLANT,
    radar::RADAR,
    ore_silo::ORE_SILO,
    veyran_power::VEYRAN_POWER,
    veyran_barracks::VEYRAN_BARRACKS,
    veyran_refinery::VEYRAN_REFINERY,
    veyran_center::VEYRAN_CENTER,
    veyran_factory::VEYRAN_FACTORY,
    veyran_radar::VEYRAN_RADAR,
    veyran_silo::VEYRAN_ORE_SILO,
    shipyard::SHIPYARD,
    veyran_shipyard::VEYRAN_SHIPYARD,
    veyran_bunker::VEYRAN_BUNKER,
    defence_tower::DEFENCE_TOWER,
    defence_tower::VEYRAN_DEFENCE_TOWER,
    defence_tower::DECOY_EMPLACEMENT,
    advanced_defences::ADVANCED_DEFENCES,
    advanced_defences::VEYRAN_ADVANCED_DEFENCES,
];

/// The five shared states of `s` and the image they are painted into at the config's side.
pub fn paint_structure(
    k: &ArchConfig,
    c: &Config,
    pal: &Palette,
    s: &Structure,
) -> (Vec<crate::kit::Model>, paint::PaintedSet) {
    let set = states::Setup { k, c, pal, s };
    let models = states::derive_all(&set);
    let spots: Vec<_> = states::State::SHARED
        .iter()
        .map(|&st| states::spots(&set, st))
        .collect();
    let painted = paint::paint_set(&models, &spots, c, c.paint.side);
    (models, painted)
}

thread_local! {
    static LISTING_PANES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The material of the Veyran window faces (they are dark openings in the models, not `arch_glass`).
fn window_mat_name() -> &'static str {
    if LISTING_PANES.with(std::cell::Cell::get) {
        "arch_glass"
    } else {
        "arch_dark"
    }
}

/// Where the window panes of the living states (finished, damaged, heavily damaged) of [`SET`] are, as the
/// text of `assets/config/window_panes.ron` (WP11.11r): the models are painted into one image each, so the glass
/// cannot be told from the file. Per model, one box per connected piece of `arch_glass` of level 0, in millimetres.
pub fn window_panes() -> String {
    let (k, c) = (ArchConfig::shipped(), Config::shipped());
    let pal = Palette::new(&k, &c);
    let mut text = String::from(
        "// Window panes per model (WP11.11r), written from the recipes: see docs/rules/light_look.md, \"Windows\".\n\
         // Do not edit; `SF_WRITE_PANES=1` on the test `window_panes_file_is_current` writes it again.\n\
         {\n",
    );
    LISTING_PANES.with(|f| f.set(true));
    for s in SET.iter() {
        let set = states::Setup {
            k: &k,
            c: &c,
            pal: &pal,
            s,
        };
        for state in [
            states::State::Finished,
            states::State::Damaged,
            states::State::Heavy,
        ] {
            let (body, _) = states::level(&set, state, crate::kit::Lod(0));
            let mut panes = pane_boxes(&body, pal.mat("arch_glass"));
            // Flat glass (skylights) is left out: only upright faces light (`sf_render::windows`).
            panes.retain(|(lo, hi)| lo[1] != hi[1]);
            if panes.is_empty() {
                continue;
            }
            text.push_str(&format!(
                "    \"set_v6/{}{}.glb\": [\n",
                s.stem(),
                state.suffix()
            ));
            for (lo, hi) in panes {
                text.push_str(&format!(
                    "        (({}, {}, {}), ({}, {}, {})),\n",
                    lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]
                ));
            }
            text.push_str("    ],\n");
        }
    }
    LISTING_PANES.with(|f| f.set(false));
    text.push_str("}\n");
    text
}

/// The bounding box of every connected piece of `mat` in `body` (pieces that share a corner are one), sorted.
fn pane_boxes(body: &crate::kit::Mesh, mat: crate::kit::Mat) -> Vec<([i32; 3], [i32; 3])> {
    let mut boxes: Vec<([i32; 3], [i32; 3], Vec<crate::kit::P>)> = Vec::new();
    for t in body.tris.iter().filter(|t| t.mat == mat) {
        let mut lo = t.v[0];
        let mut hi = t.v[0];
        let mut corners = t.v.to_vec();
        for v in t.v {
            for a in 0..3 {
                lo[a] = lo[a].min(v[a]);
                hi[a] = hi[a].max(v[a]);
            }
        }
        let mut i = 0;
        while i < boxes.len() {
            if boxes[i].2.iter().any(|c| corners.contains(c)) {
                let (l, h, more) = boxes.remove(i);
                for a in 0..3 {
                    lo[a] = lo[a].min(l[a]);
                    hi[a] = hi[a].max(h[a]);
                }
                corners.extend(more);
                i = 0;
            } else {
                i += 1;
            }
        }
        boxes.push((lo, hi, corners));
    }
    let mut out: Vec<_> = boxes.into_iter().map(|(l, h, _)| (l, h)).collect();
    out.sort_unstable();
    out
}

/// The files of this category: per structure of [`SET`], five glTF files (the finished model and its foundation,
/// scaffolding, damaged and heavily damaged states, [`states::State::SHARED`]) and the one PNG they all name
/// (`<stem>_basecolor.png`, written once: WP11.12l-3); and for a structure with a yard its cold ruin, one glTF file and
/// an image of its own ([`remains::paint_ruin`], WP11.14l-5).
pub fn files() -> Vec<(String, Vec<u8>)> {
    let (k, c) = (ArchConfig::shipped(), Config::shipped());
    let pal = Palette::new(&k, &c);
    SET.iter()
        .flat_map(|s| {
            let p = paint_structure(&k, &c, &pal, s).1;
            let mut out = p.glbs;
            out.push((p.png_name, p.png));
            if remains::has_yard(&c, s) {
                let set = states::Setup {
                    k: &k,
                    c: &c,
                    pal: &pal,
                    s,
                };
                let ruin = remains::paint_ruin(&set).1;
                out.extend(ruin.glbs);
                out.push((ruin.png_name, ruin.png));
            }
            out
        })
        .collect()
}
