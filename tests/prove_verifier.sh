#!/usr/bin/env bash
source "$(dirname "$0")/lib.sh"
echo "== prove_verifier =="

cert="$ART/cell.certificate.json"
cert2="$ART/cell.certificate.second.json"
"$RG" verify --logs "$ART/logs" --certs "$ART/certs" --kernels kernels --out "$cert" > "$ART/logs/verify.log" 2>&1 \
  || { cat "$ART/logs/verify.log" >&2 || true; fail "rev-genesis verify failed"; }
vlog="$ART/logs/verify.log"
assert_has "$vlog" "PASS parity epigenome: VM == ANE(e5rt) == Rust host"
assert_has "$vlog" "PASS parity systemic: VM == ANE(e5rt) == Rust host"
assert_has "$vlog" "PASS safety grn_rewind"
assert_has "$vlog" "PASS safety teratoma_gate"
assert_has "$vlog" "PASS safety ligand_screen"
assert_has "$vlog" "PASS safety senolytic_clear"
assert_has "$vlog" "PASS safety systemic_step"
assert_has "$vlog" "PASS safety organ_invariants"
assert_has "$vlog" "PASS safety protocol_solver"
assert_has "$vlog" "PASS proof epigenome_ane"
assert_has "$vlog" "PASS proof protocol_solver"
assert_has "$vlog" "PASS certificate $cert"
need_file "$cert"
assert_has "$cert" '"verdict": "pass"'
assert_has "$cert" '"epigenome"'
assert_has "$cert" '"systemic"'
assert_has "$cert" '"cert_sha256"'
assert_has "$cert" '"kernels/systemic_step.cy"'
if grep -Fq '"held": false' "$cert"; then fail "certificate contains not-held claim"; fi

"$RG" verify --logs "$ART/logs" --certs "$ART/certs" --kernels kernels --out "$cert2" > "$ART/logs/verify2.log" 2>&1 \
  || fail "second verify failed"
cmp -s "$cert" "$cert2" || fail "certificate is not deterministic across runs"
rm -f "$cert2"
echo "PASS verifier: three-plane parity + 7 safety audits + 8 proof bindings, deterministic cert_sha256=$(grep -oE '"cert_sha256": "[0-9a-f]+"' "$cert" | head -1 | grep -oE '[0-9a-f]{64}')"

echo "== prove_verifier PASS =="
