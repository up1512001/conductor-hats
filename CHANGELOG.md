# Changelog

Notable changes, newest first. Individual commits carry the detail and the
reasoning; this is the version-level view.

Format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).
Versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

- Resolve provider-specific tabs in shared workspace terminals, reject ambiguous
  same-provider tabs and cross-provider IDs, and recheck the visible Electron
  tab before account selection. Never infer Codex sessions from Claude logs.
- Keep the native runtime and bundled SQLite library vendor-signed. Repair
  the pinned isolated executable cache without changing user data or Keychain
  entries, and require native runner liveness and signed-out signup initiation
  in macOS CI without creating or authenticating an account.
- Derive release build versions from the selected Git tag, without requiring
  version-bump commits. Validate release metadata before allocating macOS CI.
- Fix ad-hoc Electron launch signatures for macOS 27 while preserving hardened
  runtime and existing entitlements.
- Isolate both compiled native Keychain service namespaces in the pinned
  Electron development copy. Refuse old or unknown layouts without changing
  existing Keychain entries; shared mode retains the original vendor backend.

## 0.8.0-beta

**Apple Silicon beta.** Validated against Conductor 0.105.0. The isolated
copy has its own Conductor login and database. Experimental shared mode uses
the existing live data on the exact pinned release. Back up first; real
authenticated desktop and phone acceptance are still required.

- Add an Electron-specific archive patcher and native desktop bridge support,
  retaining the Tauri path for older Conductor releases.
- Build isolated Electron development copies with recalculated ASAR integrity
  hashes, preserved entitlements, and staged replacement after verification.
- Add Electron asset inspection, diagnostic script injection, revert and repatch.
- Keep the Electron renderer sandbox, native permissions and minimum-version
  checks unchanged; refresh patched copies with hats repatch.
- Resolve project and repository checkout routing against the Electron database.
- Preserve existing routing settings and custom slash commands when installing
  or removing Hats.
- Stage and verify replacement bundles before replacing an existing copy.
- Validate Apple Silicon release installation, upgrades, rollback, and the
  updater policy; refuse unverified Electron Keychain resets.
- Publish prereleases only after full compatibility CI, using the same archive
  verified by the installer tests. Keep the latest stable release unchanged.
- Refuse database and journal aliases before Electron native startup, and prevent
  copy-scoped read commands from resolving a linked stock database.
- Bind shared-mode mobile access to the running patched native process and
  separate isolated Electron message, control and new-chat queues.
- Run portable Linux checks alongside a single macOS ARM64 job, with both
  required to pass before release publication.
- Add verified CLI updates with `hats update` (latest stable) and
  `hats update --version VERSION` (exact release), including explicit beta
  selection and downgrades. Preserve accounts, routes and routing settings.
- Use one deployed executable and a CLI symlink for new installs, retaining
  update support for older two-binary installations.
- Distribute the ARM64 CLI, installer and documentation only; patch a local
  Conductor installation rather than shipping a vendor application bundle.
- Document beta installation, data modes, migration and mobile pairing limitations.

- Add an offline local workspace metadata inventory, excluding credential
  tables and refusing to replace an existing snapshot.
- Add opt-in shared-data copy creation, preserving the vendor-signed native
  backend and original data identity, with a shared instance lock, offline
  rebuild checks, strict source fingerprints and separate browser storage.
- Preserve data mode across repatch and keep stock/shared routing state
  separate from isolated Electron session pins and composer choices.

- Separate explicit chat pins from newly recorded spawn accounts. Preserve
  ambiguous legacy pins rather than silently moving conversations.
- Scope routes by provider; keep legacy route rows readable.
- Keep report commands read-only and respect exact routes over composer choices.
- Recognize split session arguments and report unknown restart state. Add a
  session-scoped restart fallback with explicit force for unavailable idle state.
- Report profile-local API credential configuration without printing secrets.
- Record inherited managed bindings and clear stale spawn records; preserve
  launch history when clearing pins, ignore missing profiles, and restart when
  unpinning into an explicit workspace route.
- Preserve spaces in process discovery, scope restart checks to the provider and
  workspace, and refuse stale or ambiguous idle status.
- Warn about shared API settings and inherited credential variables.

## 0.7.1

### Fixed

- **A copy rebuilt with `dev-app` and then `patch` opened to a black window.**
  The pristine backup `patch` starts from is kept by app name, and only
  `repatch` used to drop it, so after a Conductor update `dev-app` followed by
  `patch` injected the panel into the previous Conductor's binary and wrote that
  into the new bundle, beside a sidecar and resources it was never built with.
  `dev-app` now drops the backup, and `patch` takes it again whenever the copy
  it is patching carries no panel, which is what a fresh copy looks like.

## 0.7.0

### Fixed

- **Conductor 0.93 could not be copied, and a failed copy was left behind sharing
  the real app's data.** 0.93 no longer places the dev URL right after the
  identifier in Tauri's config, so `dev-app` found no identifier and stopped
  after copying the bundle. `patch` would then sign that half-built copy, which
  still opened the real Conductor's database and keychain: a copy that boots and
  hangs. The identifier is now found by the product name in front of it, and a
  failed `dev-app` deletes what it copied.
- **A copy updated itself into stock Conductor.** Conductor downloads updates on
  its own and installs them on quit, which replaced the copy with the vendor's
  build: no panel, and the real app's identifier, database and keychain. The
  copy's update endpoint now points at nothing and the boot guard answers update
  checks with "no update". `hats repatch` is how a copy is refreshed.
