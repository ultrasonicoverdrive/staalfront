//! Migrating older world saves to [`FORMAT_VERSION`] (WP13.3b-2, `docs/rules/save.md`, "Migration").
//!
//! One step per format version, and only where the step is format-only: the migrated bytes must be
//! exactly what this build's [`World::save`](crate::world::World::save) writes for the same world.
//! [`World::restore`](crate::world::World::restore) still reads [`FORMAT_VERSION`] alone, so the
//! strict path stays one path; a host calls [`migrate`] first.
//!
//! * v6 -> v7 (WP10.2c): every v6 world is trigger-less (a world with trigger rules could not be
//!   saved before format 7) and the rules digest of a trigger-less world did not change, so the
//!   step inserts the empty section `T` where `World::save` writes it (last), raises the section
//!   count 15 -> 16 and the version 6 -> 7 (in that order in the bytes)
//!
//! Pure byte work: no I/O, no clock, no float, never a panic, whatever the bytes.

use std::borrow::Cow;

use sf_math::bytes::{ByteReader, ByteWriter};

use super::{FORMAT_VERSION, MAGIC, SECTION_TRIGGERS, SECTIONS, SaveError};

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
    let version = version_of(bytes)?;
    if !(OLDEST_FORMAT..=FORMAT_VERSION).contains(&version) {
        return Err(SaveError::Version(version));
    }
    if version == FORMAT_VERSION {
        return Ok(Cow::Borrowed(bytes));
    }
    // version == 6: the only step so far.
    Ok(Cow::Owned(v6_to_v7(bytes)?))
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
    for &tag in &SECTIONS[..V6_SECTIONS] {
        r.section(tag)?;
    }
    r.end()?;
    let mut w = ByteWriter::new();
    w.raw(&bytes[..VERSION_AT]);
    w.u32(7);
    w.raw(&bytes[VERSION_AT + 4..COUNT_AT]);
    w.usize(V6_SECTIONS + 1)?;
    w.raw(&bytes[COUNT_AT + 4..]);
    w.section(SECTION_TRIGGERS, |_| Ok::<(), SaveError>(()))?;
    Ok(w.finish())
}

#[cfg(test)]
#[path = "migrate_tests.rs"]
mod tests;
