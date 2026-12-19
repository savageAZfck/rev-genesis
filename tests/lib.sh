#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
COYOTE="${COYOTE:-$HOME/coyote-apple/target/release/coyote-apple}"
RG="$ROOT/target/release/rev-genesis"
AT="$ROOT/tools/ane_cell/target/release/ane-cell"
ART="${ARTIFACTS:-$ROOT/artifacts}"
mkdir -p "$ART/logs" "$ART/certs" "$ART/verilog" "$ART/ane"

fail() { echo "FAIL: $*" >&2; exit 1; }
need_file() { [ -s "$1" ] || fail "missing or empty file: $1"; }
assert_line() {
  local f="$1" line="$2"
  need_file "$f"
  grep -Fxq -- "$line" "$f" || { tail -20 "$f" >&2 || true; fail "missing exact line '$line' in $f"; }
}
assert_has() {
  local f="$1" txt="$2"
  need_file "$f"
  grep -Fq -- "$txt" "$f" || { tail -20 "$f" >&2 || true; fail "missing '$txt' in $f"; }
}

check_kernel() {
  local src="$1" tag="$2"
  local out="$ART/logs/${tag}_check.log"
  "$COYOTE" check "$src" > "$out" 2>&1 || fail "check failed for $src"
  assert_has "$out" "checked"
  echo "PASS check $src"
}

revcheck_kernel() {
  local src="$1" tag="$2"
  local out="$ART/logs/${tag}_revcheck.log"
  "$COYOTE" revcheck "$src" > "$out" 2>&1 || fail "revcheck failed for $src"
  assert_line "$out" "✓ pass — inv∘f = id on every rev pair"
  assert_has "$out" "max|Δ| 0.000000"
  echo "PASS revcheck $src $(grep -oE '[0-9]+ pairs' "$out" | head -1) max|Δ| 0.000000"
}

rev_emit_kernel() {
  local src="$1" tag="$2"
  local out="$ART/verilog/${tag}.net.json"
  "$COYOTE" rev_emit "$src" --json > "$out" 2> "$ART/logs/${tag}_rev_emit.err" || fail "rev_emit failed for $src"
  need_file "$out"
  grep -Fq '"garbage_bits_max": 0' "$out" || fail "rev_emit garbage != 0 in $out"
  if grep -Eq '"garbage_bits_max": [1-9]' "$out"; then fail "nonzero garbage_bits_max in $out"; fi
  grep -Fq '"landauer_floor_joules": 0.0' "$out" || fail "nonzero landauer in $out"
  echo "PASS rev_emit $src garbage=0 landauer=0.000e0J gates=$(grep -oE '"gates": [0-9]+' "$out" | head -1 | awk '{print $2}')"
}

therm_kernel() {
  local src="$1" tag="$2"
  local out="$ART/logs/${tag}_therm.log"
  "$COYOTE" therm "$src" > "$out" 2>&1 || fail "therm failed for $src"
  assert_has "$out" "every declared thermodynamic bound holds"
  assert_has "$out" "garbage 0 bits"
  echo "PASS therm $src $(grep -E 'gates [0-9]+' "$out" | head -1 | awk '{print "gates="$2" garbage_bits="$4" landauer="$6}')"
}

run_kernel() {
  local src="$1" out="$2"
  "$COYOTE" run "$src" --cpu > "$out" 2>&1 || fail "run failed for $src"
  assert_line "$out" "result ok"
}

certify_kernel() {
  local src="$1" tag="$2"
  local out="$ART/certs/${tag}.cert.json"
  "$COYOTE" certify "$src" -o "$out" > "$ART/logs/${tag}_certify.log" 2>&1 || fail "certify failed for $src"
  need_file "$out"
  grep -Fq '"cert_sha256"' "$out" || fail "certificate missing cert_sha256 for $tag"
  if grep -Fq '"held": false' "$out"; then fail "certificate has a not-held claim for $tag"; fi
  grep -Fq '"compiles"' "$out" || fail "certificate missing compiles claim for $tag"
  echo "PASS certify $tag claims_held"
}
