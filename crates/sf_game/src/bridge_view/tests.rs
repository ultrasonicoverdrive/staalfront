use super::*;

fn assets() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn map(name: &str) -> Map {
    Map::load(&assets().join("maps").join(name)).unwrap()
}

fn is_side(p: Part) -> bool {
    matches!(
        p,
        Part::Side | Part::SideGap | Part::SidePatched | Part::SideSlack
    )
}

/// On every shipped map with a bridge: each edge over water has its section, each land edge its cheek, and nothing else has one; every
/// end of a row is closed by a post, a corner or the next section. The counts are the maps' as drawn.
#[test]
fn the_bridges_of_the_shipped_maps_are_whole() {
    for (name, sides, ends, floats, cheeks) in [
        ("bridge", 12, 4, 6, 6),
        ("m2", 32, 8, 16, 12),
        ("m5", 60, 16, 28, 48),
        ("pathing", 12, 4, 6, 2),
        ("terrain_costs", 8, 4, 4, 2),
    ] {
        let m = map(name);
        let layer = m.terrain().unwrap();
        let placed = placed_on(&m);
        let count = |f: &dyn Fn(Part) -> bool| placed.iter().filter(|p| f(p.part)).count();
        assert_eq!(count(&is_side), sides, "{name}: sections");
        assert_eq!(count(&|p| p == Part::End), ends, "{name}: posts");
        assert_eq!(count(&|p| p == Part::Float), floats, "{name}: floats");
        assert_eq!(count(&|p| p == Part::Cheek), cheeks, "{name}: cheeks");
        let corner = |p| matches!(p, Part::CornerInner | Part::CornerOuter);
        assert_eq!(count(&corner), 0, "{name}: corners");
        // The ends of every section: another section with the same facing ends there, or a post stands there.
        for p in placed.iter().filter(|p| is_side(p.part)) {
            let (dx, dz) = if p.facing % 128 == 0 { (1, 0) } else { (0, 1) };
            for (x, z) in [(p.at.0 + dx, p.at.1 + dz), (p.at.0 - dx, p.at.1 - dz)] {
                let closed = placed.iter().any(|o| {
                    o.facing == p.facing
                        && ((o.part == Part::End && o.at == (x, z))
                            || (is_side(o.part)
                                && o.cell != p.cell
                                && o.at.0.abs_diff(x) + o.at.1.abs_diff(z) == 1))
                });
                assert!(closed, "{name}: open at {x}, {z}");
            }
        }
        // Edges over water, counted from the map itself.
        let (w, h) = (layer.width(), layer.height());
        let mut edges = 0;
        for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
            for (a, b) in [((x, y), (x + 1, y)), ((x, y), (x, y + 1))] {
                let (a, b) = (layer.get(a.0, a.1), layer.get(b.0, b.1));
                edges += usize::from([(Some(5), Some(2)), (Some(2), Some(5))].contains(&(a, b)));
            }
        }
        assert_eq!(edges, sides, "{name}");
    }
}

/// The parts are ground: no pick, no icon, no growth. In the shroud there is none, in the fog they are as dark as the ground.
#[test]
fn the_parts_are_ground_and_hide_in_the_fog() {
    let m = map("m2");
    let mut book = BridgeBook::new(&m, 1 << 20);
    book.first_shape = Some(100);
    // The southern bridge is cells 52..60 by 81..84; seen west of 54, explored west of 56.
    book.update_with(&|c| match c.x {
        ..54 => Visibility::Visible,
        54..56 => Visibility::Fog,
        _ => Visibility::Shroud,
    });
    let shown: Vec<&Placed> = book.placed.iter().filter(|p| p.cell.0 < 56).collect();
    assert!(!shown.is_empty() && shown.len() < book.placed.len());
    assert_eq!(book.motions().len(), shown.len());
    for (m, p) in book.motions().iter().zip(shown) {
        assert!(m.is_inert() && m.has_no_icon() && m.is_structure());
        let want = if p.cell.0 < 54 { 1.0 } else { 0.45 };
        assert!((m.dim() - want).abs() < 1e-6, "{p:?}: {}", m.dim());
        assert_eq!(m.id.generation(), 4_294_967_292);
    }
    assert!(
        book.motions()
            .windows(2)
            .all(|w| w[0].id.index() < w[1].id.index())
    );
}

/// A map without a bridge has no parts and loads no models.
#[test]
fn a_map_without_a_bridge_has_none() {
    let mut book = BridgeBook::new(&map("m1"), 1 << 20);
    assert!(book.placed().is_empty());
    let mut inst = Instancer::new(sf_render::Style::embedded(), (64.0, 64.0));
    let before = inst.style().shape_count();
    book.add_kit(&mut inst, Path::new("nowhere")).unwrap();
    assert_eq!(inst.style().shape_count(), before);
    assert!(!book.stands());
}

/// The mud before an end of a bridge lies on the land: in the shroud there it is not drawn, though the bridge itself is.
#[test]
fn the_mud_at_an_end_shares_the_fog_of_the_land() {
    let mut book = BridgeBook::new(&map("m2"), 1 << 20);
    book.first_shape = Some(100);
    // Both bridges of the map are cells 52..60 in x, with land on either side.
    let cheeks = |book: &BridgeBook| {
        let shape = 100 + PARTS.iter().position(|p| p.0 == Part::Cheek).unwrap() as u8;
        book.motions().iter().filter(|m| m.shape == shape).count()
    };
    book.update_with(&|_| Visibility::Visible);
    assert_eq!(cheeks(&book), 12);
    let all = book.motions().len();
    book.update_with(&|c| match c.x {
        ..60 => Visibility::Visible,
        _ => Visibility::Shroud,
    });
    assert_eq!((cheeks(&book), book.motions().len()), (6, all - 6));
}
