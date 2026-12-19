# Real public data used by rev-genesis

These are unmodified public scientific files downloaded from the original
publishers. `make data` downloads them into `data/raw/` and checks their
SHA-256 digests. `make prove_real` recomputes every result from these files.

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

## Method (implemented in `src/real_clock.rs`)

For each sample: `linear_score = 0.695507258 + sum(beta_cpg * coefficient_cpg)`
over all matched CpGs. DNAm age uses Horvath's published anti-transform with
adult age 20:

- if `linear_score < 0`: `21 * exp(linear_score) - 1`
- else: `21 * linear_score + 20`

The report flags any missing CpG; it does not impute values.

## What these data do and do not show

- Measured in this dataset: the Horvath DNAm age starts at 53.55 years
  (Day 0 fibroblasts) and falls to about zero by Day 20, with a negligible
  Day 3 rise (+4.61 years) before the decline. This reproduces the published
  finding that epigenetic age declines before full pluripotency is reached.
- Not shown by these data: partial reprogramming in a living body, 14-tissue
  rejuvenation, a 48-tick treatment, safety in humans, or any clinical
  outcome. The cells in GSE54848 are cultured cells that were driven all the
  way to iPSC status, which is not a therapy.
- Wet-lab and clinical validation: none. This is a research-grade biomarker
  analysis, not a medical device or protocol.
