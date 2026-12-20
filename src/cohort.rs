//! Independent public cohort validation for the Horvath 2013 clock.
//!
//! Reads an unmodified NCBI GEO series matrix on GPL13534 and scores every
//! sample with the published 353-CpG model. Chronological age comes only
//! from the matrix metadata (`!Sample_characteristics_ch1`, with a title
//! fallback). Profiles that miss any of the 353 CpGs are excluded and
//! counted; no beta value is imputed.
//!
//! Reports Pearson r, Spearman rho, R^2, MAE, RMSE, median absolute error,
//! mean bias, and the linear calibration slope/intercept.

use crate::real_clock::{anti_trafo, parse_horvath_csv, parse_quoted_tsv, strip_quotes};
use crate::verifier::sha256_hex;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Clone)]
pub struct LabeledScore {
    pub accession: String,
    pub title: String,
    pub chronological_age: f64,
    pub linear_score: f64,
    pub predicted_age: f64,
}

struct ParsedLine {
    label: String,
    ages: Vec<Option<f64>>,
}

fn first_number(text: &str) -> Option<f64> {
    let bytes = text.as_bytes();
    let mut start: Option<usize> = None;
    let mut i = 0;
    while i < bytes.len() {
        let c = bytes[i] as char;
        let starts_num = c.is_ascii_digit()
            || (c == '-'
                && i + 1 < bytes.len()
                && (bytes[i + 1] as char).is_ascii_digit())
            || (c == '.'
                && i + 1 < bytes.len()
                && (bytes[i + 1] as char).is_ascii_digit());
        if starts_num && start.is_none() {
            start = Some(i);
        } else if start.is_some()
            && !(c.is_ascii_digit() || c == '.' || c == '-')
        {
            break;
        }
        i += 1;
    }
    let s = start?;
    let end = i.max(s + 1).min(bytes.len());
    text[s..end].parse::<f64>().ok()
}

/// Parse one `!Sample_characteristics_ch1` field row. Returns the age field
/// label and one age per sample. The field label must start with "age" and
/// must not describe onset, death, diagnosis, or gestational age.
fn parse_age_characteristic(fields: &[String]) -> Option<ParsedLine> {
    let first = fields.iter().find(|f| !f.trim().is_empty())?;
    let (left, _) = first.split_once(':')?;
    let label = left.trim().to_string();
    let low = label.to_ascii_lowercase();
    if !low.starts_with("age") {
        return None;
    }
    for bad in ["onset", "death", "diagnos", "gestation", "delivery", "menarche"] {
        if low.contains(bad) {
            return None;
        }
    }
    let mut ages = Vec::with_capacity(fields.len());
    let mut any_value = false;
    for f in fields {
        let value = match f.split_once(':') {
            Some((_, right)) => right.trim(),
            None => f.trim(),
        };
        let lowv = value.to_ascii_lowercase();
        if value.is_empty() || lowv == "na" || lowv == "n/a" || lowv == "unknown" {
            ages.push(None);
            continue;
        }
        let n = first_number(value)?;
        if !(0.0..=120.0).contains(&n) {
            return None;
        }
        ages.push(Some(n));
        any_value = true;
    }
    if !any_value {
        return None;
    }
    Some(ParsedLine { label, ages })
}

/// Fallback age parser for titles such as "age 67y 1001" or "age: 52".
fn parse_age_from_title(title: &str) -> Option<f64> {
    let tokens: Vec<&str> = title.split_whitespace().collect();
    let mut i = 0;
    while i < tokens.len() {
        let low = tokens[i].to_ascii_lowercase();
        let trimmed = low.trim_matches(|c: char| c == ',' || c == ';' || c == '(' || c == ')');
        if trimmed == "age" {
            if let Some(next) = tokens.get(i + 1) {
                if let Some(v) = first_number(next) {
                    if (0.0..=120.0).contains(&v) {
                        return Some(v);
                    }
                }
            }
        } else if let Some(rest) = trimmed.strip_prefix("age") {
            if let Some(v) = first_number(rest) {
                if (0.0..=120.0).contains(&v) {
                    return Some(v);
                }
            }
            if let Some(next) = tokens.get(i + 1) {
                if let Some(v) = first_number(next) {
                    if (0.0..=120.0).contains(&v) {
                        return Some(v);
                    }
                }
            }
        }
        i += 1;
    }
    None
}