- **Signing a copy in to Conductor never finished.** The browser returns the code
  on `conductor://`, which macOS gave to the real app. The copy now becomes the
  handler for the length of one sign-in, started and ended by the boot guard,
  restored after ten minutes regardless. `hats signin` does it by hand, and
  `hats signin --restore` undoes it. The copy itself claims `conductor-dev://`
  so it never takes the real app's links.
- **The panel could not tell which workspace was open in 0.93**, which renamed the
  route parameter to `localWorkspaceId`. It reads Conductor's router first, then
  the component tree, then the workspace of the open chat from the database, and
  a toolbar press no longer falls back to a repository matched by name.
- **`hats patch --help` patched the copy.** `--help` on the patching commands now
  only prints help.
- **`hats doctor` reported a different account from the router** when a
  repository binding was set; its dry run now passes the binding along.

### Security

- **`source-map-js` 1.2.2**, pulled in by `sass`, for an event-loop denial of
  service through indexed source-map section offsets (build-time only; nothing
  from it ships in the panel).

### Changed

- **Dependencies:** `sass` 1.105.1, `brotli` 9.1.1 with `brotli-decompressor`
  6.2.0, `serde_json` 1.0.154, and `actions/setup-node` v7.1.0,
  `actions/upload-artifact` v7.0.2, `actions/download-artifact` v8.0.2, each
  pinned to its commit. `brotli-decompressor` stays on 6.2.0 rather than the
  day-old 6.3.0, the same week-long wait the npm side enforces.
- **Switching a running chat moves it.** The chat's agent is stopped once
  Conductor marks it idle, and the next message resumes the conversation on the
  new account. Choosing for a whole workspace moves every chat running there
  that is not set on its own. Claude only.
- **The New Workspace composer's choice outranks a repository binding** for the
  workspace it creates, as the precedence in docs/how-it-works.md always said.
  Workspaces that already existed are unaffected.

## 0.6.1

### Fixed

- **The relaunch hint after `repatch --no-launch` named two of the six variables
  it scrubs.** Following the short form from a routed shell leaves
  `CLAUDE_CONFIG_DIR` set, and the launched copy then pins every chat to one
  account whatever its routes and bindings say, which reads as a routing bug and
  is not one. The hint is built from the same list the relaunch path uses, and a
  test fails if the two drift again.

## 0.6.0

### Added

- **[docs/mobile-setup.md](docs/mobile-setup.md)**, phone access from nothing:
  prerequisites, patching a copy, the named tunnel, Cloudflare Access, pairing,
  a verification command, and a troubleshooting table for the failures that hide
  themselves. Both of the ones that cost an afternoon are in it: a tunnel
  forwarding a body-less POST as chunked, and Stop mobile access unpairing the
  app so the listener dies silently until a pairing code is created.

- **`hats serve`, bidirectional Conductor access from a phone.** The mobile UI
  mirrors Conductor's open chats, transcripts, tools, status, model, context and
  account in a project → workspace → chat hierarchy, then follows laptop changes
  over one authenticated WebSocket. A phone reply
  enters a private, durable hats queue; the injected panel submits it through
  Conductor's real composer, navigating the Mac to its exact project, workspace
  and session when needed, and acknowledges it only after Conductor's database
  records the user message. Laptop drafts are never replaced and no private
  Conductor table is written. Mobile run settings include next account, model,
  reasoning, permission and fast mode; Conductor's visible controls apply them.
  A workspace can create a new chat through Conductor's own action; the phone
  opens it only after database readback identifies the exact new session.

  The browser pairs through a short-lived, one-use secret carried in a URL
  fragment, exchanged for a separate secure session cookie and removable with
  `hats serve --revoke`. Requests and bodies are bounded, protected routes
  authenticate independently, and the page uses a self-only content policy.
  Loopback remains the default; a named outbound HTTPS tunnel supplies a stable
  public hostname without a router port. See [docs/mobile.md](docs/mobile.md).

  Pairing has a separate phone control in Conductor's toolbar. Its T3 Code-inspired share
  view stores the public HTTPS address once, creates the one-use link on demand,
  assigns every QR a fresh 64-hex path, renders a local high-contrast QR, masks
  the path and token in visible text, shows the ten-minute expiry, copies the
  link, and confirms before revoking phones. Opening the view remains read-only;
  pressing **Create pairing code** idempotently starts the protected loopback
  listener, reports listening or connected-phone status beside the public
  address, can stop and revoke the connection, and keeps the
  spawned process and pairing secret out of Conductor's shell output.

  The server stays on `std::net`; a small pure-Rust WebSocket protocol provides
  snapshot plus live-tail synchronization through the named tunnel. The secure
  same-origin cookie authenticates its upgrade, so no credential appears in the
  socket URL. The mobile source is strict TypeScript and is typechecked and
  bundled with the injected panel.

- **`hats transcript <session>`**, one chat as JSON, drawn the way Conductor
  draws it: prose, and the tool calls between it. A `Bash` or `Read` is a row of
  its own, collapsed to a verb and the one detail worth showing, and thinking is
  a row too. Keeping only what was said loses the shape of the work, which is
  most of what a transcript is for. Two
  encodings share Conductor's `content` column: a user row is plain text, an
  assistant row is Claude Code's SDK envelope. Most envelopes are tool traffic,
  and the text of a reply is not reliably the first block of its content array,
  because thinking and tool-use blocks share it.

- **`hats chats`**, every chat Conductor has open and the account each one is
  on. The panel answers that for the chat in front of you; this answers it for
  all of them, which is the question that gets asked once several agents are
  running and it is no longer obvious which is on what.

  Two accounts per chat, because they are different facts: what the running
  process took when it spawned, and what the next one will take. The listing
  counts how many are about to change and says so.

  `--json` prints the same list as an array. Archived workspaces and hidden
  chats are left out of both forms.

