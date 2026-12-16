//! Stowage and fittings: crates, jerrycans, drums, bedrolls, tarps, spare track links, tools, the pintle machine
//! gun, antennas, the radar dish, smoke dischargers, exhausts and the commander's cupola. Every function places
//! its piece with the low corner (or the base centre, said per piece) at `at`.

use super::config::VehicleConfig;
use super::plain_box;
use crate::kit::{Lod, Mesh, P, RECESS, lathe, lathe_x, seam_top};
use crate::palette::slot::{ACCENT, METAL, PAINT, PAINT2, RUBBER, STOWAGE};

/// An ammunition crate (low corner at `at`, the configured size): a plain box with a lid cross at level 0.
pub fn crate_box(k: &VehicleConfig, lod: Lod, at: P) -> Mesh {
    if !k.rule("crate").on(lod) {
        return Mesh::new();
    }
    let (x, y, z) = k.stowage.crate_box;
    let mut m = plain_box(at, [at[0] + x, at[1] + y, at[2] + z], PAINT2);
    if lod.has(0) {
        let top = at[1] + y;
        m.add(seam_top(
            [at[0] + 30, top, at[2] + z / 2],
            [at[0] + x - 30, top, at[2] + z / 2],
            30,
            14,
            METAL,
        ));
        m.add(seam_top(
            [at[0] + x / 2, top, at[2] + 30],
            [at[0] + x / 2, top, at[2] + z - 30],
            30,
            14,
            METAL,
        ));
    }
    m
}

/// A jerrycan (low corner at `at`): a body, a cap and a handle. Level 0 only.
pub fn jerrycan(k: &VehicleConfig, lod: Lod, at: P) -> Mesh {
    if !k.rule("jerrycan").on(lod) {
        return Mesh::new();
    }
    let (x, y, z) = k.stowage.jerrycan;
    let mut m = plain_box(at, [at[0] + x, at[1] + y, at[2] + z], PAINT2);
    m.add(plain_box(
        [at[0] + x / 4, at[1] + y, at[2] + z / 8],
        [at[0] + x * 3 / 4, at[1] + y + 40, at[2] + z * 3 / 8],
        METAL,
    ));
    m.add(plain_box(
        [at[0] + x / 4, at[1] + y, at[2] + z * 5 / 8],
        [at[0] + x * 3 / 4, at[1] + y + 40, at[2] + z * 7 / 8],
        METAL,
    ));
    m
}

/// A bedroll (stowage brown) lying along `X` (its start at `at`, the axis through `at`'s `Y` and `Z`): a roll with two
/// straps at level 0.
pub fn bedroll(k: &VehicleConfig, lod: Lod, at: P) -> Mesh {
    let rule = k.rule("bedroll");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let (r, len) = k.stowage.bedroll;
    let segs = rule.segs_at(lod);
    let mut m = lathe_x(
        &[(r, 0), (r, len)],
        segs,
        &[STOWAGE],
        Some(STOWAGE),
        Some(STOWAGE),
    );
    if lod.has(0) {
        for f in [2, 8] {
            m.add(
                lathe_x(
                    &[(r + 12, len * f / 10), (r + 12, len * f / 10 + 45)],
                    segs,
                    &[RUBBER],
                    None,
                    None,
                )
                .toned(RECESS),
            );
        }
    }
    m.moved(at)
}

/// A fuel drum lying along `X` (its start at `at`, the axis through `at`'s `Y` and `Z`).
pub fn drum(k: &VehicleConfig, lod: Lod, at: P) -> Mesh {
    let rule = k.rule("drum");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let (r, len) = k.stowage.drum;
    let profile: Vec<(i32, i32)> = if lod.has(0) {
        vec![(r - 20, 0), (r, 25), (r, len)]
    } else {
        vec![(r, 0), (r, len)]
    };
    lathe_x(
        &profile,
        rule.segs_at(lod),
        &[PAINT],
        Some(PAINT),
        Some(PAINT),
    )
    .moved(at)
}

/// A tarp (stowage brown) lying over stowage: a thin sheet of `size` (X, Z) with a fold along its middle at level 0 (low
/// corner at `at`).
pub fn tarp(k: &VehicleConfig, lod: Lod, at: P, size: (i32, i32)) -> Mesh {
    if !k.rule("tarp").on(lod) {
        return Mesh::new();
    }
    let t = k.stowage.tarp_mm;
    let mut m = plain_box(at, [at[0] + size.0, at[1] + t, at[2] + size.1], STOWAGE);
    if lod.has(0) {
        m.add(plain_box(
            [at[0] + size.0 / 8, at[1] + t, at[2] + size.1 * 2 / 5],
            [
                at[0] + size.0 * 7 / 8,
                at[1] + t * 2,
                at[2] + size.1 * 3 / 5,
            ],
            STOWAGE,
        ));
    }
    m
}

/// A stack of `n` spare track links (low corner at `at`), each a little out of line with the one below.
/// Level 0 only.
pub fn spare_links(k: &VehicleConfig, lod: Lod, at: P, n: i32) -> Mesh {
    let mut m = Mesh::new();
    if !k.rule("spare_links").on(lod) {
        return m;
    }
    let (x, y, z) = k.stowage.spare_link_mm;
    for i in 0..n {
        let d = (i % 2) * 24;
        m.add(
            plain_box(
                [at[0] + d, at[1] + i * y, at[2]],
                [at[0] + d + x, at[1] + (i + 1) * y, at[2] + z],
                RUBBER,
            )
            .toned(k.gear.track.shoe_tone),
        );
    }
    m
}

