//! Real-data epigenetic clock pipeline (pure Rust, std only).
//!
//! Inputs:
//!   1. Horvath 2013 pan-tissue DNA methylation age coefficients
//!      (Additional file 3 of Genome Biology 14:R115).
//!   2. GSE54848 Illumina 450K beta matrix: human dermal fibroblasts
//!      reprogrammed with OSKM, sampled at days 0..28 and fully
//!      reprogrammed iPSC lines (Ohnuki et al. 2014, Sci Rep).
//!
//! It computes the published Horvath DNAm age for every sample, groups
//! the samples by measured time point, and writes a reproducible JSON
//! report with source SHA-256 digests. No constants in this module are
//! chosen by hand: weights come from Horvath 2013, beta values come from
//! GSE54848, and the anti-transform is Horvath's published formula.

use crate::verifier::sha256_hex;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

pub struct HorvathModel {
    pub intercept: f64,
    pub cpgs: Vec<(String, f64)>,
}

pub(crate) fn strip_quotes(s: &str) -> &str {
    let t = s.trim();
    t.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(t)
}

pub fn parse_horvath_csv(path: &Path) -> Result<HorvathModel, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut header_seen = false;
    let mut intercept: Option<f64> = None;
    let mut cpgs = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        if !header_seen {
            if line.starts_with("CpGmarker,") {
                header_seen = true;
            }
            continue;
        }
        let mut it = line.split(',');
        let marker = strip_quotes(it.next().unwrap_or(""));
        let coef_s = it.next().unwrap_or("");
        if marker == "(Intercept)" {
            let v: f64 = coef_s
                .parse()
                .map_err(|_| format!("bad intercept value: {coef_s}"))?;
            intercept = Some(v);
        } else if marker.starts_with("cg") {
            if let Ok(v) = coef_s.parse::<f64>() {
                cpgs.push((marker.to_string(), v));
            }
        }
    }
    let intercept = intercept.ok_or_else(|| "Horvath intercept row not found".to_string())?;
    if cpgs.len() < 300 {
        return Err(format!(
            "expected 353 Horvath CpG coefficients, parsed {}",
            cpgs.len()
        ));
    }
    Ok(HorvathModel { intercept, cpgs })
}

