#!/usr/bin/env bash
# Fail-closed proof harness for the real-data reversible strata:
#   - exact fixed-point 353-CpG Horvath clock parity across all 30 GSE54848 samples
#   - revcheck + rev_emit (zero garbage) + therm
#   - Yao-garbled enc_rev blind screening (0 wrong-key collisions) + DP budget
#   - real-fitted OSKM trajectory kernel, revtrain/uncall unlearning
#   - bare HWX ANE bit-exact parity for the 353-CpG forward/adjoint step
#   - fail-closed rejection of out-of-range / incomplete beta profiles
source "$(dirname "$0")/lib.sh"
echo "== prove_rev_clock =="

HORVATH="data/raw/horvath2013_coefficients.csv"
MATRIX="data/raw/GSE54848-GPL13534_series_matrix.txt.gz"
[ -s "$HORVATH" ] || fail "missing $HORVATH (run: make data)"
[ -s "$MATRIX" ] || fail "missing $MATRIX (run: make data)"

TMP="$(mktemp -d "${TMPDIR:-/tmp}/revgenesis_revclock.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT

# 1. Raw-data provenance stays byte-exact.
echo "1d028d6ac2ca8fb4bc05f3a1453574f167b24e56414cc66512a854a5ac65f88c  $HORVATH" | shasum -a 256 -c - > /dev/null \
  || fail "Horvath coefficient file digest mismatch"
echo "355120134dbcb545a7c75e13e268efe4579374e0aafbdfb06e9c035a24bc29c3  $MATRIX" | shasum -a 256 -c - > /dev/null \
  || fail "GSE54848 matrix digest mismatch"
echo "PASS rev_clock: raw source SHA-256 verified"

# 2. Regenerate kernels deterministically from the real data and compare.
gen_log="$ART/logs/rev_codegen.log"
"$RG" gen-rev-kernels "$HORVATH" "$MATRIX" "$TMP" > "$gen_log" 2>&1 \
  || { cat "$gen_log" >&2 || true; fail "gen-rev-kernels failed"; }
assert_has "$gen_log" "rev_codegen horvath_weights 353 naf_adds 2022 weight_scale 250000 beta_scale 100000 lin_scale 25000000000"
assert_has "$gen_log" "rev_codegen parity samples 30 max_abs_delta_milli 0"
assert_has "$gen_log" "rev_codegen logistic_fit floor_milli -1750 top_milli 56800 k_milli 360 t0_milli 11880 rmse_milli 1925 day3_delta_milli 4608"
assert_has "$gen_log" "rev_codegen oskm_cpg_lanes 353 cpg_unit 256 max_q 11 max_init 369 max_fwd 369 adj_bias -608 ane_matrix_lanes 354"
for f in src/horvath_rev.cy src/oskm_traj_rev.cy examples/oskm_forward_data.txt examples/oskm_adjoint_data.txt; do
  need_file "$TMP/$f"
  cmp -s "$TMP/$f" "$f" || fail "generated $f differs from checked-in file"
done
echo "PASS rev_clock: generator reproduces checked-in kernels byte-for-byte from real data"

# 3. Horvath kernel: check, revcheck, rev_emit, therm.
check_kernel src/horvath_rev.cy horvath_rev
revcheck_kernel src/horvath_rev.cy horvath_rev
rev_emit_kernel src/horvath_rev.cy horvath_rev
grep -Fq '"gates": 3430529' "$ART/verilog/horvath_rev.net.json" || fail "horvath gate count changed"
therm_kernel src/horvath_rev.cy horvath_rev
assert_has "$ART/logs/horvath_rev_therm.log" "gates 3430529  garbage 0 bits  Landauer 0.000e0 J"
echo "PASS rev_clock: horvath_rev 3430529 gates, garbage_bits_max 0, Landauer 0.0 J"

# 4. Exact parity vs src/real_clock.rs across all 30 GSE54848 samples.
report="$ART/real_clock_report.json"
real_log="$ART/logs/real_clock_for_rev.log"
"$RG" real-clock "$HORVATH" "$MATRIX" "$report" > "$real_log" 2>&1 \
  || { cat "$real_log" >&2 || true; fail "real-clock failed"; }
assert_has "$real_log" "real_clock coefficients_parsed 353 matched_in_matrix 353 matrix_rows_matched 353 samples 30"
grep -qE '^real_clock logistic_fit floor -1\.750 top 56\.800 k 0\.3600 t0 11\.88 rmse_years 1\.925$' "$real_log" \
  || fail "real_clock logistic fit changed"

