//! `sf_asset_check --pictures` (WP11.17h): the committed build pictures are all there and fresh.
//! A stale one is a failure of this test (CI), whose fix is one command:
//! `cargo run -p sf_icon_gen -- --pictures`. How staleness is found is `sf_data::pictures`'s tests.

use sf_asset_check::cli::{EXIT_FAILED, EXIT_OK, EXIT_USAGE, run_cli};

fn run(args: &[&str]) -> (u8, String) {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run_cli(&args, &mut out, &mut err);
    let text = String::from_utf8(out).unwrap() + &String::from_utf8(err).unwrap();
    (code, text)
}

#[test]
fn the_committed_pictures_are_fresh() {
    let assets = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets");
    let (code, text) = run(&["--pictures", assets]);
    assert_eq!(code, EXIT_OK, "{text}");
    assert!(text.contains("47 fresh"), "{text}");
}

#[test]
fn a_folder_without_pictures_is_refused() {
    let (code, _) = run(&["--pictures"]);
    assert_eq!(code, EXIT_USAGE);
    let dir = std::env::temp_dir().join("sf_asset_check_no_pictures");
    std::fs::create_dir_all(&dir).unwrap();
    let (code, text) = run(&["--pictures", dir.to_str().unwrap()]);
    assert!(code == EXIT_USAGE || code == EXIT_FAILED, "{text}");
}
