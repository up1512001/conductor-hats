#!/bin/bash

set -euo pipefail

DATA="$HOME/Library/Application Support/com.conductor.app.hats"
DB="$DATA/conductor.db"
HATS_BIN="$HOME/.conductor-accounts/bin"

# Assert the actual vendor-created database is compatible with the read-only
# queries that back workspace targeting, chat routing and mobile transcripts.
test -f "$DATA/settings-cache.json"
test -f "$DB"
# Schema metadata only, never rows or account information.
sqlite3 -readonly -header "$DB" "SELECT name FROM sqlite_schema WHERE type='table' ORDER BY name;"
for table in workspaces projects project_repositories workspace_checkouts sessions repos session_messages session_transcript_messages; do
  printf '\nSchema: %s\n' "$table"
  sqlite3 -readonly -header "$DB" "PRAGMA table_info($table);"
  sqlite3 -readonly -header "$DB" "PRAGMA foreign_key_list($table);"
done
# Exercise the real compatibility SELECTs, not a second copy of legacy SQL.
CONDUCTOR_DB="$DB" "$HATS_BIN/hats" database-check
echo "Electron database schema matches Hats workspace, chat and transcript queries"

# Run only version commands; no login, agent session, or API usage.
export CONDUCTOR_APP_DATA_DIR="$DATA"
export CONDUCTOR_DB="$DB"
unset CONDUCTOR_ACCOUNT CONDUCTOR_ACCOUNTS_DEPTH CONDUCTOR_ACCOUNTS_ROUTING
unset CLAUDE_CONFIG_DIR CODEX_HOME CONDUCTOR_ACCOUNTS_CLAUDE_BIN CONDUCTOR_ACCOUNTS_CODEX_BIN
unset CONDUCTOR_AGENT_BIN_DIR

for agent in claude codex; do
  "$HATS_BIN/$agent-router" --version
done
"$HATS_BIN/hats" doctor
"$HATS_BIN/hats" workspaces
"$HATS_BIN/hats" repos
"$HATS_BIN/hats" chats
test ! -e "$HOME/Library/Application Support/com.conductor.app"
echo "Electron agent binaries and read-only database commands passed"