### Fixed

- **The phone stops re-downloading everything.** The socket computed one stamp
  over all state and resent the whole snapshot when any part of it moved. That
  stamp included `places::revision()`, which covers the write-ahead log, so an
  agent streaming in an unrelated workspace pushed the chat list and the open
  transcript down the tunnel about three times a second: 257 KB a time,
  measured, uncompressed. Each section carries its own stamp now and only what
  moved is sent, the database probe is one query for both sections instead of
  one per tick, and it is skipped entirely while the revision is unchanged, so
  an idle phone costs no query at all. Snapshots above 4 KB are gzipped, one
  direction only: nothing a client sends is ever decompressed. Measured on a
  real 167-line transcript, a streaming update went from 257 KB to 53 KB, an
  unrelated workspace from 257 KB to 18 KB, and write-ahead-log churn that
  changed nothing visible from 257 KB to nothing at all.

- **A repository binding now outranks the account chosen at creation time.** The
  creation choice is one global value that is never cleared, so a choice made
  for one repository was still being spent days later on the first workspace
  created in an unrelated one, quietly overriding that repository's own binding.
  A binding is a deliberate statement about one repository that stays written
  down, so it wins. The choice still applies wherever no binding has answered
  the question.

- **Pairing works through the tunnel, not only on loopback.** The request parser
  refused any request carrying `Transfer-Encoding`, and a Cloudflare Tunnel
  forwards a body-less `POST /api/pair` to the origin as `chunked` with no
  `Content-Length`. Every phone that paired through the public hostname got 400
  and "This pairing link expired or was already used", while curl against
  `127.0.0.1` paired perfectly, because a direct client sends
  `Content-Length: 0`. Chunked bodies are now decoded and held to the same
  64 KB ceiling a declared length is. What gets refused is the disagreement a
  smuggler actually needs: a request carrying both framings at once, or a
  transfer coding hats does not implement.

- **Thinking level applies from a phone.** Conductor's composer control for
  effort is a bar meter bound to `chat.toggleThinking`, so a press advances one
  level rather than opening a list. The panel was pressing it, which applied
  whichever level came next, and the phone reported "Conductor did not apply
  effort=high after 2 attempts" while the level on the Mac moved on its own. The
  setting now goes through the picker's own apply function, the same one a click
  on the Mac reaches, and falls back to the picker's Effort submenu. The panel
  never presses that button again, and a test holds it out of reach.

- **A Codex chat is checked against its own thinking level.** Conductor keeps a
  Claude effort column and a Codex thinking column on every chat and writes only
  the one its agent owns, so the other keeps whatever it last held. Reading the
  first non-empty of the two compared a Codex chat with a stale Claude value:
  the level applied on the Mac, the check never saw it, and the phone called the
  setting refused. Both the check and the chat list now pick the column by
  agent.

- **The phone offers the levels the model actually has.** Effort is per model,
  not per agent: Sonnet 4.6 has no extra-high, Opus carries Ultracode above Max,
  Haiku has no effort at all, and gpt-5.6 calls its lowest level Light. The menu
  now mirrors Conductor's own registry, the control disappears on a model with
  no levels, and the button draws Conductor's meter, filled to the level in
  force.

- **Tool rows use Conductor's own icons.** The transcript drew a hand-made set
  that answered a shape rather than a tool: one padlock, one wrench, a brain
  nothing else used. Every mark is now the lucide node Conductor draws, matched
  by the same tool names it matches, so a terminal, a file, a search and an edit
  read the same on both screens. A call and the result that answered it share
  one row, as they do on the Mac, a read is named by what came back, a change to
  a file carries what it added and removed, and the provider's own mark sits on
  the model control.

- **Thinking and tool activity now read like Conductor.** Thinking uses a brain
  icon with a quiet inline preview, while consecutive tool calls and results
  collapse into a count with semantic terminal, file, search, web, edit and
  agent icons. Expansion preserves full details without filling the transcript
  with ASCII glyph rows.

- **Model changes now use Conductor's own session-scoped picker handler.** The
  phone invokes the mounted picker callback that Conductor uses itself and keeps
  exact visible-menu selection as fallback. Database acknowledgement still
  decides success, while two short attempts replace the long retry chain that
  held a queued message on “Waiting for Conductor.”

- **Fresh mobile chats use the title Conductor presents.** Conductor can keep
  `New Chat` in the session row while its sidebar presents a workspace name or
  branch. The mobile snapshot now derives that same readable workspace label
  until Conductor generates a real chat title, and stale placeholder catalog
  entries can no longer replace it.

- **Mobile now uses Conductor's live chat titles and complete model picker.** A
  generated sidebar title can lead the persisted `sessions.title` value, so the
  panel publishes the live session title and the phone applies it by exact
  session ID. The model menu shows both Claude Code and Codex sections instead
  of filtering an already-complete catalog down to the current provider.

- **Mobile model changes now select and acknowledge the exact model.** Picker
  matching no longer confuses “Sonnet 4.6” with “Sonnet 4.6 1M”, and raw IDs
  such as `opus-5-1m` resolve to their visible Conductor label. Selecting a
  model from another provider follows Conductor into the new chat and moves the
  phone there after database readback identifies it.

