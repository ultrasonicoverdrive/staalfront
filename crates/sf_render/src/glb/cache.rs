//! A process-wide cache of decoded `.glb` files and the PNGs beside them (WP0.114e).
//!
//! Decoding a model (the glTF, its meshes and its PNG textures) is the most expensive step of making a
//! roster, and the game does it again at every restart, load, new match and replay, as the tests do for
//! every runner. The cache keeps the *decoded* data: plain CPU data ([`LoadedModel`], meshes and textures
//! as `Arc`), never a renderer, a device or any GPU object, so it is safe in a `static`.
//!
//! - **Two maps.** Models, by the path as given and the axis convention (`front`, `up`,
//!   `metres_per_unit`), kept before [`LoadedModel::scaled`] (a footprint fit), so a fit stays per use.
//!   Sibling PNGs, by path: the five state files of a structure name one PNG, which is decoded once and
//!   shared by all five as one `Arc`.
//! - **Fresh:** a file is stamped (length and modification time) *before* it is read, and every hit stats
//!   the `.glb` and each sibling PNG again and compares. A file rewritten during or after its read
//!   therefore has another stamp than the kept one, and decodes again at the next ask. A file rewritten
//!   with the same length inside the clock resolution of the file system is not seen.
//! - **Errors are not cached:** a file that failed is tried again at the next ask.
//! - **Locks:** a map is locked only to find the slot of a key. A slot's own lock is held while that one
//!   file decodes, so a second ask for the same file waits for the first (and then gets the same `Arc`),
//!   and asks for other files never wait. **Order: model slot, then PNG slot.** The decode of a model asks
//!   for its PNGs while its slot is held; the decode of a PNG asks for nothing. So no thread holding a PNG
//!   slot ever waits for another slot, and there is no cycle. [`cache_stats`] holds one slot at a time.
//! - **Panics:** a slot only changes after a decode went through, so a panic mid-decode leaves the old
//!   state; a poisoned lock is taken over, not fatal.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::SystemTime;

use super::{
    AxisConvention,
    GlbError,
    LoadedModel,
    load_glb_file_with, // the uncached reader, with the source of the sibling PNGs given
    read_sibling_image,
};
use crate::texture::BaseTexture;

/// What a file looked like just before it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Stamp {
    path: PathBuf,
    /// Length and modification time; `None` when the file could not be read (such a stamp never holds).
    seen: Option<(u64, Option<SystemTime>)>,
}

impl Stamp {
    /// The stamp of `path` now.
    fn of(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            seen: std::fs::metadata(path)
                .ok()
                .map(|meta| (meta.len(), meta.modified().ok())),
        }
    }

    fn still_holds(&self) -> bool {
        self.seen.is_some() && Self::of(&self.path) == *self
    }
}

/// A decoded value and the stamps of every file it was made from.
struct Entry<T> {
    stamps: Vec<Stamp>,
    value: Arc<T>,
}

impl<T> Clone for Entry<T> {
    fn clone(&self) -> Self {
        Self {
            stamps: self.stamps.clone(),
            value: self.value.clone(),
        }
    }
}

type Slot<T> = Arc<Mutex<Option<Entry<T>>>>;
type Slots<K, T> = Mutex<BTreeMap<K, Slot<T>>>;

/// `(path, front, up, metres per unit as bits)`; [`AxisConvention`] holds a float, so it is no key itself.
type ModelKey = (PathBuf, u8, u8, u32);

fn model_key(path: &Path, axes: &AxisConvention) -> ModelKey {
    (
        path.to_path_buf(),
        axes.front as u8,
        axes.up as u8,
        axes.metres_per_unit.to_bits(),
    )
}

fn models() -> &'static Slots<ModelKey, LoadedModel> {
    static MODELS: OnceLock<Slots<ModelKey, LoadedModel>> = OnceLock::new();
    MODELS.get_or_init(Mutex::default)
}

