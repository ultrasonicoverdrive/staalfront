//! Asset root resolution and (debug builds only) RON hot-reload.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Environment variable that overrides the asset directory.
pub const ASSET_ENV: &str = "SF_ASSETS";

/// Location of the `assets/` directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssetRoot {
    root: PathBuf,
}

impl AssetRoot {
    /// Use an explicit directory (no checks).
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Resolve from the environment and the executable location:
    /// 1. `SF_ASSETS` if set,
    /// 2. `assets/` next to the executable, or in any parent directory of it
    ///    (finds the workspace `assets/` for `target/debug/sf_game`),
    /// 3. `assets/` in the current directory,
    /// 4. otherwise `assets/` next to the executable (may not exist).
    pub fn resolve() -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf));
        let cwd = std::env::current_dir().ok();
        Self::resolve_from(
            std::env::var_os(ASSET_ENV),
            exe_dir.as_deref(),
            cwd.as_deref(),
        )
    }

    /// Pure core of [`AssetRoot::resolve`] with injected environment.
    pub fn resolve_from(env: Option<OsString>, exe_dir: Option<&Path>, cwd: Option<&Path>) -> Self {
        if let Some(v) = env.filter(|v| !v.is_empty()) {
            return Self::new(PathBuf::from(v));
        }
        if let Some(dir) = exe_dir {
            for ancestor in dir.ancestors() {
                let candidate = ancestor.join("assets");
                if candidate.is_dir() {
                    return Self::new(candidate);
                }
            }
        }
        if let Some(cwd) = cwd {
            let candidate = cwd.join("assets");
            if candidate.is_dir() {
                return Self::new(candidate);
            }
        }
        Self::new(exe_dir.unwrap_or_else(|| Path::new(".")).join("assets"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Path of an asset given relative to the root, e.g. `config/input.ron`.
    pub fn path(&self, relative: impl AsRef<Path>) -> PathBuf {
        self.root.join(relative)
    }

    /// Path of the input bindings file.
    pub fn input_bindings(&self) -> PathBuf {
        self.path("config/input.ron")
    }
}

#[cfg(debug_assertions)]
pub use hot::HotReload;

/// File watcher for RON assets. Compiled in debug builds only, so release
/// builds contain no watcher code.
#[cfg(debug_assertions)]
mod hot {
    use std::collections::BTreeMap;
    use std::path::{Path, PathBuf};
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Instant;

    use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};

    /// Quiet window before a changed file is delivered, in milliseconds.
    /// This is a tool timing for the file watcher (not a game look), chosen
    /// so an editor's burst of temp/truncate/write events becomes one reload.
    pub const QUIET_MS: u64 = 300;

    /// Pure debounce state: a path is delivered once `quiet_ms` have elapsed
    /// since the most recent event for that path.
    pub struct Debounce {
        quiet_ms: u64,
        pending: BTreeMap<PathBuf, u64>,
    }

    impl Debounce {
        pub fn new(quiet_ms: u64) -> Self {
            Self {
                quiet_ms,
                pending: BTreeMap::new(),
            }
        }

        pub fn note(&mut self, path: PathBuf, now_ms: u64) {
            self.pending.insert(path, now_ms);
        }

        pub fn ready(&mut self, now_ms: u64) -> Vec<PathBuf> {
            let mut out = Vec::new();
            self.pending.retain(|path, last| {
                if now_ms.saturating_sub(*last) >= self.quiet_ms {
                    out.push(path.clone());
                    false
                } else {
                    true
                }
            });
            out
        }
    }

    pub struct HotReload {
        // Held to keep the watcher alive.
        _watcher: RecommendedWatcher,
        rx: Receiver<notify::Result<notify::Event>>,
        debounce: Debounce,
        epoch: Instant,
    }

    impl HotReload {
        /// Watch `root` recursively. Errors if the directory cannot be watched.
        pub fn new(root: &Path) -> notify::Result<Self> {
            let (tx, rx) = channel();
            let mut watcher = notify::recommended_watcher(tx)?;
            watcher.watch(root, RecursiveMode::Recursive)?;
            Ok(Self {
                _watcher: watcher,
                rx,
                debounce: Debounce::new(QUIET_MS),
                epoch: Instant::now(),
            })
        }

        /// Changed `.ron` files that have been quiet for [`QUIET_MS`]
        /// (deduplicated, sorted).
        pub fn poll(&mut self) -> Vec<PathBuf> {
            let now_ms = self.epoch.elapsed().as_millis() as u64;
            while let Ok(ev) = self.rx.try_recv() {
                let Ok(ev) = ev else { continue };
                if !matches!(ev.kind, EventKind::Create(_) | EventKind::Modify(_)) {
                    continue;
                }
                for p in ev.paths {
                    if is_ron(&p) {
                        self.debounce.note(p, now_ms);
                    }
                }
            }
            self.debounce.ready(now_ms)
        }
    }

    fn is_ron(p: &Path) -> bool {
        p.extension().is_some_and(|e| e == "ron")
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::time::Duration;

        #[test]
        fn is_ron_filters_by_extension() {
            assert!(is_ron(Path::new("a/b.ron")));
            assert!(!is_ron(Path::new("a/b.png")));
            assert!(!is_ron(Path::new("a/ron")));
        }

        #[test]
        fn a_burst_of_events_is_delivered_once_after_the_quiet_time() {
            let mut d = Debounce::new(QUIET_MS);
            let p = PathBuf::from("assets/config/haze_look.ron");
            d.note(p.clone(), 100);
            d.note(p.clone(), 120);
            d.note(p.clone(), 150);
            assert!(d.ready(150).is_empty());
            assert!(d.ready(449).is_empty());
            assert_eq!(d.ready(450), vec![p]);
            assert!(d.ready(1000).is_empty());
        }

        #[test]
        fn a_file_still_changing_is_held_back() {
            let mut d = Debounce::new(QUIET_MS);
            let p = PathBuf::from("assets/config/bloom_look.ron");
            d.note(p.clone(), 0);
            assert!(d.ready(200).is_empty());
            d.note(p.clone(), 250);
            assert!(d.ready(400).is_empty());
            assert!(d.ready(549).is_empty());
            assert_eq!(d.ready(550), vec![p]);
        }

        #[test]
        fn detects_a_changed_ron_file() {
            let dir = std::env::temp_dir().join(format!("sf_engine_hot_{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("x.ron");
            std::fs::write(&file, "()").unwrap();
            let mut hot = HotReload::new(&dir).unwrap();
            std::fs::write(&file, "(1)").unwrap();
            std::fs::write(dir.join("ignored.txt"), "x").unwrap();

            let deadline = Instant::now() + Duration::from_secs(10);
            let mut seen = Vec::new();
            while seen.is_empty() && Instant::now() < deadline {
                seen = hot.poll();
                std::thread::sleep(Duration::from_millis(50));
            }
            std::fs::remove_dir_all(&dir).ok();
            assert_eq!(seen.len(), 1, "{seen:?}");
            assert!(seen[0].ends_with("x.ron"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("sf_engine_assets_{}_{name}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn env_override_wins() {
        let r = AssetRoot::resolve_from(Some("/somewhere".into()), Some(Path::new("/x")), None);
        assert_eq!(r.root(), Path::new("/somewhere"));
    }

    #[test]
    fn empty_env_is_ignored() {
        let d = tmp("empty_env");
        std::fs::create_dir_all(d.join("assets")).unwrap();
        let r = AssetRoot::resolve_from(Some("".into()), Some(&d), None);
        assert_eq!(r.root(), d.join("assets"));
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn finds_assets_in_a_parent_of_the_exe_dir() {
        let d = tmp("parent");
        std::fs::create_dir_all(d.join("assets")).unwrap();
        let exe_dir = d.join("target").join("debug");
        std::fs::create_dir_all(&exe_dir).unwrap();
        let r = AssetRoot::resolve_from(None, Some(&exe_dir), None);
        assert_eq!(r.root(), d.join("assets"));
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn falls_back_to_cwd_then_next_to_exe() {
        let cwd = tmp("cwd");
        std::fs::create_dir_all(cwd.join("assets")).unwrap();
        let exe = tmp("exe_no_assets_sub").join("deep");
        std::fs::create_dir_all(&exe).unwrap();
        // The temp dir itself must not contain an `assets` directory above `exe`.
        let r = AssetRoot::resolve_from(None, Some(&exe), Some(&cwd));
        assert_eq!(r.root(), cwd.join("assets"));

        let r = AssetRoot::resolve_from(None, Some(&exe), None);
        assert_eq!(r.root(), exe.join("assets"));
        std::fs::remove_dir_all(&cwd).ok();
        std::fs::remove_dir_all(exe.parent().unwrap()).ok();
    }

    #[test]
    fn path_helpers() {
        let r = AssetRoot::new("/a");
        assert_eq!(r.path("x/y.ron"), Path::new("/a/x/y.ron"));
        assert_eq!(r.input_bindings(), Path::new("/a/config/input.ron"));
    }
}
