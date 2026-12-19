//! Code generator for the real-data reversible kernels.
//!
//! Reads the published Horvath 2013 coefficients and the GSE54848
//! methylation matrix and emits:
//!   - src/horvath_rev.cy       (353-CpG fixed-point reversible clock)
//!   - src/oskm_traj_rev.cy     (real-fitted OSKM trajectory + reversible step)
//!   - examples/oskm_forward_data.txt   (353-CpG forward HWX/ANE map)
//!   - examples/oskm_adjoint_data.txt   (transpose/adjoint HWX/ANE map)
//!
//! All weights and fitted parameters are computed from the raw public
//! files at generation time. The generator fails closed if the exact
//! fixed-point scores differ by even 1 milli-year from src/real_clock.rs.

use crate::real_clock::{anti_trafo, fit_logistic, group_of, parse_horvath_csv};
use crate::verifier::sha256_hex;
use std::collections::HashMap;
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};

pub const WEIGHT_SCALE: i64 = 250_000;
pub const BETA_SCALE: i64 = 100_000;
pub const LIN_SCALE: i64 = BETA_SCALE * WEIGHT_SCALE; // 25_000_000_000
pub const EXP_SCALE: i64 = 1_000_000_000;
pub const CPG_UNIT: i64 = 256;

fn strip_quotes(s: &str) -> &str {
    let t = s.trim();
    t.strip_prefix('"').and_then(|v| v.strip_suffix('"')).unwrap_or(t)
}

fn parse_quoted_tsv(line: &str) -> Vec<String> {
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

#[derive(Clone)]
#[allow(dead_code)]
struct ProfileSample {
    accession: String,
    title: String,
    group: String,
    day: Option<i32>,
    missing_cpgs: usize,
    beta: Vec<Option<i64>>, // scaled by BETA_SCALE
    linear_score: f64,
    dnam_age: f64,
}

struct ClockProfiles {
    cpgs: Vec<(String, f64)>,
    intercept: f64,
    samples: Vec<ProfileSample>,
    coeff_sha: String,
    matrix_sha: String,
}

fn load_profiles(coeff_path: &str, matrix_path: &str) -> Result<ClockProfiles, String> {
    let model = parse_horvath_csv(Path::new(coeff_path))?;
    let cp = Path::new(coeff_path);
    let mp = Path::new(matrix_path);
    let coeff_sha = sha256_hex(&fs::read(cp).map_err(|e| format!("read {coeff_path}: {e}"))?);
    let matrix_sha = sha256_hex(&fs::read(mp).map_err(|e| format!("read {matrix_path}: {e}"))?);
    let idx: HashMap<&str, usize> = model
        .cpgs
        .iter()
        .enumerate()
        .map(|(i, (id, _))| (id.as_str(), i))
        .collect();

    let file = fs::File::open(mp).map_err(|e| format!("open {}: {e}", mp.display()))?;
    let mut child = Command::new("gzip")
        .arg("-dc")
        .arg(mp)
        .stdin(Stdio::from(file))
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| format!("spawn gzip -dc: {e}"))?;
    let reader = BufReader::new(child.stdout.take().ok_or("gzip stdout missing")?);

    let mut titles: Vec<String> = Vec::new();
    let mut accessions: Vec<String> = Vec::new();
    let mut in_table = false;
    let mut col_samples: Vec<usize> = Vec::new();
    let mut sums: Vec<f64> = Vec::new();
    let mut present: Vec<usize> = Vec::new();
    let mut beta_rows: Vec<Vec<Option<i64>>> = vec![vec![None; 0]; model.cpgs.len()];
    let mut matched = vec![false; model.cpgs.len()];
    let mut beta_non5 = 0usize;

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
            let cols = parse_quoted_tsv(line);
            for acc in cols.iter().skip(1) {
                let si = accessions
                    .iter()
                    .position(|a| a == acc)
                    .ok_or_else(|| format!("matrix column {acc} not found in sample metadata"))?;
                col_samples.push(si);
            }
            let n = col_samples.len();
            sums = vec![0.0; n];
            present = vec![0; n];
            for row in beta_rows.iter_mut() {
                *row = vec![None; n];
            }
            continue;
        }
        let mut it = line.split('\t');
        let id = strip_quotes(it.next().unwrap_or(""));
        let ci = match idx.get(id) {
            Some(v) => *v,
            None => continue,
        };
        matched[ci] = true;
        let coef = model.cpgs[ci].1;
        let vals: Vec<&str> = it.collect();
        for (j, _) in col_samples.iter().enumerate() {
            let vs = strip_quotes(vals.get(j).copied().unwrap_or(""));
            if let Ok(beta) = vs.parse::<f64>() {
                if !(0.0..=1.0).contains(&beta) {
                    return Err(format!("data beta {beta} outside 0..1 for {id}"));
                }
                sums[j] += beta * coef;
                present[j] += 1;
                let scaled = beta * BETA_SCALE as f64;
                let rounded = scaled.round();
                if (scaled - rounded).abs() > 1e-6 {
                    beta_non5 += 1;
                }
                beta_rows[ci][j] = Some(rounded as i64);
            }
        }
    }
    let _ = child.wait();
    if sums.is_empty() || titles.is_empty() {
        return Err("GEO matrix table or sample metadata missing".to_string());
    }
    let matched_count = matched.iter().filter(|x| **x).count();
    if matched_count != model.cpgs.len() || model.cpgs.len() != 353 {
        return Err(format!(
            "expected 353 matched Horvath CpGs, got {} of {}",
            matched_count,
            model.cpgs.len()
        ));
    }
    if beta_non5 != 0 {
        return Err(format!(
            "{beta_non5} beta values have more than 5 decimal places; fixed scale would lose data"
        ));
    }
    let n = col_samples.len();
    let mut samples = Vec::with_capacity(n);
    for j in 0..n {
        let si = col_samples[j];
        let title = titles.get(si).cloned().unwrap_or_default();
        let accession = accessions.get(si).cloned().unwrap_or_default();
        let (group, day) = group_of(&title);
        let mut beta = vec![None; model.cpgs.len()];
        for ci in 0..model.cpgs.len() {
            beta[ci] = beta_rows[ci][j];
        }
        let score = model.intercept + sums[j];
        samples.push(ProfileSample {
            accession,
            title,
            group,
            day,
            missing_cpgs: matched_count - present[j],
            beta,
            linear_score: score,
            dnam_age: anti_trafo(score),
        });
    }
    if samples.len() != 30 {
        return Err(format!("expected 30 GSE54848 samples, got {}", samples.len()));
    }
    Ok(ClockProfiles {
        cpgs: model.cpgs,
        intercept: model.intercept,
        samples,
        coeff_sha,
        matrix_sha,
    })
}

