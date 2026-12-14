//! hats: run any number of Claude Code or Codex accounts in Conductor.
//!
//! Carries the panel inside it, so patching needs no Python, Node or brotli
//! command installed.

mod app_patch;
mod args;
mod auth;
mod chat_target;
mod chats;
mod chats_table;
mod cli;
mod conductor_session;
mod debug;
mod devapp;
mod edit;
mod electron;
mod help;
mod http;
mod id;
mod lock;
mod macho;
mod manage;
mod mask;
mod mobile_catalog;
mod mobile_page;
mod mobile_scope;
mod mobile_service;
mod mobile_socket;
mod mobile_stamp;
mod mobile_state;
mod origin;
mod panel_login;
mod patch;
mod paths;
mod pending;
mod places;
mod process_scan;
mod profile;
mod remote;
mod remote_cli;
mod remote_control;
mod remote_control_result;
mod remote_create;
mod remote_scan;
mod repatch;
mod report;
mod resolve;
mod respawn;
mod restart;
mod router;
mod routes;
mod self_update;
mod serve;
mod session;
mod settings;
mod shared_mobile;
mod sign;
mod signin;
mod source;
mod store;
mod transcript;
mod updater;
mod urlhandler;
mod verify;
mod wiring;
mod workspace_schema;
mod workspace_snapshot;

use std::path::{Path, PathBuf};

pub(crate) use app_patch::cmd_patch_app;
use app_patch::{cmd_patch, cmd_revert};
use args::parse;

const REAL_APP: &str = "/Applications/Conductor.app";
pub const DEV_APP: &str = "/Applications/Conductor Dev.app";
const DEV_ID: &str = "com.conductor.dev";

pub fn binary_in(app: &Path) -> PathBuf {
    app.join("Contents/MacOS/conductor")
}

/// Patching the real Conductor costs it notarization and its keychain access, so
/// it takes an explicit flag.
fn guard(app: &Path, i_know: bool) -> Result<(), String> {
    let same = app
        .canonicalize()
        .ok()
        .zip(Path::new(REAL_APP).canonicalize().ok())
        .map(|(a, b)| a == b)
        .unwrap_or(false);
    if same && !i_know {
        return Err("refusing to patch your real Conductor.\n\
             Build a copy first:  hats dev-app\n\
             Then:                hats patch\n\
             Override with --i-know if you really mean it."
            .into());
    }
    Ok(())
}

/// The name this binary was invoked by. It answers to several through symlinks,
/// and reports itself as whichever was used.
fn invoked_as() -> String {
    std::env::args()
        .next()
        .and_then(|a| a.rsplit('/').next().map(str::to_string))
        .unwrap_or_else(|| "hats".into())
}

/// Conductor spawns the router by path, so the same binary answers to
/// `claude-router` and `codex-router` through symlinks install.sh creates.
fn router_agent() -> Option<&'static str> {
    let arg0 = std::env::args().next()?;
    let name = arg0.rsplit('/').next()?.to_string();
    match name.as_str() {
        "claude-router" => Some("claude"),
        "codex-router" => Some("codex"),
        _ => None,
    }
}

fn main() {
    if let Some(agent) = router_agent() {
        router::run(agent, std::env::args().skip(1).collect());
    }

    let argv: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, rest) = argv
        .split_first()
        .map(|(c, r)| (c.as_str(), r.to_vec()))
        .unwrap_or(("help", Vec::new()));
    let args = parse(&rest);

    if args::wants_help(cmd, &rest) {
        help::usage();
        return;
    }

    let result = match cmd {
        "dev-app" => electron::select_mode(&args.app, &rest).and_then(|mode| {
            devapp::build(&devapp::Options {
                src: args.src.clone(),
                dst: args.app.clone(),
                id: args.id.clone(),
                force: args.force,
                mode,
            })
        }),
        "update" => self_update::run(&rest),
        "patch" => cmd_patch(&args),
        "revert" => cmd_revert(&args),
        "repatch" => electron::select_mode(&args.app, &rest).and_then(|mode| {
            repatch::run(&repatch::Options {
                app: args.app.clone(),
                src: args.src.clone(),
                id: args.id.clone(),
                rebuild: args.rebuild,
                launch: args.launch,
                mode,
            })
        }),
        "workspaces" | "repos" => places::run(cmd),
        "database-check" => workspace_schema::check(),
        "workspace-snapshot" => workspace_snapshot::run(&rest),
        "resolve-session" => {
            session::print_workspace(rest.first().map(String::as_str).unwrap_or(""))
        }
        "resolve" | "resolve-repo" | "resolve-project" => {
            places::resolve(cmd, rest.first().map(String::as_str).unwrap_or(""))
        }
        "assets" => patch::list(&args.app, args.pattern.as_deref(), args.dump),
        "verify" => verify::run(&args.app),
        "signin" => signin::run(&args.app, &rest),
        "respawn-when-idle" => respawn::run(&rest),
        "debug" => debug::run(&rest),
        "log" => debug::write(&rest),
        "reset-keychain" if electron::is_app(&args.app) => Err(
            "Electron Keychain service is not verified; use Conductor's sign-out control. No credentials changed.".into(),
        ),
        "reset-keychain" => {
            sign::drop_keychain_items(&args.app);
            Ok(())
        }
        "claude-router" => router::run("claude", rest),
        "codex-router" => router::run("codex", rest),
        other if cli::is_account_command(other) => cli::run(other, &rest),
        "panel" => {
            print!("{}", patch::PANEL);
            Ok(())
        }
        "guard" => {
            print!("{}", patch::GUARD);
            Ok(())
        }
        "version" | "--version" | "-V" => {
            println!("{} {}", invoked_as(), env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        "help" | "-h" | "--help" => {
            help::usage();
            Ok(())
        }
        other => Err(format!("unknown command '{other}' (try --help)")),
    };

    if let Err(e) = result {
        eprintln!("hats: {e}");
        std::process::exit(1);
    }
}
