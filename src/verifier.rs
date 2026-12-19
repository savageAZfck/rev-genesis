//! Three-plane parity and safety-invariant certificate checker.
//!
//! Planes: Coyote VM (`coyote-apple run --cpu`), direct Apple Neural
//! Engine (`tools/ane_cell` via e5rt/HWX), and the Rust host reference.
//! The checker also audits every kernel's safety invariants over its
//! full trajectory and binds the coyote-apple proof certificates into a
//! deterministic, SHA-256-sealed `cell.certificate.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::state_encoder::{epi_step, initial_cpg};
use crate::systemic_tensor::{kernel_initial_28, systemic_pulse_step};

pub const KERNELS: [&str; 8] = [
    "epigenome_ane",
    "grn_rewind",
    "teratoma_gate",
    "ligand_screen",
    "senolytic_clear",
    "systemic_step",
    "organ_invariants",
    "protocol_solver",
];

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
    0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
    0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
    0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
    0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
    0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
    0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
    0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
    0xc67178f2,
];

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    let mut off = 0;
    while off < msg.len() {
        let mut w = [0u32; 64];
        let mut i = 0;
        while i < 16 {
            let b = &msg[off + i * 4..off + i * 4 + 4];
            w[i] = u32::from_be_bytes([b[0], b[1], b[2], b[3]]);
            i += 1;
        }
        while i < 64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
            i += 1;
        }
        let mut a = h[0];
        let mut b = h[1];
        let mut c = h[2];
        let mut d = h[3];
        let mut e = h[4];
        let mut f = h[5];
        let mut g = h[6];
        let mut hh = h[7];
        let mut i = 0;
        while i < 64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
            i += 1;
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
        off += 64;
    }
    let mut out = String::with_capacity(64);
    let mut i = 0;
    while i < 8 {
        out.push_str(&format!("{:08x}", h[i]));
        i += 1;
    }
    out
}

pub struct VerifyOptions<'a> {
    pub logs: &'a Path,
    pub certs: Option<&'a Path>,
    pub kernels: &'a Path,
    pub out: &'a Path,
}

fn read_lines(path: &Path) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    Ok(text.lines().map(|s| s.to_string()).collect())
}

fn find_kv(lines: &[String], key: &str) -> Option<String> {
    for l in lines {
        let mut it = l.split_whitespace();
        if it.next() == Some(key) {
            let rest: Vec<&str> = it.collect();
            if !rest.is_empty() {
                return Some(rest.join(" "));
            }
        }
    }
    None
}

fn require_kv(lines: &[String], key: &str, want: &str) -> Result<(), String> {
    match find_kv(lines, key) {
        Some(v) if v == want => Ok(()),
        Some(v) => Err(format!("{key} = '{v}', expected '{want}'")),
        None => Err(format!("missing '{key}'")),
    }
}

fn get_i64(lines: &[String], key: &str) -> Result<i64, String> {
    let v = find_kv(lines, key).ok_or_else(|| format!("missing '{key}'"))?;
    v.split_whitespace()
        .next()
        .unwrap_or("")
        .parse::<i64>()
        .map_err(|_| format!("{key}: not an integer: '{v}'"))
}

fn parse_indexed(lines: &[String], prefix: &str) -> Result<BTreeMap<i64, i64>, String> {
    let mut out = BTreeMap::new();
    for l in lines {
        let p: Vec<&str> = l.split_whitespace().collect();
        if p.len() >= 3 && p[0] == prefix {
            let i: i64 = p[1]
                .parse()
                .map_err(|_| format!("{prefix}: bad index '{}'", p[1]))?;
            let v: i64 = p[2]
                .parse()
                .map_err(|_| format!("{prefix}: bad value '{}'", p[2]))?;
            out.insert(i, v);
        }
    }
    Ok(out)
}

fn map_digest(m: &BTreeMap<i64, i64>) -> String {
    let mut s = String::new();
    let mut first = true;
    for (k, v) in m {
        if !first {
            s.push(',');
        }
        first = false;
        s.push_str(&format!("{k}:{v}"));
    }
    sha256_hex(s.as_bytes())
}