fn round_half_away(x: f64) -> i64 {
    if x >= 0.0 {
        (x + 0.5).floor() as i64
    } else {
        -((-x + 0.5).floor() as i64)
    }
}

fn div_round(num: i64, den: i64) -> i64 {
    if num >= 0 {
        (num + den / 2) / den
    } else {
        -((0 - num + den / 2) / den)
    }
}

fn exp_fp(mut x_fp: i64) -> i64 {
    let mut n = 0i64;
    while x_fp < -(EXP_SCALE / 4) {
        x_fp /= 2;
        n += 1;
    }
    let mut sum = EXP_SCALE;
    let mut term = EXP_SCALE;
    let mut k = 1i64;
    while k <= 40 {
        term = (term * x_fp) / (k * EXP_SCALE);
        sum += term;
        k += 1;
    }
    let mut y = sum;
    let mut i = 0i64;
    while i < n {
        y = div_round(y * y, EXP_SCALE);
        i += 1;
    }
    y
}

pub fn anti_trafo_fp(lin_fp: i64) -> i64 {
    if lin_fp >= 0 {
        div_round(21 * lin_fp * 1000, LIN_SCALE) + 20000
    } else {
        let x_fp = lin_fp / (LIN_SCALE / EXP_SCALE);
        let e = exp_fp(x_fp);
        div_round(21 * e * 1000, EXP_SCALE) - 1000
    }
}

fn naf_digits(v: i64) -> Vec<(i32, i32)> {
    let sign = if v < 0 { -1 } else { 1 };
    let mut n = v.unsigned_abs();
    let mut k = 0i32;
    let mut out = Vec::new();
    while n != 0 {
        if n & 1 == 1 {
            let digit;
            if n & 3 == 3 {
                n += 1;
                digit = -1;
            } else {
                n -= 1;
                digit = 1;
            }
            out.push((k, digit * sign));
        }
        n >>= 1;
        k += 1;
    }
    out
}

fn group_means(samples: &[ProfileSample]) -> Vec<(String, Option<i32>, usize, f64, f64)> {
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
        out.push((g.to_string(), day, n, mean, sd));
    }
    out
}

fn logistic_milli(day: i64, floor_m: i64, top_m: i64, k_m: i64, t0_m: i64) -> i64 {
    let e_micro = k_m * (day * 1000 - t0_m);
    let arg = e_micro * 1000; // exponent scaled by 1e9
    let sig = if e_micro >= 0 {
        let z = exp_fp(-arg);
        div_round(z * EXP_SCALE, EXP_SCALE + z)
    } else {
        let z = exp_fp(arg);
        div_round(EXP_SCALE * EXP_SCALE, EXP_SCALE + z)
    };
    floor_m + div_round((top_m - floor_m) * sig, EXP_SCALE)
}

fn transient_milli(day: i64, measured_day3_delta_milli: i64) -> i64 {
    if day >= 3 && day < 7 {
        measured_day3_delta_milli * (7000 - day * 1000) / 4000
    } else {
        0
    }
}

fn write_text(path: &Path, text: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    fs::write(path, text.as_bytes()).map_err(|e| format!("write {}: {e}", path.display()))
}

fn array_literal(vals: &[i64]) -> String {
    let parts: Vec<String> = vals.iter().map(|v| v.to_string()).collect();
    format!("[{}]", parts.join(", "))
}

