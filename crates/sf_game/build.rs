//! Link-time stack size for Windows game binaries.
//!
//! MSVC defaults to a 1 MiB main-thread stack, while starting or restarting a
//! match from the menu exceeds 1 MiB in `sf_game`. Raise it to 8 MiB to match
//! typical Linux defaults.

fn main() {
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if os != "windows" {
        return;
    }
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if env == "msvc" {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    } else if env == "gnu" {
        println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
