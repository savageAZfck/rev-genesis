#!/usr/bin/env bash
source "$(dirname "$0")/lib.sh"
echo "== prove_negative =="
TMP="$(mktemp -d "${TMPDIR:-/tmp}/revgenesis_neg.XXXXXX")"
cleanup() { rm -rf "$TMP"; }
trap cleanup EXIT

# 1. Differential-privacy budget overrun must fail closed.
sed 's/epsilon=2.0/epsilon=1.0/' kernels/ligand_screen.cy > "$TMP/overdp.cy"
if "$COYOTE" dp "$TMP/overdp.cy" > "$TMP/overdp.log" 2>&1; then
  fail "over-budget dp passed"
fi
assert_has "$TMP/overdp.log" "privacy budget violated"
echo "PASS negative: over-budget DP rejected (eps 1.5 > 1.0)"

# 2. Protocol crossing the teratoma ceiling must fail closed.
sed 's/o += 18;/o += 60;/' kernels/teratoma_gate.cy > "$TMP/badgate.cy"
"$COYOTE" run "$TMP/badgate.cy" --cpu > "$TMP/badgate.log" 2>&1 || true
assert_line "$TMP/badgate.log" "result invalid"
assert_line "$TMP/badgate.log" "teratoma_boundary_held 0"
assert_line "$TMP/badgate.log" "safe 0"
if grep -Eq '^gate_violations 0$' "$TMP/badgate.log"; then fail "badgate reported zero violations"; fi
grep -qE '^gate_violations [1-9]' "$TMP/badgate.log" || fail "badgate missing nonzero violations"
echo "PASS negative: teratoma gate rejects ceil-crossing protocol"

# 3. Tissue depletion / hyper-pluripotency in organ_invariants must fail closed.
sed 's/pluri: 80,/pluri: 320,/' kernels/organ_invariants.cy > "$TMP/badorgan.cy"
"$COYOTE" run "$TMP/badorgan.cy" --cpu > "$TMP/badorgan.log" 2>&1 || true
assert_line "$TMP/badorgan.log" "result invalid"
assert_line "$TMP/badorgan.log" "organ_gate_held false"
grep -qE '^inv_violations [1-9]' "$TMP/badorgan.log" || fail "badorgan missing nonzero violations"
echo "PASS negative: organ invariants reject pluripotency-ceiling breach"

# 4. Irreversible overwrite in a rev function must be rejected statically.
sed 's/o += 14;/o = o + 14;/' kernels/grn_rewind.cy > "$TMP/badrev.cy"
if "$COYOTE" revcheck "$TMP/badrev.cy" > "$TMP/badrev.log" 2>&1; then
  fail "revcheck accepted an irreversible overwrite"
fi
assert_has "$TMP/badrev.log" "only reversible composition"
echo "PASS negative: revcheck rejects overwrite in rev host fn"

# 5. Tampered ANE output must fail three-plane parity.
mkdir -p "$TMP/logs" "$TMP/kernels"
cp "$ART/logs"/*.log "$TMP/logs/"
cp kernels/*.cy "$TMP/kernels/"
sed -i '' -E 's/^sys_probe 0 .*/sys_probe 0 999/' "$TMP/logs/ane_systemic.log"
grep -Fq "sys_probe 0 999" "$TMP/logs/ane_systemic.log" || fail "tamper step did not apply"
if "$RG" verify --logs "$TMP/logs" --certs "$ART/certs" --kernels "$TMP/kernels" --out "$TMP/cert.json" > "$TMP/verify.log" 2>&1; then
  fail "verifier accepted tampered ANE lane"
fi
assert_has "$TMP/verify.log" "ANE != Coyote VM"
echo "PASS negative: tampered ANE lane rejected by three-plane parity"

# 6. Malformed fixed-point profile must be rejected.
sed 's/^cpg 0 0.018/cpg 0 0.0001/' examples/cell_profile.tsv > "$TMP/bad_profile.tsv"
if "$RG" encode "$TMP/bad_profile.tsv" > "$TMP/encode.log" 2>&1; then
  fail "encoder accepted 4 fractional digits"
fi
assert_has "$TMP/encode.log" "more than 3 fractional digits"
echo "PASS negative: fixed-point encoder rejects over-precision input"

echo "== prove_negative PASS =="
