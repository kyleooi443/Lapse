#!/bin/sh
cd "$(dirname "$0")" && exec node "$HOME/.claude/skills/hyperframes/scripts/plugin-cli.mjs" --cli-version 0.10.15 "$@"
