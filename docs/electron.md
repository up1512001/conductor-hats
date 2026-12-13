# Electron compatibility

Conductor 0.105.0 is an Electron app with a packed `Contents/Resources/app.asar`
archive. Hats detects that archive, uses its original desktop IPC bridge, and
does not enable Node integration, remote debugging or a new privileged bridge.
The Mach-O/Brotli patch path remains for older Tauri releases.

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
left untouched. Only use the copy
with accounts for which you have authorization. The copy needs its own login. Electron re-signing does not clear Keychain
items, and the legacy reset-keychain command refuses Electron bundles. Use the
application's normal sign-out control instead.

### Existing workspaces and shared-mode safety

An isolated copy intentionally does not open the production database or reuse
its Keychain login. Do not copy a production bundle and patch it under the same
identity, point the copy at the live database with a symlink, or copy a running
SQLite database and its WAL files with ordinary file copying. These workarounds
can expose the same data to two independent native servers and invalidate
credential access. A shared-data mode needs verified mutual exclusion with the
unmodified vendor application and explicit migration/rollback behavior;
the isolated mode is the only supported mode until those checks are complete.
The CI-only instance-lock probe tests both launch orders on a disposable runner
while keeping the two native databases separate. A second CI-only candidate
opens a disposable, populated stock database and checks that the native server
really holds that file, that both competing launches are refused, and that the
original can reopen the intact database. The native-data probe passed both launch orders on 0.105.0. A further
CI-only candidate retains the exact original signed native executable and
stock native identity, with separate Electron session storage. It still
shares appData and appConfig with stock. The vendor-created database contains
a secrets table and settings and identity-association tables. A signed-out
lock test does not establish that native credential handling, mobile scope
or agent routing are safe with a signed-in database. Requests for `--shared`
therefore still fail before modifying anything.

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
from the stock/legacy namespace. The original records are retained. Native
agent resolution and process discovery respect the selected data source.
Do not enable a remote debugger or disable its sandbox.

Hats recalculates hashes for edited ASAR files and the archive header,
re-signs the Electron bundle and helpers while preserving entitlements, and
stages replacement before swapping the copy into place. A failed verification
does not replace the existing copy. The result is ad-hoc signed, not vendor
notarized. Back up the development copy before experimenting.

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
scopes every CLI call to its own database, and its remote queue respects the
paired copy even when a different Conductor installation is also running.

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
