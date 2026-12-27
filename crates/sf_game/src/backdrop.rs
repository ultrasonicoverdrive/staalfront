//! The data of the picture behind the start menu (WP11.17d, `docs/rules/menus.md` "The backdrop"):
//! `assets/config/menu_backdrop.ron`. Presentation only; nothing here is part of a game that is played.

use std::sync::OnceLock;

use serde::Deserialize;

/// The shipped file, compiled in.
pub const EMBEDDED_MENU_BACKDROP: &str = include_str!("../../../assets/config/menu_backdrop.ron");

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Backdrop {
    /// The match file of the staged scene, relative to the assets folder.
    pub scene: String,
    /// The light preset of `light_look.ron` (its grade goes with it).
    pub light: String,
    /// The ticks that run before the scene is held.
    pub hold_tick: u32,
    pub camera: BackdropCamera,
    pub menu: BackdropMenu,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackdropCamera {
    pub focus_m: (f64, f64),
    pub zoom: f64,
    pub drift_m: f64,
    pub drift_period_s: f64,
}

impl BackdropCamera {
    /// Where the camera looks after `seconds`; without `drift` it stands at the focus.
    pub fn focus_at(&self, seconds: f64, drift: bool) -> (f64, f64) {
        let turn = if drift {
            (std::f64::consts::TAU * seconds / self.drift_period_s).sin()
        } else {
            0.0
        };
        (self.focus_m.0 + self.drift_m * turn, self.focus_m.1)
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackdropMenu {
    pub left_px: u16,
    pub dim: (u8, u8, u8, u8),
    pub fade: (u8, u8, u8, u8),
    pub fade_width: f32,
}

impl Backdrop {
    pub fn from_ron(text: &str) -> Result<Backdrop, String> {
        let b: Backdrop = ron::from_str(text).map_err(|e| e.to_string())?;
        let c = &b.camera;
        let finite = [
            c.focus_m.0,
            c.focus_m.1,
            c.zoom,
            c.drift_m,
            c.drift_period_s,
        ]
        .iter()
        .all(|v| v.is_finite());
        if b.scene.is_empty() || b.hold_tick == 0 || b.hold_tick > 2000 {
            return Err("a scene and a hold tick from 1 to 2000 are needed".into());
        }
        if !finite || !(0.0..=1.0).contains(&c.zoom) || c.drift_m < 0.0 || c.drift_period_s < 1.0 {
            return Err("the camera: zoom 0 to 1, drift 0 or more, a period of 1 s or more".into());
        }
        if !(0.0..=1.0).contains(&b.menu.fade_width) {
            return Err("menu.fade_width is a share of the width, 0 to 1".into());
        }
        Ok(b)
    }

    /// The look compiled into the binary.
    pub fn embedded() -> &'static Backdrop {
        static LOOK: OnceLock<Backdrop> = OnceLock::new();
        LOOK.get_or_init(|| {
            Backdrop::from_ron(EMBEDDED_MENU_BACKDROP)
                .expect("the shipped menu_backdrop.ron is valid")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_backdrop_is_pinned() {
        let b = Backdrop::embedded();
        assert_eq!(b.scene, "menu/backdrop_scene.ron");
        assert_eq!((b.light.as_str(), b.hold_tick), ("menu_dusk", 60));
        let c = b.camera;
        assert_eq!((c.focus_m, c.zoom), ((163.0, 184.0), 0.23));
        assert_eq!((c.drift_m, c.drift_period_s), (3.0, 40.0));
        let m = b.menu;
        assert_eq!(
            (m.left_px, m.dim, m.fade),
            (72, (6, 12, 34, 70), (0, 0, 0, 240))
        );
        assert_eq!(m.fade_width, 0.55);
    }

    #[test]
    fn a_backdrop_that_cannot_work_is_refused() {
        for (from, to) in [
            ("hold_tick: 60", "hold_tick: 0"),
            ("zoom: 0.23", "zoom: 1.5"),
            ("drift_period_s: 40.0", "drift_period_s: 0.0"),
            ("fade_width: 0.55", "fade_width: 2.0"),
        ] {
            assert!(EMBEDDED_MENU_BACKDROP.contains(from), "{from}");
            let broken = EMBEDDED_MENU_BACKDROP.replace(from, to);
            assert!(Backdrop::from_ron(&broken).is_err(), "{to}");
        }
    }

    #[test]
    fn the_drift_goes_to_and_fro_round_the_focus_and_can_stand() {
        let c = Backdrop::embedded().camera;
        assert_eq!(c.focus_at(10.0, false), c.focus_m);
        assert!((c.focus_at(10.0, true).0 - (c.focus_m.0 + c.drift_m)).abs() < 1e-9);
        assert!((c.focus_at(30.0, true).0 - (c.focus_m.0 - c.drift_m)).abs() < 1e-9);
    }
}