struct SourceInfo {
    cohort: String,
    citation: String,
    url: String,
}

fn source_info(matrix_path: &str) -> SourceInfo {
    let name = Path::new(matrix_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    if name.contains("GSE40279") {
        SourceInfo {
            cohort: "GSE40279".to_string(),
            citation: "Hannum G, Guinney J, Zhao L, et al. Genome-wide Methylation Profiles Reveal Quantitative Views of Human Aging Rates. Molecular Cell 2013;49:359-367. Whole blood, Illumina 450K (GPL13534).".to_string(),
            url: "https://ftp.ncbi.nlm.nih.gov/geo/series/GSE40nnn/GSE40279/matrix/GSE40279_series_matrix.txt.gz".to_string(),
        }
    } else if name.contains("GSE41169") {
        SourceInfo {
            cohort: "GSE41169".to_string(),
            citation: "Horvath S, Zhang Y, Langfelder P, Kahn RS, Boks MPM, van Eijk K, van den Berg LH, Ophoff RA. Aging effects on DNA methylation modules in human brain and blood tissue. Genome Biology 2012;13:R97. Whole blood, Illumina 450K (GPL13534).".to_string(),
            url: "https://ftp.ncbi.nlm.nih.gov/geo/series/GSE41nnn/GSE41169/matrix/GSE41169_series_matrix.txt.gz".to_string(),
        }
    } else {
        SourceInfo {
            cohort: "custom".to_string(),
            citation: "User-supplied GEO series matrix".to_string(),
            url: String::new(),
        }
    }
}

struct MatrixScore {
    samples_total: usize,
    with_age: usize,
    complete: usize,
    included: Vec<LabeledScore>,
    incomplete_labeled: usize,
    no_age: usize,
    matched_cpgs: usize,
    age_field: String,
}

fn parse_metadata_line(
    line: &str,
    titles: &mut Vec<String>,
    accessions: &mut Vec<String>,
    age_line: &mut Option<ParsedLine>,
    age_candidates: &mut Vec<ParsedLine>,
) {
    if let Some(rest) = line.strip_prefix("!Sample_title\t") {
        *titles = parse_quoted_tsv(rest);
    } else if let Some(rest) = line.strip_prefix("!Sample_geo_accession\t") {
        *accessions = parse_quoted_tsv(rest);
    } else if let Some(rest) = line.strip_prefix("!Sample_characteristics_ch1\t") {
        let fields = parse_quoted_tsv(rest);
        if let Some(parsed) = parse_age_characteristic(&fields) {
            if age_line.is_none() {
                *age_line = Some(parsed);
            } else if let Some(first) = age_line.as_ref() {
                // Fail closed if two different age fields disagree.
                let mut conflict = false;
                if let Some(existing) = age_candidates
                    .iter()
                    .find(|p| p.label.eq_ignore_ascii_case(&first.label))
                {
                    for (a, b) in existing.ages.iter().zip(parsed.ages.iter()) {
                        if let (Some(x), Some(y)) = (a, b) {
                            if (x - y).abs() > 1e-9 {
                                conflict = true;
                            }
                        }
                    }
                }
                if conflict {
                    age_candidates.push(parsed);
                }
            }
        }
    }
}

fn score_matrix_stream<R: BufRead>(
    reader: R,
    model: &crate::real_clock::HorvathModel,
) -> Result<MatrixScore, String> {
    let idx: HashMap<&str, (usize, f64)> = model
        .cpgs
        .iter()
        .enumerate()
        .map(|(i, (id, c))| (id.as_str(), (i, *c)))
        .collect();

    let mut titles: Vec<String> = Vec::new();
    let mut accessions: Vec<String> = Vec::new();
    let mut age_line: Option<ParsedLine> = None;
    let mut age_candidates: Vec<ParsedLine> = Vec::new();
    let mut in_table = false;
    let mut col_samples: Vec<usize> = Vec::new();
    let mut sums: Vec<f64> = Vec::new();
    let mut present: Vec<usize> = Vec::new();
    let mut matched = vec![false; model.cpgs.len()];
    let mut seen_rows: HashMap<usize, ()> = HashMap::new();

    for line_res in reader.lines() {
        let line = line_res.map_err(|e| format!("read matrix line: {e}"))?;
        let line = line.trim_end_matches('\r');
        if !in_table {
            parse_metadata_line(
                line,
                &mut titles,
                &mut accessions,
                &mut age_line,
                &mut age_candidates,
            );
            if line.starts_with("!series_matrix_table_begin") {
                in_table = true;
            }
            continue;
        }
        if line.starts_with("!series_matrix_table_end") {
            break;
        }
        if sums.is_empty() {
            let cols = parse_quoted_tsv(line);
            if cols.len() < 2 || cols[0] != "ID_REF" {
                return Err(format!(
                    "unexpected matrix header first column: {:?}",
                    cols.first()
                ));
            }
            let mut seen_acc: HashMap<&str, ()> = HashMap::new();
            for acc in cols.iter().skip(1) {
                if seen_acc.insert(acc.as_str(), ()).is_some() {
                    return Err(format!("duplicate matrix sample column: {acc}"));
                }
                let si = accessions
                    .iter()
                    .position(|a| a == acc)
                    .ok_or_else(|| format!("matrix column {acc} missing from !Sample_geo_accession"))?;
                col_samples.push(si);
            }
            let n = col_samples.len();
            sums = vec![0.0; n];
            present = vec![0; n];
            continue;
        }
        let mut it = line.split('\t');
        let id = strip_quotes(it.next().unwrap_or(""));
        let ci = match idx.get(id) {
            Some((i, _)) => *i,
            None => continue,
        };
        if seen_rows.insert(ci, ()).is_some() {
            return Err(format!("duplicate Horvath CpG row in matrix: {id}"));
        }
        matched[ci] = true;
        let coef = model.cpgs[ci].1;
        let vals: Vec<&str> = it.collect();
        if vals.len() < col_samples.len() {
            return Err(format!(
                "row {id} has {} values for {} sample columns",
                vals.len(),
                col_samples.len()
            ));
        }
        for (j, _si) in col_samples.iter().enumerate() {
            let vs = strip_quotes(vals[j]);
            if vs.is_empty() || vs.eq_ignore_ascii_case("na") || vs.eq_ignore_ascii_case("null") {
                continue;
            }
            let beta: f64 = vs
                .parse()
                .map_err(|_| format!("row {id}: non-numeric beta {vs:?}"))?;
            if !(0.0..=1.0).contains(&beta) {
                return Err(format!("row {id}: beta {beta} outside 0..1"));
            }
            sums[j] += beta * coef;
            present[j] += 1;
        }
    }

    if sums.is_empty() || titles.is_empty() || accessions.is_empty() {
        return Err("GEO matrix table or sample metadata missing".to_string());
    }
    if titles.len() != accessions.len() {
        return Err(format!(
            "metadata length mismatch: {} titles, {} accessions",
            titles.len(),
            accessions.len()
        ));
    }
    if let Some(conflicts) = {
        let mut c = None;
        if let Some(first) = age_line.as_ref() {
            for other in &age_candidates {
                for (a, b) in first.ages.iter().zip(other.ages.iter()) {
                    if let (Some(x), Some(y)) = (a, b) {
                        if (x - y).abs() > 1e-9 && c.is_none() {
                            c = Some(other.label.clone());
                        }
                    }
                }
            }
        }
        c
    } {
        return Err(format!(
            "conflicting age fields in metadata (age vs {conflicts})"
        ));
    }
    let matched_count = matched.iter().filter(|x| **x).count();
    if matched_count != model.cpgs.len() {
        return Err(format!(
            "expected {} matched Horvath CpGs in matrix, found {matched_count}",
            model.cpgs.len()
        ));
    }

    let metadata_age: Option<Vec<Option<f64>>> = match age_line.as_ref() {
        Some(p) => {
            if p.ages.len() != accessions.len() {
                return Err(format!(
                    "age field {} has {} values for {} samples",
                    p.label,
                    p.ages.len(),
                    accessions.len()
                ));
            }
            Some(p.ages.clone())
        }
        None => None,
    };
    let mut age_field = age_line
        .as_ref()
        .map(|p| p.label.clone())
        .unwrap_or_else(|| "title".to_string());

    let mut included = Vec::new();
    let mut with_age = 0usize;
    let mut complete = 0usize;
    let mut incomplete_labeled = 0usize;
    let mut no_age = 0usize;
    for (j, &si) in col_samples.iter().enumerate() {
        let age = match &metadata_age {
            Some(v) => v[si],
            None => parse_age_from_title(&titles[si]),
        };
        let is_complete = present[j] == model.cpgs.len();
        if is_complete {
            complete += 1;
        }
        match age {
            Some(a) => {
                with_age += 1;
                if is_complete {
                    let score = model.intercept + sums[j];
                    included.push(LabeledScore {
                        accession: accessions[si].clone(),
                        title: titles[si].clone(),
                        chronological_age: a,
                        linear_score: score,
                        predicted_age: anti_trafo(score),
                    });
                } else {
                    incomplete_labeled += 1;
                }
            }
            None => {
                no_age += 1;
            }
        }
    }
    if with_age == 0 {
        return Err("no chronological age field found in metadata".to_string());
    }
    if included.len() < 10 {
        return Err(format!(
            "only {} complete labeled samples; need at least 10",
            included.len()
        ));
    }
    if age_field == "title" {
        age_field = "title fallback".to_string();
    }
    Ok(MatrixScore {
        samples_total: col_samples.len(),
        with_age,
        complete,
        included,
        incomplete_labeled,
        no_age,
        matched_cpgs: matched_count,
        age_field,
    })
}

fn read_gz_scores(
    gz_path: &Path,
    model: &crate::real_clock::HorvathModel,
) -> Result<MatrixScore, String> {
    let file = fs::File::open(gz_path).map_err(|e| format!("open {}: {e}", gz_path.display()))?;
    let mut child = Command::new("gzip")
        .arg("-dc")
        .arg(gz_path)
        .stdin(Stdio::from(file))
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn gzip -dc: {e}"))?;
    let reader = BufReader::with_capacity(1 << 20, child.stdout.take().ok_or("gzip stdout missing")?);
    let res = score_matrix_stream(reader, model);
    let status = child.wait().map_err(|e| format!("wait gzip: {e}"))?;
    let scores = res?;
    if !status.success() {
        return Err(format!("gzip -dc failed with status {status}"));
    }
    Ok(scores)
}

struct Summary {
    pearson_r: f64,
    r_squared: f64,
    spearman_rho: f64,
    mae: f64,
    rmse: f64,
    median_ae: f64,
    bias: f64,
    slope: f64,
    intercept: f64,
    chrono_min: f64,
    chrono_max: f64,
    chrono_mean: f64,
    pred_min: f64,
    pred_max: f64,
    pred_mean: f64,
}

fn pearson(xs: &[f64], ys: &[f64]) -> Option<f64> {
    let n = xs.len();
    if n < 2 || ys.len() != n {
        return None;
    }
    let nf = n as f64;
    let mx = xs.iter().sum::<f64>() / nf;
    let my = ys.iter().sum::<f64>() / nf;
    let mut sxy = 0.0;
    let mut sxx = 0.0;
    let mut syy = 0.0;
    for i in 0..n {
        let dx = xs[i] - mx;
        let dy = ys[i] - my;
        sxy += dx * dy;
        sxx += dx * dx;
        syy += dy * dy;
    }
    if sxx <= 0.0 || syy <= 0.0 {
        return None;
    }
    Some(sxy / (sxx * syy).sqrt())
}

fn ranks(xs: &[f64]) -> Vec<f64> {
    let n = xs.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| xs[a].partial_cmp(&xs[b]).unwrap_or(std::cmp::Ordering::Equal));
    let mut out = vec![0.0; n];
    let mut i = 0;
    while i < n {
        let mut k = i + 1;
        while k < n && (xs[order[k]] - xs[order[i]]).abs() < 1e-12 {
            k += 1;
        }
        let avg = (i as f64 + k as f64 + 1.0) / 2.0; // 1-based average rank
        for j in i..k {
            out[order[j]] = avg;
        }
        i = k;
    }
    out
}

