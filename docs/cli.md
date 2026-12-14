# hats

The command reference. [usage.md](usage.md) is the day to day guide.

## Commands

```
setup                            guided first run
add <profile> [claude|codex]     create a profile and sign in to it
use <profile> [agent] [path]     point this workspace at a profile
status [path] [--mask]           what this workspace resolves to, in two lines
which [path] [agent]             the same, with every layer that fed into it
list [--mask]                    profiles, accounts and routes
mask <email>                     the masked form the UI shows on screen

login <profile> [agent]          re-run sign in for a profile
logout <profile> [agent]         sign out, keep the profile
remove <profile> [agent]         sign out, delete the profile and its routes

pin <profile> [agent] [session]  point one chat at a profile
unpin [agent] [session]          let that chat follow the workspace
session [path] [agent]           the chat currently open in a workspace
chats [--mask] [--json]          every open chat and the account it is on
next <profile> [agent]           the account for the workspaces created next

bind <profile> [agent] [repo]    bind a whole repository to a profile
unbind [agent] [repo]            drop a repository binding
assign default <profile>         account for workspaces with no route
unassign [path|default]          drop a route

update [--version VERSION]       latest stable or an exact released version
install                          turn the router on, add /account
uninstall                        turn it off again
sessions [clear]                 show or reset per-session pins
json [path] [session]            machine-readable, for the panel
debug [on|off|status|read|clear] record what the panel resolved
doctor                           check the setup end to end
serve [--origin URL] [--port N]  live Conductor screen for a phone
serve --pair [--origin URL]      make a one-use, ten-minute pairing link
serve --revoke [--origin URL]    sign every paired browser out
```

`bind` is the blunt one and it is worth knowing why. A binding is a single
`CLAUDE_CONFIG_DIR` written into the repository's `.conductor` settings, which
Conductor exports into every workspace under it, so it moves all of them at
once. The panel never writes one. Reach for `use` for a workspace, `pin` for a
chat, and `next` for the workspace you are about to create.


## Updating the installed CLI

```sh
hats update
hats update --version 0.8.1-beta
hats update --version v0.8.1-beta
```

The default selects the latest stable GitHub release and refuses an implicit
downgrade. Exact versions accept the optional `v` prefix and include published
prereleases and older versions. The updater requires both ARM64 release assets,
checks the archive checksum and binary architecture and version, then stages
replacement of the deployed binary and any older separate CLI copy. New installs
link the CLI to the deployed binary. It does not run downloaded
installer scripts, enable routing, change credentials or patch Conductor.

Use the installed CLI, not a source-checkout binary. The standard paths are
`~/.local/bin/hats` and `~/.conductor-accounts/bin/hats`. For custom
installations set `CONDUCTOR_HATS_BINDIR` and/or `CONDUCTOR_ACCOUNTS_ROOT`
as appropriate. `CONDUCTOR_HATS_REPO` selects a trusted release repository;
private releases can use an authenticated GitHub CLI. If the updater does not
recognize an older installation layout, reinstall from a verified archive.

After updating, restart the mobile listener and repatch the copy separately.
Quit the copy and stop mobile access before updating, especially before an
explicit downgrade. Older Hats versions may not support Electron or self-update;
do not repatch Electron with an incompatible release. If an interruption leaves
older separate CLI copies at different versions, select the intended exact
release to repair them. A normal failed replacement restores the previous copies.
The checksum is published by the same trusted GitHub release, not an independent
publisher signature.

## Electron copy commands

```sh
hats dev-app --isolated                  # default, local separate copy
hats patch                              # inject into the copy
hats verify                             # check archive, identity and signature
hats repatch --no-launch                # rebuild and preserve the current mode
hats revert                             # restore original frontend
hats workspace-snapshot before-migration # offline metadata inventory, not a backup
hats database-check                     # validate the selected database schema
```