- **Mobile model and thinking choices now match Conductor.** The model menu
  reads the ordered IDs that Conductor's own provider APIs supply to its mounted
  model picker instead of shipping a stale hats catalog. The publication is
  confined to the paired Conductor database and stored owner-only. Claude now
  exposes all five thinking levels, including **Extra high**, and model IDs are
  presented with Conductor-style names.

- **The reported header divider and crowded toolbar cluster are fixed.** The
  mobile chat header's stray bottom rule is gone, and the injected phone,
  account and Open in controls have deliberate spacing instead of running
  together.

- **Reconnects restore the active chat subscription and failed actions stay
  actionable.** A reconnected socket resubscribes to the chat or new-chat
  request that was open. Rejected messages return to the composer by request
  ID, including duplicate text, and run settings that Conductor refuses become
  visible failure receipts instead of silently disappearing. Setting and
  new-chat retries check database state before another click, preventing a slow
  success from being toggled back or duplicated.

- **The account selector is reachable from the mobile composer.** Its data and
  action path already existed, but no account button rendered beside model,
  thinking, fast mode and permission, leaving the feature inaccessible.

- **Mobile scope now fails closed.** Queue commands and the public listener
  refuse to run unless `CONDUCTOR_DB` names one readable database or Mobile
  access has recorded one paired Conductor copy. A missing or stale binding can
  no longer fall back to reading every installed copy.

- **A terminal `hats serve` shows one Conductor copy, not all of them.** The
  pairing already belonged to the app whose panel created it, and the panel
  started its listener with that app's database selected. A listener started by
  hand from a terminal had no such selection and read every Conductor copy on
  the machine at once, so the phone listed the release app's projects while the
  panel that delivers replies sat in the dev app, and the screen carried
  whichever name it guessed. `hats serve` now adopts the recorded binding before
  its first query and prints which copy it is showing; with no pairing yet, it
  refuses to start rather than exposing all copies.

- **Model and thinking moved off the chat lists and into the composer.** They
  are settings the next message is sent with, so repeating them on every row and
  again in the chat header cost three lines of small type per chat and buried
  the title. The rows carry status, agent and account; the composer carries the
  controls, and the header no longer repeats what sits directly under it.

- **The phone client is versioned, so a rebuild cannot be served stale.** The
  page asked for `/mobile.css` and `/mobile.js` at fixed addresses. Responses
  are `no-store`, which is a privacy rule rather than a freshness one, and a
  browser that already parsed a script at an address is entitled to keep it.
  Both references now carry a fingerprint of the bytes behind them, so a new
  build is a new URL and there is nothing at that address to go stale.

- **A phone message reaches Conductor about a second sooner.** The socket was
  never the delay; the panel's delivery loop was. It woke every 750 ms, so most
  of the wait was the loop not having looked yet, and it then polled for
  Conductor's confirmation every 500 ms after the message had already landed.
  The two claim commands became one `hats remote take`, which also decides in
  Rust that a queued run setting is handed over before any message, so halving
  the interval twice did not double the idle shell traffic. Confirmation now
  polls tightly at first, and a delivery is followed immediately by the next
  one rather than waiting for the interval, so a burst drains at the speed
  Conductor accepts it.

- **The phone composer no longer covers the last message.** It floated over the
  thread on a reserved strip whose height was guessed, and the guess was wrong
  once the run settings row existed. Made sticky, it was then pulled up over the
  transcript whenever the reader was not at the very end. The page is now an app
  shell: bar, one scrolling pane, composer as a real footer. Nothing overlaps and
  nothing is measured.

- **Run setting choices read as a scale again.** The current value was moved to
  the front of every list, so thinking offered `max, low, medium, high`. Lists
  keep their declared order and an unrecognised running value is appended.
  `max` joins the Claude thinking levels, which Conductor already sets and the
  list did not offer.

- **Less noise in the phone's lists.** A workspace holding one chat no longer
  prints "1 chat" under its own name, rows and headers are tighter, and a
  `default` agent personality is not shown as a badge.

- **A phone snapshot no longer throws away where the reader was.** Each update
  replaces the whole transcript, which scrolled the reader to the newest line
  mid-sentence and closed any tool row they had opened. Position and open rows
  are now carried across the replacement, a chat still opens at its end, and the
  space reserved under the last message is measured from the composer rather
  than assumed, so the taller composer no longer covers it.

- **In-panel account sign-in works again.** The Rust CLI port had dropped the
  private `login-start`, `login-code`, `login-status` and `login-cancel`
  commands that the panel still called. They now run the provider login behind
  an owner-only FIFO, capture the approval URL, accept the code without shell
  interpolation, report the resulting account, expire after five minutes and
  only cancel the process recorded for that exact provider and profile.

## 0.5.0

The release that makes an account a property of a chat rather than of a
workspace. Two chats in one workspace can be on two accounts, answering at the
same time, and the toolbar says which.

Written up as what changed rather than in the order it was found. Several of
these were fixes to earlier fixes in the same release; the failures are kept
where they explain the shape of the answer.

### Added

- **An account per chat, from the toolbar.** Choosing an account writes a pin on
  the chat on screen and leaves the workspace route alone, so the other chats in
  that workspace stay where they are. Setting every chat at once is one line
  under the accounts, shown only when the chat's account and the workspace's
  differ, which is the only time it would do anything.

- **`hats next <profile> [agent]`**, the account for the workspaces created from
  now on. What the New Workspace composer writes. It applies to workspaces that
  appear after it and never to ones that already exist, and stands until another
  is chosen, so one press covers a batch created together.

- **`hats json` reports what a chat is running on**, as `started`, beside what
  its next process will take, as `chat`. `hats json [path] [session]` also takes
  the chat to answer about, which the panel reads out of the window.

