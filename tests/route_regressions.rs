//! Regression coverage for routing and account reports.

mod common;

use common::Sandbox;

#[test]
fn pending_composer_choice_does_not_override_an_explicit_route_in_json() {
    let s = Sandbox::new();
    s.hats(&["install"]).ok();
    s.profile("claude", "work");
    s.profile("claude", "personal");
    let ws = s.workspace("ws-a");
    s.hats(&["next", "personal", "claude"]).ok();
    s.hats(&["use", "work", "claude", &ws]).ok();
    let before = s.read("accounts/routes");
    let state = s.hats(&["json", &ws]).json();
    assert_eq!(state["providers"][0]["current"], "work");
    assert_eq!(s.read("accounts/routes"), before);
}

#[test]
fn preview_does_not_claim_a_workspace_for_the_composer() {
    let s = Sandbox::new();
    s.hats(&["install"]).ok();
    s.profile("claude", "work");
    let ws = s.workspace("ws-a");
    s.hats(&["next", "work", "claude"]).ok();
    let before = s.read("accounts/routes");
    s.hats(&["json", &ws]).ok();
    s.hats(&["which", &ws]).ok();
    s.hats(&["doctor", &ws]).ok();
    assert_eq!(s.read("accounts/routes"), before);
}

#[test]
fn split_session_id_flag_records_the_selected_account() {
    let s = Sandbox::new();
    s.profile("claude", "work");
    s.hats(&["use", "work", "claude", &s.workspace("ws-a")])
        .ok();
    s.route("claude", "ws-a", &["--session-id", "abc123"]);
    assert_eq!(
        s.read("accounts/sessions/claude/started/abc123").trim(),
        "work"
    );
    assert!(!s.exists("accounts/sessions/claude/abc123"));
}

#[test]
fn missing_profile_does_not_record_a_false_started_account() {
    let s = Sandbox::new();
    s.profile("claude", "work");
    s.hats(&["use", "work", "claude", &s.workspace("ws-a")])
        .ok();
    std::fs::remove_dir_all(s.accounts().join("claude/work")).unwrap();
    s.route("claude", "ws-a", &["--session-id=abc123"]);
    assert!(!s.exists("accounts/sessions/claude/started/abc123"));
}

#[test]
fn local_api_settings_are_reported_without_exposing_credentials() {
    let s = Sandbox::new();
    s.bare("claude", "api");
    std::fs::write(
        s.accounts().join("claude/api/settings.json"),
        r#"{"env":{"ANTHROPIC_API_KEY":"fixture-secret"}}"#,
    )
    .unwrap();
    let out = s.hats(&["list"]).out();
    assert!(out.contains("API credentials configured"));
    assert!(!out.contains("fixture-secret"));
}

#[test]
fn bound_and_unmanaged_spawns_update_the_last_started_record() {
    let s = Sandbox::new();
    s.profile("claude", "work");
    let bound = s.accounts().join("claude/work");
    let bound = bound.to_str().unwrap();
    s.route_env(
        "claude",
        "ws-a",
        &["--session-id=abc123"],
        &[("CLAUDE_CONFIG_DIR", bound)],
    );
    assert_eq!(
        s.read("accounts/sessions/claude/started/abc123").trim(),
        "work"
    );
    s.route("claude", "ws-a", &["--resume=abc123"]);
    assert!(!s.exists("accounts/sessions/claude/started/abc123"));
}

#[test]
fn clearing_pins_preserves_last_started_records() {
    let s = Sandbox::new();
    s.profile("claude", "work");
    s.hats(&["pin", "work", "claude", "abc123"]).ok();
    s.route("claude", "ws-a", &["--session-id=abc123"]);
    s.hats(&["sessions", "clear"]).ok();
    assert!(!s.exists("accounts/sessions/claude/abc123"));
    assert_eq!(
        s.read("accounts/sessions/claude/started/abc123").trim(),
        "work"
    );
}

#[test]
fn a_missing_pinned_profile_does_not_block_a_valid_workspace_route() {
    let s = Sandbox::new();
    s.profile("claude", "work");
    s.profile("claude", "personal");
    let ws = s.workspace("ws-a");
    s.hats(&["use", "work", "claude", &ws]).ok();
    s.hats(&["pin", "personal", "claude", "abc123"]).ok();
    std::fs::remove_dir_all(s.accounts().join("claude/personal")).unwrap();
    assert!(s
        .route("claude", "ws-a", &["--resume=abc123"])
        .ends_with("/claude/work"));
}

#[test]
fn doctor_warns_about_ambient_api_credentials_without_printing_values() {
    let s = Sandbox::new();
    let out = s
        .hats_env(&["doctor"], &[("ANTHROPIC_API_KEY", "fixture-secret")])
        .out();
    assert!(out.contains("ANTHROPIC_API_KEY is set"));
    assert!(!out.contains("fixture-secret"));
}
