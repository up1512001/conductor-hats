//! CLI update argument handling must never download or install on help or errors.

mod common;

use common::Sandbox;

#[test]
fn update_help_and_invalid_versions_do_not_change_state() {
    let s = Sandbox::new();
    let routes = s.accounts().join("routes");
    let before = std::fs::read(&routes).unwrap();
    s.hats(&["update", "--help"])
        .ok()
        .says("update [--version VERSION]");
    s.hats(&["update", "--version"])
        .failed()
        .says("usage: hats update");
    s.hats(&["update", "--version", "../v0.8.0-beta"])
        .failed()
        .says("expected a version");
    assert_eq!(std::fs::read(routes).unwrap(), before);
    assert!(!s.accounts().join("bin/hats").exists());
}
