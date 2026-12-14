//! Reading and rewriting a signed application.
//!
//! Every offset in a Mach-O comes out of the file being read, so a malformed one
//! has to produce an error rather than a panic or a read past the buffer. And
//! the live application may not be touched until a complete patched image
//! exists, so a refusal leaves the previous installation exactly as it was.

mod common;

use common::Sandbox;

const MH_MAGIC_64: [u8; 4] = [0xcf, 0xfa, 0xed, 0xfe];

/// A 64-bit header with `ncmds` load commands, followed by whatever is given.
fn mach_o(ncmds: u32, body: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&MH_MAGIC_64);
    out.extend_from_slice(&0x0100_000cu32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&ncmds.to_le_bytes());
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(body);
    out
}

fn app_with(s: &Sandbox, name: &str, bytes: &[u8]) -> String {
    let dir = s.workspace(&format!("{name}.app/Contents/MacOS"));
    std::fs::write(format!("{dir}/conductor"), bytes).unwrap();
    s.path(&format!("{name}.app")).to_string_lossy().to_string()
}

/// Each of these was reachable with unchecked arithmetic: a length that
/// overflows when added to an offset wraps, and the slice that follows is taken
/// from somewhere else entirely. A header with no load commands is not here
/// because it is well formed and simply holds nothing.
#[test]
fn a_malformed_binary_is_refused_rather_than_followed() {
    let s = Sandbox::new();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("truncated-header", MH_MAGIC_64.to_vec()),
        ("zero-length-command", mach_o(1, &0u64.to_le_bytes())),
        (
            "command-past-the-end",
            mach_o(1, &[0x19, 0, 0, 0, 0xff, 0xff, 0xff, 0x7f]),
        ),
        (
            "command-length-overflows",
            mach_o(1, &[0x19, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]),
        ),
        (
            "ncmds-beyond-the-file",
            mach_o(u32::MAX, &[0x19, 0, 0, 0, 8, 0, 0, 0]),
        ),
        ("not-a-mach-o", b"#!/bin/sh\necho hello\n".to_vec()),
    ];

    for (name, bytes) in cases {
        let app = app_with(&s, name, &bytes);
        let run = s.hats(&["assets", "--app", &app]);
        assert_ne!(run.status, 0, "{name} should be refused:\n{}", run.out());
        assert!(
            !run.out().contains("panicked"),
            "{name} panicked instead of erroring:\n{}",
            run.out()
        );
    }
}

#[test]
fn patching_a_malformed_binary_changes_nothing() {
    let s = Sandbox::new();
    let bytes = mach_o(1, &[0x19, 0, 0, 0, 0xff, 0xff, 0xff, 0x7f]);
    let app = app_with(&s, "Broken", &bytes);
    let binary = format!("{app}/Contents/MacOS/conductor");

    s.hats(&["patch", "--app", &app, "--i-know"]).failed();

    assert_eq!(
        std::fs::read(&binary).unwrap(),
        bytes,
        "the application must be left exactly as it was"
    );
}

/// The bundle used to be chosen as "the largest JavaScript asset", which is a
/// guess. A build whose largest chunk is not the toolbar would have been patched
/// into silence: an application that launches, with a rewritten bundle and no
/// panel.
#[test]
fn a_binary_with_no_recognisable_bundle_is_refused() {
    let s = Sandbox::new();
    let app = app_with(&s, "Empty", &mach_o(0, &[]));

    s.hats(&["patch", "--app", &app, "--i-know"]).failed();
}

#[test]
fn revert_without_a_backup_leaves_the_binary_alone() {
    let s = Sandbox::new();
    let bytes = mach_o(0, &[]);
    let app = app_with(&s, "Untouched", &bytes);
    let binary = format!("{app}/Contents/MacOS/conductor");

    s.hats(&["revert", "--app", &app]).failed();
    assert_eq!(std::fs::read(&binary).unwrap(), bytes);
}

/// A Conductor update can move anything the injection depends on, so the checks
/// that were done by hand when 0.82 came up blank are a command now.
#[test]
fn verify_refuses_an_app_that_is_not_there() {
    let s = Sandbox::new();
    s.hats(&["verify", "--app", &s.path("Nothing.app").to_string_lossy()])
        .failed()
        .says("is not there");
}

#[test]
fn verify_reports_a_binary_it_cannot_read_rather_than_panicking() {
    let s = Sandbox::new();
    let app = app_with(&s, "Bogus", b"not a mach-o at all");

    let run = s.hats(&["verify", "--app", &app]);
    assert_ne!(run.status, 0, "a bogus app cannot verify:\n{}", run.out());
    assert!(
        !run.out().contains("panicked"),
        "must not panic:\n{}",
        run.out()
    );
}

