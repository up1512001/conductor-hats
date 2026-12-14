# Electron compatibility

Conductor 0.105.0 is an Electron app with a packed `Contents/Resources/app.asar`
archive. Hats detects that archive, uses its original desktop IPC bridge, and
does not enable Node integration, remote debugging or a new privileged bridge.
The Mach-O/Brotli patch path remains for older Tauri releases.

## Install the CLI

The release archive contains the ARM64 `hats` executable, installer, commands
and documentation; it contains no Conductor `.app` or `.dmg`. Install Conductor
separately and select the explicitly marked beta release from GitHub.
Download the matching archive and separate checksum, verify with
`shasum -a 256 -c hats-aarch64-apple-darwin.tar.gz.sha256`, extract and run
`./install.sh` inside the extracted directory. This installs Hats and its routing
configuration; it does not patch Conductor until you run the commands below.
No Node or Rust installation is required for release users.

After installing the beta, use `hats update` for the latest stable release
or `hats update --version v0.8.1-beta` to select a specific tag. Updates change
only the installed CLI. See [updating the CLI](cli.md#updating-the-installed-cli).

## Release versioning

Create a semantic version tag (for example, `v0.8.1-beta`) on the tested
source. Release CI derives the CLI version, panel version, package manifest,
Cargo lockfile and release notes from that tag in disposable checkouts.
No version-bump commit is required. The tag and checked-in files are not
modified. Keep the Unreleased changelog notes current; they become the tagged
release notes. Metadata validation runs before native runner allocation, and
only the fully validated ARM64 archive is published.

## Development copy

Build from this checkout with pnpm 11 and Rust:

```sh
pnpm install --frozen-lockfile
pnpm typecheck
pnpm build
cargo build --release
cargo test --all
```

Quit the development copy and run these from an external terminal:

```sh
target/release/hats dev-app --force
target/release/hats patch
target/release/hats verify
```

Electron copies use `com.conductor.app.hats` and `conductor-dev://`. The vendor's
internal bundle and helper names remain unchanged because Electron resolves its
helper executables by those names before JavaScript starts. Existing
Tauri development data is not copied or migrated automatically. Production
Conductor's application bundle, database and credentials are not modified by
copy creation or patching. Hats profiles, routes, slash commands and the
global `~/.conductor/settings.toml` routing configuration are shared with the
normal installation. Turning routing on or off changes that global setting.
Hats saves preexisting executable overrides and restores them on uninstall,
without undoing a later user edit. A preexisting custom /account command is
left untouched. Only use the copy with accounts for which you have authorization.
Isolated mode requires its own Conductor login. For the pinned ARM64 0.105.0
native server, Hats verifies the original SHA-256 fingerprint and substitutes
both encoded settings and secrets service prefixes with the separate
`com.conductor.hat` namespace (a same-length identifier, distinct from the
Tauri development namespace). The Electron app and data directory still use
`com.conductor.app.hats`. Unknown native server versions fail closed rather
than risk using production credentials. Shared mode retains the vendor's
original signed native server and namespace instead.
The separately vendor-signed runtime and SQLite library retain their original
matching signatures. Rebuilds verify both against the pinned official release.
An older isolated cache with mismatched code is repaired using only the
verified runtime and SQLite binaries for that exact runner version. Quit the
copy first; linked or in-use caches are refused. Logs, databases, other runner
versions, stock data and credentials are not modified. `hats verify` also
checks the initialized isolated runner cache, but does not claim a running
process or authenticated session. CI exercises both a clean first launch and
an upgrade with a deliberately mismatched cached library, preserving the
vendor-created database and existing log. On an isolated signed-out copy, CI
also clicks the vendor's normal Sign up button and checks the browser handoff
state without creating an account, completing sign-in, or collecting tokens.
Actual authenticated use remains a separate acceptance test.

Electron re-signing does not clear, copy, unlock or change Keychain items.
The legacy reset-keychain command refuses Electron bundles. If an older
isolated beta asks for access to `com.conductor.app.production.settings`,
deny the prompt, quit the copy, and rebuild with the corrected CLI using
`hats repatch --isolated` (without `--keep-app`). Do not grant the copy access
to stock credentials. The static namespace and signature tests do not replace
real signed-in desktop and Keychain acceptance testing.

### Existing workspaces: experimental shared mode

**Back up your Conductor data first.** Shared mode is opt-in and supports only
the pinned official Apple Silicon 0.105.0 release. It opens the original live
database and configuration using the same vendor-signed native executable and
native identity, while retaining the copy's separate bundle, URL scheme and
Electron browser session storage. Changes to shared data, including account
or settings changes made by Conductor, also affect stock.

Quit both applications, then run from a regular terminal:

```sh
hats dev-app --shared --force
hats patch
hats verify
open "/Applications/Conductor Dev.app"
```

The original bundle is never patched. Both applications contend on the stock
Electron instance lock. The shared copy checks the exact stock archive and
native executable, refuses linked databases and journals, and checks for
leftover database owners before starting the native server. It refuses a
changed or missing stock release. Quit the shared copy before updating or
opening stock. Do not replace the stock app while shared mode is running.

`hats repatch --no-launch` preserves the existing mode; specify
`--isolated` to return to the separate database, or `--shared` to choose
live shared data. A mode change requires a rebuild, not `--keep-app`.
Shared rebuilds require both apps to be stopped and never force-kill the
database owner. The initial shared build does not migrate or overwrite
either database. Do not copy, symlink or manually edit the stock database.

The signed-out native data tests use a disposable database and verify
mutual exclusion, original executable signatures, workspace preservation
and database integrity. They do not establish real-account Keychain, OAuth,
chat switching or phone behavior. Test shared mode in a disposable macOS
profile before trusting it with important work. No credentials are extracted,
copied or reset by Hats.

For a read-only inventory, quit Conductor and run
`hats workspace-snapshot before-migration` on Apple Silicon. This reads the
stock database at its normal location, ignores database overrides, and refuses
an open or linked source, unsupported schema, or existing output file.
It creates a private JSON file under `~/.conductor-hats-snapshots/` containing
local workspace paths, project and repository associations, checkout paths,
names and branches. It does not copy credential tables, chat history, scripts,
remote URLs, settings blobs or cloud-hosted and organization workspaces.
Treat the manifest as sensitive local metadata. It is not an importable
Conductor database. Use it as a reference when reopening repositories through
the normal app UI with fresh checkout paths. This does not automatically
restore workspaces or settings and is not equivalent to live shared access.
Existing Hats profiles and routes remain in `~/.conductor-accounts`.
The isolated Electron copy keeps composer choices and session pins separate
from the stock/shared/legacy namespace. The original records are retained.
Native agent resolution, process discovery, and mobile commands respect the
selected data source.
Do not enable a remote debugger or disable its sandbox.

Hats recalculates hashes for edited ASAR files and the archive header,
re-signs the Electron bundle and helpers while preserving entitlements, and
stages replacement before swapping the copy into place. A failed verification
does not replace the existing copy. The result is ad-hoc signed, not vendor
notarized. The local Electron app and its helper apps retain hardened runtime
but need the library-validation exception because ad-hoc signatures lack a
Team ID (macOS 27 can otherwise abort at launch despite valid signatures).
This relaxes library-loading protection only for the modified copy, not the
original app or the operating system. Verification checks the exception and
the original JIT entitlement. Back up the development copy before experimenting.
The native CI job targets GitHub's Apple Silicon xcode-27 image and checks the
macOS 27 major version explicitly. Signed-in desktop and Keychain acceptance
on a real user account remain necessary.

`hats revert` restores its isolated frontend, `hats repatch` rebuilds it from
the current production release, and `hats assets` reads renderer assets.
Electron diagnostic script edits target a packed renderer JavaScript asset.
Use `patch --with-panel --script FILE` to retain the normal panel and guard
when running diagnostics. The normal panel uses the same UI and CLI as Tauri. The router understands
Electron's versioned `agent-binaries/<agent>/<version>/<agent>` layout,
preferring the running copy's binaries to those of another installation. Some authentication and
backend behaviors require live testing with a real account.

The Electron compatibility workflow checks the pinned official 0.105.0 ARM64
archive, without publishing vendor application contents. This migration targets
Apple Silicon only. It also tests installation and removal from the same
packaging script used by the release workflow. Electron rebuilds verify the
panel, archive and signature before replacing the old copy; backups are keyed
by copy path and source version. The Electron panel
scopes every CLI call to its own database. Isolated Electron has separate
message, control and new-chat queues. In shared mode, mobile pairing belongs to
the running patched native process, not just the stock database path; when it
exits or the binding expires, pair again. The CI workflow runs portable Linux
checks and one native ARM64 macOS job in parallel. Both must pass before the
release publishes the tested CLI archive.

## Feature verification

| Feature | Automated coverage | Signed-in desktop acceptance |
| --- | --- | --- |
| Patch, verify, revert, repatch and asset diagnostics | Real official package and code signatures | Launch the isolated copy |
| Panel, styles, provider menus, add/sign-in forms, routing toggle | Real signed-out Electron renderer and native bridge | Verify toolbar and composer placement in a workspace |
| Claude/Codex binary discovery and routing | Real managed binary version commands, stub-agent regression tests | Route concurrent chats to two authorized accounts |
| Per-chat pins, workspace and repo routing, next-workspace choice | Existing routing, bindings and session tests | Select accounts in an actual workspace and composer |
| Login/logout and API profiles | Existing login/profile tests; real sign-in form validation | Complete provider OAuth and sign out |
| Conductor login handover | Isolated scheme and guarded bridge | Complete browser callback, check restoration |
| Chat history and transcript reads | Actual database schema and read-only commands; fixture regression tests | Check populated chats and transcripts |
| Mobile setup, QR, pairing, revocation and service scope | Real signed-out mobile view; loopback and fixture tests | Pair a phone and revoke it |
| Mobile chat creation, delivery, model/effort/permission/fast controls | Existing queue, lease and control regression tests | Exercise live workspace controls and message acknowledgement |

A green signed-out CI run does not verify OAuth, real agent conversations,
authenticated composer/React integration, or a phone connected to a real
workspace. Keep the branch separate from production until those acceptance
checks have been performed.

### Database compatibility

The Electron 0.105.0 database replaces the old workspace repository foreign
key with `project_id` and uses `local_id` as the workspace primary key, while
retaining a separate cloud `id`. Hats resolves the exact local or cloud id
to a unique local workspace, and reads project-to-repository associations
without altering the database. Projects with several repositories do not
resolve to a single repository path. The legacy Tauri schema remains
supported. `CONDUCTOR_DB=/path/to/conductor.db hats database-check` validates
the compatibility queries against one actual database, including an empty
database. Electron project navigation uses a matching route template from
the running router and leaves messages pending when it cannot resolve one.
