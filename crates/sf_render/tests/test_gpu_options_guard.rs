//! Guard: GPU tests take their adapter options from `GpuOptions::software()` or
//! `GpuOptions::test_hardware()` only. A `Backends::` literal or
//! `GpuOptions::default()` (which includes Vulkan and GL) in a test source can
//! hang on a machine whose Vulkan driver hangs (see `GpuOptions::window`).

use std::path::{Path, PathBuf};

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// The forbidden patterns, built from pieces so this file does not match itself.
fn forbidden() -> [String; 3] {
    [
        format!("{}::", "Backends"),
        format!("GpuOptions::{}()", "default"),
        format!("GpuOptions {}", "{"),
    ]
}

#[test]
fn test_sources_use_the_shared_gpu_options() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for group in ["crates", "tools"] {
        let Ok(rd) = std::fs::read_dir(root.join(group)) else {
            continue;
        };
        for krate in rd.flatten() {
            rust_files(&krate.path().join("tests"), &mut files);
        }
    }
    assert!(files.len() > 20, "found only {} test sources", files.len());
    let bad = forbidden();
    let mut hits = Vec::new();
    for f in &files {
        if f.file_name()
            .is_some_and(|n| n == "test_gpu_options_guard.rs")
        {
            continue;
        }
        let text = std::fs::read_to_string(f).unwrap();
        for pat in &bad {
            if text.contains(pat.as_str()) {
                hits.push(format!("{}: {pat}", f.display()));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "use GpuOptions::software() / test_hardware() instead:\n{}",
        hits.join("\n")
    );
}
