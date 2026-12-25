//! One route table for debug hot-reload of look files under `assets/config/` (WP1.17).
//!
//! Only files directly under `<assets>/config/` are routed. Sim, map and scenario files
//! never have an entry. Release builds do not start the watcher.

use std::path::Path;

use sf_data::ao_look::AoLook;
use sf_data::bloom_look::BloomLook;
use sf_data::debug_look::DebugLook;
use sf_data::decal_look::DecalLook;
use sf_data::effects::Effects;
use sf_data::foliage_look::FoliageLook;
use sf_data::haze_look::HazeLook;
use sf_data::shadow_look::ShadowLook;
use sf_data::smoke_look::SmokeLook;
use sf_data::surface_look::SurfaceLook;
use sf_render::renderer::Renderer;

use crate::Options;
use crate::light_state::LightState;

/// What a routed file reloads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Grade,
    Light,
    Haze,
    Bloom,
    Ao,
    Smoke,
    Decal,
    Surface,
    Foliage,
    Shadow,
    /// Only the `dust` block of `effects.ron` reloads.
    EffectsDust,
    /// `debug_look.ron` (WP1.18): the gizmo lines' CPU limits and colours; read fresh every frame by
    /// `debug_gizmos::fill`, nothing to push to the renderer here.
    Gizmos,
    /// `hud_material.ron` (WP11.17m-2): the HUD reads it anew every frame ([`crate::hud_material`]).
    HudMaterial,
    /// `radar_look.ron` (WP11.17m-3): the next frame paints the map with it ([`crate::radar_look`]).
    Radar,
    /// `ground_dress.ron` (WP11.20d-2): the outcrops are placed anew ([`crate::ground_dress`]).
    Dress,
    /// Handled by the existing `reload_style` path.
    Units,
    /// Handled by the existing `hud.reload_config` path.
    Ui,
    /// Handled by `sf_engine` plus `reload_shipped_keys`.
    Input,
}

/// How the game reacts when a file under `<assets>/config/` changes in a debug build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Reload(Target),
    Restart(&'static str),
}

/// Every routed file directly under `assets/config/`.
pub const ROUTES: &[(&str, Route)] = &[
    // Reloaded look files (11)
    ("grade_look.ron", Route::Reload(Target::Grade)),
    ("light_look.ron", Route::Reload(Target::Light)),
    ("haze_look.ron", Route::Reload(Target::Haze)),
    ("bloom_look.ron", Route::Reload(Target::Bloom)),
    ("ao_look.ron", Route::Reload(Target::Ao)),
    ("smoke_look.ron", Route::Reload(Target::Smoke)),
    ("decal_look.ron", Route::Reload(Target::Decal)),
    ("surface_look.ron", Route::Reload(Target::Surface)),
    ("foliage_look.ron", Route::Reload(Target::Foliage)),
    ("shadow_look.ron", Route::Reload(Target::Shadow)),
    ("debug_look.ron", Route::Reload(Target::Gizmos)),
    // Other reloaded config files
    ("effects.ron", Route::Reload(Target::EffectsDust)),
    ("units.ron", Route::Reload(Target::Units)),
    ("hud_material.ron", Route::Reload(Target::HudMaterial)),
    ("radar_look.ron", Route::Reload(Target::Radar)),
    ("ground_dress.ron", Route::Reload(Target::Dress)),
    ("ui.ron", Route::Reload(Target::Ui)),
    ("input.ron", Route::Reload(Target::Input)),
    // Restart-needed look files (13)
    (
        "anim_look.ron",
        Route::Restart("animation book is built once at start; reloading may reset clip state"),
    ),
    (
        "fog_look.ron",
        Route::Restart("fog parameters are baked into the fog renderer at start"),
    ),
    (
        "match_look.ron",
        Route::Restart("match result banner look is built once at start"),
    ),
    (
        "menu_look.ron",
        Route::Restart("menu layout is built once at start"),
    ),
    (
        "mission_look.ron",
        Route::Restart("mission message panel look is built once at start"),
    ),
    (
        "money_look.ron",
        Route::Restart("economy HUD settings are built once at start"),
    ),
    (
        "production_look.ron",
        Route::Restart("production sidebar settings are built once at start"),
    ),
    (
        "repair_look.ron",
        Route::Restart("repair overlay settings are built once at start"),
    ),
    (
        "selection_look.ron",
        Route::Restart("the selection's rings are painted into the UI atlas once at start"),
    ),
    (
        "storage_look.ron",
        Route::Restart("storage indicator settings are built once at start"),
    ),
    (
        "terrain_look.ron",
        Route::Restart("terrain look is baked into the terrain pipeline and textures at start"),
    ),
    (
        "vehicle_look.ron",
        Route::Restart("vehicle tuning is baked into the instancer and model setup at start"),
    ),
    (
        "vision_look.ron",
        Route::Restart("vision overlay settings are built once at start"),
    ),
];

