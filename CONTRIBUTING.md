# Contributing

## Ground rules

**The UI lives inside Conductor.** The panel is injected into Conductor's own
toolbar and composer and drawn in its theme; the chat card is drawn by
`mcp__conductor__AskUserQuestion`. Both are inside the app, which is the point of
the project.

Outside it, nothing may prompt: no `osascript`, no system dialogs, no windows of
our own. The router runs on every agent spawn, so anything that blocks there
blocks Conductor.

**The router must fail open.** A broken or missing `_resolve.sh` costs you the
routing, never the agent. All decision making happens inside one subshell whose
failure leaves `DECISION` empty, and the router still `exec`s the real binary.
There are tests for this; keep them passing.

**Only documented Conductor settings.** `claude_code_executable_path`,
`environment_variables` and `scripts.*` are in Conductor's published schemas.
Reading Conductor's SQLite database, patching its bundle or talking to its
sidecar socket are all out of scope. See
[docs/patching-conductor.md](docs/patching-conductor.md).

**Rust, one binary.** The CLI, both routers and the patcher are the same
executable under different names, and the tests run against the artifact cargo
just built. The only shell left in the repository is `install.sh`, which is the
`curl | sh` bootstrap and therefore runs before there is a binary to run.

## Running the tests

```sh
cargo test --all         # everything
cargo test --test routing # one area
cargo test route         # only tests whose name contains "route"
```

Each test gets a fresh sandbox under `$TMPDIR`, with `CONDUCTOR_ACCOUNTS_ROOT`,
`CONDUCTOR_ACCT_SETTINGS_FILE` and stub agent binaries pointed at it. No test
may touch a real Conductor install, `~/.claude`, `~/.conductor` or the keychain.
If you need a new escape hatch to keep that true, add it as an environment
variable rather than a code path that only runs under test.

A test is a shell function named `test_*`. The harness discovers them, so there
is no list to update.

```sh
test_your_thing() {
    fake_profile claude work
    "$ACCT" use work claude "$SANDBOX/ws-a" >/dev/null
    is "what you are asserting" "$(route_claude "$SANDBOX/ws-a")" \
        "$CONDUCTOR_ACCOUNTS_ROOT/claude/work"
}
```

Helpers: `is`, `contains`, `fake_profile`, `route_claude`, `route_codex`, `skip`.

## Changelog and versions

Commits carry the detail; `CHANGELOG.md` carries the version-level view. Add an
entry under the current heading when a change is worth knowing about at release
level, which is most of them.

The version in `Cargo.toml` and the one in `src/panel/index.ts` must match: the CLI and the injected panel ship
together, so a skew between them is a bug rather than a variation. A test asserts
both, and that the changelog has a heading for that version.

## Linting

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
shellcheck -x --source-path=SCRIPTDIR install.sh
pnpm typecheck
```

Zero findings is the bar in each: clippy runs with `-D warnings`, and shellcheck
exits non-zero on info-level notes too.

Conductor is macOS only. `.github/workflows/ci.yml` runs Linux portable checks
and a single native macOS job in parallel. The native `test` job uses the current
GitHub-hosted ARM64 image (`macos-latest`) and checks its architecture before
building. It runs the Rust suite, verifies the CLI package, and exercises the
pinned official Electron app. The final `checks` job requires both jobs to pass.
Linux is a CI host, not a supported distribution target; Intel is not a release
target. Feature branches use pull request CI rather than duplicate fork push
runs. Use manual CI or the Electron compatibility workflow to validate a branch
without a pull request. Release publication calls the same complete CI workflow
and requires successful release metadata validation as well.

## Cutting a release

```sh
cargo run --example set-version -- --check
# After merging the beta branch:
git tag -a v0.8.0-beta -m "hats 0.8.0-beta"
git push origin v0.8.0-beta
```

The tag must match the version in `Cargo.toml`. The release workflow runs the
full compatibility workflow, then publishes the exact tested ARM64 archive.
It contains `hats`, `install.sh`, `commands/`, `docs/`, README, license and
changelog, with a separate SHA-256 checksum and `sha256.sum`. No vendor or patched
app bundle is redistributed. Prerelease tags publish as prereleases without
replacing the latest stable release. You can also create the tag and publish a
release with the matching prerelease status in the GitHub UI; CI attaches the
verified assets to that release and preserves its notes. Existing assets must
match the verified bytes; the workflow never overwrites them. A draft or
mismatched release channel is rejected. Manual workflow dispatch is validation
only. To prepare a new version use `cargo run --example set-version -- VERSION`.

Then check the artifact rather than the workflow, because v0.3.0 shipped without
an installer and the workflow looked fine:

```sh
gh release download v0.8.0-beta --pattern '*aarch64*'
shasum -a 256 -c hats-aarch64-apple-darwin.tar.gz.sha256
tar xzf hats-aarch64-apple-darwin.tar.gz && cd hats-aarch64-apple-darwin
S=$(mktemp -d)
CONDUCTOR_ACCOUNTS_ROOT="$S/accounts" CONDUCTOR_HATS_BINDIR="$S/bin" \
  CONDUCTOR_ACCT_SETTINGS_FILE="$S/settings.toml" \
  CONDUCTOR_ACCT_COMMANDS_DIR="$S/commands" ./install.sh
"$S/bin/hats" version
```

The sandbox variables matter: without them the check installs over your own
setup.

## Manual checks before a release

Routing is exercised by the tests, but sign in and concurrency need a real
machine and two real accounts:

1. `hats add personal` and `hats add work` produce two
   different emails in `hats list`. Same email twice means the config
   directory isolation broke.
2. `hats use` in two workspaces, then a chat open in each at once,
   both answering, each reporting its own `CLAUDE_CONFIG_DIR`.
3. `hats uninstall` leaves `~/.conductor/settings.toml` valid TOML
   with your other settings intact.

Complete the signed-in desktop and mobile acceptance checklist in
[docs/electron.md](docs/electron.md) before declaring stable compatibility.
Keep experimental shared mode testing on disposable macOS data.

## Commit messages

Conventional Commits. Keep the subject under 50 characters and explain why in
the body when it is not obvious from the diff.