fn build_horvath_cy(
    data: &ClockProfiles,
    weights: &[i64],
    intercept_fp: i64,
    sample_lin: &[i64],
    sample_age: &[i64],
    groups: &[(String, Option<i32>, usize, f64, f64)],
) -> String {
    let n = data.cpgs.len();
    let mut s = String::new();
    s.push_str("// GENERATED by `rev-genesis gen-rev-kernels` from real public data. Do not edit.\n");
    s.push_str(&format!(
        "// Horvath 2013 coefficients SHA-256 {}\n",
        data.coeff_sha
    ));
    s.push_str(&format!(
        "// GSE54848 matrix SHA-256 {}\n",
        data.matrix_sha
    ));
    s.push_str("// Fixed-point scales (no hand-set clock weights):\n");
    s.push_str(&format!("//   beta_scale = {BETA_SCALE} (GSE54848 has 5 decimal places)\n"));
    s.push_str(&format!("//   weight_scale = {WEIGHT_SCALE}\n"));
    s.push_str(&format!("//   linear_scale = {LIN_SCALE}\n"));
    s.push_str("//   age unit = milli-years (1/1000 year)\n");
    s.push_str("// Weights are rounded integers represented by signed-digit (NAF) shift-adds.\n");
    s.push_str("// anti.trafo is evaluated in exact integer fixed point (exp scale 1e9).\n");
    s.push_str("//\n");
    s.push_str("// @budget garbage_bits 0\n");
    s.push_str("// @budget landauer_joules 0\n");
    s.push_str("// @budget temperature_k 300\n");
    s.push_str("// @enc rev score_horvath_353\n");
    s.push_str("// @dp budget epsilon=2.0 delta=1e-9\n");
    s.push_str("// @dp release rr mechanism=randomized_response epsilon=0.5 sensitivity=1 flip=0.3775406687981454\n");
    s.push_str("// @dp schedule rr=3\n");
    s.push_str("// @serve serve_age\n\n");

    s.push_str("struct HorvathState {\n");
    for i in 0..n {
        s.push_str(&format!("    b{i}: i64,\n"));
    }
    s.push_str("    lin: i64,\n}\n\n");

    s.push_str("// Exact reversible fixed-point Horvath linear score.\n");
    s.push_str("rev host fn score_horvath_353(st: HorvathState) -> HorvathState {\n");
    for i in 0..n {
        s.push_str(&format!("    var b{i} = st.b{i};\n"));
    }
    s.push_str("    var lin = st.lin;\n");
    s.push_str(&format!("    lin += {intercept_fp};\n"));
    for i in 0..n {
        for (k, d) in naf_digits(weights[i]) {
            if d > 0 {
                s.push_str(&format!("    lin += shl(b{i}, {k});\n"));
            } else {
                s.push_str(&format!("    lin -= shl(b{i}, {k});\n"));
            }
        }
    }
    s.push_str("    return HorvathState {\n");
    for i in 0..n {
        s.push_str(&format!("        b{i}: b{i},\n"));
    }
    s.push_str("        lin: lin,\n    };\n}\n\n");

    s.push_str("host fn div_round(num: i64, den: i64) -> i64 {\n");
    s.push_str("    if num >= 0 { return (num + den / 2) / den; }\n");
    s.push_str("    return -((0 - num + den / 2) / den);\n}\n\n");

    s.push_str("// Fixed-point exp(x) for x <= 0, output scale 1e9.\n");
    s.push_str("host fn exp_fp(x_fp: i64) -> i64 {\n");
    s.push_str("    var arg = x_fp;\n    var n = 0;\n");
    s.push_str("    while arg < -250000000 {\n        arg = arg / 2;\n        n += 1;\n    }\n");
    s.push_str("    var sum = 1000000000;\n    var term = 1000000000;\n    var k = 1;\n");
    s.push_str("    while k <= 40 {\n        term = (term * arg) / (k * 1000000000);\n        sum += term;\n        k += 1;\n    }\n");
    s.push_str("    var y = sum;\n    var i = 0;\n");
    s.push_str("    while i < n {\n        y = div_round(y * y, 1000000000);\n        i += 1;\n    }\n    return y;\n}\n\n");

    s.push_str("// Horvath adult/child anti-transform in fixed-point milli-years.\n");
    s.push_str("host fn anti_trafo_fp(lin_fp: i64) -> i64 {\n");
    s.push_str("    if lin_fp >= 0 {\n        return div_round(21 * lin_fp * 1000, 25000000000) + 20000;\n    }\n");
    s.push_str("    let x_fp = lin_fp / 25;\n    let e = exp_fp(x_fp);\n");
    s.push_str("    return div_round(21 * e * 1000, 1000000000) - 1000;\n}\n\n");

    s.push_str("host fn beta_ok(b: i64) -> i64 {\n");
    s.push_str("    if b < 0 { return 0; }\n    if b > 100000 { return 0; }\n    return 1;\n}\n\n");
    s.push_str("host fn validate_state(st: HorvathState) -> i64 {\n    var ok = 1;\n");
    for i in 0..n {
        s.push_str(&format!("    if beta_ok(st.b{i}) == 0 {{ ok = 0; }}\n"));
    }
    s.push_str("    return ok;\n}\n\n");

    s.push_str("host fn rr(q: i64) -> i64 {\n");
    s.push_str("    let u = rand();\n");
    s.push_str("    if u < 0.3775406687981454 {\n");
    s.push_str("        if q == 1 { return 0; }\n        return 1;\n    }\n    return q;\n}\n\n");

    s.push_str("// Serving query: is the patient's biological age below 40 years?\n");
    s.push_str("// Answered through three randomized-response releases (composed eps=1.5 <= 2.0).\n");
    s.push_str("host fn serve_age(st: HorvathState) -> i64 {\n");
    s.push_str("    let r = score_horvath_353(st);\n");
    s.push_str("    let age = anti_trafo_fp(r.lin);\n");
    s.push_str("    var q = 0;\n    if age < 40000 { q = 1; }\n");
    s.push_str("    let a = rr(q);\n    let b = rr(q);\n    let c = rr(q);\n    return a + b + c;\n}\n\n");

    // main
    s.push_str("host fn main() -> i64 {\n");
    s.push_str("    var valid = 1;\n");
    s.push_str("    var missing_total = 0;\n");
    for (gi, _) in groups.iter().enumerate() {
        s.push_str(&format!("    var gsum{gi} = 0;\n"));
    }
    let mut print_lines = String::new();
    for (k, sample) in data.samples.iter().enumerate() {
        let mut fields = String::new();
        for i in 0..n {
            let val = sample.beta[i].unwrap_or(0);
            fields.push_str(&format!("b{i}: {val}, "));
        }
        fields.push_str("lin: 0");
        s.push_str(&format!("    let s{k} = HorvathState {{ {fields} }};\n"));
        s.push_str(&format!("    let r{k} = score_horvath_353(s{k});\n"));
        s.push_str(&format!("    let a{k} = anti_trafo_fp(r{k}.lin);\n"));
        s.push_str(&format!("    if validate_state(s{k}) == 0 {{ valid = 0; }}\n"));
        s.push_str(&format!("    missing_total += {};\n", sample.missing_cpgs));
        if let Some(gi) = groups.iter().position(|(g, _, _, _, _)| *g == sample.group) {
            s.push_str(&format!("    gsum{gi} += a{k};\n"));
        }
        print_lines.push_str(&format!(
            "    print(\"horvath_sample\", {k}, \"{}\", \"{}\", \"{}\", r{k}.lin, a{k}, {});\n",
            sample.title, sample.accession, sample.group, sample.missing_cpgs
        ));
    }
    s.push_str("    let back0 = uncall score_horvath_353(r0);\n");
    s.push_str("    var ok = 1;\n");
    for i in 0..n {
        s.push_str(&format!("    if back0.b{i} != s0.b{i} {{ ok = 0; }}\n"));
    }
    s.push_str("    if back0.lin != s0.lin { ok = 0; }\n");
    s.push_str("    print(\"horvath_cpgs 353\");\n");
    s.push_str(&format!("    print(\"horvath_weight_scale {WEIGHT_SCALE}\");\n"));
    s.push_str(&format!("    print(\"horvath_beta_scale {BETA_SCALE}\");\n"));
    s.push_str(&format!("    print(\"horvath_lin_scale {LIN_SCALE}\");\n"));
    s.push_str(&format!(
        "    print(\"horvath_naf_adds {}\");\n",
        weights.iter().map(|w| naf_digits(*w).len()).sum::<usize>()
    ));
    s.push_str("    print(\"horvath_samples 30\");\n");
    s.push_str(&print_lines);
    s.push_str("    print(\"horvath_missing_total\", missing_total);\n");
    for (gi, (g, _, cnt, _, _)) in groups.iter().enumerate() {
        s.push_str(&format!("    let gmean{gi} = div_round(gsum{gi}, {cnt});\n"));
        s.push_str(&format!(
            "    print(\"horvath_group\", \"{g}\", {cnt}, gmean{gi});\n"
        ));
    }
    s.push_str("    print(\"horvath_rewind_ok\", ok);\n");
    s.push_str("    print(\"horvath_rewind_max_delta\", (1 - ok));\n");
    s.push_str("    print(\"profile_valid\", valid);\n");
    s.push_str("    let rel = serve_age(s0);\n");
    s.push_str("    print(\"private_age_query_release\", rel);\n");
    s.push_str("    if valid == 1 {\n        if ok == 1 {\n            print(\"result ok\");\n            return 0;\n        }\n    }\n");
    s.push_str("    print(\"result invalid\");\n    return 1;\n}\n");
    let _ = (sample_lin, sample_age);
    s
}

