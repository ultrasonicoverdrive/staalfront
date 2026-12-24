use super::*;
use crate::sidebar::{Catalog, Situation, Tab, model as build_model};
use crate::sidebar_view::{Setup, SidebarState, frame, frame_with_pictures};
use sf_data::money_look::MoneyLook;
use sf_data::sidebar_look::SidebarLook;
use sf_data::units::Model;
use sf_ui::{Texture, UiConfig, UiInput};

const FACTIONS: [Faction; 2] = [Faction::Meridian, Faction::Veyran];

fn assets() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn load(ui: &mut Ui) -> PictureSet {
    PictureSet::load(&assets(), ui).unwrap()
}

/// Every role a faction can build has its own picture in the array: 22 for Meridian and 25 for Veyran,
/// one layer each, of the master's size.
#[test]
fn every_buildable_role_with_a_model_has_its_picture() {
    let defs = UnitDefs::embedded();
    let look = SidebarLook::embedded();
    let mut ui = Ui::new(UiConfig::default());
    let set = load(&mut ui);
    assert_eq!((set.len(), ui.pictures().len()), (47, 47));
    assert_eq!(set.size(), (240, 176));
    assert_eq!(ui.pictures().size(), (240, 176));
    let mut seen = std::collections::BTreeSet::new();
    for (faction, n) in FACTIONS.into_iter().zip([22, 25]) {
        let own = set
            .layers
            .iter()
            .filter(|((f, _), _)| Some(*f) == rank(faction));
        assert_eq!(own.count(), n, "{faction:?}");
        let catalog = Catalog::build(&defs, faction, &look, sf_sim::BuildSpeed::FULL);
        for e in catalog.entries() {
            let d = defs.units().iter().find(|d| d.id == e.id).unwrap();
            assert!(matches!(d.model_for(Some(faction)), Model::Glb(_)));
            let layer = set.layer(faction, e.kind).expect("a picture");
            assert!(seen.insert(layer), "{faction:?} {} shares a picture", e.id);
        }
    }
}

/// A layer is the role's own file with its mask folded in, texel by texel.
#[test]
fn each_layer_holds_its_own_roles_picture() {
    let defs = UnitDefs::embedded();
    let mut ui = Ui::new(UiConfig::default());
    let set = load(&mut ui);
    let ground = material().tile.paint[0].1;
    for role in ["heavy_tank", "rocket_trooper", "power_plant", "gunboat"] {
        let kind = Kind(defs.kind_of(role).unwrap());
        let layer = set.layer(Faction::Veyran, kind).unwrap();
        let file = assets().join(format!("ui/pictures/{role}_veyran_240x176.png"));
        let img = sf_render::image::read_png(&file).unwrap();
        let want = layer_of(&img.pixels, ground);
        assert!(
            ui.pictures().layer(usize::from(layer)) == Some(&want[..]),
            "{role}"
        );
    }
}

#[test]
fn the_mask_goes_into_alpha_and_its_light_into_the_colour() {
    let ground = Color(10, 20, 30, 255);
    // Four texels, the picture over the mask: plain; team colour; half of each; open ground.
    let picture = [
        [100, 110, 120, 255],
        [1, 1, 1, 255],
        [100, 100, 100, 255],
        [9, 9, 9, 0],
    ];
    let mask = [
        [0, 0, 0, 0],
        [200, 190, 180, 255],
        [200, 200, 200, 128],
        [0; 4],
    ];
    let bytes: Vec<u8> = picture.into_iter().chain(mask).flatten().collect();
    let out = layer_of(&bytes, ground);
    let texels: Vec<&[u8]> = out.chunks(4).collect();
    assert_eq!(texels[0], [100, 110, 120, 0]);
    assert_eq!(texels[1], [200, 190, 180, 255]);
    assert_eq!(texels[2], [150, 150, 150, 128]);
    assert_eq!(texels[3], [10, 20, 30, 0]);
}

/// Something captured shows the other faction's picture; a neutral thing has none.
#[test]
fn a_role_of_the_other_faction_shows_its_picture_and_neutral_has_none() {
    let mut ui = Ui::new(UiConfig::default());
    let set = load(&mut ui);
    let of = |f: Faction| -> Vec<Kind> {
        let own = set.layers.iter().filter(|((g, _), _)| Some(*g) == rank(f));
        own.map(|((_, k), _)| *k).collect()
    };
    let (m, v) = (of(Faction::Meridian), of(Faction::Veyran));
    let only = v.iter().find(|k| !m.contains(k)).expect("a role of one");
    assert_eq!(
        set.layer(Faction::Meridian, *only),
        set.layer(Faction::Veyran, *only)
    );
    let both = m.iter().find(|k| v.contains(k)).expect("a role of both");
    assert_ne!(
        set.layer(Faction::Meridian, *both),
        set.layer(Faction::Veyran, *both)
    );
    assert_eq!(set.layer(Faction::Neutral, *both), None);
    assert_eq!(set.layer(Faction::Meridian, Kind(u16::MAX)), None);
}

