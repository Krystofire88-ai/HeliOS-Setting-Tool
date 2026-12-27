#!/usr/bin/env bash
# PreToolUse(Bash): route plain build/test commands through .claude/bin/q.
# Only rewrites a single simple command. Pipes, chains and redirects are left
# alone, except a trailing "2>&1" and "| tail/head -N", which q replaces.
# Fails open: any problem leaves the original command untouched.
command -v jq >/dev/null || exit 0
input=$(cat)
cmd=$(jq -r '.tool_input.command // empty' <<<"$input") || exit 0
q="${CLAUDE_PROJECT_DIR:-$PWD}/.claude/bin/q"
[ -x "$q" ] || exit 0

core=$(sed -E 's/[[:space:]]+\|[[:space:]]*(tail|head)([[:space:]]+-n)?[[:space:]]+-?[0-9]+[[:space:]]*$//; s/[[:space:]]+2>&1[[:space:]]*$//' <<<"$cmd")

tools='cargo (build|b|check|c|test|t|clippy|nextest run|miri test|bench)|make|ninja|cmake --build|ctest|meson (compile|test)|zig (build|test)|go (build|test|vet)'
pattern="^([A-Za-z_][A-Za-z0-9_]*=[^][:space:];&|<>\`\$\"']* )*(${tools})( [^;&|<>\`\$#[:cntrl:]]*)?\$"
[[ "$core" =~ $pattern ]] || exit 0

prefix=$(printf '%q' "$q")
[[ "$core" =~ ^[A-Za-z_][A-Za-z0-9_]*= ]] && prefix="$prefix env"

jq --arg c "$prefix $core" \
  '{hookSpecificOutput: {hookEventName: "PreToolUse", updatedInput: (.tool_input + {command: $c})}}' <<<"$input"