/// Returns the route for `path` if and only if it sits directly under `<assets_root>/config/`.
pub fn route_for(assets_root: &Path, path: &Path) -> Option<&'static Route> {
    let config_dir = assets_root.join("config");
    let config_canon = config_dir.canonicalize().unwrap_or(config_dir);
    let path_canon = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let parent = path_canon.parent()?;
    if parent != config_canon {
        return None;
    }
    let name = path_canon.file_name()?.to_str()?;
    ROUTES
        .iter()
        .find(|(entry, _)| *entry == name)
        .map(|(_, r)| r)
}

/// File watchers (RON and shader) are disabled under `--shots` and `--bench`.
pub fn watch_allowed(shots: bool, bench: bool) -> bool {
    !shots && !bench
}

/// In-memory copy of the reloadable looks (initialized from `embedded()`).
pub struct Looks {
    pub haze: HazeLook,
    pub bloom: BloomLook,
    pub ao: AoLook,
    pub smoke: SmokeLook,
    pub decal: DecalLook,
    pub surface: SurfaceLook,
    pub foliage: FoliageLook,
    pub shadow: ShadowLook,
    pub dust: Effects,
    pub gizmos: DebugLook,
}

impl Looks {
    pub fn embedded() -> Self {
        Self {
            haze: HazeLook::embedded(),
            bloom: BloomLook::embedded(),
            ao: AoLook::embedded(),
            smoke: SmokeLook::embedded(),
            decal: DecalLook::embedded(),
            surface: SurfaceLook::embedded(),
            foliage: FoliageLook::embedded(),
            shadow: ShadowLook::embedded(),
            dust: Effects::embedded(),
            gizmos: DebugLook::embedded(),
        }
    }

    /// Parses `text` for `target`. Assigns into `self` only when parsing succeeds.
    pub fn take(&mut self, target: Target, text: &str) -> Result<Change, String> {
        match target {
            Target::Haze => {
                let look = HazeLook::parse(text)?;
                self.haze = look;
                Ok(Change::Haze(look))
            }
            Target::Bloom => {
                let look = BloomLook::parse(text)?;
                self.bloom = look;
                Ok(Change::Bloom(look))
            }
            Target::Ao => {
                let look = AoLook::parse(text)?;
                self.ao = look;
                Ok(Change::Ao(look))
            }
            Target::Smoke => {
                let look = SmokeLook::parse(text)?;
                self.smoke = look.clone();
                Ok(Change::Smoke(look))
            }
            Target::Decal => {
                let look = DecalLook::parse(text)?;
                self.decal = look.clone();
                Ok(Change::Decal(Box::new(look)))
            }
            Target::Surface => {
                let look = SurfaceLook::parse(text)?;
                self.surface = look;
                Ok(Change::Surface(look))
            }
            Target::Foliage => {
                let look = FoliageLook::parse(text)?;
                self.foliage = look;
                Ok(Change::Foliage(look))
            }
            Target::Shadow => {
                let look = ShadowLook::parse(text)?;
                self.shadow = look;
                Ok(Change::Shadow(look))
            }
            Target::EffectsDust => {
                let effects = Effects::from_ron(text).map_err(|e| e.to_string())?;
                self.dust.dust = effects.dust.clone();
                Ok(Change::EffectsDust(Box::new(effects)))
            }
            Target::Gizmos => {
                let look = DebugLook::parse(text)?;
                self.gizmos = look;
                Ok(Change::Gizmos(look))
            }
            Target::Grade
            | Target::Light
            | Target::HudMaterial
            | Target::Units
            | Target::Ui
            | Target::Radar
            | Target::Dress
            | Target::Input => Err(format!("{target:?} is handled by its own reload path")),
        }
    }
}

/// A validated look change ready to be applied to the renderer or effects player.
pub enum Change {
    Haze(HazeLook),
    Bloom(BloomLook),
    Ao(AoLook),
    Smoke(SmokeLook),
    Decal(Box<DecalLook>),
    Surface(SurfaceLook),
    Foliage(FoliageLook),
    Shadow(ShadowLook),
    EffectsDust(Box<Effects>),
    Gizmos(DebugLook),
}