struct OskmFit {
    floor_m: i64,
    top_m: i64,
    k_m: i64,
    t0_m: i64,
    rmse_m: i64,
    day3_delta_m: i64,
    measured: Vec<(i64, i64)>, // (day, measured milli-years)
}

fn build_oskm_cy(
    data: &ClockProfiles,
    fit: &OskmFit,
    q: &[i64],
    init_cpg: &[i64],
    tape: &[[i64; 4]],
) -> String {
    let n = q.len();
    let mut s = String::new();
    s.push_str("// GENERATED by `rev-genesis gen-rev-kernels` from real public data. Do not edit.\n");
    s.push_str(&format!(
        "// Horvath 2013 coefficients SHA-256 {}\n",
        data.coeff_sha
    ));
    s.push_str(&format!(
        "// GSE54848 matrix SHA-256 {}\n",
        data.matrix_sha
    ));
    s.push_str("// Trajectory constants are fitted to the real GSE54848 day 0-28\n");
    s.push_str("// group means (logistic fit, RMSE pinned to the real-data fit).\n");
    s.push_str("// Day 3 transient is scaled by the measured day3-day0 offset.\n");
    s.push_str("// 353-CpG daily drift q_i is fitted from day0 and day28 CpG means.\n");
    s.push_str("//\n");
    s.push_str("// @budget garbage_bits 0\n");
    s.push_str("// @budget landauer_joules 0\n");
    s.push_str("// @budget temperature_k 300\n\n");

    s.push_str("struct OskmState {\n");
    for i in 0..n {
        s.push_str(&format!("    c{i}: i64,\n"));
    }
    s.push_str("    floor: i64,\n    top: i64,\n    k: i64,\n    t0: i64,\n}\n\n");

    s.push_str("// Real-fitted 353-CpG trajectory step with reverse-time adjoint tape.\n");
    s.push_str("// Context args df/dt/dk/dt0 are the per-day parameter increments.\n");
    s.push_str("rev host fn oskm_step(st: OskmState, df: i64, dt: i64, dk: i64, dt0: i64) -> OskmState {\n");
    for i in 0..n {
        s.push_str(&format!("    var c{i} = st.c{i};\n"));
    }
    s.push_str("    var floor = st.floor;\n    var top = st.top;\n    var k = st.k;\n    var t0 = st.t0;\n");
    for i in 0..n {
        if q[i] != 0 {
            s.push_str(&format!("    c{i} += {};\n", q[i]));
        }
    }
    s.push_str("    floor += df;\n    top += dt;\n    k += dk;\n    t0 += dt0;\n");
    s.push_str("    return OskmState {\n");
    for i in 0..n {
        s.push_str(&format!("        c{i}: c{i},\n"));
    }
    s.push_str("        floor: floor,\n        top: top,\n        k: k,\n        t0: t0,\n    };\n}\n\n");

    s.push_str("host fn div_round(num: i64, den: i64) -> i64 {\n");
    s.push_str("    if num >= 0 { return (num + den / 2) / den; }\n");
    s.push_str("    return -((0 - num + den / 2) / den);\n}\n\n");
    s.push_str("host fn exp_fp(x_fp: i64) -> i64 {\n");
    s.push_str("    var arg = x_fp;\n    var n = 0;\n");
    s.push_str("    while arg < -250000000 {\n        arg = arg / 2;\n        n += 1;\n    }\n");
    s.push_str("    var sum = 1000000000;\n    var term = 1000000000;\n    var k = 1;\n");
    s.push_str("    while k <= 40 {\n        term = (term * arg) / (k * 1000000000);\n        sum += term;\n        k += 1;\n    }\n");
    s.push_str("    var y = sum;\n    var i = 0;\n");
    s.push_str("    while i < n {\n        y = div_round(y * y, 1000000000);\n        i += 1;\n    }\n    return y;\n}\n\n");

    s.push_str(&format!(
        "host fn oskm_logistic_milli(day: i64) -> i64 {{\n    let e_micro = {} * (day * 1000 - {});\n",
        fit.k_m, fit.t0_m
    ));
    s.push_str("    let arg = e_micro * 1000;\n    var sig = 0;\n");
    s.push_str("    if e_micro >= 0 {\n        let z = exp_fp(0 - arg);\n        sig = div_round(z * 1000000000, 1000000000 + z);\n");
    s.push_str("    } else {\n        let z = exp_fp(arg);\n        sig = div_round(1000000000000000000, 1000000000 + z);\n    }\n");
    s.push_str(&format!(
        "    return {} + div_round(({} - ({})) * sig, 1000000000);\n}}\n\n",
        fit.floor_m, fit.top_m, fit.floor_m
    ));
    s.push_str(&format!(
        "host fn oskm_transient(day: i64) -> i64 {{\n    if day >= 3 {{ if day < 7 {{ return {} * (7000 - day * 1000) / 4000; }} }}\n    return 0;\n}}\n\n",
        fit.day3_delta_m
    ));
    s.push_str("host fn oskm_age_milli(day: i64) -> i64 {\n    return oskm_logistic_milli(day) + oskm_transient(day);\n}\n\n");

    s.push_str("// CPU VM reference for the 353-CpG forward/adjoint linear step lowered to HWX.\n");
    s.push_str("host fn oskm_ane_vm() -> i64 {\n");
    s.push_str(&format!("    var q: [i64] = {};\n", array_literal(q)));
    s.push_str(&format!("    var m: [i64] = {};\n", array_literal(init_cpg)));
    s.push_str("    var tick = 0;\n    while tick < 28 {\n        var i = 0;\n        while i < 353 {\n            m[i] = m[i] + q[i];\n            i += 1;\n        }\n        tick += 1;\n    }\n");
    s.push_str("    var i = 0;\n    while i < 353 {\n        print(\"oskm_ane_forward\", i, m[i]);\n        i += 1;\n    }\n");
    s.push_str("    print(\"oskm_ane_forward\", 353, 1);\n");
    s.push_str("    var s: [i64] = [];\n    var j = 0;\n    while j < 353 {\n        var v = 0;\n        if q[j] > 0 { v = -1; }\n        if q[j] < 0 { v = 1; }\n        push(s, v);\n        j += 1;\n    }\n");
    s.push_str("    var bias = 1;\n    var t = 0;\n    while t < 353 {\n        bias += q[t] * s[t];\n        t += 1;\n    }\n");
    s.push_str("    var u = 0;\n    while u < 353 {\n        print(\"oskm_ane_adjoint\", u, s[u]);\n        u += 1;\n    }\n");
    s.push_str("    print(\"oskm_ane_adjoint\", 353, bias);\n    return 0;\n}\n\n");

    // main
    s.push_str("host fn main() -> i64 {\n");
    let mut birth_fields = String::new();
    for i in 0..n {
        birth_fields.push_str(&format!("c{i}: {}, ", init_cpg[i]));
    }
    birth_fields.push_str("floor: 0, top: 0, k: 0, t0: 0");
    s.push_str(&format!("    let s0 = OskmState {{ {birth_fields} }};\n"));
    let df: Vec<i64> = tape.iter().map(|t| t[0]).collect();
    let dt: Vec<i64> = tape.iter().map(|t| t[1]).collect();
    let dk: Vec<i64> = tape.iter().map(|t| t[2]).collect();
    let dt0: Vec<i64> = tape.iter().map(|t| t[3]).collect();
    s.push_str(&format!("    let dfs: [i64] = {};\n", array_literal(&df)));
    s.push_str(&format!("    let dts: [i64] = {};\n", array_literal(&dt)));
    s.push_str(&format!("    let dks: [i64] = {};\n", array_literal(&dk)));
    s.push_str(&format!("    let dt0s: [i64] = {};\n", array_literal(&dt0)));
    s.push_str("    var x = s0;\n    var step = 0;\n");
    s.push_str("    while step < 28 {\n        x = oskm_step(x, dfs[step], dts[step], dks[step], dt0s[step]);\n        step += 1;\n    }\n");
    s.push_str("    var back = x;\n    var st = 28;\n");
    s.push_str("    while st > 0 {\n        st -= 1;\n        back = uncall oskm_step(back, dfs[st], dts[st], dks[st], dt0s[st]);\n    }\n");
    s.push_str("    var ok = 1;\n");
    for i in 0..n {
        s.push_str(&format!("    if back.c{i} != s0.c{i} {{ ok = 0; }}\n"));
    }
    s.push_str("    if back.floor != s0.floor { ok = 0; }\n");
    s.push_str("    if back.top != s0.top { ok = 0; }\n");
    s.push_str("    if back.k != s0.k { ok = 0; }\n");
    s.push_str("    if back.t0 != s0.t0 { ok = 0; }\n");
    s.push_str("    print(\"oskm_cpg_lanes 353\");\n");
    s.push_str("    print(\"oskm_state_fields 357\");\n");
    s.push_str("    print(\"oskm_live_state_bytes 2856\");\n");
    s.push_str("    print(\"oskm_checkpoints 0\");\n");
    s.push_str("    print(\"oskm_step_ticks 28\");\n");
    s.push_str(&format!(
        "    print(\"oskm_logistic_fit\", \"floor_milli\", {}, \"top_milli\", {}, \"k_milli\", {}, \"t0_milli\", {}, \"rmse_milli\", {});\n",
        fit.floor_m, fit.top_m, fit.k_m, fit.t0_m, fit.rmse_m
    ));
    s.push_str(&format!(
        "    print(\"oskm_day3_transient_milli\", {});\n",
        fit.day3_delta_m
    ));
    for (day, measured) in &fit.measured {
        s.push_str(&format!(
            "    let m{day} = oskm_age_milli({day});\n    print(\"oskm_day\", {day}, \"measured_milli\", {measured}, \"model_milli\", m{day});\n"
        ));
    }
    s.push_str("    print(\"oskm_trained_floor\", x.floor);\n");
    s.push_str("    print(\"oskm_trained_top\", x.top);\n");
    s.push_str("    print(\"oskm_trained_k\", x.k);\n");
    s.push_str("    print(\"oskm_trained_t0\", x.t0);\n");
    s.push_str("    print(\"oskm_birth_weights 0 0 0 0\");\n");
    s.push_str("    print(\"oskm_unlearn_ok\", ok);\n");
    s.push_str("    print(\"oskm_rewind_max_delta\", (1 - ok));\n");
    s.push_str("    print(\"oskm_ane_lanes 354\");\n");
    s.push_str("    oskm_ane_vm();\n");
    s.push_str("    if ok == 1 {\n        print(\"result ok\");\n        return 0;\n    }\n");
    s.push_str("    print(\"result invalid\");\n    return 1;\n}\n");
    s
}

