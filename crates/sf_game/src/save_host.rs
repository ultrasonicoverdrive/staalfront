//! The game's own part of a save file (WP13.1e-3, `docs/rules/save.md` "Saving and loading in the game"): section
//! `H` of `sf_headless::savefile`, host version 2. What the player remembers and where they looked, which the
//! world does not hold and cannot give back:
//!
//! * the ghosts of the other side's structures under fog ([`crate::fog_view::GhostBook`]), so that a structure
//!   the player saw and then lost sight of is still drawn after a load;
//! * the camera: its focus on the ground (metres) and its zoom.
//!
//! The selection is not kept: a loaded game starts with nothing selected.
//!
//! Layout, little-endian (the bytes after the host version):
//!
//! | Part | Content |
//! |---|---|
//! | ghosts | `u32` count, then per ghost ascending by id: `u32` index, `u32` generation, `u16` kind, `u8` owner, `u32` anchor x, `u32` anchor y, `u8` width, `u8` height, `i64` x and `i64` y (raw fixed point), `u8` facing, `u8` stage ([`stage_code`]), `u8` shape |
//! | camera | `u64` focus x, `u64` focus y, `u64` zoom: the bits of each `f64` |
//!
//! Presentation state only: nothing here enters the simulation or its checksum. The camera is the one place a
//! float is saved; it is written as its exact bits and refused unless finite (and the zoom in 0..=1).

use sf_data::damage::Stage;
use sf_headless::savefile::SaveFileError;
use sf_math::bytes::{ByteReader, ByteWriter};
use sf_math::{Facing, Fx, Vec2};
use sf_sim::{Cell, EntityId, Kind, PlayerId};

use crate::fog_view::{Ghost, GhostBook};

/// The fewest bytes one ghost takes.
const GHOST_BYTES: usize = 4 + 4 + 2 + 1 + 4 + 4 + 1 + 1 + 8 + 8 + 1 + 1 + 1;

/// Where the camera looked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameraState {
    /// The focus on the ground, in metres.
    pub focus: (f64, f64),
    /// The zoom, `0` closest, `1` the whole map.
    pub zoom: f64,
}

/// The host state of a save file.
#[derive(Clone, Debug, PartialEq)]
pub struct HostState {
    /// The ghost book's records, ascending by id.
    pub ghosts: Vec<Ghost>,
    /// The camera.
    pub camera: CameraState,
}

impl HostState {
    /// The state of a running game: its ghost book and its camera.
    pub fn of(ghosts: &GhostBook, focus: (f64, f64), zoom: f64) -> HostState {
        HostState {
            ghosts: ghosts.records().cloned().collect(),
            camera: CameraState { focus, zoom },
        }
    }
}

/// The number a stage of damage is written as. Pinned: a renumbering changes every save file.
pub fn stage_code(stage: Stage) -> u8 {
    match stage {
        Stage::Intact => 0,
        Stage::Damaged => 1,
        Stage::Heavy => 2,
    }
}

fn stage_of(code: u8) -> Option<Stage> {
    match code {
        0 => Some(Stage::Intact),
        1 => Some(Stage::Damaged),
        2 => Some(Stage::Heavy),
        _ => None,
    }
}

/// The bytes of `state` for section `H`.
pub fn encode(state: &HostState) -> Vec<u8> {
    let mut w = ByteWriter::new();
    // A book never holds 2^32 ghosts; the cast is exact for every real game.
    w.u32(state.ghosts.len() as u32);
    for g in &state.ghosts {
        w.u32(g.id.index());
        w.u32(g.id.generation());
        w.u16(g.kind.0);
        w.u8(g.owner.0);
        w.u32(g.anchor.x);
        w.u32(g.anchor.y);
        w.u8(g.width);
        w.u8(g.height);
        w.i64(g.pos.x.raw());
        w.i64(g.pos.y.raw());
        w.u8(g.facing.raw());
        w.u8(stage_code(g.stage));
        // Always fits: `roster::MAX_ROLE_SHAPES`.
        w.u8(u8::try_from(g.shape).unwrap_or(0));
    }
    w.u64(state.camera.focus.0.to_bits());
    w.u64(state.camera.focus.1.to_bits());
    w.u64(state.camera.zoom.to_bits());
    w.finish()
}

/// Reads the bytes of section `H`. Never panics, whatever the bytes; refuses ghosts out of order, an unknown stage,
/// a camera that is not finite and bytes after the camera.
pub fn decode(bytes: &[u8]) -> Result<HostState, SaveFileError> {
    let mut r = ByteReader::new(bytes);
    let n = r.count(GHOST_BYTES)?;
    let mut ghosts: Vec<Ghost> = Vec::with_capacity(n);
    for _ in 0..n {
        let id = EntityId::new(r.u32()?, r.u32()?);
        let kind = Kind(r.u16()?);
        let owner = PlayerId(r.u8()?);
        let anchor = Cell::new(r.u32()?, r.u32()?);
        let (width, height) = (r.u8()?, r.u8()?);
        let pos = Vec2::new(Fx::from_raw(r.i64()?), Fx::from_raw(r.i64()?));
        let facing = Facing::new(r.u8()?);
        let stage = stage_of(r.u8()?).ok_or(SaveFileError::Malformed("an unknown ghost stage"))?;
        let shape = r.u8()?;
        if ghosts.last().is_some_and(|last| last.id >= id) {
            return Err(SaveFileError::Malformed(
                "the ghosts are not ascending by id",
            ));
        }
        ghosts.push(Ghost {
            id,
            kind,
            owner,
            anchor,
            width,
            height,
            pos,
            facing,
            stage,
            shape: u16::from(shape),
        });
    }
    let focus = (f64::from_bits(r.u64()?), f64::from_bits(r.u64()?));
    let zoom = f64::from_bits(r.u64()?);
    if !(focus.0.is_finite() && focus.1.is_finite()) {
        return Err(SaveFileError::Malformed("the camera focus is not a number"));
    }
    if !(0.0..=1.0).contains(&zoom) {
        return Err(SaveFileError::Malformed("the camera zoom is not 0 to 1"));
    }
    if !r.is_empty() {
        return Err(SaveFileError::Malformed("bytes after the camera"));
    }
    Ok(HostState {
        ghosts,
        camera: CameraState { focus, zoom },
    })
}

#[cfg(test)]
mod tests;