hor_log="$ART/logs/horvath_rev_vm.log"
"$COYOTE" run src/horvath_rev.cy --cpu > "$hor_log" 2>&1 \
  || { cat "$hor_log" >&2 || true; fail "horvath_rev VM run failed"; }
assert_line "$hor_log" "horvath_cpgs 353"
assert_line "$hor_log" "horvath_weight_scale 250000"
assert_line "$hor_log" "horvath_beta_scale 100000"
assert_line "$hor_log" "horvath_lin_scale 25000000000"
assert_line "$hor_log" "horvath_naf_adds 2022"
assert_line "$hor_log" "horvath_samples 30"
assert_line "$hor_log" "horvath_missing_total 5"
assert_line "$hor_log" "horvath_group day0 3 53547"
assert_line "$hor_log" "horvath_group day3 2 58156"
assert_line "$hor_log" "horvath_group day7 3 46892"
assert_line "$hor_log" "horvath_group day11 3 31604"
assert_line "$hor_log" "horvath_group day15 2 13854"
assert_line "$hor_log" "horvath_group day20 2 -101"
assert_line "$hor_log" "horvath_group day28 3 -428"
assert_line "$hor_log" "horvath_group iPSC 9 -307"
assert_line "$hor_log" "horvath_group hESC 3 34"
assert_line "$hor_log" "horvath_rewind_ok 1"
assert_line "$hor_log" "horvath_rewind_max_delta 0"
assert_line "$hor_log" "profile_valid 1"
grep -qE '^private_age_query_release [0-3]$' "$hor_log" || fail "missing DP release"
assert_line "$hor_log" "result ok"

awk '
BEGIN { maxd = 0; bad = 0; total = 0; n = 0 }
FNR == NR {
  line = $0
  if (line ~ /"accession":/ && line ~ /"dnam_age_milli":/) {
    sub(/.*"accession": "/, "", line); acc = line; sub(/".*/, "", acc)
    sub(/.*"dnam_age_milli": /, "", line); milli = line; sub(/[},].*/, "", milli)
    want[acc] = milli + 0
    n++
  }
  next
}
/^horvath_sample / {
  acc = $4; got = $7; total++
  if (!(acc in want)) { print "unexpected " acc; bad = 1; next }
  d = got - want[acc]; if (d < 0) d = -d
  if (d > maxd) maxd = d
  if (d != 0) { print "mismatch " acc " got " got " want " want[acc]; bad = 1 }
}
END {
  print "samples_compared", total, "expected", n, "max_abs_delta_milli", maxd
  if (bad || total != 30 || n != 30 || maxd != 0) exit 1
}
' "$report" "$hor_log" > "$ART/logs/horvath_parity.log" \
  || { cat "$ART/logs/horvath_parity.log" >&2 || true; fail "fixed-point ages disagree with real_clock.rs"; }
assert_line "$ART/logs/horvath_parity.log" "samples_compared 30 expected 30 max_abs_delta_milli 0"
echo "PASS rev_clock: 30/30 GSE54848 samples match real_clock.rs at max|Δ| = 0 milli-years"

# 5. Strict host fixed-point scorer agrees and rejects bad profiles.
fp_log="$ART/logs/rev_age_fp_day0_1.log"
"$RG" rev-age-fp "$HORVATH" examples/real_beta_day0_1.tsv > "$fp_log" 2>&1 \
  || { cat "$fp_log" >&2 || true; fail "rev-age-fp failed on real profile"; }
assert_has "$fp_log" "fixed_cpgs_used 353"
assert_has "$fp_log" "fixed_cpgs_missing 0"
assert_has "$fp_log" "fixed_linear_fp 39769181575"
assert_has "$fp_log" "dnam_age_milli 53406"
assert_has "$fp_log" "dnam_age_years 53.406"
printf 'cg00075967\t1.5\n' > "$TMP/oob.tsv"
if "$RG" rev-age-fp "$HORVATH" "$TMP/oob.tsv" > "$TMP/oob.log" 2>&1; then
  fail "rev-age-fp accepted beta outside 0..1"
fi
assert_has "$TMP/oob.log" "expected 0..1"
printf 'cg00075967\t0.5\ncg00374717\t0.5\ncg00864867\t0.5\n' > "$TMP/partial.tsv"
if "$RG" rev-age-fp "$HORVATH" "$TMP/partial.tsv" > "$TMP/partial.log" 2>&1; then
  fail "rev-age-fp accepted an incomplete CpG vector"
