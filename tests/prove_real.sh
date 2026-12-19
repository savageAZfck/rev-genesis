#!/usr/bin/env bash
# Fail-closed proof harness for the real-data epigenetic clock pipeline.
# Verifies source data digests, Horvath 2013 coefficients, GSE54848 matrix
# parsing, trajectory checks, determinism, and negative inputs.
source "$(dirname "$0")/lib.sh"
echo "== prove_real =="

HORVATH="data/raw/horvath2013_coefficients.csv"
MATRIX="data/raw/GSE54848-GPL13534_series_matrix.txt.gz"
[ -s "$HORVATH" ] || fail "missing $HORVATH (run: make data)"
[ -s "$MATRIX" ] || fail "missing $MATRIX (run: make data)"

# 1. Source integrity: exact SHA-256 of the public files.
echo "1d028d6ac2ca8fb4bc05f3a1453574f167b24e56414cc66512a854a5ac65f88c  $HORVATH" | shasum -a 256 -c - > /dev/null \
  || fail "Horvath coefficient file digest mismatch"
echo "355120134dbcb545a7c75e13e268efe4579374e0aafbdfb06e9c035a24bc29c3  $MATRIX" | shasum -a 256 -c - > /dev/null \
  || fail "GSE54848 matrix digest mismatch"
echo "PASS real: raw public data SHA-256 verified (Horvath 2013 + GSE54848 450K matrix)"

# 2. Run the clock pipeline and check measured results.
report="$ART/real_clock_report.json"
log="$ART/logs/real_clock.log"
"$RG" real-clock "$HORVATH" "$MATRIX" "$report" > "$log" 2>&1 \
  || { cat "$log" >&2 || true; fail "real-clock failed"; }
assert_has "$log" "real_clock coefficients_parsed 353 matched_in_matrix 353 matrix_rows_matched 353 samples 30"
assert_has "$log" "real_clock group day0 day 0 n 3 mean_dnam_age 53.547 sd 1.438"
assert_has "$log" "real_clock group day7 day 7 n 3 mean_dnam_age 46.892 sd 3.439"
assert_has "$log" "real_clock group day11 day 11 n 3 mean_dnam_age 31.604 sd 3.825"
assert_has "$log" "real_clock group day20 day 20 n 2 mean_dnam_age -0.101 sd 0.347"
assert_has "$log" "real_clock group day28 day 28 n 3 mean_dnam_age -0.428 sd 0.121"
assert_has "$log" "real_clock monotone_decline_day7_to_day28 1"
assert_has "$log" "real_clock drop_day0_to_day28_years 53.975"
assert_has "$log" "real_clock day3_minus_day0_years 4.608"
grep -qE '^real_clock logistic_fit floor -1\.750 top 56\.800 k 0\.3600 t0 11\.88 rmse_years 1\.925$' "$log" \
  || fail "logistic fit differs from expected measured-data fit"

need_file "$report"
assert_has "$report" '"engine": "rev-genesis-real-clock"'
assert_has "$report" '"coefficients_parsed": 353'
assert_has "$report" '"coefficients_matched_in_matrix": 353'
assert_has "$report" '"monotone_decline_day7_to_day28": true'
assert_has "$report" '"wet_lab_or_clinical_validation": false'
assert_has "$report" '"surrogate_constants": false'
assert_has "$report" 'Horvath S. Genome Biology 2013;14:R115'
assert_has "$report" 'Ohnuki M, Tanabe K, Sutou K, et al. Sci Rep 2014;4:5706 (GSE54848)'
# All 353 coefficients must appear in the data input; no hand-set clock weights.
grep -Fq "1d028d6ac2ca8fb4bc05f3a1453574f167b24e56414cc66512a854a5ac65f88c" "$report" || fail "report missing Horvath source digest"
grep -Fq "355120134dbcb545a7c75e13e268efe4579374e0aafbdfb06e9c035a24bc29c3" "$report" || fail "report missing GSE54848 source digest"
echo "PASS real: 353/353 Horvath CpGs scored on 30 GSE54848 samples; DNAm age 53.547 -> -0.428 years (day 0 -> day 28)"

# 3. Determinism: a second run must produce byte-identical JSON.
report2="$ART/real_clock.second.json"
"$RG" real-clock "$HORVATH" "$MATRIX" "$report2" > /dev/null 2>&1 || fail "second real-clock run failed"
cmp -s "$report" "$report2" || fail "real-clock report is not deterministic across runs"
rm -f "$report2"
echo "PASS real: deterministic report across two runs"

# 4. Standalone scorer on the real Day0_1 profile (GSM1345997).
age_log="$ART/logs/real_age_day0_1.log"
"$RG" real-age "$HORVATH" examples/real_beta_day0_1.tsv > "$age_log" 2>&1 \
  || { cat "$age_log" >&2 || true; fail "real-age failed"; }
assert_has "$age_log" "horvath_cpgs_used 353"
assert_has "$age_log" "horvath_cpgs_missing 0"
assert_has "$age_log" "linear_score 1.590768"
assert_has "$age_log" "dnam_age_years 53.406"
assert_has "$age_log" "complete_profile 1"
# Must match the sample score computed inside the matrix pipeline.
grep -Fq '"accession": "GSM1345997", "title": "Day0_1", "group": "day0", "day": 0, "missing_cpgs": 0, "linear_score": 1.590768, "dnam_age_years": 53.4061' "$report" \
  || fail "standalone real-age score disagrees with matrix pipeline"
echo "PASS real: standalone real-age reproduces GSM1345997 DNAm age 53.406 years"

# 5. Negative tests.
TMP="$(mktemp -d "${TMPDIR:-/tmp}/revgenesis_real.XXXXXX")"
trap 'rm -rf "$TMP"' EXIT
printf 'cg00075967\t1.5\n' > "$TMP/out_of_range.tsv"
if "$RG" real-age "$HORVATH" "$TMP/out_of_range.tsv" > "$TMP/bad.log" 2>&1; then
  fail "real-age accepted beta outside 0..1"
fi
assert_has "$TMP/bad.log" "expected 0..1"
echo "PASS negative real: beta outside 0..1 rejected"

printf 'cg00075967\t0.5\ncg00374717\t0.5\ncg00864867\t0.5\n' > "$TMP/partial.tsv"
"$RG" real-age "$HORVATH" "$TMP/partial.tsv" > "$TMP/partial.log" 2>&1 || fail "partial profile should score with warning"
assert_has "$TMP/partial.log" "horvath_cpgs_used 3"
assert_has "$TMP/partial.log" "horvath_cpgs_missing 350"
assert_has "$TMP/partial.log" "complete_profile 0"
echo "PASS negative real: incomplete profile is flagged, never silently imputed"

echo "== prove_real PASS =="
