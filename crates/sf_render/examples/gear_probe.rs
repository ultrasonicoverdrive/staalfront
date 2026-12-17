//! `cargo run -p sf_render --example gear_probe [-- <dir>]`: writes the test models with running gear
//! (WP11.11o, `sf_render::gear::probe`) to `assets/testpack_gear/` (or `<dir>`). Opt-in; nothing else calls it.

fn main() -> std::io::Result<()> {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "assets/testpack_gear".into());
    std::fs::create_dir_all(&dir)?;
    for (name, bytes) in sf_render::gear::probe::files() {
        let path = std::path::Path::new(&dir).join(name);
        std::fs::write(&path, bytes)?;
        println!("wrote {}", path.display());
    }
    Ok(())
}
