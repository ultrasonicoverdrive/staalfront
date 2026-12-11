//! Tests of [`migrate`] on worlds built here; the committed v6 file is tested in `sf_headless`
//! (`tests/save_migrate.rs`).

use std::borrow::Cow;

use super::super::tests::{busy, fresh};
use super::*;
use crate::world::World;

/// A v6 save of the world `v7` describes, made by hand the way the build before WP10.2c wrote it:
/// version 6, 15 sections, no `T` (the last 5 bytes of a trigger-less v7 save).
fn as_v6(v7: &[u8]) -> Vec<u8> {
    assert_eq!(&v7[v7.len() - 5..], &[b'T', 0, 0, 0, 0]);
    let mut v6 = v7[..v7.len() - 5].to_vec();
    v6[4..8].copy_from_slice(&6u32.to_le_bytes());
    v6[24..28].copy_from_slice(&15u32.to_le_bytes());
    v6
}

#[test]
fn a_v7_save_passes_through_borrowed() {
    let bytes = busy(fresh(), 9).save().unwrap();
    assert!(matches!(migrate(&bytes), Ok(Cow::Borrowed(b)) if b == &bytes[..]));
    assert_eq!(OLDEST_FORMAT, 6);
}

#[test]
fn a_v6_save_becomes_the_v7_save_of_the_same_world() {
    for ticks in [0, 4, 30] {
        let w = busy(fresh(), ticks);
        let v7 = w.save().unwrap();
        let v6 = as_v6(&v7);
        let migrated = migrate(&v6).unwrap();
        assert!(matches!(migrated, Cow::Owned(_)));
        assert_eq!(&migrated[..], &v7[..], "after {ticks} ticks");
        let back = World::restore(fresh(), &migrated).unwrap();
        assert_eq!(back.checksum(), w.checksum());
    }
}

#[test]
fn formats_outside_six_to_seven_are_refused_with_their_number() {
    let v6 = as_v6(&busy(fresh(), 3).save().unwrap());
    for v in [0u32, 1, 5, 8, 9, u32::MAX] {
        let mut b = v6.clone();
        b[4..8].copy_from_slice(&v.to_le_bytes());
        assert_eq!(migrate(&b), Err(SaveError::Version(v)), "format {v}");
    }
    assert_eq!(
        SaveError::Version(5).to_string(),
        "save format 5, this build reads 7"
    );
    assert_eq!(migrate(b"SF"), Err(SaveError::BadMagic));
    assert_eq!(migrate(b"XXXX\x06\0\0\0"), Err(SaveError::BadMagic));
    assert_eq!(migrate(b"SFSV\x06\0"), Err(SaveError::Truncated));
}

#[test]
fn a_v6_save_of_another_layout_is_refused() {
    let v6 = as_v6(&busy(fresh(), 3).save().unwrap());
    // Already 16 sections (a v7 body with a v6 version word).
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
