#!/usr/bin/env bash
# Kouřový test v headless Swayi: nad kopií `fixtures/vault` otevře postupně každou poznámku,
# počká na vykreslení, uloží screenshot a ověří, že aplikace běží a nehlásí panic.
#
#   eval "$(tools/gui-test/headless.sh)"
#   tools/gui-test/smoke.sh [výstupní-složka]
#
# Proměnné: SAMAR_BIN (výchozí target/debug/samar), SMOKE_WAIT (sekundy na poznámku, výchozí 4),
# SMOKE_FILTER (regulární výraz na relativní cestu, výchozí všechny `.md`).
# Aplikace běží s HOME a XDG_* v dočasné složce: skutečná konfigurace ani data se nepoužijí.
set -euo pipefail
root=$(cd "$(dirname "$0")/../.." && pwd)
bin=${SAMAR_BIN:-$root/target/debug/samar}
wait_s=${SMOKE_WAIT:-4}
filter=${SMOKE_FILTER:-.}
: "${WAYLAND_DISPLAY:?spusť nejdřív eval \"\$(tools/gui-test/headless.sh)\"}"
[ -x "$bin" ] || { echo "chybí $bin (cargo build -p samar-app)" >&2; exit 1; }

work=$(mktemp -d)
out=${1:-$work/screenshots}
mkdir -p "$out" "$work"/{home,config,data,cache,state}
cp -r "$root/fixtures/vault" "$work/vault"

failed=0
count=0
while IFS= read -r note; do
  count=$((count + 1))
  name=$(printf '%s' "${note%.md}" | tr '/ ' '__')
  log="$work/$name.log"
  HOME="$work/home" XDG_CONFIG_HOME="$work/config" XDG_DATA_HOME="$work/data" \
    XDG_CACHE_HOME="$work/cache" XDG_STATE_HOME="$work/state" \
    "$bin" "$work/vault/$note" > "$log" 2>&1 < /dev/null &
  pid=$!
  sleep "$wait_s"
  if kill -0 "$pid" 2>/dev/null; then
    grim "$out/$name.png"
    kill "$pid"
    wait "$pid" 2>/dev/null || true
  else
    wait "$pid" 2>/dev/null || true
    echo "SPADLO  $note (log $log)"
    failed=$((failed + 1))
    continue
  fi
  if grep -q "panicked" "$log"; then
    echo "PANIC   $note (log $log)"
    failed=$((failed + 1))
  else
    echo "ok      $note"
  fi
done < <(cd "$work/vault" && find . -name '*.md' -not -path './.*' | sed 's|^\./||' | sort | grep -E "$filter")

echo "$((count - failed))/$count poznámek bez chyby, screenshoty v $out"
[ "$failed" -eq 0 ]
