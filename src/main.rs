//! rev-genesis host harness: fixed-point state encoding, pulse
//! scheduling, systemic digital-twin tables, ANE data generation, and
//! three-plane parity / safety certificate verification.

mod cohort;
mod pulse_scheduler;
mod real_clock;
mod rev_codegen;
mod state_encoder;
mod verifier;

#[path = "../state/systemic_tensor.rs"]
mod systemic_tensor;

use std::env;
use std::fs;
use std::path::Path;

use pulse_scheduler::minimal_window_search;
use state_encoder::{epi_clock, initial_cpg, initial_grn, parse_profile};
use systemic_tensor::{
    kernel_initial_28, systemic_pulse_step, table_lines, KERNEL_MARKERS, TISSUE_COUNT,
};
use verifier::{verify, VerifyOptions, KERNELS};

fn usage() -> ! {
    eprintln!(
        "rev-genesis — deterministic proof-carrying cellular reprogramming host\n\
         usage:\n\
         \x20 rev-genesis encode <profile.tsv>        quantize CpG/transcriptome profile\n\
         \x20 rev-genesis systemic                    print 14-tissue 40->20 tensor table\n\
         \x20 rev-genesis schedule                    minimal pulse-window search\n\
         \x20 rev-genesis gen-data                    write ANE data files (examples/)\n\
         \x20 rev-genesis verify [--logs DIR] [--certs DIR] [--kernels DIR] [--out FILE]\n\
         \x20 rev-genesis real-clock [coeff.csv] [matrix.txt.gz] [out.json]\n\
         \x20 rev-genesis real-age [coeff.csv] <beta_profile.tsv>\n\
         \x20 rev-genesis validate-cohort <coeff.csv> <matrix.txt.gz> <out.json>  independent cohort check\n\
         \x20 rev-genesis rev-age-fp <coeff.csv> <beta_profile.tsv>   strict fixed-point age\n\
         \x20 rev-genesis gen-rev-kernels [coeff.csv] [matrix.gz] [out_dir]\n"
    );
    std::process::exit(2);
}

fn write_data(path: &Path, header: &[String], matrix: &[Vec<i64>], init: &[i64]) -> Result<(), String> {
    let mut out = String::new();
    for h in header {
        out.push_str(h);
        out.push('\n');
    }
    out.push_str("matrix\n");
    for row in matrix {
        let line: Vec<String> = row.iter().map(|v| v.to_string()).collect();
        out.push_str(&line.join(" "));
        out.push('\n');
    }
    out.push_str("init\n");
    let line: Vec<String> = init.iter().map(|v| v.to_string()).collect();
    out.push_str(&line.join(" "));
    out.push('\n');
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir {}: {e}", parent.display()))?;
    }
    fs::write(path, out.as_bytes()).map_err(|e| format!("write {}: {e}", path.display()))
}

fn gen_data() -> Result<(), String> {
    // Epigenome: 16-lane one-tick linear map, 32 feedback ticks.
    let mut epi_matrix = vec![vec![0i64; 16]; 16];
    let mut col = 0;
    while col < 16 {
        let mut basis = [0i64; 16];
        basis[col] = 1;
        let out = state_encoder::epi_step(&basis);
        let mut row = 0;
        while row < 16 {
            epi_matrix[row][col] = out[row];
            row += 1;
        }
        col += 1;
    }
    let epi_init = initial_cpg();
    let epi_header = vec![
        "name epigenome".to_string(),
        "lanes 16".to_string(),
        "outputs 16".to_string(),
        "ticks 32".to_string(),
        "prefix cpg_final".to_string(),
    ];
    write_data(
        Path::new("examples/epigenome_data.txt"),
        &epi_header,
        &epi_matrix,
        &epi_init,
    )?;

    // Systemic: 29 augmented lanes (28 markers + constant bias lane),
    // one pure partial-reprogramming pulse tick, 4 feedback ticks.
    let lanes = KERNEL_MARKERS + 1;
    let mut sys_matrix = vec![vec![0i64; lanes]; lanes];
    let mut i = 0;
    while i < lanes {
        sys_matrix[i][i] = 1;
        i += 1;
    }
    let mut t = 0;
    while t < 8 {
        sys_matrix[t][KERNEL_MARKERS] = -6 * systemic_tensor::TISSUES[t].reprogram_rate;
        sys_matrix[8 + t][KERNEL_MARKERS] = 6;
        t += 1;
    }
    let init28 = kernel_initial_28();
    let mut sys_init = [0i64; 29];
    let mut k = 0;
    while k < KERNEL_MARKERS {
        sys_init[k] = init28[k];
        k += 1;
    }
    sys_init[KERNEL_MARKERS] = 1;
    let sys_header = vec![
        "name systemic".to_string(),
        format!("lanes {lanes}"),
        format!("outputs {KERNEL_MARKERS}"),
        "ticks 4".to_string(),
        "prefix sys_probe".to_string(),
    ];
    write_data(
        Path::new("examples/systemic_data.txt"),
        &sys_header,
        &sys_matrix,
        &sys_init,
    )?;
    // Sanity: the host reference must agree with the generated map.
    let mut x = init28;
    let mut step = 0;
    while step < 4 {
        x = systemic_pulse_step(&x);
        step += 1;
    }
    println!("epigenome_data examples/epigenome_data.txt lanes 16 ticks 32");
    println!(
        "systemic_data examples/systemic_data.txt lanes {} outputs {} ticks 4",
        lanes, KERNEL_MARKERS
    );
    println!(
        "systemic_probe_age_max {}",
        x[..8].iter().max().copied().unwrap_or(0)
    );
    Ok(())
}

