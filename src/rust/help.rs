//! The help text, kept out of the dispatch so both stay readable.

use crate::{DEV_APP, REAL_APP};

pub fn usage() {
    println!(
        "hats {}   one Claude or Codex account per Conductor workspace

Accounts
  add <profile> [agent]              create a profile and sign in to it
  login <profile> [agent]            sign in again
  logout <profile> [agent]           sign out, keep the profile
  remove <profile> [agent] [--force] sign out, delete the profile and its routes
  list [--mask]                      profiles, accounts and routes

Choosing one
  use <profile> [agent] [path]       point this workspace at a profile
  pin <profile> [agent] [session]    point one chat at a profile
  unpin [agent] [session]            let that chat follow the workspace
  restart [agent] [session] [--force] restart only the selected routed agent
  bind <profile> [agent] [repo]      point a whole repository at one
  unbind [agent] [repo]              drop a repository binding
  assign <profile> [path]            the same as use, by path
  assign default <profile>           account for workspaces with no route
  unassign [path|default]            drop a route

Reporting
  status [path] [--mask]             what this workspace resolves to
  which [path] [agent]               the same, with every layer that fed in
  chats [--mask] [--json]            every open chat and the account it is on
  transcript <session> [--limit N]   what was said in one chat, as JSON
  serve [--origin URL] [--port N]    live Conductor screen for a phone
  serve --pair [--origin URL]        make a one-use, ten-minute pairing link
  serve --revoke [--origin URL]      sign every phone out and make a new link
  json [path]                        machine-readable, for the panel
  workspaces                         every workspace Conductor knows, name and path
  repos                              every repository, the same
  workspace-snapshot <name>          offline local workspace metadata inventory
  resolve <workspace-id>             its path, for the panel
  resolve-repo <repository-id>       the same for a repository
  check [path]                       one line, for an agent prompt
  mask <email>                       the masked form shown on screen
  doctor [path]                      check the setup end to end

The panel inside Conductor
  dev-app [--force] [--shared|--isolated]
                                     build a copy (isolated by default)
  patch [--app PATH] [--i-know]      inject the account panel into it
  patch --script FILE [--asset KEY] [--prepend]
                                     inject something else, for diagnosis
  patch --with-panel --script FILE   keep the normal Electron panel as well
  revert [--app PATH]                restore the copy's original frontend
  repatch [--keep-app|--no-launch] [--shared|--isolated]
                                     rebuild, preserving the data mode
  assets [--app PATH] [PATTERN]      list the frontend assets in an app
  assets --dump PATTERN              print one asset, for diagnosis
  verify [--app PATH]                check a patched copy end to end
  signin [--restore]                 sign the copy in to Conductor
  debug [on|off|status|read|clear]   record what the panel resolved, for diagnosis
  reset-keychain [--app PATH]        sign out a legacy Tauri copy (not Electron)
  panel                              print the panel this binary carries
  guard                              print the boot guard this binary carries

Routing
  update [--version VERSION]         update the CLI (latest stable by default)
  install                            turn routing on, add /account
  uninstall                          turn it off again
  session [path] [agent]             the chat currently live in a workspace
  sessions [clear]                   show or reset per-chat pins
  version

Patching rewrites a signed application, so it works on a copy by default:
  {DEV_APP}
For Tauri only, --i-know allows patching {REAL_APP}, which costs it notarization
and keychain access. Electron requires a separate bundle.
Shared mode is experimental, ARM64 Conductor 0.105.0 only. Back up your
data and quit the original and copy before rebuilding; they cannot run
together in shared mode.",
        env!("CARGO_PKG_VERSION")
    );
}