pub(crate) fn parse_quoted_tsv(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    for ch in line.trim_end_matches('\r').chars() {
        match ch {
            '"' => in_q = !in_q,
            '\t' if !in_q => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    out.push(cur.trim().to_string());
    out
}

pub struct Sample {
    pub accession: String,
    pub title: String,
    pub group: String,
    pub day: Option<i32>,
    pub missing_cpgs: usize,
    pub linear_score: f64,
    pub dnam_age: f64,
}

pub fn group_of(title: &str) -> (String, Option<i32>) {
    let t = title.trim();
    if let Some(rest) = t.strip_prefix("Day") {
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(d) = digits.parse::<i32>() {
            return (format!("day{d}"), Some(d));
        }
    }
    if t.starts_with('p') && t.chars().nth(1).map(|c| c.is_ascii_digit()).unwrap_or(false) {
        // p1_1, p2_2, p3_3: fully reprogrammed iPSC lines one week after sorting.
        return ("iPSC".to_string(), None);
    }
    if t.starts_with("H9") || t.starts_with("201B7") || t.to_lowercase().contains("embryonic") {
        return ("hESC".to_string(), None);
    }
    ("other".to_string(), None)
}

/// Horvath's published anti-transform (adult.age = 20).
pub fn anti_trafo(x: f64) -> f64 {
    if x < 0.0 {
        21.0 * x.exp() - 1.0
    } else {
        21.0 * x + 20.0
    }
}

fn read_gz_matrix(
    gz_path: &Path,
    model: &HorvathModel,
) -> Result<(Vec<String>, Vec<String>, Vec<Sample>, usize, usize, usize), String> {
    let file = fs::File::open(gz_path).map_err(|e| format!("open {}: {e}", gz_path.display()))?;
    let mut child = Command::new("gzip")
        .arg("-dc")
        .arg(gz_path)
        .stdin(Stdio::from(file))
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn gzip -dc: {e}"))?;
    let reader = BufReader::new(child.stdout.take().ok_or("gzip stdout missing")?);
    let res = read_matrix_stream(reader, model, gz_path);
    let _ = child.wait();
    res
}

fn read_matrix_stream<R: BufRead>(
    reader: R,
    model: &HorvathModel,
    _gz_path: &Path,
) -> Result<(Vec<String>, Vec<String>, Vec<Sample>, usize, usize, usize), String> {
    let mut titles: Vec<String> = Vec::new();
    let mut accessions: Vec<String> = Vec::new();
    let mut in_table = false;
    let mut col_samples: Vec<usize> = Vec::new();
    let mut sums: Vec<f64> = Vec::new();
    let mut present: Vec<usize> = Vec::new();
    let mut coef_found: HashMap<&str, f64> = HashMap::new();
    for (id, c) in &model.cpgs {
        coef_found.insert(id.as_str(), *c);
    }
    let mut matched: Vec<bool> = vec![false; model.cpgs.len()];
    let mut total_rows = 0usize;
    for line_res in reader.lines() {
        let line = line_res.map_err(|e| format!("read matrix line: {e}"))?;
        let line = line.trim_end_matches('\r');
        if !in_table {
            if let Some(rest) = line.strip_prefix("!Sample_title\t") {
                titles = parse_quoted_tsv(rest);
            } else if let Some(rest) = line.strip_prefix("!Sample_geo_accession\t") {
                accessions = parse_quoted_tsv(rest);
            } else if line.starts_with("!series_matrix_table_begin") {
                in_table = true;
            }
            continue;
        }
        if line.starts_with("!series_matrix_table_end") {
            break;
        }
        if sums.is_empty() {
            // Column header: "ID_REF" then GSM accessions.
            let cols = parse_quoted_tsv(line);
            for acc in cols.iter().skip(1) {
                let idx = accessions.iter().position(|a| a == acc).ok_or_else(|| {
                    format!("matrix column {acc} not found in !Sample_geo_accession")
                })?;
                col_samples.push(idx);
            }
            sums = vec![0.0; col_samples.len()];
            present = vec![0; col_samples.len()];
            continue;
        }
        let mut it = line.split('\t');
        let id = strip_quotes(it.next().unwrap_or(""));
        let coef = match coef_found.get(id) {
            Some(c) => *c,
            None => continue,
        };
        total_rows += 1;
        // Find coefficient index for the matched marker to mark it present.
        if let Some(ci) = model.cpgs.iter().position(|(m, _)| m == id) {
            matched[ci] = true;
        }
        let vals: Vec<&str> = it.collect();
        for (j, _si) in col_samples.iter().enumerate() {
            if let Some(vs) = vals.get(j) {
                let vs = strip_quotes(vs);
                if let Ok(beta) = vs.parse::<f64>() {
                    sums[j] += beta * coef;
                    present[j] += 1;
                }
            }
        }
    }
    if sums.is_empty() || titles.is_empty() {
        return Err("GEO matrix table or sample metadata missing".to_string());
    }
    let matched_count = matched.iter().filter(|x| **x).count();
    let mut samples = Vec::new();
    for (j, &si) in col_samples.iter().enumerate() {
        let title = titles.get(si).cloned().unwrap_or_default();
        let accession = accessions.get(si).cloned().unwrap_or_default();
        let (group, day) = group_of(&title);
        let score = model.intercept + sums[j];
        samples.push(Sample {
            accession,
            title,
            group,
            day,
            missing_cpgs: matched_count.saturating_sub(present[j]),
            linear_score: score,
            dnam_age: anti_trafo(score),
        });
    }
    Ok((titles, accessions, samples, matched_count, model.cpgs.len(), total_rows))
}

struct GroupStat {
    group: String,
    day: Option<i32>,
    n: usize,
    mean: f64,
    sd: f64,
}

fn group_stats(samples: &[Sample]) -> Vec<GroupStat> {
    let order = [
        ("day0", Some(0)),
        ("day3", Some(3)),
        ("day7", Some(7)),
        ("day11", Some(11)),
        ("day15", Some(15)),
        ("day20", Some(20)),
        ("day28", Some(28)),
        ("iPSC", None),
        ("hESC", None),
        ("other", None),
    ];
    let mut out = Vec::new();
    for (g, day) in order {
        let vals: Vec<f64> = samples
            .iter()
            .filter(|s| s.group == g)
            .map(|s| s.dnam_age)
            .collect();
        if vals.is_empty() {
            continue;
        }
        let n = vals.len();
        let mean = vals.iter().sum::<f64>() / n as f64;
        let sd = if n > 1 {
            let var = vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n as f64 - 1.0);
            var.sqrt()
        } else {
            0.0
        };
        out.push(GroupStat { group: g.to_string(), day, n, mean, sd });
    }
    out
}

fn slope(points: &[(f64, f64)]) -> Option<f64> {
    if points.len() < 2 {
        return None;
    }
    let n = points.len() as f64;
    let mx = points.iter().map(|p| p.0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1).sum::<f64>() / n;
    let mut num = 0.0;
    let mut den = 0.0;
    for (x, y) in points {
        num += (x - mx) * (y - my);
        den += (x - mx).powi(2);
    }
    if den == 0.0 {
        return None;
    }
    Some(num / den)
}

pub fn logistic(day: f64, floor: f64, top: f64, k: f64, t0: f64) -> f64 {
    floor + (top - floor) / (1.0 + (k * (day - t0)).exp())
}

/// Deterministic grid fit of age(day) = floor + (top-floor)/(1+exp(k*(day-t0))).
/// Returns (floor, top, k, t0, rmse).
pub fn fit_logistic(points: &[(f64, f64)]) -> Option<(f64, f64, f64, f64, f64)> {
    if points.len() < 3 {
        return None;
    }
    let sse = |floor: f64, top: f64, k: f64, t0: f64| -> f64 {
        points
            .iter()
            .map(|(d, y)| {
                let r = logistic(*d, floor, top, k, t0) - y;
                r * r
            })
            .sum()
    };
    let mut best = (f64::MAX, -2.0, 60.0, 0.5, 12.0);
    let mut fi = 0;
    while fi <= 30 {
        let floor = -4.0 + 0.15 * fi as f64;
        let mut ti = 0;
        while ti <= 20 {
            let top = 48.0 + 1.2 * ti as f64;
            let mut ki = 0;
            while ki <= 28 {
                let k = 0.08 + 0.045 * ki as f64;
                let mut t0i = 0;
                while t0i <= 32 {
                    let t0 = 4.0 + 0.5 * t0i as f64;
                    let e = sse(floor, top, k, t0);
                    if e < best.0 {
                        best = (e, floor, top, k, t0);
                    }
                    t0i += 1;
                }
                ki += 1;
            }
            ti += 1;
        }
        fi += 1;
    }
    // Local refinement around the coarse optimum.
    let (_, f0, tp0, k0, t00) = best;
    let mut fine = best;
    for df in -3..=3 {
        for dt in -3..=3 {
            for dk in -4..=4 {
                for dt0 in -4..=4 {
                    let floor = f0 + 0.05 * df as f64;
                    let top = tp0 + 0.4 * dt as f64;
                    let k = (k0 + 0.01 * dk as f64).max(0.01);
                    let t0 = t00 + 0.12 * dt0 as f64;
                    let e = sse(floor, top, k, t0);
                    if e < fine.0 {
                        fine = (e, floor, top, k, t0);
                    }
                }
            }
        }
    }
    let rmse = (fine.0 / points.len() as f64).sqrt();
    Some((fine.1, fine.2, fine.3, fine.4, rmse))
}

/// Score a user-supplied beta profile (CpG id and beta in 0..1 per line)
/// with the published Horvath 2013 model.
pub fn run_real_age(coeff_path: &str, profile_path: &str) -> Result<Vec<String>, String> {
    let model = parse_horvath_csv(Path::new(coeff_path))?;
    let text = fs::read_to_string(profile_path)
        .map_err(|e| format!("read profile {profile_path}: {e}"))?;
    let mut coef_of: HashMap<&str, (usize, f64)> = HashMap::new();
    for (i, (id, c)) in model.cpgs.iter().enumerate() {
        coef_of.insert(id.as_str(), (i, *c));
    }
    let mut seen = vec![false; model.cpgs.len()];
    let mut sum = 0.0f64;
    let mut used = 0usize;
    let mut ignored = 0usize;
    for (ln, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split(|c: char| c == '\t' || c == ',' || c == ' ').filter(|s| !s.is_empty());
        let id = strip_quotes(parts.next().unwrap_or(""));
        let val = match parts.next() {
            Some(v) => strip_quotes(v),
            None => continue,
        };
        let beta: f64 = match val.parse() {
            Ok(v) => v,
            Err(_) => continue, // header line or non-numeric row
        };
        if !(0.0..=1.0).contains(&beta) {
            return Err(format!(
                "line {}: beta for {} is {beta}, expected 0..1",
                ln + 1,
                id
            ));
        }
        if let Some(&(ci, c)) = coef_of.get(id) {
            if !seen[ci] {
                sum += beta * c;
                seen[ci] = true;
                used += 1;
            }
        } else {
            ignored += 1;
        }
    }
    let missing = seen.iter().filter(|s| !**s).count();
    let score = model.intercept + sum;
    let age = anti_trafo(score);
    let mut lines = Vec::new();
    lines.push(format!("profile {profile_path}"));
    lines.push(format!("horvath_cpgs_used {used}"));
    lines.push(format!("horvath_cpgs_missing {missing}"));
    lines.push(format!("profile_rows_ignored {ignored}"));
    lines.push(format!("linear_score {score:.6}"));
    lines.push(format!("dnam_age_years {age:.3}"));
    lines.push(format!("complete_profile {}", if missing == 0 { 1 } else { 0 }));
    lines.push(
        "note research biomarker only; missing CpGs are not imputed".to_string(),
    );
    Ok(lines)
}

pub fn run_real_clock(
    coeff_path: &str,
    matrix_path: &str,
    out_path: &str,
) -> Result<Vec<String>, String> {
    let cp = Path::new(coeff_path);
    let mp = Path::new(matrix_path);
    let model = parse_horvath_csv(cp)?;
    let (_, _, samples, matched_count, coeff_count, rows_read) = read_gz_matrix(mp, &model)?;

    let coeff_bytes = fs::read(cp).map_err(|e| format!("read {coeff_path}: {e}"))?;
    let matrix_bytes = fs::read(mp).map_err(|e| format!("read {matrix_path}: {e}"))?;
    let coeff_sha = sha256_hex(&coeff_bytes);
    let matrix_sha = sha256_hex(&matrix_bytes);

    let groups = group_stats(&samples);
    let day_points: Vec<(f64, f64)> = groups
        .iter()
        .filter(|g| g.day.is_some())
        .map(|g| (g.day.unwrap() as f64, g.mean))
        .collect();
    let late_points: Vec<(f64, f64)> = day_points
        .iter()
        .copied()
        .filter(|p| p.0 >= 7.0 && p.0 <= 28.0)
        .collect();
    let late_means: Vec<f64> = late_points.iter().map(|p| p.1).collect();
    let monotone_decline_day7 = late_means.windows(2).all(|w| w[1] <= w[0] + 1e-9);
    let day3_mean = groups.iter().find(|g| g.group == "day3").map(|g| g.mean);
    let day0_for_check = groups.iter().find(|g| g.group == "day0").map(|g| g.mean);
    let day3_rise = match (day3_mean, day0_for_check) {
        (Some(d3), Some(d0)) => Some(d3 - d0),
        _ => None,
    };
    let logistic_fit = fit_logistic(&day_points);
    let drop_day0_to_day28 = day_points
        .iter()
        .find(|p| p.0 == 0.0)
        .zip(day_points.iter().find(|p| p.0 == 28.0))
        .map(|(a, b)| a.1 - b.1);
    let slope_0_28 = slope(&day_points);
    let slope_3_28 = slope(
        &day_points
            .iter()
            .copied()
            .filter(|p| p.0 >= 3.0 && p.0 <= 28.0)
            .collect::<Vec<_>>(),
    );
    let ipsc_mean = groups.iter().find(|g| g.group == "iPSC").map(|g| g.mean);
    let day0_mean = groups.iter().find(|g| g.group == "day0").map(|g| g.mean);

    let mut lines = Vec::new();
    lines.push(format!(
        "real_clock source_horvath_sha256 {coeff_sha} source_gse54848_sha256 {matrix_sha}"
    ));
    lines.push(format!(
        "real_clock coefficients_parsed {} matched_in_matrix {} matrix_rows_matched {} samples {}",
        coeff_count,
        matched_count,
        rows_read,
        samples.len()
    ));
    for g in &groups {
        let d = g
            .day
            .map(|d| format!("day {d}"))
            .unwrap_or_else(|| "day none".to_string());
        lines.push(format!(
            "real_clock group {} {d} n {} mean_dnam_age {:.3} sd {:.3}",
            g.group, g.n, g.mean, g.sd
        ));
    }
    if let Some(s) = slope_0_28 {
        lines.push(format!("real_clock slope_day0_to_day28_years_per_day {s:.4}"));
    }
    if let Some(s) = slope_3_28 {
        lines.push(format!("real_clock slope_day3_to_day28_years_per_day {s:.4}"));
    }
    if let Some(d) = drop_day0_to_day28 {
        lines.push(format!("real_clock drop_day0_to_day28_years {d:.3}"));
    }
    lines.push(format!(
        "real_clock monotone_decline_day7_to_day28 {}",
        if monotone_decline_day7 { 1 } else { 0 }
    ));
    if let Some(r) = day3_rise {
        lines.push(format!("real_clock day3_minus_day0_years {r:.3}"));
    }
    if let Some((fl, top, k, t0, rmse)) = logistic_fit {
        lines.push(format!(
            "real_clock logistic_fit floor {fl:.3} top {top:.3} k {k:.4} t0 {t0:.2} rmse_years {rmse:.3}"
        ));
    }
    if let (Some(d0), Some(ip)) = (day0_mean, ipsc_mean) {
        lines.push(format!(
            "real_clock dnam_age_day0 {d0:.3} dnam_age_ipsc {ip:.3} reset_to_ipsc {:.3}",
            d0 - ip
        ));
    }
    lines.push(
        "real_clock note 48-day OSKM time course ends in iPSC (full pluripotency), not partial in-vivo reprogramming"
            .to_string(),
    );

    // JSON report (hand-emitted, stable key order, 6 decimals).
    let mut j = String::new();
    j.push_str("{\n");
    j.push_str("  \"engine\": \"rev-genesis-real-clock\",\n");
    j.push_str("  \"model\": \"Horvath 2013 pan-tissue DNA methylation age (353 CpGs, adult.age=20, anti-trafo applied)\",\n");
    j.push_str("  \"sources\": {\n");
    j.push_str(&format!(
        "    \"horvath2013_coefficients\": {{\"path\": \"{}\", \"url\": \"https://static-content.springer.com/esm/art%3A10.1186%2Fgb-2013-14-10-r115/MediaObjects/13059_2013_3156_MOESM3_ESM.csv\", \"sha256\": \"{}\"}},\n",
        coeff_path, coeff_sha
    ));
    j.push_str(&format!(
        "    \"gse54848_beta_matrix\": {{\"path\": \"{}\", \"url\": \"https://ftp.ncbi.nlm.nih.gov/geo/series/GSE54nnn/GSE54848/matrix/GSE54848-GPL13534_series_matrix.txt.gz\", \"sha256\": \"{}\"}},\n",
        matrix_path, matrix_sha
    ));
    j.push_str("    \"citations\": [\"Horvath S. Genome Biology 2013;14:R115\", \"Ohnuki M, Tanabe K, Sutou K, et al. Sci Rep 2014;4:5706 (GSE54848)\"]\n");
    j.push_str("  },\n");
    j.push_str(&format!(
        "  \"coefficients_parsed\": {},\n  \"coefficients_matched_in_matrix\": {},\n  \"matrix_rows_matched\": {},\n",
        coeff_count, matched_count, rows_read
    ));
    j.push_str("  \"samples\": [\n");
    for (i, s) in samples.iter().enumerate() {
        j.push_str(&format!(
            "    {{\"accession\": \"{}\", \"title\": \"{}\", \"group\": \"{}\", \"day\": {}, \"missing_cpgs\": {}, \"linear_score\": {:.6}, \"dnam_age_years\": {:.4}, \"dnam_age_milli\": {}}}{}\n",
            s.accession,
            s.title,
            s.group,
            s.day.map(|d| d.to_string()).unwrap_or_else(|| "null".to_string()),
            s.missing_cpgs,
            s.linear_score,
            s.dnam_age,
            (s.dnam_age * 1000.0).round() as i64,
            if i + 1 == samples.len() { "" } else { "," }
        ));
    }
    j.push_str("  ],\n  \"groups\": [\n");
    for (i, g) in groups.iter().enumerate() {
        j.push_str(&format!(
            "    {{\"group\": \"{}\", \"day\": {}, \"n\": {}, \"mean_dnam_age_years\": {:.4}, \"sd_dnam_age_years\": {:.4}}}{}\n",
            g.group,
            g.day.map(|d| d.to_string()).unwrap_or_else(|| "null".to_string()),
            g.n,
            g.mean,
            g.sd,
            if i + 1 == groups.len() { "" } else { "," }
        ));
    }
    j.push_str("  ],\n  \"checks\": {\n");
    j.push_str(&format!(
        "    \"monotone_decline_day7_to_day28\": {},\n",
        monotone_decline_day7
    ));
    j.push_str(&format!(
        "    \"day3_minus_day0_years\": {},\n",
        day3_rise.map(|v| format!("{:.4}", v)).unwrap_or_else(|| "null".to_string())
    ));
    if let Some((fl, top, k, t0, rmse)) = logistic_fit {
        j.push_str(&format!(
            "    \"logistic_fit\": {{\"floor_years\": {:.4}, \"top_years\": {:.4}, \"k_per_day\": {:.5}, \"t0_days\": {:.3}, \"rmse_years\": {:.4}}},\n",
            fl, top, k, t0, rmse
        ));
    }
    j.push_str(&format!(
        "    \"slope_day0_to_day28_years_per_day\": {},\n",
        slope_0_28.map(|v| format!("{:.6}", v)).unwrap_or_else(|| "null".to_string())
    ));
    j.push_str(&format!(
        "    \"slope_day3_to_day28_years_per_day\": {},\n",
        slope_3_28.map(|v| format!("{:.6}", v)).unwrap_or_else(|| "null".to_string())
    ));
    j.push_str(&format!(
        "    \"drop_day0_to_day28_years\": {},\n",
        drop_day0_to_day28.map(|v| format!("{:.4}", v)).unwrap_or_else(|| "null".to_string())
    ));
    j.push_str("    \"wet_lab_or_clinical_validation\": false,\n");
    j.push_str("    \"surrogate_constants\": false\n");
    j.push_str("  }\n}\n");
    if let Some(parent) = Path::new(out_path).parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
    }
    fs::write(out_path, j.as_bytes()).map_err(|e| format!("write {out_path}: {e}"))?;
    lines.push(format!("real_clock report {out_path}"));
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anti_trafo_matches_published_branches() {
        // x = 0 -> 20 years; x = ln(2)/21 -> 2*21 - 1 = 41
        assert!((anti_trafo(0.0) - 20.0).abs() < 1e-9);
        assert!((anti_trafo(0.5) - 30.5).abs() < 1e-9);
        let x = -1.0f64;
        assert!((anti_trafo(x) - (21.0 * x.exp() - 1.0)).abs() < 1e-9);
        assert!(anti_trafo(-4.0) < 0.0);
        assert!(anti_trafo(0.0) > anti_trafo(-0.001));
    }

    #[test]
    fn group_names_parse_from_titles() {
        assert_eq!(group_of("Day0_1"), ("day0".to_string(), Some(0)));
        assert_eq!(group_of("Day28_3"), ("day28".to_string(), Some(28)));
        assert_eq!(group_of("p2_1"), ("iPSC".to_string(), None));
        assert_eq!(group_of("H9_1"), ("hESC".to_string(), None));
    }
}
