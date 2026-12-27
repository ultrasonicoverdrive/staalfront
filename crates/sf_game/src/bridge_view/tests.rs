use super::*;

fn assets() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn map(name: &str) -> Map {
    Map::load(&assets().join("maps").join(name)).unwrap()
}

fn water() -> WaterLook {
    TerrainLooks::embedded().water().unwrap().clone()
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
    let known = [
        ("bridge", [12, 4, 6, 6]),
        ("m2", [32, 8, 16, 12]),
        ("m5", [60, 16, 28, 48]),
        ("pathing", [12, 4, 6, 2]),
        ("terrain_costs", [8, 4, 4, 2]),
    ];
    let mut names: Vec<String> = std::fs::read_dir(assets().join("maps"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    let mut with_a_bridge = Vec::new();
    for name in &names {
        let name = name.as_str();
        let m =
            Map::load(&assets().join("maps").join(name)).unwrap_or_else(|e| panic!("{name}: {e}"));
        let placed = BridgeBook::new(&m, &water(), &[]).placed;
        let Some(layer) = m.terrain().filter(|l| l.ids().contains(&5)) else {
            assert!(placed.is_empty(), "{name}: no bridge");
            continue;
        };
        with_a_bridge.push(name);
        let count = |f: &dyn Fn(Part) -> bool| placed.iter().filter(|p| f(p.part)).count();
        let sides = count(&is_side);
        let is = |part: Part| count(&|p| p == part);
        let parts = [sides, is(Part::End), is(Part::Float), is(Part::Cheek)];
        println!("{name}: {parts:?} sections, posts, floats and cheeks");
        if let Some((_, want)) = known.iter().find(|k| k.0 == name) {
            assert_eq!(parts, *want, "{name}: sections, posts, floats, cheeks");
        }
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
        let (mut edges, mut lands) = (0, 0);
        for (x, y) in (0..h).flat_map(|y| (0..w).map(move |x| (x, y))) {
            for (a, b) in [((x, y), (x + 1, y)), ((x, y), (x, y + 1))] {
                let (a, b) = (layer.get(a.0, a.1), layer.get(b.0, b.1));
                edges += usize::from([(Some(5), Some(2)), (Some(2), Some(5))].contains(&(a, b)));
                let land = |t: Option<u8>| t.is_some_and(|t| t != 5 && t != 2);
                lands += usize::from((a == Some(5) && land(b)) || (b == Some(5) && land(a)));
            }
        }
        assert_eq!((edges, lands), (sides, parts[3]), "{name}");
    }
    for (name, _) in known {
        assert!(with_a_bridge.contains(&name), "{name} in {with_a_bridge:?}");
    }
    assert!(with_a_bridge.contains(&"m7"), "{with_a_bridge:?}");
}

/// The parts are ground: no pick, no icon, no growth. In the shroud there is none, in the fog they are as dark as the ground.
#[test]
fn the_parts_are_ground_and_hide_in_the_fog() {
    let mut book = BridgeBook::new(&map("m2"), &water(), &[]);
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
    let mut book = BridgeBook::new(&map("m1"), &water(), &[]);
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
    let mut book = BridgeBook::new(&map("m2"), &water(), &[]);
    book.first_shape = Some(100);
    // Both bridges of the map are cells 52..60 in x, with land on either side.
    let cheeks = |book: &BridgeBook| {
        let shape = 100 + PARTS.iter().position(|p| p.0 == Part::Cheek).unwrap() as u16;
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

fn instancer() -> Instancer {
    Instancer::new(sf_render::Style::embedded(), (512.0, 512.0))
}

/// The kit, the bed and the low water come together or not at all: without water to draw (`--water off`, `--splat off`), with water at the height of
/// the land, on a map without water and when the models do not load.
#[test]
fn the_kit_and_the_low_water_come_together() {
    let laid = |name: &str, look: Option<&WaterLook>, root: &Path| {
        let mut inst = instancer();
        let before = inst.style().shape_count();
        let (bed, book) = lay_water(&map(name), look, &mut inst, &[], root);
        let shapes = inst.style().shape_count() - before;
        (bed.is_some(), book.stands(), book.placed().len(), shapes)
    };
    let (low, level) = (water(), water().level());
    let none = (false, false, 0, 0);
    assert_eq!(laid("m2", Some(&low), &assets()), (true, true, 68, 9));
    assert_eq!(laid("m2", None, &assets()), none);
    assert_eq!(laid("m2", Some(&level), &assets()), none);
    assert_eq!(laid("m2", Some(&low), Path::new("nowhere")), none);
    assert_eq!(laid("m3", Some(&low), &assets()), none, "a dry map");
    // Water without a bridge needs no kit: it lies low without one being there.
    assert_eq!(
        laid("m1", Some(&low), Path::new("nowhere")),
        (true, false, 0, 0)
    );
}

/// The parts keep their slots whatever the table of the props is: no prop can have one of them, and they come after all of the props, as the
/// instancer wants its slots.
#[test]
fn the_slots_of_the_parts_are_no_props() {
    let last_prop = crate::looks::PROP_SLOT_BASE + sf_sim::props::MAX_PROPS as u32 - 1;
    let mut book = BridgeBook::new(&map("m2"), &water(), &[]);
    book.first_shape = Some(100);
    book.update_with(&|_| Visibility::Visible);
    let slots: Vec<u32> = book.motions().iter().map(|m| m.id.index()).collect();
    assert_eq!(slots.len(), 68);
    assert_eq!(slots[0], last_prop + 1);
    assert_eq!(slots[67], last_prop + 68);
    for m in book.motions() {
        assert_eq!(crate::prop_view::prop_index_of(m.id), None);
    }
}

/// What the nine models cost at the start, for whoever reads the log: the first time, and again (the files are kept decoded, `glb::cache`).
#[test]
fn what_the_kit_costs_to_load() {
    let mut inst = instancer();
    let mut ms = || {
        let began = std::time::Instant::now();
        let mut book = BridgeBook::new(&map("m2"), &water(), &[]);
        book.add_kit(&mut inst, &assets()).unwrap();
        began.elapsed().as_secs_f64() * 1e3
    };
    let (first, again) = (ms(), ms());
    println!("the kit of the bridges: {first:.0} ms, again {again:.0} ms");
}

/// The footbridge of F1-M02 crosses a dry channel (`ditches` of its props file): the kit stands on it, there is no bed, and the map of the
/// picture is level under the deck with the lips, while the rest of it does not move.
#[test]
fn the_footbridge_of_f1_m02_stands_over_its_dry_channel() {
    let m = map("f1_m02");
    let text = std::fs::read_to_string(assets().join("maps/f1_m02/props.ron")).unwrap();
    let ditches = sf_data::props::PropsFile::from_ron(&text).unwrap().ditches;
    let (bed, book) = lay_water(&m, Some(&water()), &mut instancer(), &ditches, &assets());
    assert!(bed.is_none() && book.stands());
    assert!(book.placed().iter().any(|p| p.part == Part::Side));
    assert!(book.placed().iter().all(|p| p.part != Part::Float));
    // Metres (180, 188) is the middle of the deck, (160, 188) the floor of the channel beside it.
    let level = book.level(m.clone(), &ditches);
    assert_eq!(m.vertex_height(180, 188), 0.0);
    assert!((level.vertex_height(180, 188) - 1.2).abs() < 0.01);
    assert_eq!(level.vertex_height(160, 188), m.vertex_height(160, 188));
    // Without the ditches there is nothing to stand over.
    let (bed, book) = lay_water(&m, Some(&water()), &mut instancer(), &[], &assets());
    assert!(bed.is_none() && !book.stands());
}