fi
assert_has "$TMP/partial.log" "incomplete profile"
echo "PASS rev_clock: strict fixed scorer matches 53.406 y and rejects out-of-range/incomplete profiles"

# 6. Compile-time DP budget and blind Yao-garbled enc_rev screening.
dp_log="$ART/logs/horvath_dp.log"
"$COYOTE" dp src/horvath_rev.cy > "$dp_log" 2>&1 \
  || { cat "$dp_log" >&2 || true; fail "dp check failed for horvath_rev.cy"; }
assert_has "$dp_log" "within the declared privacy budget"
assert_has "$dp_log" "composed ε=1.500000"
sed 's/@dp budget epsilon=2.0/@dp budget epsilon=1.0/' src/horvath_rev.cy > "$TMP/dp_over.cy"
if "$COYOTE" dp "$TMP/dp_over.cy" > "$TMP/dp_over.log" 2>&1; then
  fail "over-budget DP passed for horvath_rev.cy"
fi
assert_has "$TMP/dp_over.log" "privacy budget violated"
echo "PASS rev_clock: DP budget holds (eps=1.5 <= 2.0) and over-budget fails closed"

enc_log="$ART/logs/enc_rev_horvath.log"
"$COYOTE" enc_rev src/horvath_rev.cy --fn score_horvath_353 > "$enc_log" 2>&1 \
  || { tail -20 "$enc_log" >&2 || true; fail "enc_rev failed for score_horvath_353"; }
grep -qE 'faithful=true inverse_labels=true wrong-key probes=[0-9]+ collisions=0' "$enc_log" \
  || fail "enc_rev did not report faithful/inverse/collisions=0"
assert_has "$enc_log" "128 labels"
assert_has "$enc_log" "✓ pass — encrypted forward and backward evaluation hold"
echo "PASS rev_clock: enc_rev score_horvath_353 faithful, inverse labels exact, 0 wrong-key collisions"

# 7. OSKM trajectory kernel: revtrain/uncall exact unlearning.
check_kernel src/oskm_traj_rev.cy oskm_traj_rev
revcheck_kernel src/oskm_traj_rev.cy oskm_traj_rev
rt_log="$ART/logs/oskm_revtrain.log"
"$COYOTE" revtrain src/oskm_traj_rev.cy --steps 12 > "$rt_log" 2>&1 \
  || { cat "$rt_log" >&2 || true; fail "revtrain failed for oskm_traj_rev.cy"; }
assert_has "$rt_log" "chain 12, tape 48 ctx, recovered bit-exact"
assert_has "$rt_log" "gates 358394  garbage 0 bits  Landauer 0.000e0 J"
assert_has "$rt_log" "✓ pass — the training run is a bijection; the inverse recovers the initial model"
therm_kernel src/oskm_traj_rev.cy oskm_traj_rev
echo "PASS rev_clock: revtrain inv^N ∘ f^N = id on 357-field OSKM state (gates 358394, garbage 0)"

oskm_log="$ART/logs/oskm_traj_vm.log"
"$COYOTE" run src/oskm_traj_rev.cy --cpu > "$oskm_log" 2>&1 \
  || { cat "$oskm_log" >&2 || true; fail "oskm_traj_rev VM run failed"; }
assert_line "$oskm_log" "oskm_cpg_lanes 353"
assert_line "$oskm_log" "oskm_state_fields 357"
assert_line "$oskm_log" "oskm_live_state_bytes 2856"
assert_line "$oskm_log" "oskm_checkpoints 0"
assert_line "$oskm_log" "oskm_step_ticks 28"
assert_line "$oskm_log" "oskm_logistic_fit floor_milli -1750 top_milli 56800 k_milli 360 t0_milli 11880 rmse_milli 1925"
assert_line "$oskm_log" "oskm_day3_transient_milli 4608"
assert_line "$oskm_log" "oskm_day 0 measured_milli 53547 model_milli 55998"
assert_line "$oskm_log" "oskm_day 3 measured_milli 58156 model_milli 59108"
assert_line "$oskm_log" "oskm_day 7 measured_milli 46892 model_milli 48182"
assert_line "$oskm_log" "oskm_day 11 measured_milli 31604 model_milli 32124"
assert_line "$oskm_log" "oskm_day 15 measured_milli 13854 model_milli 12619"
assert_line "$oskm_log" "oskm_day 20 measured_milli -101 model_milli 1237"
assert_line "$oskm_log" "oskm_day 28 measured_milli -428 model_milli -1574"
assert_line "$oskm_log" "oskm_trained_floor -1750"
assert_line "$oskm_log" "oskm_trained_top 56800"
assert_line "$oskm_log" "oskm_trained_k 360"
assert_line "$oskm_log" "oskm_trained_t0 11880"
assert_line "$oskm_log" "oskm_birth_weights 0 0 0 0"
assert_line "$oskm_log" "oskm_unlearn_ok 1"
assert_line "$oskm_log" "oskm_rewind_max_delta 0"
assert_line "$oskm_log" "oskm_ane_lanes 354"
assert_line "$oskm_log" "result ok"
awk '
/^oskm_day / {
  d = $2
  for (i = 3; i <= NF; i++) {
    if ($i == "model_milli") m[d] = $(i + 1)
  }
}
END {
  if (m[3] <= m[0]) { print "day3 spike missing"; exit 1 }
  if (!(m[7] > m[11] && m[11] > m[15] && m[15] > m[20] && m[20] > m[28])) {
    print "day7-day28 decline not monotone"; exit 1
  }
}
' "$oskm_log" || fail "OSKM trajectory does not capture day3 spike and day7-28 decline"
echo "PASS rev_clock: OSKM kernel pinned to real fit (rmse 1.925 y), captures day3 spike and day7-28 decline, unlearns to birth exactly"

