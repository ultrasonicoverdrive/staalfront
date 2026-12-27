use super::*;

/// The parts of a map drawn in letters: `.` land, `~` water, `#` bridge.
fn parts_of(rows: &[&str]) -> Vec<Placed> {
    let ids = rows
        .iter()
        .flat_map(|r| r.chars())
        .map(|c| match c {
            '~' => 2,
            '#' => 5,
            _ => 0,
        })
        .collect();
    let layer = TerrainLayer::new(rows[0].len() as u32, rows.len() as u32, ids).unwrap();
    parts(&layer, 5, 2)
}

fn is_side(p: Part) -> bool {
    matches!(
        p,
        Part::Side | Part::SideGap | Part::SidePatched | Part::SideSlack
    )
}

/// Place (half cells) and facing of every part `which` names, sorted.
fn where_are(parts: &[Placed], which: impl Fn(Part) -> bool) -> Vec<((u32, u32), u8)> {
    let mut v: Vec<_> = parts
        .iter()
        .filter(|p| which(p.part))
        .map(|p| (p.at, p.facing))
        .collect();
    v.sort_unstable();
    v
}

/// A straight bridge of three cells by two: a section on every water edge and nowhere else, a post at each of the four open ends, a cheek
/// at every land edge, floats at the second section, on both sides in the same place.
#[test]
fn a_straight_bridge_has_all_its_parts() {
    let p = parts_of(&["~~~~~", "..~~.", ".###.", ".###.", ".~~~."]);
    // The upper edge of the first cell borders on land: a cheek there, and the row begins one cell on.
    assert_eq!(
        where_are(&p, is_side),
        [
            ((3, 8), 0),
            ((5, 4), 128),
            ((5, 8), 0),
            ((7, 4), 128),
            ((7, 8), 0)
        ]
    );
    assert_eq!(
        where_are(&p, |p| p == Part::End),
        [((2, 8), 0), ((4, 4), 128), ((8, 4), 128), ((8, 8), 0)]
    );
    assert_eq!(
        where_are(&p, |p| p == Part::Cheek),
        [
            ((2, 5), 64),
            ((2, 7), 64),
            ((3, 4), 128),
            ((8, 5), 192),
            ((8, 7), 192)
        ]
    );
    assert_eq!(
        where_are(&p, |p| p == Part::Float),
        [((5, 8), 0), ((7, 4), 128)]
    );
    assert!(
        p.iter()
            .filter(|p| p.part != Part::Cheek)
            .all(|p| p.raised_m == 0.0)
    );
}

/// One cell wide and one cell long, north to south: a section on both sides, turned outward, each with its two posts and a float.
#[test]
fn a_bridge_of_one_cell_is_whole() {
    let p = parts_of(&["~.~", "~#~", "~.~"]);
    assert_eq!(where_are(&p, is_side), [((2, 3), 64), ((4, 3), 192)]);
    assert_eq!(
        where_are(&p, |p| p == Part::End),
        [((2, 2), 64), ((2, 4), 64), ((4, 2), 192), ((4, 4), 192)]
    );
    assert_eq!(
        where_are(&p, |p| p == Part::Cheek),
        [((3, 2), 128), ((3, 4), 0)]
    );
    assert_eq!(
        where_are(&p, |p| p == Part::Float),
        [((2, 3), 64), ((4, 3), 192)]
    );
}

/// A staircase: where the edge steps in, two sections cross at an inner corner with one of them raised; where it steps out, an outer
/// corner closes it. No post in mid water.
#[test]
fn a_staircase_has_its_corners() {
    let p = parts_of(&["~~~~~~", ".##~~~", "~~##~~", "~~~##.", "~~~~~~"]);
    assert_eq!(
        where_are(&p, |p| p == Part::CornerOuter),
        [((4, 6), 64), ((6, 2), 192), ((6, 8), 64), ((8, 4), 192)]
    );
    let inner = where_are(&p, |p| p == Part::CornerInner);
    assert_eq!(inner.len(), 4, "{inner:?}");
    for (at, _) in &inner {
        assert!([(4, 4), (6, 4), (6, 6), (8, 6)].contains(at), "{at:?}");
    }
    // Both open ends, on both sides.
    assert_eq!(
        where_are(&p, |p| p == Part::End),
        [((2, 2), 128), ((2, 4), 0), ((10, 6), 128), ((10, 8), 0)]
    );
    // Of the two sections that cross at an inner corner exactly one is raised.
    let raised = |x, z| {
        p.iter()
            .filter(|p| is_side(p.part) && p.raised_m > 0.0)
            .filter(|p| p.at.0.abs_diff(x) + p.at.1.abs_diff(z) == 1)
            .count()
    };
    for (at, _) in inner {
        assert_eq!(raised(at.0, at.1), 1, "{at:?}");
    }
}