- **`hats debug [on|off|status|read|clear]`** records what the panel resolved:
  the scope asked for, the workspace and chat it found and how, the target that
  came back, and what a choice wrote. Off unless turned on, and it records
  decisions rather than anything typed. Diagnosing the panel otherwise means
  injecting a probe, and every injection re-signs the copy and signs it out of
  Conductor. Every diagnosis in this release after it landed was a measurement.

- **The toolbar shows the provider beside the account**, Claude's mark or
  Codex's, so it says whose account it is naming rather than only which one.

### Fixed

- **One toolbar choice moved every chat in the workspace.** It wrote the
  workspace route and then cleared the open chat's pin, so two chats set to two
  accounts converged on whichever was chosen last. That was deliberate in #7,
  which was fixing a label that lied, and it removed the capability along with
  the bug.

- **The panel could not tell which workspace was on screen.** It counted
  workspace ids across React's tree and took the commonest, but every sidebar row
  is handed the id of the workspace it links to: measured on a real window, 4296
  fibers held 38 distinct ids and the winner was a workspace that was not open.
  Failing that it matched names, where the only name it could find was the
  repository's, and a choice then bound the whole repository.

  The toolbar button is mounted inside the open chat, so the components
  enclosing it are the answer. Its DOM ancestors carry no React key here, so the
  tree is walked once for the innermost element containing the button and the
  components are climbed from there. The element is remembered, never the fiber:
  React replaces a fiber on every render and leaves the old one holding the props
  it had at the time, and keeping one reported the workspace that was open when
  it was cached for every workspace after it.

- **The panel could not tell which chat was open.** Transcript timestamps were
  the old answer and they fail three ordinary ways: a workspace idle for five
  minutes read as empty, two chats answering within two seconds were refused as
  ambiguous, and a conversation resumed after a compaction is filed under a
  different id. Each left the toolbar with no chat to act on. Conductor's own
  `workspaces.active_session_id` answers instead, filtered to the agent whose
  accounts are on screen so a Codex chat is never offered as the Claude one, and
  `sessions.claude_session_id` wins where the two ids differ because that is the
  one on the command line the router reads. The timestamp scan stays as the
  fallback for a Conductor with no database to read.

- **An account chosen while creating a workspace bound the whole repository.**
  The composer is pressed before the workspace exists, and a binding is one
  `CLAUDE_CONFIG_DIR` in the repository's `.conductor` settings, inherited by
  every workspace under it. Creating one workspace on Work and the next on
  Personal left both on Personal, and moved every other workspace in that
  repository with them. It is recorded and used by the workspaces created after
  it instead.

  Which workspaces those are took three attempts, each corrected against the
  log. Any agent could take it, and Conductor starts one with the working
  directory set to `/` before the workspace's own, which swallowed it.
  Restricting it to real workspaces was still not enough, because a dozen are
  open at any time and each respawns an agent on a resume, a model switch or a
  generator restart. So the workspaces that already exist are written down beside
  the choice and only one absent from that list may use it. The workspace that
  uses it writes itself an ordinary route there and then, which is what stops a
  later choice moving it.

  The panel reports it before anything has run, too. A workspace created a moment
  ago has no route yet, and showing the default until the first message named one
  account while the next spawn used another. Pressing an account in that view
  also left the tick where it was, so it read as a dead control.

- **The toolbar named the account a chat would take next, not the one it is
  running on.** A conversation cannot change account once its agent has spawned,
  so a pin decides the next process and nothing about the one answering.
  Reporting the pin made the toolbar say Work while `CLAUDE_CONFIG_DIR` in that
  very chat said personal. The router records the account it hands each agent as
  it starts it, kept apart from the pin because a pin is a different fact, and
  that is what the label names. Where the two differ the panel says which account
  the conversation is on and which it will come up on next.

- **The panel and the toolbar disagreed in plain sight.** Level one showed the
  workspace route while the toolbar showed the chat's account, so where a chat
  carried a pin the panel said Personal and the toolbar beside it said Work. Both
  were right about different questions. Level one reads what the toolbar reads.

- **An open panel described the place it was opened from.** Moving to another
  workspace left `This chat in macau` above a window showing amman. It is redrawn
  with the toolbar when the workspace or chat changes.

- **The toolbar kept the last chat's account after switching chats.** Each chat
  can be on its own account, so a leftover label does not read as stale, it names
  the wrong account. The button survives a switch, so nothing prompted a re-read
  and the old label stood until the panel was opened by hand.

- **Switching chats felt slow.** Two process spawns stood between the switch and
  the new label: one to turn the workspace id into a path, then one to read the
  account. The first is the same answer every time, so it is asked once and kept.
  The chat is watched on a short interval as well as on DOM mutation, because a
  switch need not touch the toolbar's own subtree.

- **Every lookup in Conductor's database could fail silently.** It is in WAL
  mode, and a WAL database opened read-only fails outright unless its `-shm` file
  already exists, which it does not while Conductor is closed or between a quit
  and the next launch. `sqlite3` exited non-zero with an empty result and the
  status was ignored, so an error and an empty table were the same value:
  `workspaces`, `repos`, `resolve` and the open chat all read as "Conductor knows
  of none". A refusal is retried as `immutable=1`, which reads the file without
  the shared index.

- **`no such directory` where an account should have been.** Conductor records a
  workspace before it finishes making its working tree, so the panel can ask
  about one that does not exist on disk yet. Nothing in that answer needs the
  directory: routes are matched as paths.

