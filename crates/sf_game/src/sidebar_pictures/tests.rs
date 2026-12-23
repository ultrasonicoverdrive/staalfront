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

/// The atlas holds each role's own file: the texels of a sprite are the top half of the master
/// `<role>_<faction>_240x176.png` filtered down to 60 x 44 by `sf_data::pictures::filter` (the very
/// function the loader uses), its mask the bottom half; no two roles share texels.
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
        let file = assets().join(format!("ui/pictures/{role}_veyran_240x176.png"));
        let img = sf_render::image::read_png(&file).unwrap();
        let half = img.pixels.len() / 2;
        let down = |px: &[u8]| sf_data::pictures::filter::box_filter(px, 240, 176, 60, 44);
        assert_eq!(
            texels(s.color),
            down(&img.pixels[..half]),
            "{role}: picture"
        );
        assert_eq!(texels(s.mask), down(&img.pixels[half..]), "{role}: mask");
        seen.push(texels(s.color));
    }
    for (i, a) in seen.iter().enumerate() {
        assert!(
            seen[i + 1..].iter().all(|b| b != a),
            "two roles share a picture"
        );
    }
}

/// S5 of the first review: the pictures the game shows at 60 x 44 against the 60 x 44 files the
/// generator committed. The two are not the same bytes: the generator filters its own drawing
/// (960 x 704) and bakes the outline, the shadow and the infantry glyph at the final size, the game
/// filters the finished 240 x 176 master. Compared as they are seen, laid over the tile's back.
#[test]
fn the_game_s_60x44_is_the_generator_s_60x44_to_the_eye() {
    let defs = UnitDefs::embedded();
    let back = SidebarLook::embedded().colors.tile_back;
    let back = [back.0, back.1, back.2];
    let seen = |p: &[u8]| -> [f32; 3] {
        let a = f32::from(p[3]) / 255.0;
        std::array::from_fn(|c| f32::from(p[c]) * a + f32::from(back[c]) * (1.0 - a))
    };
    let (mut worst, mut nearest_other) = (0.0f32, f32::INFINITY);
    for faction in [Faction::Meridian, Faction::Veyran] {
        let mut atlas = Atlas::default();
        let set = load(faction, &mut atlas);
        let manifest = Manifest::embedded();
        let files: Vec<(Kind, Vec<u8>)> = entries(&manifest, &defs, faction)
            .unwrap()
            .into_iter()
            .map(|(kind, e)| {
                let file = assets().join(PICTURE_DIR).join(e.file_of((60, 44)));
                let img = sf_render::image::read_png(&file).unwrap();
                assert_eq!((img.width, img.height), (60, 88), "{}", file.display());
                (kind, img.pixels)
            })
            .collect();
        // The mean difference per channel between the game's picture of one role and a file.
        let mean = |kind: Kind, file: &[u8]| -> f32 {
            let r = set.sprite(kind).unwrap().color;
            assert_eq!((r.w, r.h), (60, 44));
            let mut sum = 0.0;
            for (i, p) in file.chunks_exact(4).take(60 * 44).enumerate() {
                let (x, y) = (i as u32 % 60, i as u32 / 60);
                let (g, f) = (seen(&atlas.texel(r.x + x, r.y + y)), seen(p));
                sum += (0..3).map(|c| (g[c] - f[c]).abs()).sum::<f32>();
            }
            sum / (60.0 * 44.0 * 3.0)
        };
        for (kind, file) in &files {
            let own = mean(*kind, file);
            assert!(own < GENERATOR_DIFF, "{faction:?} {kind:?}: {own}");
            // Of all the faction's files the role's own is the nearest.
            for (other, file) in files.iter().filter(|(k, _)| k != kind) {
                let far = mean(*kind, file);
                assert!(far > own, "{faction:?} {kind:?} looks like {other:?}");
                nearest_other = nearest_other.min(far);
            }
            worst = worst.max(own);
        }
    }
    println!("largest mean difference {worst}, nearest file of another role {nearest_other}");
}