/// A shovel lying along `X` (low corner at `at`): a handle and a blade. Level 0 only.
pub fn tool(k: &VehicleConfig, lod: Lod, at: P) -> Mesh {
    if !k.rule("tool").on(lod) {
        return Mesh::new();
    }
    let (len, blade) = k.stowage.tool_mm;
    let mut m = plain_box(
        [at[0], at[1], at[2] + 30],
        [at[0] + len, at[1] + 30, at[2] + 60],
        RUBBER,
    );
    m.add(plain_box(
        [at[0] + len, at[1], at[2]],
        [at[0] + len + blade, at[1] + 14, at[2] + 110],
        METAL,
    ));
    m
}

/// The pintle machine gun on its post (the base centre at `at`): post, receiver, barrel along `+X`, ammunition
/// box. Level 0 only.
pub fn pintle_mg(k: &VehicleConfig, lod: Lod, at: P) -> Mesh {
    let rule = k.rule("pintle_mg");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let (r, len) = k.stowage.mg_mm;
    let mut m = lathe(
        &[(30, 0), (30, 160)],
        rule.segs_at(lod),
        &[METAL],
        None,
        None,
    );
    m.add(plain_box([-90, 160, -50], [250, 270, 50], METAL));
    m.add(
        lathe_x(
            &[(r, 250), (r, 250 + len)],
            rule.segs_at(lod),
            &[METAL],
            Some(METAL),
            None,
        )
        .moved([0, 215, 0]),
    );
    m.add(plain_box([-60, 80, 60], [160, 230, 190], PAINT2));
    m.moved(at)
}

/// A whip antenna `height` tall (the base centre at `at`).
pub fn antenna(k: &VehicleConfig, lod: Lod, at: P, height: i32) -> Mesh {
    let rule = k.rule("antenna");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let r = k.stowage.antenna_mm;
    lathe(
        &[(r, 0), (r, height)],
        rule.segs_at(lod),
        &[METAL],
        Some(METAL),
        None,
    )
    .moved(at)
}

/// A radar dish on a stem (the stem's foot at `at`), the dish facing `+X`. Level 0 only.
pub fn dish(k: &VehicleConfig, lod: Lod, at: P) -> Mesh {
    let rule = k.rule("dish");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let r = k.stowage.dish_mm;
    let mut m = lathe(&[(16, 0), (16, 180)], 4, &[METAL], None, None);
    m.add(
        lathe_x(
            &[(40, 0), (r, 90)],
            rule.segs_at(lod),
            &[METAL],
            Some(METAL),
            None,
        )
        .moved([-50, 180 + r * 4 / 5, 0]),
    );
    m.moved(at)
}

/// A bank of `n` smoke dischargers: tubes along `+X` side by side along `Z` on a mount (the mount's low corner
/// at `at`). Level 0 only.
pub fn smoke_dischargers(k: &VehicleConfig, lod: Lod, at: P, n: i32) -> Mesh {
    let rule = k.rule("smoke_discharger");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let (r, len) = k.stowage.tube_mm;
    let pitch = 2 * r + 24;
    let mut m = plain_box(
        at,
        [at[0] + 80, at[1] + 2 * r + 20, at[2] + n * pitch],
        METAL,
    );
    for i in 0..n {
        m.add(
            lathe_x(
                &[(r, 0), (r, len)],
                rule.segs_at(lod),
                &[METAL],
                Some(RUBBER),
                None,
            )
            .moved([at[0] + 80, at[1] + r + 10, at[2] + i * pitch + pitch / 2]),
        );
    }
    m
}

/// An exhaust: a pipe `height` high with an elbow that points back (`-X`) at the top (the foot centre at
/// `at`); level 1 keeps the upright only.
pub fn exhaust(k: &VehicleConfig, lod: Lod, at: P, height: i32) -> Mesh {
    let rule = k.rule("exhaust");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let r = k.stowage.pipe_mm;
    let mut m = lathe(
        &[(r, 0), (r, height)],
        rule.segs_at(lod),
        &[METAL],
        Some(METAL),
        None,
    );
    if lod.has(0) {
        m.add(
            lathe_x(
                &[(r, 0), (r, 260)],
                rule.segs_at(lod),
                &[METAL],
                None,
                Some(RUBBER),
            )
            .moved([-260, height - r, 0]),
        );
    }
    m.moved(at)
}

/// The commander's cupola: a collar with vision blocks round it at level 0 (the base centre at `at`).
pub fn cupola(k: &VehicleConfig, lod: Lod, at: P) -> Mesh {
    let rule = k.rule("cupola");
    if !rule.on(lod) {
        return Mesh::new();
    }
    let (r, h) = k.stowage.cupola_mm;
    let mut m = lathe(
        &[(r, 0), (r, h), (r - 30, h + 20)],
        rule.segs_at(lod),
        &[PAINT],
        Some(PAINT),
        None,
    );
    if lod.has(0) {
        for (dx, dz) in [(r, 0), (-r, 0), (0, r), (0, -r)] {
            let (sx, sz) = if dx == 0 { (70, 14) } else { (14, 70) };
            m.add(plain_box(
                [dx - sx + dx.signum() * 8, h / 4, dz - sz + dz.signum() * 8],
                [
                    dx + sx + dx.signum() * 8,
                    h * 3 / 4,
                    dz + sz + dz.signum() * 8,
                ],
                ACCENT,
            ));
        }
    }
    m.moved(at)
}