- **The panel said "Workspace" while acting on a chat.** The scope line reads
  `This chat in <name>` when a chat is open, `The next workspace in <repo>` in
  the New Workspace view, and the note under the accounts says which of the two a
  choice writes.

### Security

- **`repatch` quit the real Conductor.** It asked LaunchServices to quit the copy
  by bundle identifier, `quit app id "com.conductor.dev"`. The copy is Conductor
  with one string rewritten, so LaunchServices resolved that identifier back to
  the original and quit that: the real application, and every agent running
  inside it, including whichever one had asked for the rebuild. It also fell back
  to `pkill -f`, whose pattern is a regular expression, so every `.` in an
  application path is a wildcard and the two paths differ by very little.

  Nothing is resolved by name or identifier now. The process list is read and
  only processes whose executable path sits inside the target bundle are
  signalled, compared as a plain prefix. Two refusals sit in front of that:
  rebuilding a bundle onto itself, and quitting an application this process is
  running inside. The second holds whatever else goes wrong, so an agent cannot
  be made to close the window it is working in.

## 0.4.0

### Security

- **A profile name could escape the accounts root.** Validation existed but was
  called from one place, so `hats remove ../../foo` resolved outside the root and
  recursively deleted whatever was there. A crafted `--session-id` wrote a pin
  file to any path the user could write to. Every identifier that becomes a path
  component is now validated in one module, at each of the five boundaries it can
  arrive through: argv, `CONDUCTOR_ACCOUNT`, the session id Conductor passes, the
  pin file, and the routes file. `remove` checks containment before deleting.
- **A bad signature no longer reports success.** `patch`, `revert` and `dev-app`
  printed `INVALID` beside the signature and exited 0, so an application macOS
  would refuse to launch looked installed.
- **Signing no longer falls back to dropping entitlements.** The retry produced
  the worst outcome available: a bundle that verifies and dies the moment the
  WebView needs to JIT.
- Entitlements were written to a fixed path in a world-writable temporary
  directory. They now go in a directory created with `create_dir`, which fails
  rather than follows if the name is taken.
- Every offset read out of a Mach-O is bounds-checked. A malformed binary
  produces an error rather than a panic or a read past the buffer.

### Added

- **`patch` can inject something other than the panel**, for working out what a
  release broke: `--script FILE`, `--asset KEY`, `--prepend`, repeatable, so one
  patch can carry a probe alongside the real panel. `hats guard` prints the boot
  guard as `hats panel` prints the panel.
- **`verify` checks the boot guard**, and finds Conductor's entry module by
  reading index.html rather than guessing at a hash-versioned name.
- **Both injected scripts are checked as ES modules** by the tests. They are
  spliced into modules, where strict mode applies; `node --check` parses its
  input as a script and allows what a module forbids.

- **An account per chat, not just per workspace.** A workspace holds many chats
  and each runs its own agent process, but the panel only ever read the
  workspace route, so every chat in a workspace claimed the same account and
  switching from the toolbar appeared to move all of them while the running ones
  stayed exactly where they were. The panel now reports what the chat on screen
  actually resolves to, and a scope switch says which layer a selection writes
  to. `hats pin`, `hats unpin` and `hats session` expose the same thing in the
  terminal, and `hats json` carries `session`, `chat` and `pinned`.

  A pin cannot move a conversation that is already running: its agent took a
  config directory when it spawned and never reads one again. It decides the
  next process Conductor starts for that chat, and every message that mentions
  it says so.

  Which chat is live is read from the newest transcript in the workspace's
  project directory. Two written within two seconds of each other are both
  plausibly on screen, so that case is refused rather than guessed at.

### Fixed

- **The copy no longer asks for the login keychain password.** A re-signed copy
  looks like a different application to the keychain, so macOS either blocks it
  from reading what the previous build stored, with a password dialog on launch,
  or the items are removed and the copy simply starts signed out. Removing them
  is the choice: a dialog asking for the login password is not something to
  answer by habit. `hats reset-keychain` does it on demand, and a signing
  identity that stays the same between patches would remove both, which is
  written up rather than built.
- **The panel could not see which workspace was on screen.** The port to Rust
  dropped `workspaces` and `repos`, which the panel matches the visible chrome
  against, so every account row disabled itself under "Open a workspace to
  choose its account". Restored, reading Conductor's database read-only.
- **The toolbar button bound the whole repository rather than the workspace.**
  Both names are on screen and the longer one won, which was the repository. The
  target now follows the control pressed: the toolbar button means this
  workspace, the composer chip means workspaces created from here.
- **A patched copy came up blank on Conductor 0.82.** 0.82 renders the whole UI
  only once `GET /minimum-client-version` has settled, and in a re-signed copy
  that query never settles: the window stays empty with nothing logged. `patch`
  now also injects a boot guard, ahead of Conductor's entry module, which answers
  that one request with an error. Conductor already handles a failed check by
  carrying on. The copy therefore does not enforce the minimum client version,
  which is stated in the docs rather than hidden, and should be removed when a
  release settles the query. `verify` reports whether the guard is present.
  The panel, the identifier rewrite, the profile and the network were each ruled
  out against a control first. See [docs/blank-window.md](docs/blank-window.md).

- **Concurrent account changes lost each other.** Every workspace shares one
  routes file and each write read it, edited a copy and wrote it back. With the
  lock removed, 100 concurrent writers lost 9 routes. Writes now take a lock and
  land by atomic rename.
- **A failed sign-out no longer deletes the account anyway.** `login`, `logout`
  and `remove` discarded the agent's exit status. `remove` now refuses when
  sign-out fails, and `--force` deletes with a warning that the provider may
  still consider the account signed in.