/// The mean difference (sRGB levels per channel) the test above allows. Measured: 7.32 at most, most
/// of it the outline and the shadow, which the generator draws one pixel wide at each final size.
const GENERATOR_DIFF: f32 = 8.0;

/// The atlas room the pictures take (WP11.17i, fix round): one block of the whole width, 342 rows for
/// both sizes of a 1080p window, whichever faction's set is in it. In the game the skin and the 24
/// cursors fill 128 rows, the pictures' block makes that 512; the minimap's slot stands beside them
/// in the 1024 rows the HUD reserves.
#[test]
fn the_atlas_room_of_the_pictures_is_pinned() {
    assert_eq!((SMALL_ROWS, LARGE_ROWS, BLOCK_WIDTH), (342, 838, 1022));
    let mut atlas = Atlas::default();
    let mut room = PictureRoom::default();
    let mut put = |atlas: &mut Atlas, faction, size| {
        TilePictures::load_in(
            &assets(),
            &Manifest::embedded(),
            &UnitDefs::embedded(),
            faction,
            atlas,
            &mut room,
            size,
        )
        .unwrap()
    };
    assert_eq!(atlas.height(), 128);
    let revision = atlas.revision();
    assert_eq!(put(&mut atlas, Faction::Meridian, (60, 44)).len(), 22);
    assert_eq!(atlas.height(), 512);
    assert!(atlas.revision() <= revision + 2, "one write and one growth");
    // The other faction and the other size go into the same room.
    assert_eq!(put(&mut atlas, Faction::Veyran, (52, 38)).len(), 25);
    assert_eq!(atlas.height(), 512);
    let mut ui = Ui::new(UiConfig::default());
    sf_ui::CursorSet::load(&assets().join("ui/cursors"), ui.atlas_mut()).unwrap();
    let with_cursors = ui.atlas().height();
    load(Faction::Veyran, ui.atlas_mut());
    assert_eq!((with_cursors, ui.atlas().height()), (128, 512));
}

/// Which block a well goes to and how large its pictures are there (50 bitmaps, Veyran's 25 roles).
#[test]
fn a_well_gets_its_own_size_until_the_large_block_is_full() {
    let n = 50;
    // 1080p at UI scale 1, 1.25, 1.5; 1440p at 1.5: the small block, 1:1.
    for size in [(52, 38), (60, 44), (65, 48), (78, 57), (90, 66)] {
        assert_eq!(fit(SMALL_ROWS, n, size), size);
    }
    // 1440p and 4K at UI scale 2: the large block, 1:1.
    for size in [(104, 76), (120, 88), (140, 102)] {
        assert_ne!(fit(SMALL_ROWS, n, size), size);
        assert_eq!(fit(LARGE_ROWS, n, size), size);
    }
    // 4K at 4: the largest size of the same shape that fits; drawn 1.5 times larger.
    assert_eq!(fit(LARGE_ROWS, n, (208, 152)), (141, 103));
}

