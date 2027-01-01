//! The `bunkerli_seed` tool the UI tests' fixture runs: a usage error, then an account made, filled,
//! and signed in to again for a later, newer seed. Against a throwaway local server. Opt-in:
//! `cargo test -p bunkerli-photos --test seed_cli_live -- --ignored`

#[path = "../../bunkerli-client/tests/backend/mod.rs"]
#[allow(dead_code)]
mod backend;

use std::process::Command;

fn seed(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_bunkerli_seed")).args(args).output().unwrap()
}

#[test]
#[ignore]
fn the_seed_tool_makes_and_fills_an_account() {
    let backend = tokio::runtime::Runtime::new().unwrap().block_on(backend::Backend::start());
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("device").to_string_lossy().into_owned();
    let picture = dir.path().join("extra.jpg");
    image::RgbImage::from_fn(32, 24, |x, y| image::Rgb([x as u8 * 8, y as u8 * 9, 40])).save(&picture).unwrap();

    let usage = seed(&[&backend.url, "seeded"]);
    assert_eq!(usage.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&usage.stderr).contains("usage: bunkerli-seed"));

    let made = seed(&[&backend.url, "seeded", "a good password", "3", &data, "--located", "--photo", &picture.to_string_lossy(), "--first"]);
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    assert!(String::from_utf8_lossy(&made.stdout).starts_with("seeded 3 photos into vault "));

    let again = seed(&[&backend.url, "seeded", "a good password", "2", &data, "--newest", "4102444800000", "--first", "7"]);
    assert!(again.status.success(), "{}", String::from_utf8_lossy(&again.stderr));
    assert!(String::from_utf8_lossy(&again.stdout).starts_with("seeded 2 photos"));
}
