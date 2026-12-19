#!/usr/bin/env bash
source "$(dirname "$0")/lib.sh"
echo "== prove_ane =="

ane_run() {
  local name="$1"
  local log="$ART/logs/ane_${name}.log"
  local dir="$ART/ane/${name}_dir"
  local ok=0 rc attempt
  for attempt in 1 2 3 4; do
    rm -rf "$dir"
    set +e
    "$AT" run "examples/${name}_data.txt" "$dir" > "$log" 2>&1
    rc=$?
    set -e
    if [ "$rc" -eq 0 ]; then ok=1; break; fi
  done
  [ "$ok" -eq 1 ] || { tail -30 "$log" >&2 || true; fail "ANE run failed for $name"; }
  assert_line "$log" "ane_execution e5rt"
  assert_line "$log" "external_model_runtime 0"
  assert_line "$log" "coreml_used 0"
  assert_line "$log" "result ok"
  grep -q '^hwx_file ' "$log" || fail "no hwx_file line for $name"
  grep -q '^hwx_bytes [1-9]' "$log" || fail "no hwx emitted for $name"
  local bytes
  bytes="$(awk '/^hwx_bytes /{print $2}' "$log")"
  echo "PASS ANE $name execution=e5rt hwx_bytes=$bytes coreml_used=0"
}

ane_run epigenome
assert_line "$ART/logs/ane_epigenome.log" "graph_lanes 16 padded 32"
assert_line "$ART/logs/ane_epigenome.log" "ticks 32"
ane_run systemic
assert_line "$ART/logs/ane_systemic.log" "graph_lanes 29 padded 32"
assert_line "$ART/logs/ane_systemic.log" "ticks 4"

echo "== prove_ane PASS =="
