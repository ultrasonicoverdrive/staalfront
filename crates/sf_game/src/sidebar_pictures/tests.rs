use super::*;
use crate::sidebar::{Catalog, Situation, Tab, model as build_model};
use crate::sidebar_view::{Setup, SidebarState, frame, frame_with_pictures};
use sf_data::money_look::MoneyLook;
use sf_data::sidebar_look::SidebarLook;
use sf_data::units::Model;
use sf_ui::{Texture, UiConfig, UiInput};

fn assets() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn load(faction: Faction, atlas: &mut Atlas) -> TilePictures {
    TilePictures::load(&assets(), &UnitDefs::embedded(), faction, atlas).unwrap()
}

/// Every role a faction can build whose model for that faction is a glTF file has its picture in
/// the atlas: 22 for Meridian, 25 for Veyran (47 files). The roles drawn as placeholder shapes keep
/// the coloured tile (none in the shipped definitions).
#[test]
fn every_buildable_role_with_a_model_has_its_picture() {
    let defs = UnitDefs::embedded();
    let look = SidebarLook::embedded();
    for (faction, n) in [(Faction::Meridian, 22), (Faction::Veyran, 25)] {
        let mut atlas = Atlas::default();
        let set = load(faction, &mut atlas);
        assert_eq!(set.len(), n, "{faction:?}");
        assert_eq!(set.faction(), faction);
        let catalog = Catalog::build(&defs, faction, &look, sf_sim::BuildSpeed::FULL);
        for e in catalog.entries() {
            let d = defs.units().iter().find(|d| d.id == e.id).unwrap();
            let glb = matches!(d.model_for(Some(faction)), Model::Glb(_));
            assert_eq!(set.sprite(e.kind).is_some(), glb, "{faction:?} {}", e.id);
            assert!(
                glb,
                "{faction:?} {}: every buildable role has a model today",
                e.id
            );
        }
    }
}

/// The atlas holds each role's own file: the texels of a sprite are the top half of
/// `<role>_<faction>_60x44.png`, its mask the bottom half; no two roles share texels.
#[test]
fn each_sprite_holds_its_own_roles_picture() {
    let defs = UnitDefs::embedded();
    let mut atlas = Atlas::default();
    let set = load(Faction::Veyran, &mut atlas);
    let texels = |r: AtlasRect| -> Vec<u8> {
        let mut v = Vec::new();
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                v.extend_from_slice(&atlas.texel(x, y));
            }
        }
        v
    };
    let mut seen = Vec::new();
    for role in ["heavy_tank", "rocket_trooper", "power_plant", "gunboat"] {
        let kind = Kind(defs.kind_of(role).unwrap());
        let s = set.sprite(kind).unwrap();
        assert_eq!((s.color.w, s.color.h), (60, 44));
        let file = assets().join(format!("ui/pictures/{role}_veyran_60x44.png"));
        let img = sf_render::image::read_png(&file).unwrap();
        let half = img.pixels.len() / 2;
        assert_eq!(texels(s.color), img.pixels[..half], "{role}: picture");
        assert_eq!(texels(s.mask), img.pixels[half..], "{role}: mask");
        seen.push(texels(s.color));
    }
    for (i, a) in seen.iter().enumerate() {
        assert!(
            seen[i + 1..].iter().all(|b| b != a),
            "two roles share a picture"
        );
    }
}