/// A bridge that runs off the map: its edges over water are there, and nothing stands beyond the border.
#[test]
fn nothing_stands_beyond_the_map() {
    let p = parts_of(&["~~~", "###", "~~~"]);
    assert_eq!(where_are(&p, is_side).len(), 6);
    assert!(where_are(&p, |p| p == Part::Cheek).is_empty());
    assert!(p.iter().all(|p| p.at.0 <= 6 && p.at.1 <= 6));
}

/// The cheeks along the end of a wide bridge lie at different depths, none higher than its model (the lane keeps its limit of 0.05 m).
#[test]
fn the_cheeks_do_not_lie_alike() {
    let p = parts_of(
        &["......", "~~~~~~", "~~~~~~"]
            .map(|r| {
                if r.contains('.') {
                    r.into()
                } else {
                    r.replace('~', "#")
                }
            })
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>(),
    );
    let deep: Vec<f32> = p
        .iter()
        .filter(|p| p.part == Part::Cheek)
        .map(|p| p.raised_m)
        .collect();
    assert_eq!(deep.len(), 6);
    assert!(deep.iter().all(|d| (-0.03..=0.0).contains(d)), "{deep:?}");
    assert!(deep.windows(2).any(|w| w[0] != w[1]), "{deep:?}");
}

/// The rectangle of a float: 1.8 m wide, 2.5 m out from the edge of the cell, on every side.
#[test]
fn a_float_covers_its_rectangle() {
    let p = parts_of(&["~~~", "~#~", "~~~"]);
    let mut hulls: Vec<_> = p
        .iter()
        .filter_map(Placed::hull)
        .map(|h| h.map(|c| c.map(|v| (v * 10.0).round() as i32)))
        .collect();
    hulls.sort();
    assert_eq!(
        hulls,
        [
            [[15, 51], [40, 69]],
            [[51, 15], [69, 40]],
            [[51, 80], [69, 105]],
            [[80, 51], [105, 69]]
        ]
    );
}

/// `FLOAT_M`, from which the foam round a float is made, is the size of the model that stands there: it reaches as far, and at its sides the
/// ropes and bolts of the model stick out by a hand or two at most.
#[test]
fn a_float_is_as_large_as_its_model() {
    let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let config = std::fs::read_to_string(assets.join(crate::glb::MODELS_CONFIG)).unwrap();
    let file = crate::glb::parse_pack_file(&config).unwrap();
    let (_, path) = PARTS.iter().find(|p| p.0 == Part::Float).unwrap();
    let icon = crate::icons::IconId::from(crate::icons::IconShape::Square);
    let pack = crate::glb::load_pack_model_in(&file, path, icon, &assets, None).unwrap();
    let mut size = [0.0f32; 2];
    for v in pack.set.extra_meshes().iter().flat_map(|m| &m.vertices) {
        size[0] = size[0].max(v.position[0].abs());
        size[1] = size[1].max(v.position[2]);
    }
    println!("the float reaches {size:?} m aside and out");
    let [half, reach] = FLOAT_M;
    assert!((0.0..0.15).contains(&(size[0] - half)), "{size:?}");
    assert!((size[1] - reach).abs() < 0.05, "{size:?}");
}

/// A dry ditch beside the deck is the drop: sides and posts along it, cheeks on the land, no float; and no kit without the ditch.
#[test]
fn a_bridge_over_a_dry_ditch_has_sides_and_no_floats() {
    let ids = [0, 0, 0, 0, 0, 5, 5, 0, 0, 5, 5, 0, 0, 0, 0, 0];
    let layer = TerrainLayer::new(4, 4, ids.to_vec()).unwrap();
    let ditch = [sf_data::props::Patch {
        cell: (0, 1),
        size: (4, 2),
    }];
    let p = parts_over(&layer, 5, 2, &ditch);
    assert_eq!(p.iter().filter(|p| is_side(p.part)).count(), 4);
    assert_eq!(p.iter().filter(|p| p.part == Part::Cheek).count(), 4);
    assert_eq!(p.iter().filter(|p| p.part == Part::Float).count(), 0);
    assert!(parts(&layer, 5, 2).iter().all(|p| p.part == Part::Cheek));
}
