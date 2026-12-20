#!/usr/bin/env bash
# Fail-closed proof harness for independent external cohort validation.
# Verifies source digests, scores two independent whole-blood 450K cohorts
# with the published Horvath 2013 model, checks error metrics, checks
# determinism, and checks that an incomplete matrix is rejected.
source "$(dirname "$0")/lib.sh"
echo "== prove_external =="

HORVATH="data/raw/horvath2013_coefficients.csv"
GSE40279="data/raw/GSE40279_series_matrix.txt.gz"
GSE41169="data/raw/GSE41169_series_matrix.txt.gz"
[ -s "$HORVATH" ] || fail "missing $HORVATH (run: make data)"
[ -s "$GSE40279" ] || fail "missing $GSE40279 (run: make data)"
[ -s "$GSE41169" ] || fail "missing $GSE41169 (run: make data)"

# 1. Source integrity.
echo "1d028d6ac2ca8fb4bc05f3a1453574f167b24e56414cc66512a854a5ac65f88c  $HORVATH" | shasum -a 256 -c - > /dev/null \
  || fail "Horvath coefficient digest mismatch"
echo "1f6ef8b5ce08f9a5f1c09b047b36d1f3342757b6e8e19dce0398581bb76807eb  $GSE40279" | shasum -a 256 -c - > /dev/null \
  || fail "GSE40279 digest mismatch"
echo "2f215e8b72d3c97c7793114f72cd2251f1ef2b225924c88a7bc1c414043663a0  $GSE41169" | shasum -a 256 -c - > /dev/null \
  || fail "GSE41169 digest mismatch"
echo "PASS external: source SHA-256 verified (Horvath 2013 + GSE40279 + GSE41169)"

# 2. External cohort 1: GSE40279, 656 whole-blood samples, all 353 CpGs.
log1="$ART/logs/external_GSE40279.log"
report1="$ART/external_GSE40279.json"
"$RG" validate-cohort "$HORVATH" "$GSE40279" "$report1" > "$log1" 2>&1 \
  || { cat "$log1" >&2 || true; fail "GSE40279 validation failed"; }
assert_has "$log1" "cohort_validation cohort GSE40279"
assert_has "$log1" 'cohort_validation age_field "age (y)" samples_total 656 samples_with_age 656 samples_complete_353 656 samples_included 656 excluded_incomplete 0 excluded_no_age 0'
assert_has "$log1" "cohort_validation cpgs_matched 353 cpgs_used 353 included_complete 1 all_labeled_complete 1"
assert_has "$log1" "cohort_validation pearson_r 0.918344 r_squared 0.843355 spearman_rho 0.914856"
assert_has "$log1" "cohort_validation mae_years 4.7737 rmse_years 6.3259 median_abs_error_years 3.8666 mean_bias_years -2.3427"
assert_has "$log1" "cohort_validation calibration_slope 0.79658 calibration_intercept 10.6833"
assert_has "$log1" "cohort_validation checks positive_correlation_r_ge_0_80 1 mae_le_6_years 1 included_complete 1 all_labeled_complete 1"
need_file "$report1"
assert_has "$report1" '"cohort": "GSE40279"'
assert_has "$report1" '"samples_total": 656'
assert_has "$report1" '"samples_included": 656'
assert_has "$report1" '"pearson_r": 0.918344'
assert_has "$report1" '"mae_years": 4.7737'
assert_has "$report1" '"positive_correlation_r_ge_0_80": true'
assert_has "$report1" '"imputed_betas": false'
assert_has "$report1" '"wet_lab_or_clinical_validation": false'
grep -Fq "1f6ef8b5ce08f9a5f1c09b047b36d1f3342757b6e8e19dce0398581bb76807eb" "$report1" \
  || fail "GSE40279 report missing matrix digest"
echo "PASS external: GSE40279 n=656 r=0.918344 MAE=4.774y RMSE=6.326y bias=-2.343y"

