use super::*;
use sf_render::Style;

fn assets() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn map(name: &str) -> Map {
    Map::load(&assets().join("maps").join(name)).unwrap()
}

fn book(name: &str) -> DressBook {
    let mut book = DressBook::new(&map(name), Dress::embedded());
    book.first_shape = Some(100);
    book
}

/// A piece is ground: no pick, no icon, no growth; its slot is no entity's, no prop's and no bridge's.
#[test]
fn the_pieces_are_ground() {
    let mut book = book("m2");
    book.update_with(&|_| Visibility::Visible);
    let puts = book.puts().to_vec();
    assert!(puts.len() > 100, "{} pieces", puts.len());
    assert_eq!(book.motions().len(), puts.len());
    // 1 << 20 entities, 20,000 props and as many parts of bridges.
    let first = (1 << 20) + 40_000;
    for ((i, m), p) in (0u32..).zip(book.motions()).zip(&puts) {
        assert!(m.is_inert() && m.has_no_icon() && m.is_structure());
        assert_eq!((m.id.index(), m.id.generation()), (first + i, 0xffff_fffb));
        assert_eq!(crate::prop_view::prop_index_of(m.id), None);
        assert_eq!(m.shape, 100 + u16::from(p.piece));
        assert_eq!(m.dim(), 1.0);
    }
}

/// Nothing shows in the shroud: a piece waits until every cell it stands on is explored. In the fog it is as dark as the ground.
#[test]
fn the_pieces_hide_in_the_shroud_and_darken_in_the_fog() {
    let mut book = book("m2");
    // The rock at cells 44 to 47: its west half is in sight, a column is fog, the rest shroud.
    let seen = |c: Cell| match c.x {
        ..46 => Visibility::Visible,
        46 => Visibility::Fog,
        _ => Visibility::Shroud,
    };
    book.update_with(&seen);
    let kit = Kit::new(&Dress::embedded());
    let puts = book.puts().to_vec();
    let mut motions = book.motions().iter();
    let (mut hidden, mut cut, mut dark) = (0, 0, 0);
    for (i, p) in (0u32..).zip(&puts) {
        let cells = kit.cells(p);
        let shroud = cells.iter().filter(|c| c.0 > 46).count();
        if shroud > 0 {
            hidden += 1;
            cut += u32::from(shroud < cells.len());
            continue;
        }
        let m = motions.next().expect("a motion for every known piece");
        assert_eq!(m.id.index(), DRESS_SLOT_BASE + i);
        let lit = cells.iter().any(|c| c.0 < 46);
        dark += u32::from(!lit);
        let want = if lit { 1.0 } else { 0.45 };
        assert!((m.dim() - want).abs() < 1e-6, "{p:?}: {}", m.dim());
    }
    assert!(motions.next().is_none());
    assert!(hidden > 0 && cut > 0 && dark > 0, "{hidden} {cut} {dark}");
}

/// The models come after those the scene has, whatever they are, and once more after its shapes were set anew. A map without rock loads none.
#[test]
fn the_kit_goes_after_the_shapes_of_the_scene() {
    let shapes = |i: &Instancer| (i.style().shape_count(), i.models().models().len());
    let mut inst = Instancer::new(Style::embedded(), (512.0, 512.0));
    let before = shapes(&inst);
    let mut book = DressBook::new(&map("m2"), Dress::embedded());
    book.add_kit(&mut inst, &assets()).unwrap();
    assert_eq!(shapes(&inst), (before.0 + 7, before.1 + 7));
    assert_eq!(book.first_shape, Some(before.0 as u16));
    assert!(book.add_kit(&mut inst, Path::new("nowhere")).is_err());
    book.update_with(&|_| Visibility::Visible);
    assert!(book.motions().is_empty(), "no models, no pieces");

    let off = Dress {
        enabled: false,
        ..Dress::embedded()
    };
    let grass = {
        let types = sf_data::terrain::TerrainTypes::embedded();
        let m2 = map("m2");
        let (w, h) = m2.size_in_cells();
        let ids = vec![types.id_of("grass").unwrap(); (w * h) as usize];
        let layer = sf_data::terrain::TerrainLayer::new(w, h, ids).unwrap();
        m2.with_terrain(layer, &types).unwrap()
    };
    for mut none in [
        DressBook::new(&grass, Dress::embedded()),
        DressBook::new(&map("m2"), off),
    ] {
        none.add_kit(&mut inst, Path::new("nowhere")).unwrap();
        none.update_with(&|_| Visibility::Visible);
        assert!(none.motions().is_empty() && none.puts().is_empty());
    }
}