/// The pictures are not in the atlas any more: loading them neither grows nor writes it.
#[test]
fn the_pictures_take_no_room_in_the_atlas() {
    let mut ui = Ui::new(UiConfig::default());
    let before = (ui.atlas().height(), ui.atlas().revision());
    load(&mut ui);
    assert_eq!((ui.atlas().height(), ui.atlas().revision()), before);
}

/// WP11.17m-6: each picture has its own upright portrait, the file of its role with the mask folded in; a set whose
/// portraits cannot be read is a set all the same, and says so.
#[test]
fn every_picture_has_its_own_portrait() {
    let defs = UnitDefs::embedded();
    let mut ui = Ui::new(UiConfig::default());
    let set = load(&mut ui);
    assert_eq!(set.missing_portrait(), None);
    let ground = material().tile.paint[0].1;
    let mut seen = std::collections::BTreeSet::new();
    for e in &Manifest::embedded().pictures {
        let kind = Kind(defs.kind_of(&e.role).unwrap());
        let layer = set.layer(e.faction, kind).unwrap();
        let file = assets().join("ui/pictures").join(e.file_of((225, 303)));
        let png = sf_render::image::read_png(&file).unwrap();
        assert_eq!((png.width, png.height), (225, 606));
        let own = set.portrait(layer).unwrap();
        assert!(own == layer_of(&png.pixels, ground), "{file:?}");
        assert!(seen.insert(own), "{file:?} is another one's too");
        assert_eq!(set.portrait_height(layer, 150.0), Some(202.0));
        assert_eq!(set.portrait_height(layer, 72.0), Some(97.0));
        let focus = f32::from(e.focus_pct) / 100.0;
        assert_eq!(set.portrait_focus(layer), focus, "{file:?}");
    }
    assert_eq!(seen.len(), 47);
    assert_eq!(set.portrait(47), None);

    // The cards alone in a root of their own.
    let root = std::env::temp_dir().join(format!("sf-portraits-{}", std::process::id()));
    std::fs::create_dir_all(root.join("ui/pictures")).unwrap();
    for e in &Manifest::embedded().pictures {
        let card = Path::new("ui/pictures").join(e.file_of((240, 176)));
        std::fs::copy(assets().join(&card), root.join(&card)).unwrap();
    }
    let set = PictureSet::load(&root, &mut ui);
    std::fs::remove_dir_all(&root).unwrap();
    let set = set.unwrap();
    assert_eq!((set.len(), set.portrait(0)), (47, None));
    assert_eq!(set.portrait_height(0, 150.0), None);
    let why = set.missing_portrait().unwrap();
    assert!(why.contains("225x303"), "{why}");
}

/// A root without the files: the error names the file, and the array stays as it was.
#[test]
fn a_set_that_cannot_be_read_leaves_the_array_alone() {
    let mut ui = Ui::new(UiConfig::default());
    load(&mut ui);
    let revision = ui.pictures().revision();
    let error = PictureSet::load(Path::new("nowhere"), &mut ui).unwrap_err();
    assert!(error.contains("240x176"), "{error}");
    assert_eq!(
        (ui.pictures().revision(), ui.pictures().len()),
        (revision, 47)
    );
}

/// The team area takes the player's colour as the world's light mutes it (`Lighting::mute_team`):
/// with the shipped `day` light (saturation 0.9, value 0.95) a red player is a little greyer and
/// darker; a light that does not mute leaves the colour as it is.
#[test]
fn the_tint_is_the_muted_player_colour() {
    let lights = sf_data::light_look::LightLook::embedded();
    let day = lights.preset("day").unwrap().light;
    assert_eq!(tint([200, 40, 40], &day), Color(189, 50, 50, 255));
    let neutral = lights.preset("neutral").unwrap().light;
    assert_eq!(tint([200, 40, 40], &neutral), Color(200, 40, 40, 255));
}

struct Shot {
    /// Place and vertex colour of every picture quad.
    pictures: Vec<(Rect, [u8; 4])>,
    texts: Vec<(String, Rect)>,
    /// Per shown item: its kind, its name for people, its price and its tile.
    tiles: Vec<(Kind, String, u32, Rect)>,
}