/// The atlas room the pictures take: two sprites of 60 x 44 (with their 1 px margin 62 x 46) per
/// picture, 47 pictures for both factions: 268,088 texels, 1,072,352 bytes at RGBA8. In a fresh
/// atlas both sets fit at most 1024 rows (2 MiB of VRAM at the atlas's 512 width, `sf_ui::atlas`);
/// the game loads one faction at a time (the local player's), a second only when a match with the
/// other faction starts.
#[test]
fn the_atlas_room_of_the_pictures_is_pinned() {
    let mut atlas = Atlas::default();
    let before = atlas.height();
    let m = load(Faction::Meridian, &mut atlas);
    let after_one = atlas.height();
    let v = load(Faction::Veyran, &mut atlas);
    let sprites = (m.len() + v.len()) * 2;
    assert_eq!(sprites, 94);
    let pad = 2 * sf_ui::atlas::PAD as usize;
    let texels = sprites * (60 + pad) * (44 + pad);
    assert_eq!(texels, 268_088);
    assert_eq!(texels * 4, 1_072_352);
    let vram = |h: u32| u64::from(sf_ui::atlas::WIDTH) * u64::from(h) * 4;
    assert!(atlas.height() <= 1024, "rows {}", atlas.height());
    assert!(
        vram(atlas.height()) <= 4 << 20,
        "{} bytes",
        vram(atlas.height())
    );
    println!(
        "atlas rows: {before} empty, {after_one} with Meridian, {} with both; {} bytes",
        atlas.height(),
        vram(atlas.height())
    );
    // As in the game: the UI's own atlas (the skin), the 24 cursors, then one faction's pictures.
    let mut ui = Ui::new(UiConfig::default());
    sf_ui::CursorSet::load(&assets().join("ui/cursors"), ui.atlas_mut()).unwrap();
    let with_cursors = ui.atlas().height();
    load(Faction::Veyran, ui.atlas_mut());
    let game = ui.atlas().height();
    println!(
        "game atlas rows: {with_cursors} with the skin and cursors, {game} with Veyran's pictures"
    );
    assert!(game <= 1024, "rows {game}");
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

/// A picture is drawn at its own size times the UI scale at most, smaller when the well is, centred.
#[test]
fn the_picture_fits_its_well() {
    let well = Rect::new(10.0, 20.0, 114.0, 46.0);
    assert_eq!(
        picture_rect(well, (60, 44), 1.0),
        Rect::new(37.0, 21.0, 60.0, 44.0)
    );
    let big = Rect::new(0.0, 0.0, 228.0, 92.0);
    assert_eq!(
        picture_rect(big, (60, 44), 2.0),
        Rect::new(54.0, 2.0, 120.0, 88.0)
    );
    let small = Rect::new(0.0, 0.0, 30.0, 40.0);
    assert_eq!(
        picture_rect(small, (60, 44), 1.0),
        Rect::new(0.0, 9.0, 30.0, 22.0)
    );
}

struct Shot {
    quads: usize,
    batches: Vec<Texture>,
    /// The vertex colours of the quads drawn from the sprites, one per quad.
    sprite_colors: Vec<[u8; 4]>,
    items: usize,
    labels: usize,
}

/// One frame of the sidebar (the game's own `frame_with_pictures`) on the structures tab of a
/// Meridian player with everything standing.
fn shot(pictures: Option<Pictures<'_>>) -> Shot {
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
    let mut ui = Ui::new(UiConfig::default());
    let input = UiInput::default();
    ui.begin_frame(input, (1600, 900), 1.0);
    let mut state = SidebarState::default();
    match pictures {
        Some(p) => frame_with_pictures(&mut ui, &input, &mut state, &model, &setup, Some(p)),
        None => frame(&mut ui, &input, &mut state, &model, &setup),
    };
    let list = ui.draw_list();
    let mut sprite_colors = Vec::new();
    for b in &list.batches {
        if b.texture == Texture::Sprites {
            for q in (b.start..b.end).step_by(6) {
                let v = list.indices[q as usize] as usize;
                sprite_colors.push(list.vertices[v].color);
            }
        }
    }
    let lay = crate::sidebar_layout::layout(ui.screen(), 1.0, &look, 4.0, true);
    let items = model.items.len().min(lay.visible_slots());
    let labels = model.items[..items]
        .iter()
        .map(|i| {
            i.picture
                .label
                .chars()
                .filter(|c| !c.is_whitespace())
                .count()
        })
        .sum();
    Shot {
        quads: list.quad_count(),
        batches: list.batches.iter().map(|b| b.texture).collect(),
        sprite_colors,
        items,
        labels,
    }
}

/// With the pictures, each item's well shows its picture and its tinted mask (two quads) instead of
/// the coloured tile and the short name: no label is drawn over a picture. The pictures cost two
/// batches in all (one run of sprites between the tiles and what lies over them), not two per item.
#[test]
fn the_sidebar_draws_the_pictures_instead_of_the_coloured_tiles() {
    let mut ui = Ui::new(UiConfig::default());
    let set = load(Faction::Meridian, ui.atlas_mut());
    let tint = Color(191, 47, 47, 255);
    let without = shot(None);
    let with = shot(Some(Pictures { set: &set, tint }));
    let n = with.items;
    assert_eq!(n, 10, "the structures tab of a Meridian player");
    assert!(without.sprite_colors.is_empty());
    assert_eq!(with.sprite_colors.len(), 2 * n);
    // Each item: its picture in white, then its mask in the tint.
    for pair in with.sprite_colors.chunks(2) {
        assert_eq!(pair[0], Color::WHITE.to_array());
        assert_eq!(pair[1], tint.to_array());
    }
    // The well fill and the label's glyphs are gone, the two sprite quads came.
    assert_eq!(with.quads, without.quads - n - without.labels + 2 * n);
    let sprite_runs = with
        .batches
        .iter()
        .filter(|t| **t == Texture::Sprites)
        .count();
    assert_eq!(sprite_runs, 1, "{:?}", with.batches);
    assert_eq!(with.batches.len(), without.batches.len() + 2);
}
