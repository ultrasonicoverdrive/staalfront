//! Migrating older world saves to [`FORMAT_VERSION`] (WP13.3b-2, `docs/rules/save.md`, "Migration").
//!
//! One step per format version, and only where the step is format-only: the migrated bytes must be
//! exactly what this build's [`World::save`](crate::world::World::save) writes for the same world.
//! [`World::restore`](crate::world::World::restore) still reads [`FORMAT_VERSION`] alone, so the
//! strict path stays one path; a host calls [`migrate`] first.
//!
//! * v6 -> v7 (WP10.2c): every v6 world is trigger-less (a world with trigger rules could not be
//!   saved before format 7) and the rules digest of a trigger-less world did not change, so the
//!   step inserts the empty section `T` where `World::save` writes it (last), raises the version
//!   word 6 -> 7 and the section count 15 -> 16; nothing else changes
//! * v7 -> v8 (WP11.14d): a world with props could not be saved before format 8 and the rules digest of a
//!   world without props did not change, so the step appends the empty section `p` (last), raises the
//!   version word 7 -> 8 and the section count 16 -> 17; nothing else changes
//!
//! * v8 -> v9 (WP12.8-4): a world with teams could not be saved before format 9, the rules digest of a world
//!   without teams did not change and section `T` of such a world has the same bytes, so the step only raises
//!   the version word 8 -> 9
//!
//! A v6 save goes through all three steps, one after the other.
//!
//! Pure byte work: no I/O, no clock, no float, never a panic, whatever the bytes.

use std::borrow::Cow;

use sf_math::bytes::{ByteReader, ByteWriter};

use super::{FORMAT_VERSION, MAGIC, SECTION_PROPS, SECTION_TRIGGERS, SECTIONS, SaveError};

/// The oldest world format [`migrate`] brings to [`FORMAT_VERSION`]; anything older is refused.
pub const OLDEST_FORMAT: u32 = 6;

/// The byte offset of the format version in a world save (after the magic).
const VERSION_AT: usize = 4;

/// The byte offset of the section count: after the magic, the version, the digest and the tick.
const COUNT_AT: usize = 24;

/// `bytes` (a world save as [`World::save`](crate::world::World::save) of any format from
/// [`OLDEST_FORMAT`] wrote it) as the bytes of a [`FORMAT_VERSION`] save: borrowed when they already
/// are, else rewritten step by step. [`SaveError::Version`] names a format older than
/// [`OLDEST_FORMAT`] or newer than [`FORMAT_VERSION`]; [`SaveError::BadMagic`],
/// [`SaveError::Truncated`] and [`SaveError::Corrupt`] for bytes a step cannot read. Only the
/// layout is checked: the world itself is checked by `World::restore`.
pub fn migrate(bytes: &[u8]) -> Result<Cow<'_, [u8]>, SaveError> {
    // One explicit arm per format: lowering `OLDEST_FORMAT` without writing the new step's arm
    // still refuses that format here (it never falls into another format's step).
    match version_of(bytes)? {
        FORMAT_VERSION => Ok(Cow::Borrowed(bytes)),
        8 => Ok(Cow::Owned(v8_to_v9(bytes)?)),
        7 => Ok(Cow::Owned(v8_to_v9(&v7_to_v8(bytes)?)?)),
        6 => Ok(Cow::Owned(v8_to_v9(&v7_to_v8(&v6_to_v7(bytes)?)?)?)),
        other => Err(SaveError::Version(other)),
    }
}

/// The format version of a world save, after its magic.
fn version_of(bytes: &[u8]) -> Result<u32, SaveError> {
    let mut r = ByteReader::new(bytes);
    if r.take(MAGIC.len()).map_err(|_| SaveError::BadMagic)? != MAGIC {
        return Err(SaveError::BadMagic);
    }
    Ok(r.u32()?)
}

/// The sections of format 6: those of format 7 without `T`.
const V6_SECTIONS: usize = 15;

/// v6 -> v7: the 15 sections of format 6 in their order, then the empty section `T`.
fn v6_to_v7(bytes: &[u8]) -> Result<Vec<u8>, SaveError> {
    let mut r = ByteReader::new(bytes);
    r.take(COUNT_AT)?;
    if r.usize()? != V6_SECTIONS {
        return Err(SaveError::Corrupt("wrong number of sections"));
    }
    // The first 15 tags of format 7 are the v6 order (`W` .. `V`); format 7 added `T` after them
    for &tag in &SECTIONS[..V6_SECTIONS] {
        r.section(tag)?;
    }
    r.end()?;
    let mut w = ByteWriter::new();
    w.raw(&bytes[..VERSION_AT]);
    // The target of this step (7), not `FORMAT_VERSION`: a later format adds its own step after this.
    w.u32(7);
    w.raw(&bytes[VERSION_AT + 4..COUNT_AT]);
    w.usize(V6_SECTIONS + 1)?;
    w.raw(&bytes[COUNT_AT + 4..]);
    w.section(SECTION_TRIGGERS, |_| Ok::<(), SaveError>(()))?;
    Ok(w.finish())
}

/// The sections of format 7: those of format 8 without `p`.
const V7_SECTIONS: usize = 16;

/// v7 -> v8: the 16 sections of format 7 in their order, then the empty section `p`.
fn v7_to_v8(bytes: &[u8]) -> Result<Vec<u8>, SaveError> {
    let mut r = ByteReader::new(bytes);
    r.take(COUNT_AT)?;
    if r.usize()? != V7_SECTIONS {
        return Err(SaveError::Corrupt("wrong number of sections"));
    }
    // The first 16 tags of format 8 are the v7 order (`W` .. `T`); format 8 added `p` after them
    for &tag in &SECTIONS[..V7_SECTIONS] {
        r.section(tag)?;
    }
    r.end()?;
    let mut w = ByteWriter::new();
    w.raw(&bytes[..VERSION_AT]);
    // The target of this step (8), not `FORMAT_VERSION`: a later format adds its own step after this.
    w.u32(8);
    w.raw(&bytes[VERSION_AT + 4..COUNT_AT]);
    w.usize(V7_SECTIONS + 1)?;
    w.raw(&bytes[COUNT_AT + 4..]);
    w.section(SECTION_PROPS, |_| Ok::<(), SaveError>(()))?;
    Ok(w.finish())
}

/// The sections of format 8, the same as those of format 9.
const V8_SECTIONS: usize = 17;

/// v8 -> v9: the 17 sections of format 8 in their order, untouched.
fn v8_to_v9(bytes: &[u8]) -> Result<Vec<u8>, SaveError> {
    let mut r = ByteReader::new(bytes);
    r.take(COUNT_AT)?;
    if r.usize()? != V8_SECTIONS {
        return Err(SaveError::Corrupt("wrong number of sections"));
    }
    for &tag in &SECTIONS[..V8_SECTIONS] {
        r.section(tag)?;
    }
    r.end()?;
    let mut w = ByteWriter::new();
    w.raw(&bytes[..VERSION_AT]);
    // The target of this step (9), not `FORMAT_VERSION`: a later format adds its own step after this.
    w.u32(9);
    w.raw(&bytes[VERSION_AT + 4..]);
    Ok(w.finish())
}

#[cfg(test)]
#[path = "migrate_tests.rs"]
mod tests;
