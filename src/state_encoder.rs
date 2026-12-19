//! Fixed-point encoder for single-cell CpG / transcriptome profiles.
//!
//! Input values are decimal numbers with at most three fractional digits.
//! Quantization is exact integer milli-units (scale 1000): no floating
//! point arithmetic is used anywhere on the encode path.

pub const SCALE: i64 = 1000;
pub const CPG_COUNT: usize = 16;
pub const GRN_COUNT: usize = 8;
pub const GRN_NAMES: [&str; GRN_COUNT] = [
    "o", "s", "k", "m", "somatic", "p53", "stress", "age",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CellProfile {
    pub cpg: [i64; CPG_COUNT],
    pub grn: [i64; GRN_COUNT],
}

/// Parse a decimal string into exact fixed-point milli-units.
/// Rejects exponents, fractions longer than three digits, and junk.
pub fn parse_fixed(s: &str) -> Result<i64, String> {
    let s = s.trim();
    if s.is_empty() {
        return Err("empty number".to_string());
    }
    let mut chars = s.chars().peekable();
    let neg = match chars.peek() {
        Some('-') => {
            chars.next();
            true
        }
        Some('+') => {
            chars.next();
            false
        }
        _ => false,
    };
    let mut whole: i64 = 0;
    let mut frac: i64 = 0;
    let mut frac_digits = 0usize;
    let mut saw_digit = false;
    while let Some(&c) = chars.peek() {
        if c.is_ascii_digit() {
            saw_digit = true;
            whole = whole
                .checked_mul(10)
                .and_then(|v| v.checked_add((c as u8 - b'0') as i64))
                .ok_or_else(|| format!("number overflow: {s}"))?;
            chars.next();
        } else {
            break;
        }
    }
    if let Some(&'.') = chars.peek() {
        chars.next();
        while let Some(&c) = chars.peek() {
            if !c.is_ascii_digit() {
                return Err(format!("bad decimal digit in: {s}"));
            }
            if frac_digits >= 3 {
                return Err(format!("more than 3 fractional digits: {s}"));
            }
            frac = frac * 10 + (c as u8 - b'0') as i64;
            frac_digits += 1;
            saw_digit = true;
            chars.next();
        }
    }
    if chars.next().is_some() {
        return Err(format!("trailing characters in number: {s}"));
    }
    if !saw_digit {
        return Err(format!("not a number: {s}"));
    }
    while frac_digits < 3 {
        frac *= 10;
        frac_digits += 1;
    }
    let value = whole
        .checked_mul(SCALE)
        .and_then(|v| v.checked_add(frac))
        .ok_or_else(|| format!("number overflow: {s}"))?;
    if neg {
        Ok(-value)
    } else {
        Ok(value)
    }
}

pub fn initial_cpg() -> [i64; CPG_COUNT] {
    [
        18, -14, 11, -9, 7, -6, 5, -4, 3, -2, 2, -1, 1, 0, -1, 1,
    ]
}

pub fn initial_grn() -> [i64; GRN_COUNT] {
    [120, 110, 100, 90, 640, 480, 160, 780]
}

/// Host reference for one epigenome remodeling tick.
/// Must match `epi_step` in kernels/epigenome_ane.cy.
pub fn epi_step(state: &[i64; CPG_COUNT]) -> [i64; CPG_COUNT] {
    let mut x = *state;
    let mut p = 0;
    while p < 8 {
        let i = 2 * p;
        let j = i + 1;
        x[i] += x[j];
        x[j] -= x[i];
        p += 1;
    }
    let mut p = 0;
    while p < 8 {
        let i = (2 * p + 1) % CPG_COUNT;
        let j = (i + 1) % CPG_COUNT;
        x[i] += x[j];
        x[j] -= x[i];
        p += 1;
    }
    x
}

pub fn epi_clock(state: &[i64; CPG_COUNT]) -> i64 {
    let weights: [i64; CPG_COUNT] = [
        64, 34, 21, 13, 8, 5, 3, 2, -2, -3, -5, -8, -13, -21, -34, -64,
    ];
    let mut acc = 0i64;
    let mut i = 0;
    while i < CPG_COUNT {
        acc += state[i] * weights[i];
        i += 1;
    }
    acc
}

fn grn_index(name: &str) -> Option<usize> {
    let mut i = 0;
    while i < GRN_COUNT {
        if GRN_NAMES[i] == name {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// Parse a profile file with `cpg <index> <value>` and
/// `factor <name> <value>` lines (decimal values, quantized to 1/1000).
pub fn parse_profile(text: &str) -> Result<CellProfile, String> {
    let mut cpg = [0i64; CPG_COUNT];
    let mut grn = [0i64; GRN_COUNT];
    let mut seen_cpg = [false; CPG_COUNT];
    let mut seen_grn = [false; GRN_COUNT];
    for (ln, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        match f[0] {
            "profile" => {}
            "cpg" => {
                if f.len() != 3 {
                    return Err(format!("line {}: cpg needs <index> <value>", ln + 1));
                }
                let idx: usize = f[1]
                    .parse()
                    .map_err(|_| format!("line {}: bad CpG index {}", ln + 1, f[1]))?;
                if idx >= CPG_COUNT {
                    return Err(format!("line {}: CpG index {idx} out of range", ln + 1));
                }
                if seen_cpg[idx] {
                    return Err(format!("line {}: duplicate CpG index {idx}", ln + 1));
                }
                let v = parse_fixed(f[2]).map_err(|e| format!("line {}: {e}", ln + 1))?;
                if v < -2000 || v > 2000 {
                    return Err(format!(
                        "line {}: CpG deviation {} outside [-2.0, 2.0]",
                        ln + 1,
                        f[2]
                    ));
                }
                cpg[idx] = v;
                seen_cpg[idx] = true;
            }
            "factor" => {
                if f.len() != 3 {
                    return Err(format!("line {}: factor needs <name> <value>", ln + 1));
                }
                let idx = grn_index(f[1])
                    .ok_or_else(|| format!("line {}: unknown factor {}", ln + 1, f[1]))?;
                if seen_grn[idx] {
                    return Err(format!("line {}: duplicate factor {}", ln + 1, f[1]));
                }
                let v = parse_fixed(f[2]).map_err(|e| format!("line {}: {e}", ln + 1))?;
                if v < 0 || v > 1000 {
                    return Err(format!(
                        "line {}: factor {} = {} outside 0..1000 permille",
                        ln + 1,
                        f[1],
                        v
                    ));
                }
                grn[idx] = v;
                seen_grn[idx] = true;
            }
            other => {
                return Err(format!("line {}: unknown record '{other}'", ln + 1));
            }
        }
    }
    let mut i = 0;
    while i < CPG_COUNT {
        if !seen_cpg[i] {
            return Err(format!("missing cpg {i}"));
        }
        i += 1;
    }
    let mut i = 0;
    while i < GRN_COUNT {
        if !seen_grn[i] {
            return Err(format!("missing factor {}", GRN_NAMES[i]));
        }
        i += 1;
    }
    Ok(CellProfile { cpg, grn })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_point_is_exact() {
        assert_eq!(parse_fixed("0.018").unwrap(), 18);
        assert_eq!(parse_fixed("-0.014").unwrap(), -14);
        assert_eq!(parse_fixed("1.5").unwrap(), 1500);
        assert_eq!(parse_fixed("0").unwrap(), 0);
        assert!(parse_fixed("0.0001").is_err());
        assert!(parse_fixed("1e3").is_err());
        assert!(parse_fixed("abc").is_err());
    }

    #[test]
    fn epi_rewind_identity() {
        let mut x = initial_cpg();
        let inv = x;
        for _ in 0..32 {
            x = epi_step(&x);
        }
        // Host inverse of epi_step: reverse matching B then A.
        for _ in 0..32 {
            let mut y = x;
            // inverse of matching B (i,j): b += a; a -= b in reverse order
            let mut p = 7;
            loop {
                let i = (2 * p + 1) % CPG_COUNT;
                let j = (i + 1) % CPG_COUNT;
                y[j] += y[i];
                y[i] -= y[j];
                if p == 0 {
                    break;
                }
                p -= 1;
            }
            let mut p = 7;
            loop {
                let i = 2 * p;
                let j = i + 1;
                y[j] += y[i];
                y[i] -= y[j];
                if p == 0 {
                    break;
                }
                p -= 1;
            }
            x = y;
        }
        assert_eq!(x, inv);
    }
}
