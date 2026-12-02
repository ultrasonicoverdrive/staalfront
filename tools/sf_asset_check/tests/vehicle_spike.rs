//! The tank of the vehicle pipeline spike (WP11.8-0), `assets/source/vehicles/meridian_heavy_tank.glb`,
//! judged by the checker: PASS with no finding at all (no `team-mask` warning), 4000/1200/300 triangles
//! at most, one material, one 512 px texture, the team mask inside its band, the vehicle nodes.

use std::path::PathBuf;

use sf_asset_check::{Checker, Status};

fn path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/source/vehicles/meridian_heavy_tank.glb")
}

#[test]
fn the_spike_tank_passes_the_checker_with_no_finding() {
    let report = Checker::embedded().check_path(&path());
    assert_eq!(report.status(), Status::Pass, "{:#?}", report.findings);
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
}

#[test]
fn the_spike_tank_has_the_measured_counts() {
    let f = Checker::embedded().check_path(&path()).facts;
    assert_eq!(f.triangles, vec![3080, 880, 240]);
    assert_eq!(f.budget, Some([4000, 1200, 300]));
    assert_eq!(f.materials, 1);
    assert_eq!(f.textures, 1);
    assert_eq!(f.texture_side, 512);
    // No `team` material: the player colour is the mask in the texture, inside its 3 to 25 % band,
    // pinned near the measured 4.4 %.
    let share = f.mask_share.expect("the texture carries a team mask");
    assert!((0.03..=0.06).contains(&share), "{share}");
    let (lo, hi) = f.bounds.expect("bounds");
    // Front +X, ground at Y = 0, inside the 6 m footprint of size 1.5 cells (unit_defs.ron kind 20).
    assert!(lo.y.abs() < 0.05, "{lo}");
    assert!(hi.x - lo.x <= 6.1, "{}", hi.x - lo.x);
    assert!(hi.x - lo.x > hi.z - lo.z, "longer along X than Z");
}

/// SHA-256 (FIPS 180-4), written out here so the test needs no crate.
fn sha256(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[test]
fn the_sha256_helper_is_right() {
    assert_eq!(
        sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

/// The file the findings page (`docs/pipeline/vehicles.md`) names by hash and length: when the script,
/// the sheet or the photographs change, this fails until the docs and the pin are updated together.
#[test]
fn the_committed_file_is_the_one_the_findings_page_names() {
    let bytes = std::fs::read(path()).unwrap();
    assert_eq!(bytes.len(), 573_696);
    assert_eq!(
        sha256(&bytes),
        "d26f21337655bba294713026236a1c05077eb82444ffe397af7c784cd389e516"
    );
}

/// The MakeHuman soldier (`tools/makehuman/build_soldier.py`, WP11.7d-0) was only loaded by a test,
/// never pinned. WP11.8a moved its PNG writer into `tools/blender_kit`; this pin says the rebuilt
/// file is the committed one, so a later change to the kit that moves its bytes fails here.
#[test]
fn the_makehuman_soldier_is_pinned_by_hash() {
    let bytes = std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/source/makehuman/meridian_rifleman.glb"),
    )
    .unwrap();
    assert_eq!(
        sha256(&bytes),
        "138573bfa2f83d16dbfc71b86a671a08dda82396f1c0bfca38f292a2bbb661f5"
    );
}