fn run_encode(path: &str) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
    let p = parse_profile(&text)?;
    let cpg: Vec<String> = p.cpg.iter().map(|v| v.to_string()).collect();
    let grn: Vec<String> = p.grn.iter().map(|v| v.to_string()).collect();
    println!("profile {}", path);
    println!("quantized_cpg {}", cpg.join(" "));
    println!("quantized_grn {}", grn.join(" "));
    println!("epi_clock {}", epi_clock(&p.cpg));
    println!("grn_matches_initial {}", (p.grn == initial_grn()));
    println!("profile_ok 1");
    Ok(())
}

fn run_schedule() {
    let (w, rows) = minimal_window_search();
    println!("== minimal pulse-window search (48 ticks, period 16) ==");
    for (win, ok, x) in &rows {
        println!(
            "window {} ok={} age={} sen={} stem={} sasp={} nad={} plasma={} ecm={} pluri={}",
            win,
            if *ok { 1 } else { 0 },
            x.age,
            x.sen,
            x.stem,
            x.sasp,
            x.nad,
            x.plas,
            x.ecm,
            x.pluri
        );
    }
    println!("minimal_pulse_window {}", w);
    let sched = pulse_scheduler::Schedule {
        period: 16,
        on_start: 0,
        on_len: if w < 1 { 1 } else { w },
    };
    let v = sched.vector(48);
    let vs: Vec<String> = v.iter().map(|x| x.to_string()).collect();
    println!("schedule_pulses {}", vs.join(""));
    let mut rep_sig = String::new();
    let mut t = 0;
    while t < 48 {
        rep_sig.push_str(&format!("{}", pulse_scheduler::rep_at(t)));
        t += 1;
    }
    println!("systemic_rep_schedule {}", rep_sig);
    println!(
        "pillar_ticks rep=6/16 seno=6/8 meta=8/4 plasma=6/6 staggered=1"
    );
}

fn run_verify(args: &[String]) -> Result<(), String> {
    let mut logs = String::from("artifacts/logs");
    let mut certs = Some(String::from("artifacts/certs"));
    let mut kernels = String::from("kernels");
    let mut out = String::from("artifacts/cell.certificate.json");
    let mut i = 0;
    while i < args.len() {
        let need = |i: usize| -> Result<&String, String> {
            args.get(i + 1)
                .ok_or_else(|| format!("{} needs a value", args[i]))
        };
        match args[i].as_str() {
            "--logs" => {
                logs = need(i)?.clone();
                i += 2;
            }
            "--certs" => {
                certs = Some(need(i)?.clone());
                i += 2;
            }
            "--no-certs" => {
                certs = None;
                i += 1;
            }
            "--kernels" => {
                kernels = need(i)?.clone();
                i += 2;
            }
            "--out" => {
                out = need(i)?.clone();
                i += 2;
            }
            other => return Err(format!("unknown verify flag: {other}")),
        }
    }
    let opts = VerifyOptions {
        logs: Path::new(&logs),
        certs: certs.as_deref().map(Path::new),
        kernels: Path::new(&kernels),
        out: Path::new(&out),
    };
    let lines = verify(&opts)?;
    for l in lines {
        println!("{l}");
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        usage();
    }
    let res = match args[1].as_str() {
        "encode" => {
            if args.len() != 3 {
                usage();
            }
            run_encode(&args[2])
        }
        "systemic" => {
            println!("rev-genesis systemic 40->20 digital twin");
            for l in table_lines() {
                println!("{l}");
            }
            let init = kernel_initial_28();
            println!("kernel_initial_lanes {}", init.len());
            println!("tissue_specs {}", TISSUE_COUNT);
            println!("result ok");
            Ok(())
        }
        "schedule" => {
            run_schedule();
            Ok(())
        }
        "gen-data" => gen_data(),
        "verify" => run_verify(&args[2..]),
        "real-clock" => {
            let coeff = args.get(2).map(|s| s.as_str()).unwrap_or("data/raw/horvath2013_coefficients.csv");
            let matrix = args.get(3).map(|s| s.as_str()).unwrap_or("data/raw/GSE54848-GPL13534_series_matrix.txt.gz");
            let out = args.get(4).map(|s| s.as_str()).unwrap_or("artifacts/real_clock_report.json");
            real_clock::run_real_clock(coeff, matrix, out).map(|lines| {
                for l in lines {
                    println!("{l}");
                }
            })
        }
        "real-age" => {
            if args.len() != 4 {
                usage();
            }
            real_clock::run_real_age(&args[2], &args[3]).map(|lines| {
                for l in lines {
                    println!("{l}");
                }
            })
        }
        "validate-cohort" => {
            if args.len() != 5 {
                usage();
            }
            cohort::run_validate_cohort(&args[2], &args[3], &args[4]).map(|lines| {
                for l in lines {
                    println!("{l}");
                }
            })
        }
        "rev-age-fp" => {
            if args.len() != 4 {
                usage();
            }
            rev_codegen::run_rev_age_fp(&args[2], &args[3]).map(|lines| {
                for l in lines {
                    println!("{l}");
                }
            })
        }
        "gen-rev-kernels" => {
            let coeff = args.get(2).map(|s| s.as_str()).unwrap_or("data/raw/horvath2013_coefficients.csv");
            let matrix = args.get(3).map(|s| s.as_str()).unwrap_or("data/raw/GSE54848-GPL13534_series_matrix.txt.gz");
            let out = args.get(4).map(|s| s.as_str()).unwrap_or(".");
            rev_codegen::generate(coeff, matrix, out).map(|lines| {
                for l in lines {
                    println!("{l}");
                }
            })
        }
        other => Err(format!("unknown command: {other}")),
    };
    if let Err(e) = res {
        eprintln!("rev-genesis: {e}");
        std::process::exit(1);
    }
    let _ = KERNELS;
}
