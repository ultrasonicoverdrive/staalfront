//! A process-wide cache of decoded `.glb` files (WP0.114e).
//!
//! Decoding a model (the glTF, its meshes and its PNG textures) is the most expensive step of making a
//! roster, and the game does it again at every restart, load, new match and replay, as the tests do for
//! every runner. The cache keeps the *decoded* model: plain CPU data ([`LoadedModel`], textures as
//! `Arc`), never a renderer, a device or any GPU object, so it is safe in a `static`.
//!
//! - **Key:** the path as given and the axis convention (`front`, `up`, `metres_per_unit`). The model is
//!   cached before [`LoadedModel::scaled`] (a footprint fit), so a fit stays per use.
//! - **Fresh:** every hit stats the `.glb` and each sibling PNG it read and compares length and
//!   modification time with the stamps taken when it was decoded; a changed file decodes again. A file
//!   rewritten with the same length inside the clock resolution of the file system is not seen.
//! - **Errors are not cached:** a file that failed is tried again at the next ask.
//! - **Locks:** the global map is locked only to find the slot of a key. The slot's own lock is held
//!   while that one file decodes, so a second ask for the same file waits for the first (and then gets
//!   the same `Arc`), and asks for other files never wait. A slot only changes after a decode went
//!   through, so a panic mid-decode leaves the old state; a poisoned lock is taken over, not fatal.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::SystemTime;

use super::{
    AxisConvention,
    GlbError,
    LoadedModel,
    MeshData,
    load_glb_file_tracking, // the uncached reader
};

/// What a file looked like when it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    /// The stamp of `path` now; `None` when it cannot be read (then a stamp never matches).
    fn of(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        Some(Self {
            path: path.to_path_buf(),
            len: meta.len(),
            modified: meta.modified().ok(),
        })
    }

    fn still_holds(&self) -> bool {
        Self::of(&self.path).is_some_and(|now| now == *self)
    }
}

struct Entry {
    stamps: Vec<Stamp>,
    model: Arc<LoadedModel>,
}

type Slot = Arc<Mutex<Option<Entry>>>;

/// `(path, front, up, metres per unit as bits)`; [`AxisConvention`] holds a float, so it is no key itself.
type Key = (PathBuf, u8, u8, u32);

fn key_of(path: &Path, axes: &AxisConvention) -> Key {
    (
        path.to_path_buf(),
        axes.front as u8,
        axes.up as u8,
        axes.metres_per_unit.to_bits(),
    )
}

fn slots() -> &'static Mutex<BTreeMap<Key, Slot>> {
    static SLOTS: OnceLock<Mutex<BTreeMap<Key, Slot>>> = OnceLock::new();
    SLOTS.get_or_init(Mutex::default)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// [`super::load_glb_file`] through the cache: the decoded model, shared. The file is decoded again
/// when it (or a sibling PNG it read) changed since, and never twice at once.
///
/// # Errors
/// The errors of [`super::load_glb_file`]; they are not remembered.
pub fn load_glb_file_cached(
    path: &Path,
    axes: &AxisConvention,
) -> Result<Arc<LoadedModel>, GlbError> {
    if std::env::var_os("SF_NO_MODEL_CACHE").is_some() {
        // TEMPORARY, for the before/after measurement only; removed before the PR is final.
        return load_glb_file_tracking(path, axes, &mut Vec::new()).map(Arc::new);
    }
    get_or_decode(path, axes, |reads| {
        load_glb_file_tracking(path, axes, reads)
    })
}

/// The cache's whole logic, with the decode as a parameter so a test can make it panic.
fn get_or_decode(
    path: &Path,
    axes: &AxisConvention,
    decode: impl FnOnce(&mut Vec<PathBuf>) -> Result<LoadedModel, GlbError>,
) -> Result<Arc<LoadedModel>, GlbError> {
    let slot: Slot = lock(slots()).entry(key_of(path, axes)).or_default().clone();
    let mut held = lock(&slot);
    if let Some(entry) = held.as_ref()
        && entry.stamps.iter().all(Stamp::still_holds)
    {
        return Ok(entry.model.clone());
    }
    // Stamp the glb before it is read: a change during the read then shows at the next ask.
    let glb_stamp = Stamp::of(path);
    let mut reads = Vec::new();
    let model = match decode(&mut reads) {
        Ok(model) => Arc::new(model),
        Err(e) => {
            *held = None;
            return Err(e);
        }
    };
    let stamps: Option<Vec<Stamp>> = std::iter::once(glb_stamp)
        .chain(reads.iter().map(|p| Stamp::of(p)))
        .collect();
    *held = stamps.map(|stamps| Entry {
        stamps,
        model: model.clone(),
    });
    Ok(model)
}

/// What the cache holds: files, and the bytes of their meshes and textures (shared textures once).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub models: usize,
    pub mesh_bytes: usize,
    pub texture_bytes: usize,
}

/// A count of what the cache holds now (a diagnostic; it locks every slot in turn).
pub fn cache_stats() -> CacheStats {
    let slots: Vec<Slot> = lock(slots()).values().cloned().collect();
    let mut out = CacheStats::default();
    let mut seen = std::collections::BTreeSet::new();
    for slot in slots {
        let held = lock(&slot);
        let Some(entry) = held.as_ref() else { continue };
        out.models += 1;
        for level in &entry.model.levels {
            for part in &level.parts {
                let m: &MeshData = &part.mesh;
                out.mesh_bytes += std::mem::size_of_val(m.vertices.as_slice())
                    + std::mem::size_of_val(m.indices.as_slice())
                    + std::mem::size_of_val(m.uvs.as_slice());
                if let Some(t) = &m.texture
                    && seen.insert(Arc::as_ptr(t) as usize)
                {
                    out.texture_bytes += t.rgba().len();
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
