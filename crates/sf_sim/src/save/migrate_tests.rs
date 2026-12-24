//! Tests of [`migrate`] on worlds built here; the committed v6 file is tested in `sf_headless`
//! (`tests/save_migrate.rs`).

use std::borrow::Cow;

use super::super::tests::{busy, fresh};
use super::*;
use crate::world::World;

/// A v8 save of the world `v9` describes (a world without teams), as the build before WP12.8-4 wrote it: only
/// the version word differs.
fn as_v8(v9: &[u8]) -> Vec<u8> {
    let mut v8 = v9.to_vec();
    v8[4..8].copy_from_slice(&8u32.to_le_bytes());
    v8
}

/// A v7 save of the world `v9` describes (a world without props), made by hand the way the build before
/// WP11.14d wrote it: version 7, 16 sections, no `p` (the last 5 bytes of a prop-less v8 save).
fn as_v7(v9: &[u8]) -> Vec<u8> {
    let v8 = as_v8(v9);
    assert_eq!(&v8[v8.len() - 5..], &[b'p', 0, 0, 0, 0]);
    let mut v7 = v8[..v8.len() - 5].to_vec();
    v7[4..8].copy_from_slice(&7u32.to_le_bytes());
    v7[24..28].copy_from_slice(&16u32.to_le_bytes());
    v7
}

/// A v6 save of the same world, made by hand the way the build before WP10.2c wrote it: version 6, 15
/// sections, no `T` (the last 5 bytes of a trigger-less v7 save).
fn as_v6(v9: &[u8]) -> Vec<u8> {
    let v7 = as_v7(v9);
    assert_eq!(&v7[v7.len() - 5..], &[b'T', 0, 0, 0, 0]);
    let mut v6 = v7[..v7.len() - 5].to_vec();
    v6[4..8].copy_from_slice(&6u32.to_le_bytes());
    v6[24..28].copy_from_slice(&15u32.to_le_bytes());
    v6
}

#[test]
fn a_v9_save_passes_through_borrowed() {
    let bytes = busy(fresh(), 9).save().unwrap();
    assert!(matches!(migrate(&bytes), Ok(Cow::Borrowed(b)) if b == &bytes[..]));
    assert_eq!(OLDEST_FORMAT, 6);
}

#[test]
fn a_v7_save_goes_through_two_steps_to_the_v9_save_of_the_same_world() {
    for ticks in [0, 4, 30] {
        let w = busy(fresh(), ticks);
        let v9 = w.save().unwrap();
        let v7 = as_v7(&v9);
        let migrated = migrate(&v7).unwrap();
        assert!(matches!(migrated, Cow::Owned(_)));
        assert_eq!(&migrated[..], &v9[..], "after {ticks} ticks");
        let back = World::restore(fresh(), &migrated).unwrap();
        assert_eq!(back.checksum(), w.checksum());
    }
}

#[test]
fn a_v6_save_goes_through_three_steps_to_the_v9_save_of_the_same_world() {
    for ticks in [0, 4, 30] {
        let w = busy(fresh(), ticks);
        let v9 = w.save().unwrap();
        let v6 = as_v6(&v9);
        let migrated = migrate(&v6).unwrap();
        assert!(matches!(migrated, Cow::Owned(_)));
        assert_eq!(&migrated[..], &v9[..], "after {ticks} ticks");
        let back = World::restore(fresh(), &migrated).unwrap();
        assert_eq!(back.checksum(), w.checksum());
    }
}

/// The step 7 -> 8 appends an empty section, which is only the save of a world without props; the
/// rules digest of such a world is the one a v7 build wrote (the header copy is untouched).
#[test]
fn the_v7_step_keeps_the_rules_digest_and_the_tick_of_the_header() {
    let w = busy(fresh(), 5);
    let v9 = w.save().unwrap();
    let v7 = as_v7(&v9);
    let migrated = migrate(&v7).unwrap();
    assert_eq!(&migrated[8..16], &w.rules_digest().to_le_bytes());
    assert_eq!(&migrated[16..24], &5u64.to_le_bytes());
    assert_eq!(&migrated[4..8], &9u32.to_le_bytes());
    assert_eq!(&migrated[24..28], &17u32.to_le_bytes());
    assert_eq!(&migrated[migrated.len() - 5..], &[b'p', 0, 0, 0, 0]);
}

#[test]
fn formats_outside_six_to_nine_are_refused_with_their_number() {
    let v6 = as_v6(&busy(fresh(), 3).save().unwrap());
    for v in [0u32, 1, 5, 10, 11, u32::MAX] {
        let mut b = v6.clone();
        b[4..8].copy_from_slice(&v.to_le_bytes());
        assert_eq!(migrate(&b), Err(SaveError::Version(v)), "format {v}");
    }
    assert_eq!(
        SaveError::Version(5).to_string(),
        "save format 5, this build reads 9"
    );
    assert_eq!(migrate(b"SF"), Err(SaveError::BadMagic));
    assert_eq!(migrate(b"XXXX\x06\0\0\0"), Err(SaveError::BadMagic));
    assert_eq!(migrate(b"SFSV\x06\0"), Err(SaveError::Truncated));
}