/// D2 of the first review: the wells of windows from 780 x 440 to 4K at UI scales up and down, both
/// factions: every step ends with the whole set at the size of the well (or the largest that fits),
/// and the atlas takes two blocks in all, however many steps there are.
#[test]
fn a_sweep_of_sizes_always_ends_with_the_pictures_in_the_same_room() {
    let defs = UnitDefs::embedded();
    let manifest = Manifest::embedded();
    let mut atlas = Atlas::default();
    atlas.reserve_height(1024);
    let mut room = PictureRoom::default();
    let up = [
        (52, 38),
        (60, 44),
        (66, 48),
        (78, 57),
        (90, 66),
        (104, 76),
        (120, 88),
        (144, 106),
        (208, 152),
    ];
    let mut blocks = None;
    for round in 0..2 {
        for (i, asked) in up.into_iter().chain(up.into_iter().rev()).enumerate() {
            let faction = [Faction::Veyran, Faction::Meridian][(i + round) % 2];
            let set = TilePictures::load_in(
                &assets(),
                &manifest,
                &defs,
                faction,
                &mut atlas,
                &mut room,
                asked,
            )
            .unwrap_or_else(|e| panic!("{asked:?} round {round}: {e}"));
            assert_eq!(set.asked(), asked);
            assert_eq!(set.len(), if faction == Faction::Veyran { 25 } else { 22 });
            if asked.0 <= 120 {
                assert_eq!(set.size(), asked, "1:1");
            }
            // No two sprites share texels, all lie in the atlas.
            let rects: Vec<AtlasRect> = set
                .slots
                .iter()
                .flat_map(|s| [s.sprite.color, s.sprite.mask])
                .collect();
            for (k, a) in rects.iter().enumerate() {
                assert!(a.x + a.w < atlas.width() && a.y + a.h < atlas.height());
                assert!(rects[k + 1..].iter().all(|b| {
                    a.x + a.w < b.x || b.x + b.w < a.x || a.y + a.h < b.y || b.y + b.h < a.y
                }));
            }
        }
        // After the first round the room never changes again.
        assert!(room.small.is_some() && room.large.is_some());
        assert_eq!(*blocks.get_or_insert(room), room);
    }
    // Room for text is left: a third block of 400 rows still fits.
    assert!(atlas.alloc(BLOCK_WIDTH, 400).is_some());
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

/// A picture fills the well it was made for; the loader makes it at the well's exact size, so that is
/// 1:1 (`hud::tests::the_pictures_follow_the_size_of_the_well` checks the quads of the game's frame).
#[test]
fn a_picture_and_its_mask_fill_the_well() {
    let mut ui = Ui::new(UiConfig::default());
    let set = load(Faction::Meridian, ui.atlas_mut());
    let sprite = set.slots[0].sprite;
    let well = Rect::new(100.0, 200.0, 60.0, 44.0);
    draw(&mut ui, well, sprite, Color(1, 2, 3, 255));
    let list = ui.draw_list();
    assert_eq!(list.quad_count(), 2);
    for q in 0..2 {
        let v = list.quad_vertices(q);
        assert_eq!(v[0].pos, [100.0, 200.0]);
        assert_eq!(v[2].pos, [160.0, 244.0]);
    }
}

struct Shot {
    quads: usize,
    /// The first vertex colour of every quad that is not a sprite.
    colors: Vec<[u8; 4]>,
    /// The boxes of the texts drawn.
    texts: Vec<Rect>,
    /// Per shown item: its kind, its tile and its picture well.
    tiles: Vec<(Kind, Rect, Rect)>,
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
    let texts = ui.text_boxes().to_vec();
    let lay = crate::sidebar_layout::layout(ui.screen(), 1.0, 4.0, true);
    let items = model.items.len().min(lay.visible_slots());
    let tiles = (0..items)
        .map(|n| {
            let tile = lay.slot(n);
            (
                model.items[n].kind,
                tile,
                crate::sidebar_view::picture_rect(&lay, tile),
            )
        })
        .collect();
    let list = ui.draw_list();
    let mut sprite_colors = Vec::new();
    let mut colors = Vec::new();
    for q in 0..list.quad_count() {
        let v = list.quad_vertices(q)[0];
        if v.texture() == Texture::Sprites {
            sprite_colors.push(v.color);
        } else {
            colors.push(v.color);
        }
    }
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
        colors,
        texts,
        tiles,
        sprite_colors,
        items,
        labels,
    }
}