/// Another file while the game runs places the pieces anew.
#[test]
fn a_changed_file_places_the_pieces_anew() {
    let mut book = book("m2");
    let before = book.puts().to_vec();
    let mut dress = Dress::embedded();
    dress.scree.gaps = 1000;
    book.replace(dress);
    book.update_with(&|_| Visibility::Visible);
    assert!(!book.motions().is_empty() && book.puts().len() < before.len());
}

/// Reeds clear the row north of a bridge as well (row `z + 1` in the neighbour check).
#[test]
fn reeds_clear_a_bridge_in_row_z_plus_one() {
    let base = map("m2");
    let (w, h) = base.size_in_cells();
    let ditch = Patch {
        cell: (4, 4),
        size: (30, 2),
    };
    let looks = crate::prop_looks::PropLooks::shipped();
    let (cx, cz) = looks
        .reeds
        .clumps_of(&ditch)
        .into_iter()
        .find_map(|c| {
            let x = u32::try_from(c.at.0.div_euclid(1000)).ok()?;
            let z = u32::try_from(c.at.1.div_euclid(1000)).ok()?;
            let inside = c.at.0.rem_euclid(1000) != 0 && c.at.1.rem_euclid(1000) != 0;
            (inside && x < w && z + 1 < h).then_some((x, z))
        })
        .expect("a clump strictly inside the map with a row below it");

    let types = sf_data::terrain::TerrainTypes::embedded();
    let grass = types.id_of("grass").unwrap();
    let bridge = types.id_of("bridge").unwrap();
    let roster = crate::roster::Roster::build(
        &sf_data::units::UnitDefs::embedded(),
        &Style::embedded(),
        &sf_render::IconAtlas::base(),
        &assets(),
        "",
        false,
    )
    .unwrap();
    let cell_of = |m: &Motion| {
        let at = m.at(1.0).0;
        ((at[0] / 4.0).floor() as u32, (at[1] / 4.0).floor() as u32)
    };

    let grass_ids = vec![grass; (w * h) as usize];
    let grass_layer = sf_data::terrain::TerrainLayer::new(w, h, grass_ids.clone()).unwrap();
    let grass_map = base.with_terrain(grass_layer, &types).unwrap();
    let mut grass_book = DressBook::new(&grass_map, Dress::embedded());
    grass_book.set_reeds(&roster, &grass_map, &[ditch]);
    grass_book.update_with(&|_| Visibility::Visible);
    assert!(
        grass_book.motions().iter().any(|m| cell_of(m) == (cx, cz)),
        "without a bridge, the clump in ({cx}, {cz}) should stand"
    );

    let mut bridge_ids = grass_ids;
    bridge_ids[((cz + 1) * w + cx) as usize] = bridge;
    let bridge_layer = sf_data::terrain::TerrainLayer::new(w, h, bridge_ids).unwrap();
    let bridge_map = map("m2").with_terrain(bridge_layer, &types).unwrap();
    let mut bridge_book = DressBook::new(&bridge_map, Dress::embedded());
    bridge_book.set_reeds(&roster, &bridge_map, &[ditch]);
    bridge_book.update_with(&|_| Visibility::Visible);
    assert!(
        bridge_book.motions().iter().all(|m| cell_of(m) != (cx, cz)),
        "a bridge in ({cx}, {}) should clear reeds in ({cx}, {cz})",
        cz + 1
    );
}
