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
for table in workspaces sessions repos repositories session_messages messages; do
  printf '\nSchema: %s\n' "$table"
  sqlite3 -readonly -header "$DB" "PRAGMA table_info($table);"
  sqlite3 -readonly -header "$DB" "PRAGMA foreign_key_list($table);"
done
sqlite3 -readonly "$DB" '
SELECT w.id, w.directory_name, w.workspace_path, w.repository_id,
       w.workspace_name, w.branch, w.created_at, w.active_session_id, w.state,
       s.id, s.claude_session_id, s.agent_type, s.status, s.unread_count,
       s.title, s.context_used_percent, s.agent_personality, s.fast_mode,
       s.updated_at, s.created_at, s.is_hidden, s.model, s.rowid,
       s.codex_thinking_level, s.claude_effort_level, s.permission_mode
  FROM sessions s JOIN workspaces w ON w.id = s.workspace_id LIMIT 0;
SELECT id, name, root_path FROM repos LIMIT 0;
SELECT id, role, content, sent_at, created_at, model, session_id, cancelled_at
  FROM session_messages LIMIT 0;
'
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