- **Uninstall no longer edits somebody else's TOML table.** The settings keys were
  matched by name anywhere in the file. Install followed by uninstall now returns
  Conductor's settings byte for byte.
- **The account address is parsed rather than scanned.** Looking for the literal
  `"emailAddress"` returned the wrong value on a state file that mentions the key
  before the field.
- **Patching is transactional.** The live binary was overwritten before the
  patched image existed. It is now built from the pristine copy and renamed into
  place in one step, so a refusal leaves the previous installation byte for byte.
- **The bundle is identified rather than guessed.** The patcher fell back to the
  largest JavaScript asset, which in a future build would produce an application
  that launches with a rewritten bundle and no panel. It now requires exactly one
  `renderApp` asset carrying the expected anchors, and refuses otherwise.

### Changed

- **The CLI and the routers are Rust.** The shell implementation is gone,
  replaced by modules in `src/rust`. One binary answers to three names:
  `install.sh` symlinks `claude-router` and `codex-router` at `hats`, and it
  reports itself as whichever name invoked it.
- **The test suite is `cargo test`.** 1550 lines of shell became 120 integration
  tests sharing one sandbox. `tools/set-version.sh` is now
  `examples/set-version.rs`. `install.sh` is the only shell left in the
  repository, because it runs before there is a binary to run.
- CI runs `cargo fmt --check`, `cargo clippy -D warnings` and `cargo test --all`.
- A release tarball is the binary, `install.sh` and `commands/`. No shell
  implementation travels with it.
- The router fails open through `catch_unwind` rather than a subshell, and
  `panic = "abort"` is out of the release profile: an abort there would mean no
  agent starts at all, which is the failure fail-open exists to prevent.
- The README leads with the one-line install now that the repository is public
  and it works.

## 0.3.4

### Fixed

- **A symlinked `conductor-acct` could not find its libraries.** `install.sh` puts
  one on `$PATH`, and the CLI resolved `$0` without following it, so it looked for
  `lib/` beside the symlink and every command died on a missing `_resolve.sh`. The
  CLI and both routers follow symlinks now. Found by installing the release for
  real: the sandbox checks called the target directly and never saw it.

### Added

- `install.sh` falls back to the GitHub CLI when an anonymous download fails, so
  it works against a private repository for anyone signed in with `gh`. The
  public `curl` path is unchanged and still tried first.

## 0.3.3

### Changed

- CI runs on macOS only. Conductor is macOS software, `install.sh` refuses any
  other system, and the tests shell out to `security`, which does not exist on
  Linux, so a Linux run either failed as noise or passed for the wrong reason. It
  was also the slow half: on the last run macOS had finished while Ubuntu was
  still installing shellcheck through apt.
- The README was 351 lines. It is the pitch, a numbered walkthrough from download
  to a working panel, what the panel does, and links. Day to day usage moved to
  `docs/usage.md` and the command reference to `docs/cli.md`.

### Fixed

- `AGENTS.md` and `CLAUDE.md` linked to a parent repository that stopped existing
  when this became its own repo.

## 0.3.2

### Added

- A section for the Conductor team: how this modifies their app, that a copy is
  patched and their binary never redistributed, that routing itself uses only
  documented settings, and where to write if they want something changed.
- CONTRIBUTING documents how to cut a release and how to verify the artifact
  afterwards, since v0.3.0 shipped without an installer while the workflow looked
  correct.

### Changed

- The README gave the CLI a full command reference and left the panel described in
  a paragraph. The panel now has a section of its own, listing what each control
  does, ahead of the section on what patching costs rather than after it.

## 0.3.1

### Fixed

- **The release tarball had no `install.sh`.** It shipped the binary, the router
  and the libraries, so anyone who downloaded it had to read the README and wire
  things up by hand. It is packaged now.
- **`install.sh` installed from a git clone**, which is not how anyone installs a
  release. It detects the architecture, downloads the matching tarball, verifies
  it against the published `.sha256`, deploys the router and puts `hats` on
  `~/.local/bin`. Run from an extracted tarball or a checkout it uses the files
  beside it and downloads nothing.
- README install instructions described the clone rather than the release.

## 0.3.0

### Changed

- **The panel is TypeScript and SCSS now, built with pnpm and esbuild.** It was
  one 1,294 line hand-written script. The artifact still has to be a single
  self-contained file, because it is appended to a compiled bundle with no module
  loader, so the source is many small files and the build joins them. Styles moved
  from a JavaScript array of string fragments to real SCSS partials, compiled and
  inlined at build time; the compiled CSS is byte-identical to what the array
  produced. `dist/` is generated and gitignored, and the build rewrites module
  paths to repo-relative so two builds of the same source produce identical bytes
  on any machine. `pnpm verify` checks both.
- **`bin/conductor-acct` is dispatch only.** 1,360 lines became 13 files under
  `lib/`, one concern each. `install` deploys them beside the CLI and `doctor`
  reports drift in them, which it previously only did for `bin/`.
- **The test suite is one file per area** plus `test/harness.sh`, collected by
  `test/run.sh`.
- No source file exceeds 300 lines, and a test enforces it with no allowlist.
- CI pins every action to a verified commit SHA, runs on Node 24, and uses
  pnpm 11 with its settings in `pnpm-workspace.yaml`.

## 0.2.0, the account panel inside Conductor

Routing worked in 0.1.0 but had to be driven from the chat or a terminal. This
release puts it in the app: a toolbar button next to "Open in" and a chip in the
New Workspace composer, both opening the same panel.

### Added

