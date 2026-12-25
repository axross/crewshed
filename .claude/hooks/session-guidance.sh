#!/bin/bash

set -euo pipefail

if [ "${CLAUDE_CODE_REMOTE:-}" = "true" ]; then
  echo "Read this checkout's AGENTS.md and follow its Response Approach. Before planning, delegating or editing a change, load its prerequisites. The skills goal-driven-development and multiagent-orchestration belong to the maintainer's personal set: load each one that this session has. If it lacks either, say which and follow the documents under docs/agent-work/. That neither blocks work nor waives a gate."
fi
