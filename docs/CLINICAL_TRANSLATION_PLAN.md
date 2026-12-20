# Clinical translation plan and gates

This plan lists the evidence and controls needed before `rev-genesis` can be
used in a clinical or routine laboratory setting. It is a plan, not a claim
that those gates are already passed. Computational validation is finished for
the research stage; the gates below need samples, assays, people, and
regulatory review.

## Current evidence (research stage)

- Horvath 2013 353-CpG scoring: exact coefficient match, fixed-point parity,
  and reversible kernel proofs pass.
- GSE54848: measured OSKM time course, day 28 DNAm age 53.98 years below day 0.
- GSE40279: 656/656 complete whole-blood samples, r = 0.918, MAE 4.77 years.
- GSE41169: 76/95 complete whole-blood samples, r = 0.942, MAE 2.90 years.
- Not yet available: replicate precision, plate/assay robustness, clinical
  outcomes, animal safety, human safety, or regulatory clearance.

## Gate 1: Assay and pre-analytical validation (wet lab)

Run on the intended sample type and array (450K or EPIC with a validated
probe-mapping rule). Use at least 3 operators, 3 days, and 2 instrument runs.

- Accuracy: compare against an orthogonal method or a certified reference
  material where available.
- Precision: 3 replicates per level, 5 levels, report repeatability and
  intermediate precision as SD and CV of DNAm age in years.
- Technical noise gate: replicate SD of DNAm age <= 1.0 year, and maximum
  replicate range <= 3.0 years. This is tighter than the 1.8-year median and
  4.8-year maximum reported for Horvath1 technical replicates in the
  literature and must be verified on the chosen assay.
- Reportable range and linearity: 5 age levels spanning 18-90 years, with
  passing correlation and no calibration change that is larger than the
  pre-set error budget.
- Probe completeness: any sample with fewer than 353/353 CpGs is rejected.
  Do not impute. If an array lacks a probe, validate the affected probe set
  separately before reporting any result.
- Sample stability: whole blood or other tissue at 4, 25, and -80 degrees C
  over the intended hold times; document failure limits.
- Batch and plate controls: include paired repeats across plates and batches;
  report the mean shift and 95% limits of agreement.

Deliverable: a CLIA-style validation report with acceptance criteria set
before sample measurement, signed by the laboratory director.

## Gate 2: Clinical performance and utility (human studies)

Do not use DNAm age as a diagnostic or treatment target until these studies
exist for the exact claim.

- Observational study: prospective cohort with pre-registered age and outcome
  hypotheses, blinded scoring, and calibration by age decade and sex.
- Individual-level accuracy: pre-set thresholds on MAE, RMSE, and 95% limits
  of agreement. Current group correlations do not prove individual accuracy.
- Clinical utility: show that the test changes a medical decision and improves
  a patient outcome. A marker that only correlates with age is not enough.
- If used as a trial endpoint: apply for FDA Biomarker Qualification or agree
  on the endpoint with FDA before the trial. Epigenetic clocks are not
  currently qualified surrogate endpoints.

Deliverable: peer-reviewed prospective studies with a pre-registered
analysis plan, plus a report of harms from false positives and false negatives.

## Gate 3: Reprogramming safety and efficacy (cell, animal, human)

The current repository uses an in-vitro OSKM time course. Before any therapy
claim:

- In-vitro safety: teratoma and pluripotency assays after partial OSKM,
  karyotype stability, off-target methylation, and dose-response.
- Animal studies: at least two species or two independent models, with
  survival, tumor incidence, organ histology, immune response, and reversibility
  of the reprogramming pulse. Use a pre-registered primary endpoint and a
  control arm.
- Human trials: first-in-human safety and tolerability, then dose-ranging,
  then efficacy in a defined disease population. The Life Biosciences ER-100
  Phase 1 trial (NCT07290244) is an example of this stage for a different
  indication and is not approval.
- Regulatory path: FDA IND for a drug or biologic, or FDA marketing
  authorization for a test. An IND permits testing in people; it is not
  approval.

Deliverable: an investigator's brochure, GLP toxicology package, GMP product
control, IRB-approved protocol, and trial results.

## Gate 4: Software and laboratory quality system

- Lock the release binary and source digest. Re-run `make prove` on the exact
  release commit.
- Add a report format control: model version, coefficient SHA-256, matrix
  SHA-256, probe count, age field, and exclusion count.
- Access control, audit logs, backup, and privacy review for any sample data.
- For a laboratory test under CLIA, establish accuracy, precision, analytical
  sensitivity, analytical specificity, reportable range, and reference
  intervals as required by 42 CFR 493.1253.
- For FDA marketing clearance or approval, run the appropriate pre-submission
  (Q-Sub) and provide analytical and clinical validation data.

Deliverable: a controlled quality management system and a regulatory
submission packet.

## Status

| Gate | Status |
| --- | --- |
| Research scoring and proofs | Passed |
| External computational cohort validation | Passed (GSE40279, GSE41169) |
| Assay and pre-analytical validation | Not started |
| Prospective clinical utility | Not started |
| Animal and human safety | Not started |
| CLIA laboratory verification | Not started |
| FDA authorization | Not started |