#[test]
fn dumping_an_asset_from_a_bogus_binary_fails_cleanly() {
    let s = Sandbox::new();
    let app = app_with(&s, "Bogus2", b"still not a mach-o");

    let run = s.hats(&["assets", "--dump", "renderApp", "--app", &app]);
    assert_ne!(run.status, 0);
    assert!(!run.out().contains("panicked"), "{}", run.out());
}

/// Rebuilding the copy must never disturb the original.
///
/// `quit` used to ask LaunchServices to quit the copy by bundle identifier. The
/// copy is Conductor with one string rewritten, so LaunchServices resolved the id
/// back to the original and quit that instead: the real Conductor, and every
/// agent running inside it, including the one that had asked for the rebuild.
#[test]
fn repatch_refuses_to_rebuild_the_real_application_onto_itself() {
    let s = Sandbox::new();
    let app = s.path("Conductor.app");
    std::fs::create_dir_all(app.join("Contents/MacOS")).expect("a bundle");
    let path = app.to_string_lossy().to_string();

    s.hats(&["repatch", "--app", &path, "--src", &path, "--no-launch"])
        .failed()
        .says("refusing");
}

/// The hint printed after `--no-launch` has to name every variable the relaunch
/// path scrubs.
///
/// It named two while `LEAKED` held six. Following the short form from a routed
/// shell leaves `CLAUDE_CONFIG_DIR` set, and the launched copy then pins every
/// chat to one account regardless of its routes and bindings, which looks like
/// a routing bug and is not one.
#[test]
fn the_no_launch_hint_scrubs_everything_the_relaunch_does() {
    let body = std::fs::read_to_string(common::repo().join("src/rust/repatch.rs")).unwrap();
    let leaked = body
        .split("const LEAKED: [&str; 20] = [")
        .nth(1)
        .and_then(|rest| rest.split("];").next())
        .expect("the leaked list");
    let names: Vec<&str> = leaked
        .lines()
        .filter_map(|line| line.trim().strip_prefix('"'))
        .filter_map(|line| line.split('"').next())
        .collect();
    assert_eq!(names.len(), 20, "the leaked list changed shape: {names:?}");
    assert!(names.contains(&"CONDUCTOR_APP_IDENTIFIER"));
    assert!(names.contains(&"CONDUCTOR_APP_DATA_DIR"));
    assert!(names.contains(&"CONDUCTOR_DB"));
    assert!(names.contains(&"CODEX_HOME"));
    assert!(names.contains(&"CLAUDE_CONFIG_DIR"));
    assert!(
        body.contains("fn scrubbed_launch("),
        "the hint is written out again instead of derived from LEAKED"
    );
    for name in names {
        assert!(
            body.contains(&format!("\"{name}\"")),
            "{name} is scrubbed but cannot reach the hint"
        );
    }
    assert!(
        !body.contains("env -u CONDUCTOR_ACCOUNTS_ROUTING -u CONDUCTOR_ACCOUNTS_DEPTH open"),
        "the hand-written two-variable hint came back"
    );
}

#[test]
fn unsupported_shared_source_never_silently_creates_an_isolated_copy() {
    let s = Sandbox::new();
    let app = s.path("Existing.app");
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(app.join("keep"), "original").unwrap();
    for command in ["dev-app", "repatch"] {
        s.hats(&[
            command,
            "--shared",
            "--force",
            "--src",
            &s.path("Unsupported.app").to_string_lossy(),
            "--app",
            &app.to_string_lossy(),
        ])
        .failed()
        .says("shared-data mode requires the pinned Electron release");
        assert_eq!(
            std::fs::read_to_string(app.join("keep")).unwrap(),
            "original"
        );
    }
}

#[test]
fn legacy_dev_app_force_never_replaces_the_source_or_an_unknown_bundle() {
    let s = Sandbox::new();
    let stock = s.path("Stock.app");
    let unrelated = s.path("Unrelated.app");
    for app in [&stock, &unrelated] {
        std::fs::create_dir_all(app).unwrap();
        std::fs::write(app.join("keep"), "original").unwrap();
    }
    let source = stock.to_string_lossy();
    for destination in [&stock, &unrelated] {
        s.hats(&[
            "dev-app",
            "--src",
            &source,
            "--app",
            &destination.to_string_lossy(),
            "--force",
        ])
        .failed()
        .says("refusing");
        assert_eq!(
            std::fs::read_to_string(destination.join("keep")).unwrap(),
            "original"
        );
    }
}

#[test]
fn electron_keychain_reset_refuses_to_guess_a_service_name() {
    let s = Sandbox::new();
    let resources = s.path("Copy.app/Contents/Resources");
    std::fs::create_dir_all(&resources).unwrap();
    std::fs::write(resources.join("app.asar"), "fixture").unwrap();
    s.hats(&[
        "reset-keychain",
        "--app",
        &s.path("Copy.app").to_string_lossy(),
    ])
    .failed()
    .says("Electron Keychain service is not verified");
}