# 8. Bare Apple Neural Engine (HWX/e5rt, no CoreML) parity for 353-CpG forward/adjoint.
ane_run_rev() {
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
  assert_line "$log" "graph_lanes 354 padded 512"
  assert_line "$log" "result ok"
  grep -q '^hwx_bytes [1-9]' "$log" || fail "no hwx emitted for $name"
}
ane_run_rev oskm_forward
assert_line "$ART/logs/ane_oskm_forward.log" "ticks 28"
ane_run_rev oskm_adjoint
assert_line "$ART/logs/ane_oskm_adjoint.log" "ticks 1"

awk '/^oskm_ane_forward /{print "oskm_forward", $2, $3}' "$oskm_log" > "$TMP/vm_fwd.txt"
awk '/^oskm_forward /{print $1, $2, $3}' "$ART/logs/ane_oskm_forward.log" > "$TMP/ane_fwd.txt"
awk '/^oskm_ane_adjoint /{print "oskm_adjoint", $2, $3}' "$oskm_log" > "$TMP/vm_adj.txt"
awk '/^oskm_adjoint /{print $1, $2, $3}' "$ART/logs/ane_oskm_adjoint.log" > "$TMP/ane_adj.txt"
[ "$(wc -l < "$TMP/vm_fwd.txt" | tr -d ' ')" = "354" ] || fail "VM forward lane count != 354"
[ "$(wc -l < "$TMP/ane_fwd.txt" | tr -d ' ')" = "354" ] || fail "ANE forward lane count != 354"
[ "$(wc -l < "$TMP/vm_adj.txt" | tr -d ' ')" = "354" ] || fail "VM adjoint lane count != 354"
[ "$(wc -l < "$TMP/ane_adj.txt" | tr -d ' ')" = "354" ] || fail "ANE adjoint lane count != 354"
cmp -s "$TMP/vm_fwd.txt" "$TMP/ane_fwd.txt" || fail "forward 353-CpG step differs between CPU VM and HWX ANE"
cmp -s "$TMP/vm_adj.txt" "$TMP/ane_adj.txt" || fail "adjoint 353-CpG step differs between CPU VM and HWX ANE"
echo "PASS rev_clock: HWX ANE forward(28 ticks)+adjoint(1 tick) 354 lanes each match CPU VM bit-exact (max|Δ| 0, coreml_used 0)"

# 9. Negative: out-of-range beta in the reversible .cy kernel must fail closed.
awk 'BEGIN{done=0} { if (!done && $0 ~ /let s0 = HorvathState \{ b0: /) { sub(/b0: [0-9]+,/, "b0: 150000,"); done=1 } print }' \
  src/horvath_rev.cy > "$TMP/beta_oob.cy"
grep -Fq "b0: 150000," "$TMP/beta_oob.cy" || fail "beta_oob mutation did not apply"
"$COYOTE" run "$TMP/beta_oob.cy" --cpu > "$TMP/beta_oob.log" 2>&1 || true
assert_line "$TMP/beta_oob.log" "profile_valid 0"
assert_line "$TMP/beta_oob.log" "result invalid"
echo "PASS rev_clock: out-of-range beta fails closed inside the .cy kernel (profile_valid 0, result invalid)"

echo "== prove_rev_clock PASS =="