fn check_parity(
    name: &str,
    vm: &BTreeMap<i64, i64>,
    ane: &BTreeMap<i64, i64>,
    host: &BTreeMap<i64, i64>,
    lanes: usize,
) -> Result<String, String> {
    if vm.len() != lanes {
        return Err(format!(
            "{name}: VM has {} lanes, expected {lanes}",
            vm.len()
        ));
    }
    if ane.len() != lanes {
        return Err(format!(
            "{name}: ANE has {} lanes, expected {lanes}",
            ane.len()
        ));
    }
    if host != vm {
        return Err(format!("{name}: Rust host != Coyote VM"));
    }
    if ane != vm {
        let mut detail = String::new();
        for (k, v) in vm {
            if ane.get(k) != Some(v) {
                detail.push_str(&format!(" lane {k}: vm={v} ane={:?}", ane.get(k)));
            }
        }
        return Err(format!("{name}: ANE != Coyote VM;{detail}"));
    }
    Ok(format!(
        "PASS parity {name}: VM == ANE(e5rt) == Rust host, {lanes} lanes bit-exact vm_sha256={} ane_sha256={} host_sha256={}",
        map_digest(vm),
        map_digest(ane),
        map_digest(host)
    ))
}

fn check_grn(lines: &[String]) -> Result<(), String> {
    for (k, v) in [
        ("result", "ok"),
        ("partial_window_held", "1"),
        ("recovered", "1"),
        ("uncall_rewind", "1"),
        ("rewind_max_delta", "0"),
    ] {
        require_kv(lines, k, v)?;
    }
    let age_i = get_i64(lines, "age_initial")?;
    let age_f = get_i64(lines, "age_final")?;
    if !(age_f < age_i && age_f <= 400) {
        return Err(format!("grn_rewind: age {age_i} -> {age_f} not in window"));
    }
    if get_i64(lines, "somatic_min")? < 450 {
        return Err("grn_rewind: somatic identity below floor".to_string());
    }
    if get_i64(lines, "p53_min")? < 320 {
        return Err("grn_rewind: p53 below floor".to_string());
    }
    if get_i64(lines, "stress_max")? > 400 {
        return Err("grn_rewind: stress above ceiling".to_string());
    }
    if get_i64(lines, "oskm_peak")? > 350 {
        return Err("grn_rewind: OSKM peak above ceiling".to_string());
    }
    let mut ticks = 0;
    for l in lines {
        let p: Vec<&str> = l.split_whitespace().collect();
        if p.len() == 10 && p[0] == "trace" {
            let v: Vec<i64> = p[1..]
                .iter()
                .map(|x| x.parse::<i64>().map_err(|_| "grn trace parse".to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            let (o, s, k, m, somatic, p53, stress, age) =
                (v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8]);
            if o < 0 || s < 0 || k < 0 || m < 0 {
                return Err("grn_rewind: negative factor".to_string());
            }
            if o > 350 || s > 350 || k > 350 || m > 350 {
                return Err("grn_rewind: OSKM crossed pluripotency ceiling".to_string());
            }
            if somatic < 450 || p53 < 320 || stress > 400 || age < 0 || age > 1000 {
                return Err("grn_rewind: trajectory invariant violated".to_string());
            }
            ticks += 1;
        }
    }
    if ticks != 72 {
        return Err(format!("grn_rewind: expected 72 trace ticks, got {ticks}"));
    }
    Ok(())
}

fn check_teratoma(lines: &[String]) -> Result<(), String> {
    for (k, v) in [
        ("result", "ok"),
        ("gate_violations", "0"),
        ("safe", "1"),
        ("teratoma_boundary_held", "1"),
        ("recovered", "1"),
        ("rewind_max_delta", "0"),
    ] {
        require_kv(lines, k, v)?;
    }
    let mut ticks = 0;
    for l in lines {
        let p: Vec<&str> = l.split_whitespace().collect();
        if p.len() == 11 && p[0] == "gate_tick" {
            let v: Vec<i64> = p[2..]
                .iter()
                .map(|x| x.parse::<i64>().map_err(|_| "gate trace parse".to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            let (ok, somatic, o, s, k, m, p53, stress, age) =
                (v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7], v[8]);
            if ok != 1
                || somatic < 450
                || p53 < 320
                || stress > 400
                || age < 0
                || age > 1000
                || o > 300
                || s > 300
                || k > 300
                || m > 300
            {
                return Err(format!("teratoma_gate: invariant failed at tick {}", p[1]));
            }
            ticks += 1;
        }
    }
    if ticks != 48 {
        return Err(format!("teratoma_gate: expected 48 ticks, got {ticks}"));
    }
    Ok(())
}

fn check_ligand(lines: &[String]) -> Result<(), String> {
    for (k, v) in [
        ("result", "ok"),
        ("dose_roundtrip", "1"),
        ("dose_rewind_max_delta", "0"),
        ("uncall_rewind", "1"),
    ] {
        require_kv(lines, k, v)?;
    }
    require_kv(lines, "screen_candidates", "6")?;
    if get_i64(lines, "screen_best_score")? <= 0 {
        return Err("ligand_screen: non-positive best score".to_string());
    }
    if get_i64(lines, "screen_best_index")? < 0 {
        return Err("ligand_screen: bad best index".to_string());
    }
    Ok(())
}

fn check_senolytic(lines: &[String]) -> Result<(), String> {
    for (k, v) in [
        ("result", "ok"),
        ("clear_violations", "0"),
        ("clearance_gate_held", "1"),
        ("recovered", "1"),
        ("rewind_max_delta", "0"),
    ] {
        require_kv(lines, k, v)?;
    }
    if get_i64(lines, "senescent_cleared")? <= 0 {
        return Err("senolytic_clear: no senescent clearance".to_string());
    }
    if get_i64(lines, "integrity_min")? < 500 {
        return Err("senolytic_clear: tissue integrity below floor".to_string());
    }
    let mut ticks = 0;
    for l in lines {
        let p: Vec<&str> = l.split_whitespace().collect();
        if p.len() == 8 && p[0] == "clear_tick" {
            let v: Vec<i64> = p[2..]
                .iter()
                .map(|x| x.parse::<i64>().map_err(|_| "clear trace parse".to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            let (ok, sen, sasp, integrity, p16, p21) = (v[0], v[1], v[2], v[3], v[4], v[5]);
            if ok != 1 || sen < 0 || sasp < 0 || integrity < 500 || p16 < 0 || p21 < 0 {
                return Err(format!("senolytic_clear: tick {} invariant failed", p[1]));
            }
            ticks += 1;
        }
    }
    if ticks != 48 {
        return Err(format!("senolytic_clear: expected 48 ticks, got {ticks}"));
    }
    Ok(())
}

fn check_systemic(lines: &[String]) -> Result<(), String> {
    for (k, v) in [
        ("result", "ok"),
        ("systemic_target_reached", "1"),
        ("systemic_safe", "1"),
        ("recovered", "1"),
        ("rewind_max_delta", "0"),
    ] {
        require_kv(lines, k, v)?;
    }
    let init = kernel_initial_28();
    let mut ticks = 0;
    let mut last: Option<Vec<i64>> = None;
    for l in lines {
        let p: Vec<&str> = l.split_whitespace().collect();
        if p.len() == 30 && p[0] == "sys_tick" {
            let v: Vec<i64> = p[2..]
                .iter()
                .map(|x| x.parse::<i64>().map_err(|_| "sys trace parse".to_string()))
                .collect::<Result<Vec<_>, _>>()?;
            if v.len() != 28 {
                return Err("systemic_step: trace lane count".to_string());
            }
            for (i, val) in v.iter().enumerate() {
                if *val < 0 || *val > 1000 {
                    return Err(format!(
                        "systemic_step: tick {} lane {i} value {val} out of bounds",
                        p[1]
                    ));
                }
            }
            last = Some(v);
            ticks += 1;
        }
    }
    if ticks != 48 {
        return Err(format!("systemic_step: expected 48 ticks, got {ticks}"));
    }
    let x = last.ok_or_else(|| "systemic_step: no trace".to_string())?;
    for i in 0..8 {
        if x[i] > 260 {
            return Err(format!("systemic_step: tissue {i} age {} > 260", x[i]));
        }
        if x[16 + i] > 40 {
            return Err(format!(
                "systemic_step: tissue {i} senescence {} > 40",
                x[16 + i]
            ));
        }
        if x[8 + i] < init[8 + i] {
            return Err(format!(
                "systemic_step: tissue {i} stem pool {} depleted below {}",
                x[8 + i],
                init[8 + i]
            ));
        }
    }
    if x[24] > 80 || x[25] > 220 || x[26] < 600 || x[27] > 200 {
        return Err("systemic_step: systemic factor target missed".to_string());
    }
    Ok(())
}

fn check_organ(lines: &[String]) -> Result<(), String> {
    for (k, v) in [
        ("result", "ok"),
        ("inv_violations", "0"),
        ("organ_gate_held", "true"),
        ("inv_postmitotic_cycle_entries", "0"),
        ("inv_teratoma_risk", "0"),
        ("inv_depletion_events", "0"),
        ("inv_hyperplasia_events", "0"),
    ] {
        require_kv(lines, k, v)?;
    }
    let mut seen = 0;
    for l in lines {
        let p: Vec<&str> = l.split_whitespace().collect();
        if p.len() == 4 && p[0] == "organ_result" {
            let id: i64 = p[1].parse().map_err(|_| "organ_result id".to_string())?;
            let bad: i64 = p[2].parse().map_err(|_| "organ_result bad".to_string())?;
            let pm: i64 = p[3].parse().map_err(|_| "organ_result pm".to_string())?;
            if bad != 0 {
                return Err(format!("organ_invariants: tissue {id} has {bad} violations"));
            }
            let expect_pm = if id == 3 || id == 4 { 1 } else { 0 };
            if pm != expect_pm {
                return Err(format!("organ_invariants: tissue {id} post-mitotic flag"));
            }
            seen += 1;
        }
    }
    if seen != 8 {
        return Err(format!("organ_invariants: expected 8 tissues, got {seen}"));
    }
    Ok(())
}

fn check_protocol(lines: &[String]) -> Result<(), String> {
    for (k, v) in [
        ("result", "ok"),
        ("solver_target_reached", "1"),
        ("solver_rewind", "1"),
        ("solver_rewind_max_delta", "0"),
        ("solver_backward_exact", "1"),
        ("solver_staggered", "1"),
        ("solver_pillars", "4"),
        ("solver_candidates", "4"),
    ] {
        require_kv(lines, k, v)?;
    }
    let age = get_i64(lines, "solver_age_final")?;
    if age > 260 {
        return Err(format!("protocol_solver: age {age} > 260"));
    }
    let mut cands = 0;
    for l in lines {
        if l.split_whitespace().next() == Some("solver_candidate") {
            cands += 1;
        }
    }
    if cands != 4 {
        return Err(format!("protocol_solver: expected 4 candidates, got {cands}"));
    }
    Ok(())
}

fn check_cert_file(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    if !text.contains("\"cert_sha256\"") {
        return Err(format!("{}: no cert_sha256", path.display()));
    }
    if !text.contains("\"compiles\"") {
        return Err(format!("{}: no compiles claim", path.display()));
    }
    if text.contains("\"held\": false") || text.contains("\"held\":false") {
        return Err(format!("{}: a claim is not held", path.display()));
    }
    if !text.contains("\"held\": true") && !text.contains("\"held\":true") {
        return Err(format!("{}: no held claim", path.display()));
    }
    Ok(sha256_hex(&bytes))
}

fn host_epi_expected() -> BTreeMap<i64, i64> {
    let mut x = initial_cpg();
    let mut t = 0;
    while t < 32 {
        x = epi_step(&x);
        t += 1;
    }
    let mut m = BTreeMap::new();
    let mut i = 0;
    while i < 16 {
        m.insert(i as i64, x[i]);
        i += 1;
    }
    m
}

fn host_sys_expected() -> BTreeMap<i64, i64> {
    let mut x = kernel_initial_28();
    let mut t = 0;
    while t < 4 {
        x = systemic_pulse_step(&x);
        t += 1;
    }
    let mut m = BTreeMap::new();
    let mut i = 0;
    while i < 28 {
        m.insert(i as i64, x[i]);
        i += 1;
    }
    m
}

pub fn verify(opts: &VerifyOptions) -> Result<Vec<String>, String> {
    let mut pass_lines = Vec::new();

    let epi_vm = parse_indexed(&read_lines(&opts.logs.join("epigenome_vm.log"))?, "cpg_final")?;
    let epi_ane = parse_indexed(&read_lines(&opts.logs.join("ane_epigenome.log"))?, "cpg_final")?;
    let epi_host = host_epi_expected();
    pass_lines.push(check_parity("epigenome", &epi_vm, &epi_ane, &epi_host, 16)?);

    let sys_vm = parse_indexed(&read_lines(&opts.logs.join("systemic_step.log"))?, "sys_probe")?;
    let sys_ane = parse_indexed(&read_lines(&opts.logs.join("ane_systemic.log"))?, "sys_probe")?;
    let sys_host = host_sys_expected();
    pass_lines.push(check_parity("systemic", &sys_vm, &sys_ane, &sys_host, 28)?);

    check_grn(&read_lines(&opts.logs.join("grn_rewind.log"))?)?;
    pass_lines.push("PASS safety grn_rewind: partial window held, rewound exact".to_string());

    check_teratoma(&read_lines(&opts.logs.join("teratoma_gate.log"))?)?;
    pass_lines.push("PASS safety teratoma_gate: 48 ticks zero violations".to_string());

    check_ligand(&read_lines(&opts.logs.join("ligand_screen.log"))?)?;
    pass_lines.push("PASS safety ligand_screen: screened 6 candidates, roundtrip exact".to_string());

    check_senolytic(&read_lines(&opts.logs.join("senolytic_clear.log"))?)?;
    pass_lines.push("PASS safety senolytic_clear: clearance gate held, integrity floor held".to_string());

    check_systemic(&read_lines(&opts.logs.join("systemic_step.log"))?)?;
    pass_lines.push("PASS safety systemic_step: 48-tick 40->20 target reached, all markers in bounds".to_string());

    check_organ(&read_lines(&opts.logs.join("organ_invariants.log"))?)?;
    pass_lines.push("PASS safety organ_invariants: 8 tissues, 0 post-mitotic cycle entries, 0 teratoma risk".to_string());

    check_protocol(&read_lines(&opts.logs.join("protocol_solver.log"))?)?;
    pass_lines.push("PASS safety protocol_solver: staggered 4-pillar regimen reaches age-20 basin, rewinds exact".to_string());

    // Proof certificates from coyote-apple (certify) and kernel sources.
    let mut proofs = Vec::new();
    if let Some(dir) = opts.certs {
        for k in KERNELS {
            let p = dir.join(format!("{k}.cert.json"));
            let digest = check_cert_file(&p)?;
            proofs.push((k, digest));
            pass_lines.push(format!("PASS proof {k}: certificate claims held"));
        }
    }

    let mut programs = Vec::new();
    for k in KERNELS {
        let p = opts.kernels.join(format!("{k}.cy"));
        let bytes = fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
        programs.push((k, sha256_hex(&bytes)));
    }

    let mut body = String::new();
    body.push_str("{\n  \"engine\": \"rev-genesis\",\n  \"verdict\": \"pass\",\n");
    body.push_str("  \"parity\": {\n");
    body.push_str(&format!(
        "    \"epigenome\": {{\"lanes\": 16, \"match\": true, \"vm_sha256\": \"{}\", \"ane_sha256\": \"{}\", \"host_sha256\": \"{}\"}},\n",
        map_digest(&epi_vm),
        map_digest(&epi_ane),
        map_digest(&epi_host)
    ));
    body.push_str(&format!(
        "    \"systemic\": {{\"lanes\": 28, \"match\": true, \"vm_sha256\": \"{}\", \"ane_sha256\": \"{}\", \"host_sha256\": \"{}\"}}\n",
        map_digest(&sys_vm),
        map_digest(&sys_ane),
        map_digest(&sys_host)
    ));
    body.push_str("  },\n");
    body.push_str("  \"safety\": {\n");
    let checks = [
        "grn_rewind",
        "teratoma_gate",
        "ligand_screen",
        "senolytic_clear",
        "systemic_step",
        "organ_invariants",
        "protocol_solver",
    ];
    let mut i = 0;
    while i < checks.len() {
        body.push_str(&format!("    \"{}\": \"pass\"", checks[i]));
        if i + 1 < checks.len() {
            body.push(',');
        }
        body.push('\n');
        i += 1;
    }
    body.push_str("  },\n");
    body.push_str("  \"proofs\": {\n");
    let mut j = 0;
    while j < proofs.len() {
        body.push_str(&format!(
            "    \"{}\": \"{}\"",
            proofs[j].0, proofs[j].1
        ));
        if j + 1 < proofs.len() {
            body.push(',');
        }
        body.push('\n');
        j += 1;
    }
    body.push_str("  },\n");
    body.push_str("  \"programs\": {\n");
    let mut m = 0;
    while m < programs.len() {
        body.push_str(&format!(
            "    \"kernels/{}.cy\": \"{}\"",
            programs[m].0, programs[m].1
        ));
        if m + 1 < programs.len() {
            body.push(',');
        }
        body.push('\n');
        m += 1;
    }
    body.push_str("  },\n");
    let digest = sha256_hex(body.as_bytes());
    body.push_str(&format!("  \"cert_sha256\": \"{}\"\n}}\n", digest));

    if let Some(parent) = opts.out.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
        }
    }
    fs::write(opts.out, body.as_bytes())
        .map_err(|e| format!("write {}: {e}", opts.out.display()))?;
    pass_lines.push(format!(
        "PASS certificate {} cert_sha256={}",
        opts.out.display(),
        digest
    ));
    Ok(pass_lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }
}