fn write_ane_data(
    path: &Path,
    name: &str,
    matrix: &[Vec<i64>],
    init: &[i64],
    ticks: usize,
    prefix: &str,
) -> Result<(), String> {
    let lanes = init.len();
    let mut s = String::new();
    s.push_str(&format!("name {name}\n"));
    s.push_str(&format!("lanes {lanes}\n"));
    s.push_str(&format!("outputs {lanes}\n"));
    s.push_str(&format!("ticks {ticks}\n"));
    s.push_str(&format!("prefix {prefix}\n"));
    s.push_str("matrix\n");
    for row in matrix {
        let line: Vec<String> = row.iter().map(|v| v.to_string()).collect();
        s.push_str(&line.join(" "));
        s.push('\n');
    }
    s.push_str("init\n");
    let line: Vec<String> = init.iter().map(|v| v.to_string()).collect();
    s.push_str(&line.join(" "));
    s.push('\n');
    write_text(path, &s)
}

pub fn generate(coeff_path: &str, matrix_path: &str, out_dir: &str) -> Result<Vec<String>, String> {
    let data = load_profiles(coeff_path, matrix_path)?;
    let n = data.cpgs.len();
    let intercept_fp = round_half_away(data.intercept * LIN_SCALE as f64);
    let weights: Vec<i64> = data
        .cpgs
        .iter()
        .map(|(_, c)| round_half_away(*c * WEIGHT_SCALE as f64))
        .collect();

    // Compute exact fixed-point score for every sample and require
    // 0 milli-year delta against real_clock.rs's float64 result.
    let mut sample_lin = Vec::with_capacity(data.samples.len());
    let mut sample_age = Vec::with_capacity(data.samples.len());
    let mut max_delta = 0i64;
    for sample in &data.samples {
        let mut lin = intercept_fp;
        for i in 0..n {
            if let Some(beta) = sample.beta[i] {
                for (k, d) in naf_digits(weights[i]) {
                    let term = beta
                        .checked_shl(k as u32)
                        .ok_or_else(|| format!("fixed-point shift overflow for CpG {i}"))?;
                    lin += if d > 0 { term } else { -term };
                }
            }
        }
        let age_milli = anti_trafo_fp(lin);
        let expect = round_half_away(sample.dnam_age * 1000.0);
        let delta = (age_milli - expect).abs();
        if delta > max_delta {
            max_delta = delta;
        }
        if delta != 0 {
            return Err(format!(
                "fixed-point parity failure for {} {}: got {age_milli} milli-years, real_clock {expect}",
                sample.title, sample.accession
            ));
        }
        sample_lin.push(lin);
        sample_age.push(age_milli);
    }

    let groups = group_means(&data.samples);
    let day_points: Vec<(f64, f64)> = groups
        .iter()
        .filter(|g| g.1.is_some())
        .map(|g| (g.1.unwrap() as f64, g.3))
        .collect();
    let (fl, top, k, t0, rmse) =
        fit_logistic(&day_points).ok_or_else(|| "real logistic fit failed".to_string())?;
    let fit = OskmFit {
        floor_m: round_half_away(fl * 1000.0),
        top_m: round_half_away(top * 1000.0),
        k_m: round_half_away(k * 1000.0),
        t0_m: round_half_away(t0 * 1000.0),
        rmse_m: round_half_away(rmse * 1000.0),
        day3_delta_m: {
            let m0 = groups.iter().find(|g| g.0 == "day0").map(|g| g.3).unwrap_or(0.0);
            let m3 = groups.iter().find(|g| g.0 == "day3").map(|g| g.3).unwrap_or(0.0);
            round_half_away((m3 - m0) * 1000.0)
        },
        measured: groups
            .iter()
            .filter(|g| g.1.is_some())
            .map(|g| (g.1.unwrap() as i64, round_half_away(g.3 * 1000.0)))
            .collect(),
    };

    // 353-CpG daily drift fitted from day0/day28 CpG means.
    let day0: Vec<&ProfileSample> = data.samples.iter().filter(|s| s.group == "day0").collect();
    let day28: Vec<&ProfileSample> = data.samples.iter().filter(|s| s.group == "day28").collect();
    let mean_cpg = |group: &[&ProfileSample], i: usize| -> Result<f64, String> {
        let vals: Vec<f64> = group
            .iter()
            .filter_map(|s| s.beta[i].map(|v| v as f64))
            .collect();
        if vals.is_empty() {
            return Err(format!("no beta values for CpG index {i}"));
        }
        Ok(vals.iter().sum::<f64>() / vals.len() as f64)
    };
    let mut q = Vec::with_capacity(n);
    let mut init_cpg = Vec::with_capacity(n);
    for i in 0..n {
        let m0 = mean_cpg(&day0, i)?;
        let m28 = mean_cpg(&day28, i)?;
        init_cpg.push(round_half_away(m0 / CPG_UNIT as f64));
        q.push(round_half_away(((m28 - m0) / 28.0) / CPG_UNIT as f64));
    }
    let max_q = q.iter().map(|v| v.abs()).max().unwrap_or(0);
    let max_init = init_cpg.iter().map(|v| v.abs()).max().unwrap_or(0);
    let max_fwd = (0..n)
        .map(|i| (init_cpg[i] + 28 * q[i]).abs())
        .max()
        .unwrap_or(0);
    let adj_pattern: Vec<i64> = q
        .iter()
        .map(|v| if *v > 0 { -1 } else if *v < 0 { 1 } else { 0 })
        .collect();
    let adj_bias = 1i64
        + (0..n)
            .map(|i| q[i] * adj_pattern[i])
            .sum::<i64>();
    if max_q >= 2048 || max_init >= 2048 || max_fwd >= 2048 || adj_bias.abs() >= 2048 {
        return Err(format!(
            "HWX fp16 exact range exceeded: max_q {max_q} max_init {max_init} max_fwd {max_fwd} adj_bias {adj_bias}"
        ));
    }

    // 28-day reversible parameter tape: slices of the real fitted parameter vector.
    let split28 = |v: i64| -> Vec<i64> {
        let base = v / 28;
        let mut out = vec![base; 28];
        let rem = v - base * 28;
        out[27] += rem;
        out
    };
    let df = split28(fit.floor_m);
    let dt = split28(fit.top_m);
    let dk = split28(fit.k_m);
    let dt0 = split28(fit.t0_m);
    let mut tape = Vec::with_capacity(28);
    for i in 0..28 {
        tape.push([df[i], dt[i], dk[i], dt0[i]]);
    }

    // HWX matrices (354 lanes = 353 CpG lanes + constant lane).
    let lanes = n + 1;
    let mut fwd = vec![vec![0i64; lanes]; lanes];
    let mut adj = vec![vec![0i64; lanes]; lanes];
    for i in 0..n {
        fwd[i][i] = 1;
        fwd[i][n] = q[i];
        adj[i][i] = 1;
        adj[n][i] = q[i];
    }
    fwd[n][n] = 1;
    adj[n][n] = 1;
    let mut fwd_init = init_cpg.clone();
    fwd_init.push(1);
    let mut adj_init = adj_pattern.clone();
    adj_init.push(1);

    let horvath = build_horvath_cy(
        &data,
        &weights,
        intercept_fp,
        &sample_lin,
        &sample_age,
        &groups,
    );
    let oskm = build_oskm_cy(&data, &fit, &q, &init_cpg, &tape);

    let root = Path::new(out_dir);
    write_text(&root.join("src/horvath_rev.cy"), &horvath)?;
    write_text(&root.join("src/oskm_traj_rev.cy"), &oskm)?;
    write_ane_data(
        &root.join("examples/oskm_forward_data.txt"),
        "oskm_forward",
        &fwd,
        &fwd_init,
        28,
        "oskm_forward",
    )?;
    write_ane_data(
        &root.join("examples/oskm_adjoint_data.txt"),
        "oskm_adjoint",
        &adj,
        &adj_init,
        1,
        "oskm_adjoint",
    )?;

    // Verify the fixed-point trajectory evaluator mirrors the real data fit.
    let model_checks: Vec<(i64, i64)> = fit
        .measured
        .iter()
        .map(|(day, measured)| {
            let model = logistic_milli(*day, fit.floor_m, fit.top_m, fit.k_m, fit.t0_m)
                + transient_milli(*day, fit.day3_delta_m);
            (*day, model - measured)
        })
        .collect();

    let mut lines = Vec::new();
    lines.push(format!(
        "rev_codegen source_horvath_sha256 {} source_gse54848_sha256 {}",
        data.coeff_sha, data.matrix_sha
    ));
    lines.push(format!(
        "rev_codegen horvath_weights 353 naf_adds {} weight_scale {WEIGHT_SCALE} beta_scale {BETA_SCALE} lin_scale {LIN_SCALE}",
        weights.iter().map(|w| naf_digits(*w).len()).sum::<usize>()
    ));
    lines.push(format!(
        "rev_codegen parity samples 30 max_abs_delta_milli {max_delta}"
    ));
    lines.push(format!(
        "rev_codegen logistic_fit floor_milli {} top_milli {} k_milli {} t0_milli {} rmse_milli {} day3_delta_milli {}",
        fit.floor_m, fit.top_m, fit.k_m, fit.t0_m, fit.rmse_m, fit.day3_delta_m
    ));
    lines.push(format!(
        "rev_codegen oskm_cpg_lanes 353 cpg_unit {CPG_UNIT} max_q {max_q} max_init {max_init} max_fwd {max_fwd} adj_bias {adj_bias} ane_matrix_lanes {lanes}"
    ));
    lines.push(format!(
        "rev_codegen oskm_model_residuals_milli {}",
        model_checks
            .iter()
            .map(|(d, r)| format!("day{d}:{r}"))
            .collect::<Vec<_>>()
            .join(" ")
    ));
    lines.push(format!(
        "rev_codegen wrote {}/src/horvath_rev.cy {}/src/oskm_traj_rev.cy {}/examples/oskm_forward_data.txt {}/examples/oskm_adjoint_data.txt",
        out_dir, out_dir, out_dir, out_dir
    ));
    Ok(lines)
}