The ARM64 release contains the CLI, not a Conductor application. Install
Conductor separately. `hats dev-app --shared --force` is experimental, uses
live stock data and requires both apps stopped and a backup. It works only
with the pinned official 0.105.0 release; stock and shared cannot run together.
`--keep-app` cannot switch modes. `reset-keychain` and `--i-know` are legacy
Tauri options, not Electron options. See [electron.md](electron.md).

## Layout

```
~/.conductor-accounts/
  routes                  workspace path -> profile
  config                  reserved
  claude/<profile>/       CLAUDE_CONFIG_DIR, one per account
  codex/<profile>/        CODEX_HOME, one per account
  sessions/claude/<id>    legacy/stock/shared session state
  sessions-electron/      isolated Electron session state
  remote/                 stock/shared/legacy queued messages
  remote-electron/        isolated Electron queued messages
  bin/hats                installed CLI and router symlinks
```

Each Claude profile symlinks `projects`, `skills`, `plugins`, `commands`,
`agents`, `settings.json` and `CLAUDE.md` back to `~/.claude`, so every account
shares your skills, hooks and transcripts. Only credentials and `.claude.json`
are per account. `doctor` warns if a symlink is replaced by a real file.


## Diagnosing a copy

```sh
hats verify                                  # check a patched copy end to end
hats assets                                  # list the frontend assets in a binary
hats assets --dump '/index.html'             # print one decompressed
hats panel                                   # print the panel this binary injects
hats guard                                   # print the boot guard it injects
hats patch --asset KEY --prepend --script F  # inject something else, for diagnosis
```

`--script` may be repeated, and `--asset`/`--prepend` apply to the next one, so a
single patch can carry a probe alongside the real panel. See
[blank-window.md](blank-window.md) for the method this exists for.


## Turning it off

```sh
hats uninstall     # router off, /account removed
hats unbind        # per repository
rm -rf ~/.conductor-accounts # removes both logins
```

Restart Conductor. That removes the routing side completely: no modified
`~/.claude`, no changes to Conductor's database, nothing left in
`~/.conductor/settings.toml`.

If you also patched a copy for the in-app panel, that copy is separate and stays
until you remove it:

```sh
hats revert                                # the injected UI only
rm -rf "/Applications/Conductor Dev.app"   # the whole copy
```

Your real Conductor was never touched by either.

## `hats debug [on|off|status|read|clear]`

An opt-in log of what the injected panel resolved, for when it picks the wrong
place. Off unless turned on, and it records decisions rather than anything
typed: the scope asked for, the workspace id found in Conductor's fiber tree and
how much of the tree was walked to find it, the target that came back, and what
a choice wrote.

```sh
hats debug on
# reproduce it in Conductor
hats debug read
hats debug off
```

The log lives at `~/.conductor-accounts/debug.log`. `hats debug clear` empties it.

It avoids unnecessary re-signing. Legacy Tauri re-signing clears the copy's
Keychain items; Electron does not clear them. Electron real-account sign-in
and Keychain behavior still require acceptance testing.

## `hats next <profile> [agent]`

The account for the workspaces created from now on. What the account chip in the
New Workspace composer writes.

It applies to workspaces that appear after it and not to any that already exist,
which is checked against Conductor's own list rather than assumed: Conductor
starts an agent with the working directory set to `/` before a new workspace's
own, and every open workspace respawns agents on resumes and model switches, and
any of those would otherwise have taken it.

It stands until another is chosen, so one press of the chip covers a batch of
workspaces created together. Each one writes itself an ordinary route as its
first agent starts, so choosing again later does not move it.

## `hats json [path] [session]`

What the injected panel reads. One object per agent, and the two fields worth
naming:

- `chat` is the account the **next** process for that chat will take
- `started` is the account the process **already running** took when it spawned

They differ whenever a chat has been pointed somewhere new and not yet
restarted, and conflating them is what made the toolbar say Work while the agent
answering was on Personal. Anything showing a label wants `started`, falling
back to `chat` when the chat has not started yet.