/// One frame of the deck (the game's own `frame_with_pictures`) on the structures tab of a
/// Meridian player with everything standing, in a 1920 x 1080 window.
fn shot(ui: &mut Ui, pictures: Option<Pictures<'_>>) -> Shot {
    let defs = UnitDefs::embedded();
    let look = SidebarLook::embedded();
    let money = MoneyLook::embedded();
    let catalog = Catalog::build(&defs, Faction::Meridian, &look, sf_sim::BuildSpeed::FULL);
    let mut standing: Vec<Kind> = catalog.entries().iter().map(|e| e.kind).collect();
    standing.push(Kind(defs.kind_of("construction_center").unwrap()));
    standing.sort();
    let sit = Situation {
        standing,
        anchor: true,
        credits: Some(10_000),
        ..Situation::default()
    };
    let model = build_model(&catalog, &sit, Tab::Structures, None, None, &look);
    let setup = Setup {
        look: &look,
        money: &money,
        edge_band_px: 4.0,
        minimap: true,
    };
    ui.record_texts();
    let input = UiInput::default();
    ui.begin_frame(input, (1920, 1080), 1.0);
    let mut state = SidebarState::default();
    match pictures {
        Some(p) => frame_with_pictures(ui, &input, &mut state, &model, &setup, Some(p)),
        None => frame(ui, &input, &mut state, &model, &setup),
    };
    let lay = crate::sidebar_layout::layout(ui.screen(), 1.0, 4.0, true);
    let items = model.items.len().min(lay.visible_slots());
    let tiles = (0..items)
        .map(|n| {
            let item = &model.items[n];
            let name = crate::production_view::sentence(&item.name);
            (item.kind, name, item.cost, lay.slot(n))
        })
        .collect();
    let list = ui.draw_list();
    let pictures = (0..list.quad_count())
        .map(|q| list.quad_vertices(q))
        .filter(|v| v[0].texture() == Texture::Picture)
        .map(|v| {
            let (a, b) = (v[0].pos, v[2].pos);
            let rect = Rect::new(a[0], a[1], b[0] - a[0], b[1] - a[1]);
            (rect, v[0].color)
        })
        .collect();
    Shot {
        pictures,
        texts: ui.texts().map(|(t, r)| (t.to_owned(), r)).collect(),
        tiles,
    }
}

const TINT: Color = Color(191, 47, 47, 255);

/// A picture fills its tile, one quad each, in the player's tint; the price stands in the upper right corner
/// of every tile and the name along its foot, both inside it.
#[test]
fn a_picture_fills_its_tile_and_the_price_and_the_name_stand_on_it() {
    let mut ui = Ui::new(UiConfig::default());
    let set = load(&mut ui);
    let with = shot(
        &mut ui,
        Some(Pictures {
            set: &set,
            faction: Faction::Meridian,
            tint: TINT,
        }),
    );
    assert!(with.tiles.len() > 5, "more than one row");
    assert_eq!(with.pictures.len(), with.tiles.len());
    for ((rect, color), (kind, name, cost, tile)) in with.pictures.iter().zip(&with.tiles) {
        assert_eq!(*color, TINT.to_array(), "{kind:?}");
        assert!(rect.x >= tile.x && rect.right() <= tile.right());
        assert!(rect.w >= tile.w - 2.0 && rect.h >= tile.h - 2.0, "{kind:?}");
        let text = |what: &str| {
            let on = |b: &Rect| tile.contains(b.x, b.y);
            let hit = with.texts.iter().find(|(t, b)| t == what && on(b));
            hit.unwrap_or_else(|| panic!("{kind:?}: no {what}")).1
        };
        let (name, cost) = (text(name), text(&cost.to_string()));
        assert!(name.right() <= tile.right() && cost.right() <= tile.right());
        assert!(name.y > tile.center().1 && name.y < tile.bottom());
        assert!(cost.x > tile.center().0 && cost.bottom() < tile.center().1);
    }
    // Without the pictures none is drawn.
    let without = shot(&mut ui, None);
    assert!(without.pictures.is_empty());
}

/// A set without one role's picture draws that item as a coloured tile; the others show theirs.
#[test]
fn a_set_without_one_role_draws_that_tile_coloured() {
    let defs = UnitDefs::embedded();
    let mut manifest = Manifest::embedded();
    manifest.pictures.retain(|e| e.role != "power_plant");
    let mut ui = Ui::new(UiConfig::default());
    let set = PictureSet::load_in(&assets(), &manifest, &defs, &mut ui).unwrap();
    let plant = Kind(defs.kind_of("power_plant").unwrap());
    assert_eq!(set.layer(Faction::Meridian, plant), None);
    let pictures = Pictures {
        set: &set,
        faction: Faction::Meridian,
        tint: TINT,
    };
    let with = shot(&mut ui, Some(pictures));
    assert_eq!(with.pictures.len(), with.tiles.len() - 1);
    let (_, _, _, tile) = with.tiles.iter().find(|(k, ..)| *k == plant).unwrap();
    assert!(with.pictures.iter().all(|(r, _)| !tile.contains(r.x, r.y)));
}