- **In-app account panel**, injected into a Conductor copy's compiled frontend by
  `hats patch`. Two levels: providers, then that provider's accounts.
  Switch, sign in, sign out and turn routing on or off, without leaving the app.
- **Sign-in without a terminal.** Type a name, the browser opens at the OAuth URL,
  paste the code back into the panel. `claude auth login` prints the URL then
  blocks on stdin, so `login-start` runs it with stdin on a FIFO and `login-code`
  feeds the answer in.
- **`hats dev-app`**, which builds an isolated `Conductor Dev.app`
  with its own bundle identifier, database and keychain items, so nothing here has
  to be tried on a Conductor you rely on.
- **`hats assets`**, which walks the Tauri asset map in `__DATA_CONST`
  to read the compiled frontend out of the binary.
- **`hats repatch`**: one command to re-apply everything after a
  Conductor update, including the two steps that fail quietly if done by hand.
- **Address masking.** Every address the UI renders is masked
  (`fir**ast@ex**e.com`), so a recorded session or shared screenshot cannot hand
  one out. `conductor-acct mask`, `list --mask` and `status --mask` expose the same
  rule to the `/account` chat card; a test asserts the shell and panel
  implementations agree on every case.
- **`conductor-acct update`**, and `ask on` to have a fresh workspace's first chat
  ask which account to use.
- CI at the repository root, covering shellcheck, `node --check` on the injected
  script, and the test suite on macOS and Linux.

### Changed

- **Signed-in state is read from the credentials, not from a cached address.**
  See Fixed; this changes `json`'s shape, which now reports `signedIn` alongside
  `email`.
- **The panel signs out; it never deletes.** Signing out drops that account's
  credentials and leaves the profile, its routes, its session pins and its
  transcripts alone. Deleting a profile stays `conductor-acct remove` in a
  terminal, because it is the one irreversible operation here.
- Destructive confirmation is a dialog with a scrim, not a control that arms on a
  first click. An armed control is still one stray click from acting.
- Provider marks are Conductor's own, extracted from its frontend rather than
  approximated.
- The AppleScript account picker and the menu bar app from early prototyping are
  gone. No `osascript` anywhere, no separate window.

### Fixed

- **An account could ask to sign in again minutes after signing in.** Signed-in
  state was inferred from `.label`, a cached address only written when
  `oauthAccount.emailAddress` is readable from `.claude.json`, which is not always
  populated when a sign-in finishes. A profile with working credentials read as
  signed out for ever. It now checks `.credentials.json` and the keychain item
  keyed on `sha256(config_dir)[0:8]`, which is Claude Code's own resolution order.
  `login-status` had the mirror-image bug and reported a completed sign-in as an
  error.
- **Two profiles on one address take turns signing each other out**, because a
  provider keeps one live token per account. Now reported by the panel during
  sign-in, by `login` on stderr, and by `doctor` for any pair.
- **Nothing in the panel responded to clicks**, and eventually it stopped opening
  at all: pointer events were sealed on the capture phase, which stopped the event
  before it reached the row that was clicked. Sealing happens on the bubble phase
  now.
- **The panel sometimes needed several presses to open.** Two causes: the trigger
  was rebuilt between mousedown and mouseup by Conductor's re-render, so no click
  was ever fired, and the label refresh ran per render pass, spawning a process
  each time so the press's own read queued behind a backlog. Opens on pointerdown
  now, with one shared cached read and a slow refresh timer.
- **The panel jumped as it was used.** Position is measured once on open, the width
  is fixed, the tick has its own slot, and the triggers stay hidden until labelled.
- **Choosing an account dismissed the New Workspace modal**, taking the typed
  prompt with it. The panel mounts inside the dialog.
- **A repository binding was invisible while the router was on**, so a bound
  repository reported "default account". The router never exports a binding because
  Conductor applies it directly; `effective_dir` now falls back to it.
- Nothing was selectable in the panel, because the workspace was read from
  `location` and Conductor's webview runs an in-memory router. It matches the app
  chrome against every `com.conductor*` database instead.
- The loop guard tripped on an inherited `CONDUCTOR_ACCOUNTS_ROUTING`, refusing
  every agent with exit code 70. It counts depth now, so one inherited generation
  is tolerated.
- `install` pointed Conductor at the checkout, so archiving the workspace holding
  it would have stopped every agent starting. It deploys to
  `~/.conductor-accounts/bin` and `doctor` warns if that drifts.
- Every shellcheck finding, on its first run: `$key[` parsed as an array
  expansion, and a test ran `rm -rf` on a path that would have been `/bin` had a
  variable been empty.
- `cursor: pointer` on everything clickable. A popover injected over an app cannot
  borrow the app's affordances.

## 0.1.0, per-workspace routing

- `claude-router` and `codex-router`, spawned by Conductor in place of the real
  agent, resolve which account this workspace should use, export
  `CLAUDE_CONFIG_DIR` or `CODEX_HOME`, and `exec` the real binary with the argv
  they were given. All routing logic runs in a subshell whose failure leaves the
  agent starting normally, so a broken install cannot stop work.
- Precedence: `CONDUCTOR_ACCOUNT`, the session pin, a route on this workspace, a
  repository binding, a parent-directory route, the default.
- `conductor-acct` with `setup`, `add`, `use`, `bind`, `status`, `which`, `list`,
  `login`, `logout`, `remove`, `install`, `uninstall`, `doctor`.
- `/account` in any Conductor chat, which needs no patching and survives updates.
- Test suite running against a `$TMPDIR` sandbox with stub agent binaries, so no
  real Conductor install, `~/.claude` or keychain item is touched.
