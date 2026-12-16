//! Set v6, category `vehicles`: the 16 painted vehicles and vessels of WP11.12b, written exactly as
//! `--vehicles` writes them (this is the same [`crate::vehicles`] call). The likeness packages
//! 11.12h-i replace the recipes behind it.

/// `<stem>.glb` for every vehicle of [`crate::VEHICLE_STEMS`], in stem order.
pub fn files() -> Vec<(String, Vec<u8>)> {
    crate::vehicles()
        .into_iter()
        .map(|v| (format!("{}.glb", v.model.stem), v.painted.glb))
        .collect()
}