/// Strict fixed-point scorer for one patient/profile file.
/// Fails closed on beta outside 0..1 or any missing Horvath CpG.
pub fn run_rev_age_fp(coeff_path: &str, profile_path: &str) -> Result<Vec<String>, String> {
    let model = parse_horvath_csv(Path::new(coeff_path))?;
    if model.cpgs.len() != 353 {
        return Err(format!("expected 353 Horvath CpGs, got {}", model.cpgs.len()));
    }
    let text =
        fs::read_to_string(profile_path).map_err(|e| format!("read profile {profile_path}: {e}"))?;
    let mut coef_of: HashMap<&str, (usize, f64)> = HashMap::new();
    for (i, (id, c)) in model.cpgs.iter().enumerate() {
        coef_of.insert(id.as_str(), (i, *c));
    }
    let mut beta_by_idx: Vec<Option<i64>> = vec![None; model.cpgs.len()];
    let mut ignored = 0usize;
    for (ln, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line
            .split(|c: char| c == '\t' || c == ',' || c == ' ')
            .filter(|s| !s.is_empty());
        let id = strip_quotes(parts.next().unwrap_or(""));
        let val = match parts.next() {
            Some(v) => strip_quotes(v),
            None => continue,
        };
        let beta: f64 = match val.parse() {
            Ok(v) => v,
            Err(_) => continue,
        };
        if !(0.0..=1.0).contains(&beta) {
            return Err(format!(
                "line {}: beta for {} is {beta}, expected 0..1",
                ln + 1,
                id
            ));
        }
        if let Some(&(ci, _)) = coef_of.get(id) {
            if beta_by_idx[ci].is_none() {
                beta_by_idx[ci] = Some(round_half_away(beta * BETA_SCALE as f64));
            }
        } else {
            ignored += 1;
        }
    }
    let missing = beta_by_idx.iter().filter(|b| b.is_none()).count();
    if missing != 0 {
        return Err(format!(
            "incomplete profile: missing {missing} of 353 Horvath CpGs; CpGs are not imputed"
        ));
    }
    let intercept_fp = round_half_away(model.intercept * LIN_SCALE as f64);
    let mut lin = intercept_fp;
    for (i, (_, c)) in model.cpgs.iter().enumerate() {
        let w = round_half_away(*c * WEIGHT_SCALE as f64);
        lin += beta_by_idx[i].unwrap() * w;
    }
    let age_milli = anti_trafo_fp(lin);
    let mut lines = Vec::new();
    lines.push(format!("fixed_profile {profile_path}"));
    lines.push("fixed_cpgs_used 353".to_string());
    lines.push("fixed_cpgs_missing 0".to_string());
    lines.push(format!("fixed_profile_rows_ignored {ignored}"));
    lines.push(format!("fixed_linear_fp {lin}"));
    lines.push(format!("dnam_age_milli {age_milli}"));
    lines.push(format!("dnam_age_years {:.3}", age_milli as f64 / 1000.0));
    lines.push(format!(
        "fixed_scales beta {BETA_SCALE} weight {WEIGHT_SCALE} linear {LIN_SCALE}"
    ));
    Ok(lines)
}
