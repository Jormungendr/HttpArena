#!/usr/bin/env bash
# Inside the container: one review of what is mounted at /review, its answer as JSON on stdout.
set -euo pipefail

# --restricted: no settings files, so no hooks, and the file tools stay within the two directories.
# A CLAUDE.md the pull request brings along is no instruction either (CLAUDE_CODE_DISABLE_CLAUDE_MDS
# in the Dockerfile). --bare would cover both, but it does not work with a subscription's token.
# dontAsk: whatever is not allowed below is refused.
exec claude -p "Review pull request #${PR_NUMBER:?}." \
  --restricted --strict-mcp-config --no-session-persistence \
  --model "${REVIEW_MODEL:?}" \
  --system-prompt-file /opt/review/system-prompt.md \
  --mcp-config /opt/review/mcp.json \
  --add-dir /work \
  --tools "Read,Grep,Glob,Bash,WebFetch,WebSearch" \
  --allowedTools "Read,Grep,Glob,Bash,WebFetch,WebSearch,mcp__http-arena" \
  --permission-mode dontAsk \
  --output-format json \
  --json-schema "$(cat /opt/review/schema.json)"
