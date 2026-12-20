# Real public data used by rev-genesis

These are unmodified public scientific files downloaded from the original
publishers. `make data` downloads them into `data/raw/` and checks their
SHA-256 digests. `make prove_real` and `make prove_external` recompute every
result from these files. Nothing is imputed, edited, or tuned.

## 1. Horvath 2013 DNA methylation age clock

- File: `data/raw/horvath2013_coefficients.csv`
- SHA-256: `1d028d6ac2ca8fb4bc05f3a1453574f167b24e56414cc66512a854a5ac65f88c`
- Source: Additional file 3 of Horvath S. "DNA methylation age of human
  tissues and cell types." *Genome Biology* 2013;14:R115.
- URL: https://static-content.springer.com/esm/art%3A10.1186%2Fgb-2013-14-10-r115/MediaObjects/13059_2013_3156_MOESM3_ESM.csv
- Contents: 353 CpG markers, training coefficients, and an intercept
  (0.695507258). Coefficients are used exactly as published; none are edited
  or tuned.
- License: Creative Commons Attribution 2.0 (per the article).

## 2. Ohnuki 2014 human fibroblast OSKM reprogramming time course

- File: `data/raw/GSE54848-GPL13534_series_matrix.txt.gz`
- SHA-256: `355120134dbcb545a7c75e13e268efe4579374e0aafbdfb06e9c035a24bc29c3`
- Source: NCBI GEO series GSE54848, platform GPL13534 (Illumina
  HumanMethylation450 BeadChip). Human dermal fibroblasts transduced with
  OSKM (Oct4, Sox2, Klf4, c-Myc), sampled at days 0, 3, 7, 11, 15, 20 and 28
  and in fully reprogrammed iPSC lines.
- URL: https://ftp.ncbi.nlm.nih.gov/geo/series/GSE54nnn/GSE54848/matrix/GSE54848-GPL13534_series_matrix.txt.gz
- Sample map (30 columns): Day0_1..3 (3), Day3_1..2 (2), Day7_1..3 (3),
  Day11_1..3 (3), Day15_1..2 (2), Day20_1..2 (2), Day28_1..3 (3),
  p1_1..3 / p2_1..3 / p3_1..3 (9 iPSC), H9_1..2 and 201B7 (3 hESC).
- Related paper: Ohnuki M, Tanabe K, Sutou K, et al. "Dynamic regulation of
  human endogenous retroviruses by KAP1 and ZFP809 in human pluripotent stem
  cells." *Scientific Reports* 2014;4:5706. The 49-day eAge analysis of this
  same time course is in Olova N, et al. *Aging Cell* 2019;18:e12877.

## 3. Hannum 2013 whole-blood aging cohort (independent validation)

- File: `data/raw/GSE40279_series_matrix.txt.gz`
- SHA-256: `1f6ef8b5ce08f9a5f1c09b047b36d1f3342757b6e8e19dce0398581bb76807eb`
- Source: NCBI GEO series GSE40279, platform GPL13534 (Illumina 450K).
  656 whole-blood samples with chronological age in `age (y)`.
- URL: https://ftp.ncbi.nlm.nih.gov/geo/series/GSE40nnn/GSE40279/matrix/GSE40279_series_matrix.txt.gz
- Related paper: Hannum G, Guinney J, Zhao L, et al. "Genome-wide Methylation
  Profiles Reveal Quantitative Views of Human Aging Rates." *Molecular Cell*
  2013;49:359-367.
- Our measured result: 656/656 complete profiles, Pearson r = 0.918344,
  Spearman rho = 0.914856, MAE = 4.7737 years, RMSE = 6.3259 years, median
  absolute error = 3.8666 years, mean bias = -2.3427 years, calibration slope
  0.79658 with intercept 10.6833 years.
- Note: this cohort is not independent of the Horvath model's original
  training data. Horvath 2013 used public datasets in its training set, and
  GSE40279 is a public 450K blood cohort from that period. It is an external
  public cohort from a different study, but it is not a prospectively held-out
  test set.

## 4. Horvath 2012 Dutch whole-blood cohort (independent validation)

- File: `data/raw/GSE41169_series_matrix.txt.gz`
- SHA-256: `2f215e8b72d3c97c7793114f72cd2251f1ef2b225924c88a7bc1c414043663a0`
- Source: NCBI GEO series GSE41169, platform GPL13534 (Illumina 450K).
  95 whole-blood samples with chronological age in `age`.
- URL: https://ftp.ncbi.nlm.nih.gov/geo/series/GSE41nnn/GSE41169/matrix/GSE41169_series_matrix.txt.gz
- Related paper: Horvath S, Zhang Y, Langfelder P, Kahn RS, Boks MPM,
  van Eijk K, van den Berg LH, Ophoff RA. "Aging effects on DNA methylation
  modules in human brain and blood tissue." *Genome Biology* 2012;13:R97.
- Measured result: 95 samples have age metadata. 76 have all 353 Horvath CpGs
  and enter the statistics. 19 lack one or more Horvath CpGs and are excluded,
  not imputed. On the 76 complete samples: Pearson r = 0.941753, Spearman
  rho = 0.919262, MAE = 2.9026 years, RMSE = 3.9125 years, median absolute
  error = 2.0785 years, mean bias = +0.4974 years, calibration slope 1.03566
  with intercept -0.6244 years.
- Note: this is also a public cohort from the Horvath group's earlier work,
  not a prospectively held-out clinical test set.

## Screened but not used: GSE50660

GSE50660 (Tsaprouni et al., *Epigenetics* 2014, 464 peripheral-blood samples)
was checked as a third candidate. Its matrix contains 351 of the 353 Horvath
CpGs: `cg05755779` and `cg25683012` are absent. The validator fails closed
when a matrix lacks any Horvath CpG, so GSE50660 is not included in the
validation set. Skipping missing probes would silently change the score.

## Method (implemented in `src/real_clock.rs` and `src/cohort.rs`)

For each sample: `linear_score = 0.695507258 + sum(beta_cpg * coefficient_cpg)`
over all 353 CpGs. DNAm age uses Horvath's published anti-transform with
adult age 20:

- if `linear_score < 0`: `21 * exp(linear_score) - 1`
- else: `21 * linear_score + 20`

Cohort validation uses only samples with all 353 CpGs. It reports Pearson r,
Spearman rho, R^2, MAE, RMSE, median absolute error, mean bias, and linear
calibration slope/intercept. It writes source SHA-256 digests and never
imputes beta values.

## What these data do and do not show

- GSE54848: the Horvath DNAm age starts at 53.55 years (Day 0 fibroblasts)
  and falls to about zero by Day 20. This reproduces the published finding
  that epigenetic age declines before full pluripotency is reached.
- GSE40279 and GSE41169: the published Horvath clock tracks chronological age
  at the group level in two more public whole-blood cohorts. The errors are
  several years per person, and GSE40279 shows compression toward the mean
  (slope 0.80, mean bias -2.34 years). Group correlation is not individual
  diagnosis.
- Not shown by these data: partial reprogramming in a living body, 14-tissue
  rejuvenation, a 48-tick treatment, safety in humans, or any clinical
  outcome. GSE54848 cells were driven all the way to iPSC status, which is not
  a therapy.
- Wet-lab and clinical validation: none. This is a research-grade biomarker
  analysis, not a medical device or protocol.