/// With the pictures, each item's well shows its picture and its tinted mask (two quads) instead of
/// the coloured tile; no label is drawn over a picture (the name is in the tooltip). A picture costs
/// no draw call of its own since WP11.17g (`gpu::hud_draw_calls` pins 1 for the whole HUD).
#[test]
fn the_sidebar_draws_the_pictures_instead_of_the_coloured_tiles() {
    let mut ui = Ui::new(UiConfig::default());
    let set = load(Faction::Meridian, ui.atlas_mut());
    let tint = Color(191, 47, 47, 255);
    let without = shot(None);
    let with = shot(Some(Pictures { set: &set, tint }));
    let n = with.items;
    assert!(
        n > 8,
        "the structures tab fills more than one row of the deck: {n}"
    );
    assert!(without.sprite_colors.is_empty());
    assert_eq!(with.sprite_colors.len(), 2 * n);
    // Each item: its picture in white, then its mask in the tint.
    for pair in with.sprite_colors.chunks(2) {
        assert_eq!(pair[0], Color::WHITE.to_array());
        assert_eq!(pair[1], tint.to_array());
    }
    // The well fill and the label's glyphs are gone, the two sprite quads came.
    assert!(without.labels > 0);
    assert_eq!(with.quads, without.quads - n - without.labels + 2 * n);
}

fn meets(a: Rect, b: Rect) -> bool {
    a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
}

/// WP11.17i: a tile is 60 px wide and has no room for the item's name beside the price: an idle
/// tile's strip holds the price only, with a picture and without; the name is the tooltip's. No
/// text lies over a picture.
#[test]
fn a_pictured_tile_has_only_its_price_in_the_strip_and_no_text_over_its_picture() {
    let mut ui = Ui::new(UiConfig::default());
    let set = load(Faction::Meridian, ui.atlas_mut());
    let with = shot(Some(Pictures {
        set: &set,
        tint: Color(191, 47, 47, 255),
    }));
    let without = shot(None);
    assert_eq!(with.tiles.len(), without.tiles.len());
    for (kind, tile, well) in &with.tiles {
        let strip: Vec<&Rect> = with
            .texts
            .iter()
            .filter(|b| tile.contains(b.x, b.y) && b.y >= well.bottom())
            .collect();
        assert_eq!(strip.len(), 1, "{kind:?}: only the price: {strip:?}");
        assert!(
            strip[0].x < tile.x + tile.w * 0.5,
            "the price is on the left"
        );
        assert!(
            with.texts.iter().all(|b| !meets(*b, *well)),
            "{kind:?}: a text over the picture"
        );
    }
    for (kind, tile, well) in &without.tiles {
        let strip = without
            .texts
            .iter()
            .filter(|b| tile.contains(b.x, b.y) && b.y >= well.bottom())
            .count();
        assert_eq!(strip, 1, "{kind:?}: only the price");
    }
}

/// A set without one role's picture (a picture missing from the manifest) draws that item as before:
/// its coloured well with its name in it; the others show their pictures.
#[test]
fn a_set_without_one_role_draws_that_tile_coloured_with_its_label() {
    let defs = UnitDefs::embedded();
    let mut manifest = Manifest::embedded();
    manifest
        .pictures
        .retain(|e| !(e.role == "power_plant" && e.faction == Faction::Meridian));
    let mut ui = Ui::new(UiConfig::default());
    let set = TilePictures::load_in(
        &assets(),
        &manifest,
        &defs,
        Faction::Meridian,
        ui.atlas_mut(),
        &mut PictureRoom::default(),
        (60, 44),
    )
    .unwrap();
    let plant = Kind(defs.kind_of("power_plant").unwrap());
    assert!(set.sprite(plant).is_none());
    let with = shot(Some(Pictures {
        set: &set,
        tint: Color(191, 47, 47, 255),
    }));
    let n = with.tiles.len();
    assert_eq!(with.sprite_colors.len(), 2 * (n - 1));
    let look = SidebarLook::embedded();
    let catalog = Catalog::build(&defs, Faction::Meridian, &look, sf_sim::BuildSpeed::FULL);
    let c = catalog
        .entries()
        .iter()
        .find(|e| e.kind == plant)
        .unwrap()
        .picture
        .color;
    assert!(
        with.colors.contains(&[c.0, c.1, c.2, 255]),
        "the power plant's coloured well"
    );
    let (_, _, well) = with.tiles.iter().find(|(k, _, _)| *k == plant).unwrap();
    assert!(
        with.texts.iter().any(|b| meets(*b, *well)),
        "the power plant's name in its well"
    );
}
