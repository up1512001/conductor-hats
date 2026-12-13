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
Conductor, its database and credentials are not modified. Only use the copy
with accounts for which you have authorization. The copy needs its own login.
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
archive, without publishing vendor application contents. A passing archive and
signature check is not proof that authenticated UI flows work. Validate startup,
account switching, the composer, sign-in and sign-out, and mobile delivery
before releasing.