#[test]
fn a_v6_save_of_another_layout_is_refused() {
    let v6 = as_v6(&busy(fresh(), 3).save().unwrap());
    // Already 17 sections (a v9 body with a v6 version word).
    let mut b = busy(fresh(), 3).save().unwrap();
    b[4..8].copy_from_slice(&6u32.to_le_bytes());
    assert_eq!(
        migrate(&b),
        Err(SaveError::Corrupt("wrong number of sections"))
    );
    // A byte after the last section.
    let mut b = v6.clone();
    b.push(0);
    assert!(matches!(migrate(&b), Err(SaveError::Corrupt(_))));
    // Two later sections in the other order (`E` and `Q` swapped): `Corrupt`, not migrated.
    let mut swapped = v6[..28].to_vec();
    let mut at = 28;
    let mut spans = Vec::new();
    while at < v6.len() {
        let len = u32::from_le_bytes(v6[at + 1..at + 5].try_into().unwrap()) as usize;
        spans.push(at..at + 5 + len);
        at += 5 + len;
    }
    spans.swap(1, 2);
    for s in &spans {
        swapped.extend_from_slice(&v6[s.clone()]);
    }
    assert_eq!(swapped.len(), v6.len());
    assert_eq!(
        migrate(&swapped),
        Err(SaveError::Corrupt("a section has the wrong tag or length"))
    );
    // Another tag where `W` stands.
    let mut b = v6.clone();
    b[28] = b'T';
    assert!(matches!(migrate(&b), Err(SaveError::Corrupt(_))));
}

#[test]
fn every_cut_of_a_v6_save_is_refused_and_no_flip_panics() {
    let v6 = as_v6(&busy(fresh(), 6).save().unwrap());
    for n in 0..v6.len() {
        assert!(migrate(&v6[..n]).is_err(), "cut at {n}");
    }
    for i in 0..v6.len() {
        for bit in 0..8 {
            let mut b = v6.clone();
            b[i] ^= 1 << bit;
            // Every flip goes through `migrate`; one byte in 16 also through `World::restore` (debug time).
            match migrate(&b) {
                Ok(m) if i % 16 == 0 => {
                    let _ = World::restore(fresh(), &m);
                }
                _ => {}
            }
        }
    }
}

#[test]
fn a_v7_save_of_another_layout_is_refused() {
    let v9 = busy(fresh(), 3).save().unwrap();
    let v7 = as_v7(&v9);
    // Already 17 sections (a v9 body with a v7 version word).
    let mut b = v9.clone();
    b[4..8].copy_from_slice(&7u32.to_le_bytes());
    assert_eq!(
        migrate(&b),
        Err(SaveError::Corrupt("wrong number of sections"))
    );
    // A byte after the last section.
    let mut b = v7.clone();
    b.push(0);
    assert!(matches!(migrate(&b), Err(SaveError::Corrupt(_))));
    // Another tag where `W` stands.
    let mut b = v7.clone();
    b[28] = b'p';
    assert!(matches!(migrate(&b), Err(SaveError::Corrupt(_))));
    for n in 0..v7.len() {
        assert!(migrate(&v7[..n]).is_err(), "cut at {n}");
    }
}

/// WP12.8-4: the step 8 -> 9 raises the version word and touches nothing else. Worlds with trigger rules saved
/// in format 8 too: `the_v8_save_of_a_world_with_triggers_loads` (`triggers/tests/teams/saving.rs`).
#[test]
fn a_v8_save_becomes_the_v9_save_of_the_same_world() {
    for ticks in [0, 4, 30] {
        let w = busy(fresh(), ticks);
        let v9 = w.save().unwrap();
        let v8 = as_v8(&v9);
        assert_eq!(&v8[4..8], &8u32.to_le_bytes());
        let migrated = migrate(&v8).unwrap();
        assert!(matches!(migrated, Cow::Owned(_)));
        assert_eq!(&migrated[..], &v9[..], "after {ticks} ticks");
        let back = World::restore(fresh(), &migrated).unwrap();
        assert_eq!(back.checksum(), w.checksum());
    }
}

#[test]
fn a_v8_save_of_another_layout_is_refused() {
    let v8 = as_v8(&busy(fresh(), 3).save().unwrap());
    // One section less than format 8 has (a v7 body with a v8 version word).
    let mut b = as_v7(&v8);
    b[4..8].copy_from_slice(&8u32.to_le_bytes());
    assert_eq!(
        migrate(&b),
        Err(SaveError::Corrupt("wrong number of sections"))
    );
    // A byte after the last section.
    let mut b = v8.clone();
    b.push(0);
    assert!(matches!(migrate(&b), Err(SaveError::Corrupt(_))));
    // Another tag where `W` stands.
    let mut b = v8.clone();
    b[28] = b'p';
    assert!(matches!(migrate(&b), Err(SaveError::Corrupt(_))));
    for n in 0..v8.len() {
        assert!(migrate(&v8[..n]).is_err(), "cut at {n}");
    }
}