# 3. Determinism: second GSE40279 run must be byte-identical.
report1b="$ART/external_GSE40279.second.json"
"$RG" validate-cohort "$HORVATH" "$GSE40279" "$report1b" > /dev/null 2>&1 \
  || fail "second GSE40279 run failed"
cmp -s "$report1" "$report1b" || fail "GSE40279 report is not deterministic"
rm -f "$report1b"
echo "PASS external: deterministic GSE40279 report across two runs"

# 4. External cohort 2: GSE41169, 95 blood samples, 76 complete profiles.
# The other 19 are incomplete and must be excluded, never imputed.
log2="$ART/logs/external_GSE41169.log"
report2="$ART/external_GSE41169.json"
"$RG" validate-cohort "$HORVATH" "$GSE41169" "$report2" > "$log2" 2>&1 \
  || { cat "$log2" >&2 || true; fail "GSE41169 validation failed"; }
assert_has "$log2" "cohort_validation cohort GSE41169"
assert_has "$log2" 'cohort_validation age_field "age" samples_total 95 samples_with_age 95 samples_complete_353 76 samples_included 76 excluded_incomplete 19 excluded_no_age 0'
assert_has "$log2" "cohort_validation cpgs_matched 353 cpgs_used 353 included_complete 1 all_labeled_complete 0"
assert_has "$log2" "cohort_validation pearson_r 0.941753 r_squared 0.886899 spearman_rho 0.919262"
assert_has "$log2" "cohort_validation mae_years 2.9026 rmse_years 3.9125 median_abs_error_years 2.0785 mean_bias_years 0.4974"
assert_has "$log2" "cohort_validation calibration_slope 1.03566 calibration_intercept -0.6244"
assert_has "$log2" "cohort_validation checks positive_correlation_r_ge_0_80 1 mae_le_6_years 1 included_complete 1 all_labeled_complete 0"
need_file "$report2"
assert_has "$report2" '"cohort": "GSE41169"'
assert_has "$report2" '"samples_total": 95'
assert_has "$report2" '"samples_included": 76'
assert_has "$report2" '"excluded_incomplete": 19'
assert_has "$report2" '"pearson_r": 0.941753'
assert_has "$report2" '"mae_years": 2.9026'
assert_has "$report2" '"included_complete": true'
assert_has "$report2" '"all_labeled_complete": false'
assert_has "$report2" '"imputed_betas": false'
grep -Fq "2f215e8b72d3c97c7793114f72cd2251f1ef2b225924c88a7bc1c414043663a0" "$report2" \
  || fail "GSE41169 report missing matrix digest"
echo "PASS external: GSE41169 n=76 complete (19 excluded) r=0.941753 MAE=2.903y RMSE=3.913y"

# 5. Negative: a matrix missing Horvath CpGs must fail closed.
TMP="$(mktemp -d "${TMPDIR:-/tmp}/revgenesis_ext.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
cat > "$TMP/incomplete_matrix.txt" <<'EOF'
!Sample_title	"age 50 s1"	"age 55 s2"
!Sample_geo_accession	"GSM1"	"GSM2"
!Sample_characteristics_ch1	"age: 50"	"age: 55"
!series_matrix_table_begin
"ID_REF"	"GSM1"	"GSM2"
"cg00075967"	0.5	0.6
"cg00374717"	0.4	0.7
!series_matrix_table_end
EOF
gzip -c "$TMP/incomplete_matrix.txt" > "$TMP/incomplete_matrix.txt.gz"
if "$RG" validate-cohort "$HORVATH" "$TMP/incomplete_matrix.txt.gz" "$TMP/bad.json" > "$TMP/bad.log" 2>&1; then
  fail "incomplete probe matrix was accepted"
fi
assert_has "$TMP/bad.log" "expected 353 matched Horvath CpGs in matrix, found 2"
[ ! -s "$TMP/bad.json" ] || fail "failed validation still wrote a report"
echo "PASS negative external: matrix missing Horvath probes rejected, no report written"

echo "== prove_external PASS =="