/// Applies a renderer-side [`Change`], honouring `--haze off`, `--bloom off`,
/// `--ao off` and `--surface off`, and re-pushing dependent light parameters.
pub fn apply_to_renderer(
    change: &Change,
    renderer: &mut Renderer,
    light: &LightState,
    options: &Options,
) -> Result<(), String> {
    match change {
        Change::Haze(look) => {
            if options.haze && look.enabled {
                renderer.set_haze(Some(*look))?;
            } else {
                renderer.set_haze(None)?;
            }
        }
        Change::Bloom(look) => {
            if options.bloom && look.enabled {
                renderer.set_bloom(Some(*look))?;
                renderer.set_bloom_light(light.bloom_light());
            } else {
                renderer.set_bloom(None)?;
            }
        }
        Change::Ao(look) => {
            if options.ao && look.enabled {
                renderer.set_ao(Some(*look))?;
            } else {
                renderer.set_ao(None)?;
            }
        }
        Change::Surface(look) => {
            let mut next = *look;
            next.enabled &= options.surface;
            renderer.set_surface_look(next);
        }
        Change::Foliage(look) => {
            renderer.set_foliage_look(options.woods.look(*look));
        }
        Change::Shadow(_) | Change::Smoke(_) | Change::Decal(_) | Change::EffectsDust(_) => {}
        // Read fresh from `looks.gizmos` by `debug_gizmos::fill` every frame; nothing to push here.
        Change::Gizmos(_) => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assets_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
    }

    #[test]
    fn every_look_file_has_a_route_or_a_restart_entry() {
        let config_dir = assets_dir().join("config");
        let mut on_disk = Vec::new();
        for entry in std::fs::read_dir(&config_dir).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            if name.ends_with("_look.ron") {
                on_disk.push(name);
            }
        }
        on_disk.sort();
        assert!(!on_disk.is_empty());
        for name in &on_disk {
            assert!(
                ROUTES.iter().any(|(entry, _)| entry == name),
                "missing route entry for {name}"
            );
        }
        let root = assets_dir();
        for (entry, route) in ROUTES {
            let path = config_dir.join(entry);
            assert!(
                path.exists(),
                "ROUTES entry {entry} does not exist in assets/config/"
            );
            assert_eq!(
                route_for(&root, &path),
                Some(route),
                "route_for failed to resolve {entry}"
            );
        }
    }

    #[test]
    fn the_reloading_files_are_exactly_these() {
        let mut got: Vec<&str> = ROUTES
            .iter()
            .filter_map(|(name, route)| matches!(route, Route::Reload(_)).then_some(*name))
            .collect();
        got.sort();
        let mut expected = vec![
            "ao_look.ron",
            "bloom_look.ron",
            "debug_look.ron",
            "decal_look.ron",
            "effects.ron",
            "foliage_look.ron",
            "grade_look.ron",
            "ground_dress.ron",
            "haze_look.ron",
            "hud_material.ron",
            "input.ron",
            "light_look.ron",
            "radar_look.ron",
            "shadow_look.ron",
            "smoke_look.ron",
            "surface_look.ron",
            "ui.ron",
            "units.ron",
        ];
        expected.sort();
        assert_eq!(got, expected);
    }

    #[test]
    fn sim_files_are_never_routed() {
        let root = assets_dir();
        for name in [
            "unit_defs.ron",
            "weapon_defs.ron",
            "unit_classes.ron",
            "sim.ron",
            "terrain_types.ron",
        ] {
            let path = root.join("config").join(name);
            assert!(
                route_for(&root, &path).is_none(),
                "{name} must not be routed"
            );
        }
        assert!(route_for(&root, &root.join("maps/test.ron")).is_none());
        assert!(route_for(&root, &root.join("scenarios/test.ron")).is_none());
    }

    #[test]
    fn a_file_outside_config_is_never_routed() {
        let root = assets_dir();
        assert!(route_for(&root, &root.join("grade_look.ron")).is_none());
        assert!(route_for(&root, &root.join("config/sub/grade_look.ron")).is_none());
        assert!(route_for(&root, Path::new("other/config/grade_look.ron")).is_none());
    }

    #[test]
    fn a_refused_file_keeps_the_old_look() {
        let cases: [(Target, String); 10] = [
            (
                Target::Haze,
                sf_data::haze_look::EMBEDDED_HAZE_LOOK.replacen(
                    "sky_amount: 0.0",
                    "sky_amount: 2.0",
                    1,
                ),
            ),
            (
                Target::Bloom,
                sf_data::bloom_look::EMBEDDED_BLOOM_LOOK.replacen("levels: 4", "levels: 9", 1),
            ),
            (
                Target::Ao,
                sf_data::ao_look::EMBEDDED_AO_LOOK.replacen("radius_m: 0.7", "radius_m: 9.0", 1),
            ),
            (
                Target::Smoke,
                sf_data::smoke_look::EMBEDDED_SMOKE_LOOK.replacen(
                    "size_scale: 1.6",
                    "size_scale: 0.0",
                    1,
                ),
            ),
            (
                Target::Decal,
                sf_data::decal_look::EMBEDDED_DECAL_LOOK.replacen(
                    "capacity: 3072",
                    "capacity: 0",
                    1,
                ),
            ),
            (
                Target::Surface,
                sf_data::surface_look::EMBEDDED_SURFACE_LOOK.replacen(
                    "normal_strength: 1.0",
                    "normal_strength: 2.5",
                    1,
                ),
            ),
            (
                Target::Foliage,
                sf_data::foliage_look::EMBEDDED_FOLIAGE_LOOK.replacen(
                    "strength_m: 0.14",
                    "strength_m: 5.0",
                    1,
                ),
            ),
            (
                Target::Shadow,
                sf_data::shadow_look::EMBEDDED_SHADOW_LOOK.replacen(
                    "min_radius: 0.3",
                    "min_radius: -1.0",
                    1,
                ),
            ),
            (
                Target::EffectsDust,
                sf_data::effects::EMBEDDED_EFFECTS.replacen("max_px: 320.0", "max_px: 4.0", 1),
            ),
            (
                Target::Gizmos,
                sf_data::debug_look::EMBEDDED_DEBUG_LOOK.replacen(
                    "max_lines: 16384",
                    "max_lines: 100",
                    1,
                ),
            ),
        ];
        let mut looks = Looks::embedded();
        let before_haze = looks.haze;
        let before_bloom = looks.bloom;
        let before_ao = looks.ao;
        let before_smoke = looks.smoke.clone();
        let before_decal = looks.decal.clone();
        let before_surface = looks.surface;
        let before_foliage = looks.foliage;
        let before_shadow = looks.shadow;
        let before_dust = looks.dust.dust.clone();
        let before_gizmos = looks.gizmos;

        for (target, bad) in &cases {
            let err = looks.take(*target, bad);
            assert!(err.is_err(), "{target:?} should fail range validation");
        }

        assert_eq!(looks.haze, before_haze);
        assert_eq!(looks.bloom, before_bloom);
        assert_eq!(looks.ao, before_ao);
        assert_eq!(looks.smoke, before_smoke);
        assert_eq!(looks.decal, before_decal);
        assert_eq!(looks.surface, before_surface);
        assert_eq!(looks.foliage, before_foliage);
        assert_eq!(looks.shadow, before_shadow);
        assert_eq!(looks.dust.dust, before_dust);
        assert_eq!(looks.gizmos, before_gizmos);
    }

    #[test]
    fn a_good_file_replaces_only_its_own_look() {
        let mut looks = Looks::embedded();
        let before_haze = looks.haze;
        let before_bloom = looks.bloom;
        let before_ao = looks.ao;
        let before_smoke = looks.smoke.clone();
        let before_decal = looks.decal.clone();
        let before_surface = looks.surface;
        let before_foliage = looks.foliage;
        let before_shadow = looks.shadow;
        let before_dust = looks.dust.dust.clone();
        let before_gizmos = looks.gizmos;
        let text = sf_data::haze_look::EMBEDDED_HAZE_LOOK.replacen(
            "sky_amount: 0.0",
            "sky_amount: 0.5",
            1,
        );
        let res = looks.take(Target::Haze, &text);
        assert!(res.is_ok(), "mutated embedded haze_look should parse");
        assert_eq!(looks.haze.sky_amount, 0.5);
        assert_ne!(looks.haze, before_haze);
        assert_eq!(looks.bloom, before_bloom);
        assert_eq!(looks.ao, before_ao);
        assert_eq!(looks.smoke, before_smoke);
        assert_eq!(looks.decal, before_decal);
        assert_eq!(looks.surface, before_surface);
        assert_eq!(looks.foliage, before_foliage);
        assert_eq!(looks.shadow, before_shadow);
        assert_eq!(looks.dust.dust, before_dust);
        assert_eq!(looks.gizmos, before_gizmos);
    }

    #[test]
    fn a_good_gizmos_file_replaces_only_its_own_look() {
        let mut looks = Looks::embedded();
        let before_haze = looks.haze;
        let before_shadow = looks.shadow;
        let text = sf_data::debug_look::EMBEDDED_DEBUG_LOOK.replacen(
            "max_lines: 16384",
            "max_lines: 20000",
            1,
        );
        let res = looks.take(Target::Gizmos, &text);
        assert!(
            res.is_ok(),
            "an edited debug_look.ron within range should parse"
        );
        assert_eq!(looks.gizmos.gizmos.max_lines, 20000);
        assert_eq!(looks.haze, before_haze);
        assert_eq!(looks.shadow, before_shadow);
        match res.unwrap() {
            Change::Gizmos(look) => assert_eq!(look.gizmos.max_lines, 20000),
            _ => panic!("expected Change::Gizmos"),
        }
    }

    #[test]
    fn no_watcher_under_shots_or_bench() {
        assert!(watch_allowed(false, false));
        assert!(!watch_allowed(true, false));
        assert!(!watch_allowed(false, true));
        assert!(!watch_allowed(true, true));
    }
}