The `session` argument names the chat to answer about. The panel reads that out
of the window, which is exact; without it the chat is worked out from
Conductor's database, which is the fallback for callers with no window to read.

A path that does not exist yet is not an error here. Conductor records a
workspace before it finishes making its working tree, and the panel asks about
one in that state every time a workspace is created.

## `hats chats [--mask] [--json]`

Every chat Conductor has open, and the account each one is on. The panel answers
that for the chat in front of you; this answers it for all of them, which is the
question that gets asked once several agents are running.

```
WORKSPACE            AGENT    STATUS      CTX  ON         NEXT       TITLE
atlanta              claude   working     62%  work       personal   Update Conductor-hats
lagos                claude   idle        17%  work       work       Create rtcamp2 PR
```

Two accounts per chat, and the difference is the point. **ON** is what the
process already running took when it spawned, which cannot be changed. **NEXT**
is what the process after it will take. They differ exactly when a chat has been
pointed somewhere new and not yet restarted, and the listing says how many are
in that state.

`-` in either column means there is nothing recorded: a chat that has not
started yet, or one that started before hats began keeping this.

`--json` prints the same list as an array, which is what anything drawing a
screen should read. Archived workspaces and hidden chats are left out of both.

## Account switching and recovery

`hats use <profile> <agent>` updates only that provider's workspace route.
New sessions record the account they started on separately from an explicit pin.
`hats pin` continues to override the workspace. Existing v0.7.1 pin files do not
record their origin, so they are preserved conservatively. To make an existing
chat follow the workspace, run `hats unpin <agent> <session>` and resume it.
If an explicit workspace route exists, unpinning also requests a safe restart.
`hats sessions clear` removes pins without discarding last-spawn records.

Old route rows are accepted. A legacy profile found only under Codex is treated
as Codex; an ambiguous legacy profile name keeps the Claude default. Set the
Codex route explicitly with `hats use <profile> codex [path]` if required.

`hats json`, `hats which`, and `hats doctor` preview routing without claiming a
new-workspace selection. The exact workspace route outranks the composer choice.
The `started` field is the last recorded managed spawn, not a provider identity
or process-liveness check. Inherited managed repository bindings are recorded too.
An unmanaged launch clears the record instead of displaying the previous profile.

If an idle chat does not restart automatically, run `hats restart claude <session>`
from its workspace. It requires a live, unambiguous idle record for the same
provider and workspace. A stale database snapshot cannot authorize termination. Only if the chat
is definitely idle but its database state is unavailable, use `--force` to
request termination of that one matching routed process. This can interrupt a
reply if used while the chat is working. Send the next message to resume it.
If the matching process is not discoverable, reopen the chat or Conductor.

API credentials require separate configuration. A profile-local `settings.json`
(not the default shared symlink) can contain Claude Code's supported API settings
or `apiKeyHelper`. Hats can report that such credentials are configured without
printing them. It cannot prove that a key is accepted or that global environment
or project settings do not override authentication. `hats doctor` warns about
shared API settings and authentication variables in its own environment without
printing their values. It cannot inspect the future agent's complete environment.
Do not put secrets in shared
settings, repository files, bug reports, or command output. OAuth logout and
API credential removal remain separate operations. This change does not migrate
or modify any existing profile settings or credentials.

### Pinning a tab in a multi-tab workspace

A workspace terminal is shared by all chat tabs. `hats pin <profile>` defaults to Claude; `hats pin <profile> codex` selects Codex. If exactly one open tab of that provider belongs to the workspace, Hats resolves its agent session ID even if the saved active pointer names a different provider. If several tabs of the requested provider exist, use `hats chats --json` and `hats pin <profile> <agent> <session>` to name the intended tab. The visible Electron panel instead requires the current tab identity. Explicit UI session IDs are mapped to their resumed agent IDs; known provider mismatches are refused. The stock and isolated data scopes keep separate pins.
