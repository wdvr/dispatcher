#!/bin/bash
# Dispatcher Claude Code Stop Hook
# Classifies session state and writes status for Dispatcher UI.
# Installed automatically by Dispatcher; runs as a Claude Code Stop hook.
#
# Classification strategy (in order):
#   1. Direct API call via ANTHROPIC_API_KEY (if set)
#   2. claude -p wrapper (if available and not recursing)
#   3. Pattern matching on transcript (always works)

set -euo pipefail

# Prevent recursion: if this hook spawns `claude -p`, that session's
# Stop hook must not re-enter classification.
[ "${DISPATCHER_HOOK_RUNNING:-}" = "1" ] && exit 0

INPUT=$(cat)
TRANSCRIPT_PATH=$(echo "$INPUT" | jq -r '.transcript_path // empty' 2>/dev/null)

[ -z "$TRANSCRIPT_PATH" ] && exit 0
[ ! -f "$TRANSCRIPT_PATH" ] && exit 0

# Find our Dispatcher terminal ID by walking up the process tree
find_terminal_id() {
  local pid=$$
  while [ "$pid" -gt 1 ]; do
    if [ -f "$HOME/.dispatcher/terminal-env/$pid" ]; then
      cat "$HOME/.dispatcher/terminal-env/$pid"
      return 0
    fi
    pid=$(ps -o ppid= -p "$pid" 2>/dev/null | tr -d ' ')
    [ -z "$pid" ] && return 1
  done
  return 1
}

TERMINAL_ID=$(find_terminal_id) || exit 0
[ -z "$TERMINAL_ID" ] && exit 0

# Get last assistant message (last 500 chars for classification)
LAST_MSG=$(tac "$TRANSCRIPT_PATH" 2>/dev/null | grep -m1 '"role":"assistant"' | \
  jq -r 'if .content | type == "array" then
    [.content[] | select(.type == "text") | .text] | join("\n")
  else
    .content // ""
  end' 2>/dev/null | tail -c 500)

[ -z "$LAST_MSG" ] && exit 0

# Check if last assistant turn used AskUserQuestion tool (strong signal)
LAST_TOOL=$(tac "$TRANSCRIPT_PATH" 2>/dev/null | grep -m1 '"type":"tool_use"' | \
  jq -r '.name // empty' 2>/dev/null)

# --- Classification ---

PROMPT="Classify this Claude Code assistant message. Reply with EXACTLY one word: done, needs_input, or error.

- done: task is complete, no user action needed
- needs_input: asking a question, waiting for approval, or requesting user input
- error: encountered an error or is stuck

Message:
$LAST_MSG"

STATUS=""

# Strategy 1: Direct API call (ANTHROPIC_API_KEY)
if [ -n "${ANTHROPIC_API_KEY:-}" ] && [ -z "$STATUS" ]; then
  RESPONSE=$(curl -s --max-time 5 https://api.anthropic.com/v1/messages \
    -H "x-api-key: $ANTHROPIC_API_KEY" \
    -H "anthropic-version: 2023-06-01" \
    -H "content-type: application/json" \
    -d "$(jq -n --arg msg "$PROMPT" '{
      model: "claude-haiku-4-5-20251001",
      max_tokens: 10,
      messages: [{role: "user", content: $msg}]
    }')" 2>/dev/null) || true
  STATUS=$(echo "$RESPONSE" | jq -r '.content[0].text // empty' 2>/dev/null | tr '[:upper:]' '[:lower:]' | tr -d '[:space:]')
fi

# Strategy 2: claude -p wrapper (with recursion guard)
if [ -z "$STATUS" ] || ! echo "$STATUS" | grep -qE '^(done|needs_input|error)$'; then
  STATUS=""
  if command -v claude >/dev/null 2>&1; then
    RESPONSE=$(DISPATCHER_HOOK_RUNNING=1 claude -p --model claude-haiku-4-5-20251001 "$PROMPT" 2>/dev/null) || true
    STATUS=$(echo "$RESPONSE" | tr '[:upper:]' '[:lower:]' | tr -d '[:space:]' | grep -oE '(done|needs_input|error)' | head -1)
  fi
fi

# Strategy 3: Pattern matching fallback
if [ -z "$STATUS" ] || ! echo "$STATUS" | grep -qE '^(done|needs_input|error)$'; then
  # Strong signal: AskUserQuestion tool was used
  if [ "$LAST_TOOL" = "AskUserQuestion" ] || [ "$LAST_TOOL" = "AskUser" ]; then
    STATUS="needs_input"
  # Check for question patterns
  elif echo "$LAST_MSG" | grep -qiE '(\?\s*$|would you like|should I |do you want|please (choose|select|confirm|let me know)|which (option|approach)|waiting for|your (input|thoughts|preference|feedback|decision|approval))'; then
    STATUS="needs_input"
  # Check for error patterns
  elif echo "$LAST_MSG" | grep -qiE '(error[: ]|failed[: ]|cannot |unable to |exception|traceback|panic|fatal)'; then
    STATUS="error"
  else
    STATUS="done"
  fi
fi

# Final normalization
case "$STATUS" in
  done|needs_input|error) ;;
  *) STATUS="done" ;;
esac

# Write status file
mkdir -p "$HOME/.dispatcher/claude-status"
printf '{"status":"%s","timestamp":%d}\n' "$STATUS" "$(date +%s)" \
  > "$HOME/.dispatcher/claude-status/$TERMINAL_ID.json"
exit 0
