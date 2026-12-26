#!/usr/bin/env bash
# Antigravity Stop hook: when Rust sources changed, run clippy + lib tests.
# Strict AGY Stop JSON contract:
#   - allow stop: {"decision":"allow"}
#   - retry turn: {"decision":"continue","reason":"..."}
# Cap at 3 consecutive failures per conversation (/var/tmp/agy-on-stop-mcp-airbnb-<id>.tries).
set -u

allow_stop() {
  printf '{"decision":"allow"}\n'
  exit 0
}

payload=$(cat 2>/dev/null || true)
meta=$(printf '%s' "$payload" | python3 -c '
import json, re, sys
try:
    d = json.load(sys.stdin) if not sys.stdin.isatty() else {}
    if not isinstance(d, dict):
        d = {}
except Exception:
    d = {}
cid = re.sub(r"[^A-Za-z0-9._-]", "_", str(d.get("conversationId") or "x"))[:80] or "x"
cwd = str(d.get("cwd") or "").replace("\n", " ")
reason = str(d.get("terminationReason") or "")
idle = "true" if d.get("fullyIdle") is True else "false"
cont = "true" if d.get("continuationActive") is True else "false"
print("\n".join([cid, cwd, reason, idle, cont]))
' 2>/dev/null) || allow_stop

{
  IFS= read -r cid
  IFS= read -r hook_cwd
  IFS= read -r term_reason
  IFS= read -r fully_idle
  IFS= read -r cont_active
} <<<"$meta"

# Only gate normal idle completion; never loop on cancel/error/background work.
if [ "$term_reason" != "NO_TOOL_CALL" ] || [ "$fully_idle" != "true" ]; then
  allow_stop
fi

script_dir=$(cd "$(dirname "$0")" && pwd)
repo_root=$(cd "$script_dir/../.." && pwd)
if [ -n "$hook_cwd" ] && [ -d "$hook_cwd" ]; then
  work_dir="$hook_cwd"
else
  work_dir="$repo_root"
fi
cd "$work_dir" || allow_stop

counter="/var/tmp/agy-on-stop-mcp-airbnb-${cid}.tries"

# Reset retry counter on a fresh user turn; enforce 3-try cap while continuing.
if [ "$cont_active" != "true" ]; then
  tries=0
  rm -f "$counter"
else
  if [ -f "$counter" ]; then
    tries=$(cat "$counter" 2>/dev/null || echo 3)
  else
    tries=3
  fi
  case "$tries" in
    ''|*[!0-9]*) tries=3 ;;
  esac
  if [ "$tries" -ge 3 ]; then
    rm -f "$counter"
    allow_stop
  fi
fi

# Nothing to verify if no Rust source or Cargo manifest/lock changed.
if [ -z "$(git -C "$repo_root" status --porcelain -- '*.rs' '*Cargo.toml' 'Cargo.lock' 2>/dev/null)" ]; then
  rm -f "$counter"
  allow_stop
fi

log=$(mktemp -p /var/tmp agy-on-stop-mcp-airbnb.XXXXXX)
if TMPDIR=/var/tmp cargo clippy --workspace --all-targets --all-features --locked -- -D warnings >"$log" 2>&1 \
   && TMPDIR=/var/tmp cargo test --workspace --lib --all-features --locked >>"$log" 2>&1; then
  rm -f "$counter" "$log"
  allow_stop
fi

next=$((tries + 1))
printf '%s\n' "$next" >"$counter"
tail_out=$(tail -n 80 "$log" 2>/dev/null || true)
rm -f "$log"

python3 -c '
import json, sys
attempt = sys.argv[1]
tail = sys.argv[2]
msg = f"on-stop : clippy ou tests en échec (essai {attempt}/3), corriger avant de s'\''arrêter.\n\n{tail}"
print(json.dumps({"decision": "continue", "reason": msg}, ensure_ascii=False))
' "$next" "$tail_out"
exit 0