fn images() -> &'static Slots<PathBuf, BaseTexture> {
    static IMAGES: OnceLock<Slots<PathBuf, BaseTexture>> = OnceLock::new();
    IMAGES.get_or_init(Mutex::default)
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
    cached_model(path, axes, read_sibling_image)
}

/// [`load_glb_file_cached`] with the reader of a sibling PNG given, so a test can change the file under it.
fn cached_model(
    path: &Path,
    axes: &AxisConvention,
    read_image: impl Fn(&Path) -> Result<BaseTexture, GlbError>,
) -> Result<Arc<LoadedModel>, GlbError> {
    let entry = get_or_decode(models(), model_key(path, axes), path, |stamps| {
        load_glb_file_with(path, axes, &mut |png| {
            let image = get_or_decode(images(), png.to_path_buf(), png, |_| read_image(png))?;
            // The stamp the pixels were read under, not one taken now.
            stamps.extend(image.stamps);
            Ok(image.value)
        })
    })?;
    Ok(entry.value)
}

/// The logic of both maps: the fresh entry of `key`, or what `decode` makes of the file at `path`.
/// `decode` adds the stamps of whatever else it read.
fn get_or_decode<K: Ord, T>(
    slots: &Slots<K, T>,
    key: K,
    path: &Path,
    decode: impl FnOnce(&mut Vec<Stamp>) -> Result<T, GlbError>,
) -> Result<Entry<T>, GlbError> {
    let slot: Slot<T> = lock(slots).entry(key).or_default().clone();
    let mut held = lock(&slot);
    if let Some(entry) = held.as_ref()
        && entry.stamps.iter().all(Stamp::still_holds)
    {
        return Ok(entry.clone());
    }
    // Stamped before it is read: a change during the read then shows at the next ask.
    let mut stamps = vec![Stamp::of(path)];
    match decode(&mut stamps) {
        Ok(value) => {
            let entry = Entry {
                stamps,
                value: Arc::new(value),
            };
            *held = Some(entry.clone());
            Ok(entry)
        }
        Err(e) => {
            *held = None;
            Err(e)
        }
    }
}

/// What the cache holds: files, and the bytes of their meshes and textures (shared ones once).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    /// Decoded `.glb` files (one read under two axis conventions counts twice).
    pub models: usize,
    /// Decoded sibling PNG files.
    pub images: usize,
    /// The vertex, index and UV bytes of the meshes.
    pub mesh_bytes: usize,
    /// The RGBA bytes of the base-colour textures, embedded and sibling.
    pub texture_bytes: usize,
}

/// The values a map holds now; one slot is locked at a time.
fn values<K, T>(slots: &Slots<K, T>) -> Vec<Arc<T>> {
    let slots: Vec<Slot<T>> = lock(slots).values().cloned().collect();
    slots
        .iter()
        .filter_map(|slot| lock(slot).as_ref().map(|entry| entry.value.clone()))
        .collect()
}

/// A count of what the cache holds now (a diagnostic).
pub fn cache_stats() -> CacheStats {
    let (models, images) = (values(models()), values(images()));
    let mut out = CacheStats {
        models: models.len(),
        images: images.len(),
        ..CacheStats::default()
    };
    let mut textures: BTreeMap<*const BaseTexture, usize> = images
        .iter()
        .map(|t| (Arc::as_ptr(t), t.rgba().len()))
        .collect();
    for part in models.iter().flat_map(|m| &m.levels).flat_map(|l| &l.parts) {
        let m = &part.mesh;
        out.mesh_bytes += std::mem::size_of_val(m.vertices.as_slice())
            + std::mem::size_of_val(m.indices.as_slice())
            + std::mem::size_of_val(m.uvs.as_slice());
        if let Some(t) = &m.texture {
            textures.insert(Arc::as_ptr(t), t.rgba().len());
        }
    }
    out.texture_bytes = textures.values().sum();
    out
}

#[cfg(test)]
mod tests;