fn spearman(xs: &[f64], ys: &[f64]) -> Option<f64> {
    let rx = ranks(xs);
    let ry = ranks(ys);
    pearson(&rx, &ry)
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = v.len();
    if n == 0 {
        return 0.0;
    }
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

fn summarize(included: &[LabeledScore]) -> Result<Summary, String> {
    let xs: Vec<f64> = included.iter().map(|s| s.chronological_age).collect();
    let ys: Vec<f64> = included.iter().map(|s| s.predicted_age).collect();
    let pearson_r = pearson(&xs, &ys).ok_or("cannot compute Pearson r: zero variance")?;
    let spearman_rho = spearman(&xs, &ys).ok_or("cannot compute Spearman rho: zero variance")?;
    let n = xs.len() as f64;
    let mx = xs.iter().sum::<f64>() / n;
    let my = ys.iter().sum::<f64>() / n;
    let abs_errors: Vec<f64> = xs
        .iter()
        .zip(ys.iter())
        .map(|(a, b)| (b - a).abs())
        .collect();
    let mae = abs_errors.iter().sum::<f64>() / n;
    let rmse = (xs
        .iter()
        .zip(ys.iter())
        .map(|(a, b)| (b - a).powi(2))
        .sum::<f64>()
        / n)
        .sqrt();
    let bias = my - mx;
    let median_ae = median(abs_errors);
    let mut sxx = 0.0;
    let mut sxy = 0.0;
    for (x, y) in xs.iter().zip(ys.iter()) {
        sxx += (x - mx).powi(2);
        sxy += (x - mx) * (y - my);
    }
    if sxx <= 0.0 {
        return Err("zero chronological-age variance".to_string());
    }
    let slope = sxy / sxx;
    let intercept = my - slope * mx;
    Ok(Summary {
        pearson_r,
        r_squared: pearson_r * pearson_r,
        spearman_rho,
        mae,
        rmse,
        median_ae,
        bias,
        slope,
        intercept,
        chrono_min: xs.iter().copied().fold(f64::INFINITY, f64::min),
        chrono_max: xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        chrono_mean: mx,
        pred_min: ys.iter().copied().fold(f64::INFINITY, f64::min),
        pred_max: ys.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        pred_mean: my,
    })
}

pub fn run_validate_cohort(
    coeff_path: &str,
    matrix_path: &str,
    out_path: &str,
) -> Result<Vec<String>, String> {
    let cp = Path::new(coeff_path);
    let mp = Path::new(matrix_path);
    let model = parse_horvath_csv(cp)?;
    let score = read_gz_scores(mp, &model)?;
    let s = summarize(&score.included)?;
    let coeff_sha = sha256_hex(&fs::read(cp).map_err(|e| format!("read {coeff_path}: {e}"))?);
    let matrix_sha =
        sha256_hex(&fs::read(mp).map_err(|e| format!("read {matrix_path}: {e}"))?);
    let src = source_info(matrix_path);
    let positive = s.pearson_r >= 0.80;
    let mae_ok = s.mae <= 6.0;
    let included_complete = true; // only 353/353 profiles enter the statistics
    let all_labeled_complete = score.incomplete_labeled == 0;

    let mut lines = Vec::new();
    lines.push(format!(
        "cohort_validation cohort {} matrix {matrix_path}",
        src.cohort
    ));
    lines.push(format!(
        "cohort_validation source_horvath_sha256 {coeff_sha} source_matrix_sha256 {matrix_sha}"
    ));
    lines.push(format!(
        "cohort_validation age_field \"{}\" samples_total {} samples_with_age {} samples_complete_353 {} samples_included {} excluded_incomplete {} excluded_no_age {}",
        score.age_field,
        score.samples_total,
        score.with_age,
        score.complete,
        score.included.len(),
        score.incomplete_labeled,
        score.no_age
    ));
    lines.push(format!(
        "cohort_validation cpgs_matched {} cpgs_used 353 included_complete {} all_labeled_complete {}",
        score.matched_cpgs,
        if included_complete { 1 } else { 0 },
        if all_labeled_complete { 1 } else { 0 }
    ));
    lines.push(format!(
        "cohort_validation pearson_r {:.6} r_squared {:.6} spearman_rho {:.6}",
        s.pearson_r, s.r_squared, s.spearman_rho
    ));
    lines.push(format!(
        "cohort_validation mae_years {:.4} rmse_years {:.4} median_abs_error_years {:.4} mean_bias_years {:.4}",
        s.mae, s.rmse, s.median_ae, s.bias
    ));
    lines.push(format!(
        "cohort_validation calibration_slope {:.5} calibration_intercept {:.4}",
        s.slope, s.intercept
    ));
    lines.push(format!(
        "cohort_validation chronological_age_mean {:.3} min {:.1} max {:.1} predicted_age_mean {:.3} min {:.3} max {:.3}",
        s.chrono_mean, s.chrono_min, s.chrono_max, s.pred_mean, s.pred_min, s.pred_max
    ));
    lines.push(format!(
        "cohort_validation checks positive_correlation_r_ge_0_80 {} mae_le_6_years {} included_complete {} all_labeled_complete {}",
        if positive { 1 } else { 0 },
        if mae_ok { 1 } else { 0 },
        if included_complete { 1 } else { 0 },
        if all_labeled_complete { 1 } else { 0 }
    ));
    lines.push(format!("cohort_validation report {out_path}"));

    let mut j = String::new();
    j.push_str("{\n");
    j.push_str("  \"engine\": \"rev-genesis-cohort-validation\",\n");
    j.push_str(&format!("  \"cohort\": \"{}\",\n", src.cohort));
    j.push_str("  \"model\": \"Horvath 2013 pan-tissue DNA methylation age (353 CpGs, adult.age=20)\",\n");
    j.push_str("  \"sources\": {\n");
    j.push_str(&format!(
        "    \"horvath2013_coefficients\": {{\"path\": \"{}\", \"sha256\": \"{}\"}},\n",
        coeff_path, coeff_sha
    ));
    j.push_str(&format!(
        "    \"cohort_matrix\": {{\"path\": \"{}\", \"url\": \"{}\", \"sha256\": \"{}\", \"citation\": \"{}\"}}\n",
        matrix_path, src.url, matrix_sha, src.citation
    ));
    j.push_str("  },\n");
    j.push_str(&format!("  \"age_field\": \"{}\",\n", score.age_field));
    j.push_str(&format!(
        "  \"samples_total\": {},\n  \"samples_with_age\": {},\n  \"samples_complete_353\": {},\n  \"samples_included\": {},\n  \"excluded_incomplete\": {},\n  \"excluded_no_age\": {},\n",
        score.samples_total,
        score.with_age,
        score.complete,
        score.included.len(),
        score.incomplete_labeled,
        score.no_age
    ));
    j.push_str(&format!(
        "  \"results\": {{\n    \"pearson_r\": {:.6},\n    \"r_squared\": {:.6},\n    \"spearman_rho\": {:.6},\n    \"mae_years\": {:.4},\n    \"rmse_years\": {:.4},\n    \"median_abs_error_years\": {:.4},\n    \"mean_bias_years\": {:.4},\n    \"calibration_slope\": {:.5},\n    \"calibration_intercept\": {:.4},\n    \"chronological_age_mean\": {:.3},\n    \"chronological_age_min\": {:.1},\n    \"chronological_age_max\": {:.1},\n    \"predicted_age_mean\": {:.3},\n    \"predicted_age_min\": {:.3},\n    \"predicted_age_max\": {:.3}\n  }},\n",
        s.pearson_r,
        s.r_squared,
        s.spearman_rho,
        s.mae,
        s.rmse,
        s.median_ae,
        s.bias,
        s.slope,
        s.intercept,
        s.chrono_mean,
        s.chrono_min,
        s.chrono_max,
        s.pred_mean,
        s.pred_min,
        s.pred_max
    ));
    j.push_str("  \"checks\": {\n");
    j.push_str(&format!(
        "    \"positive_correlation_r_ge_0_80\": {},\n    \"mae_le_6_years\": {},\n    \"included_complete\": {},\n    \"all_labeled_complete\": {},\n    \"imputed_betas\": false,\n    \"wet_lab_or_clinical_validation\": false\n",
        positive, mae_ok, included_complete, all_labeled_complete
    ));
    j.push_str("  },\n");
    j.push_str("  \"samples\": [\n");
    for (i, sm) in score.included.iter().enumerate() {
        j.push_str(&format!(
            "    {{\"accession\": \"{}\", \"title\": \"{}\", \"chronological_age\": {:.1}, \"linear_score\": {:.6}, \"predicted_age_years\": {:.4}}}{}\n",
            sm.accession,
            sm.title.replace('"', "\\\""),
            sm.chronological_age,
            sm.linear_score,
            sm.predicted_age,
            if i + 1 == score.included.len() { "" } else { "," }
        ));
    }
    j.push_str("  ]\n}\n");

    if let Some(parent) = Path::new(out_path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
    }
    fs::write(out_path, j.as_bytes()).map_err(|e| format!("write {out_path}: {e}"))?;
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn age_fields_parse_and_reject_non_age() {
        let fields = vec![
            "age (y): 67".to_string(),
            "age (y): 89".to_string(),
            "age (y): NA".to_string(),
        ];
        let p = parse_age_characteristic(&fields).expect("age field");
        assert_eq!(p.label, "age (y)");
        assert_eq!(p.ages, vec![Some(67.0), Some(89.0), None]);
        let smoking = vec![
            "smoking (0, 1 and 2): 1".to_string(),
            "smoking (0, 1 and 2): 0".to_string(),
        ];
        assert!(parse_age_characteristic(&smoking).is_none());
        let onset = vec!["age of onset: 55".to_string(), "age of onset: 60".to_string()];
        assert!(parse_age_characteristic(&onset).is_none());
    }

    #[test]
    fn title_age_parses() {
        assert_eq!(parse_age_from_title("age 67y 1001"), Some(67.0));
        assert_eq!(parse_age_from_title("age: 52 sample_4"), Some(52.0));
        assert_eq!(parse_age_from_title("Day7_1"), None);
    }

    #[test]
    fn ranks_handle_ties() {
        let r = ranks(&[10.0, 20.0, 20.0, 30.0]);
        assert_eq!(r, vec![1.0, 2.5, 2.5, 4.0]);
    }

    #[test]
    fn correlations_are_known() {
        let x = vec![1.0, 2.0, 3.0, 4.0];
        let y = vec![2.0, 4.0, 6.0, 8.0];
        assert!((pearson(&x, &y).unwrap() - 1.0).abs() < 1e-12);
        assert!((spearman(&x, &y).unwrap() - 1.0).abs() < 1e-12);
        let y2 = vec![8.0, 6.0, 4.0, 2.0];
        assert!((pearson(&x, &y2).unwrap() + 1.0).abs() < 1e-12);
    }
}
