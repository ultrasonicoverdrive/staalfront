//! The look of the radar map in use (WP11.17m-3): `assets/config/radar_look.ron` ([`sf_ui::RadarLook`]), read
//! again while a debug build runs. The next frame paints the map with it.

use sf_ui::RadarLook;

/// The look in use; `None` until it is asked for.
static LOOK: std::sync::RwLock<Option<&'static RadarLook>> = std::sync::RwLock::new(None);

/// The look in use: the shipped one, or the last file that was read again ([`reload`]).
pub fn shipped() -> &'static RadarLook {
    let now = *LOOK.read().unwrap_or_else(|e| e.into_inner());
    now.unwrap_or_else(|| {
        let mut slot = LOOK.write().unwrap_or_else(|e| e.into_inner());
        slot.get_or_insert_with(|| Box::leak(Box::new(RadarLook::embedded())))
    })
}

/// Takes `text` as the look from now on. A wrong file changes nothing. Each reload keeps its few hundred
/// bytes until the game ends, so that what is drawn may hold on to a look. What the terrain types are
/// (`kinds`) is read when a map is loaded.
pub fn reload(text: &str) -> Result<(), String> {
    let read: &'static RadarLook = Box::leak(Box::new(RadarLook::parse(text)?));
    *LOOK.write().unwrap_or_else(|e| e.into_inner()) = Some(read);
    Ok(())
}
