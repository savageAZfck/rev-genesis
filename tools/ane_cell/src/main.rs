// ane-cell: lower exact-integer Coyote linear maps (epigenome CpG
// remodeling and systemic 40->20 pulse step) to standalone Apple Neural
// Engine HWX/e5rt programs through mil_infer (no CoreML), run the
// feedback trajectory, and print VM-comparable state lines.

use std::path::{Path, PathBuf};

struct Data {
    name: String,
    lanes: usize,
    outputs: usize,
    ticks: usize,
    prefix: String,
    matrix: Vec<Vec<i64>>,
    init: Vec<i64>,
}

fn parse_data(path: &str) -> Result<Data, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
    let mut d = Data {
        name: String::new(),
        lanes: 0,
        outputs: 0,
        ticks: 0,
        prefix: String::new(),
        matrix: Vec::new(),
        init: Vec::new(),
    };
    let mut mode = "";
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        match f[0] {
            "name" => d.name = f[1].to_string(),
            "lanes" => d.lanes = f[1].parse().map_err(|_| "bad lanes".to_string())?,
            "outputs" => d.outputs = f[1].parse().map_err(|_| "bad outputs".to_string())?,
            "ticks" => d.ticks = f[1].parse().map_err(|_| "bad ticks".to_string())?,
            "prefix" => d.prefix = f[1].to_string(),
            "matrix" => mode = "matrix",
            "init" => mode = "init",
            _ => match mode {
                "matrix" => {
                    let row: Vec<i64> = f
                        .iter()
                        .map(|s| s.parse::<i64>().map_err(|_| "bad matrix int".to_string()))
                        .collect::<Result<Vec<_>, _>>()?;
                    d.matrix.push(row);
                }
                "init" => {
                    for s in &f {
                        d.init.push(s.parse::<i64>().map_err(|_| "bad init int".to_string())?);
                    }
                }
                _ => return Err(format!("unexpected data line: {raw}")),
            },
        }
    }
    if d.lanes == 0 || d.matrix.len() != d.lanes {
        return Err(format!("matrix rows {} != lanes {}", d.matrix.len(), d.lanes));
    }
    for row in &d.matrix {
        if row.len() != d.lanes {
            return Err("matrix not square".to_string());
        }
    }
    if d.init.len() != d.lanes {
        return Err(format!("init len {} != lanes {}", d.init.len(), d.lanes));
    }
    if d.outputs == 0 {
        d.outputs = d.lanes;
    }
    if d.outputs > d.lanes {
        return Err("outputs > lanes".to_string());
    }
    if d.ticks == 0 {
        return Err("ticks must be > 0".to_string());
    }
    if d.prefix.is_empty() {
        return Err("missing prefix".to_string());
    }
    Ok(d)
}

fn pad32(x: usize) -> usize {
    let mut p = 32usize;
    while p < x {
        p *= 2;
    }
    p
}

fn f16_bytes(vals: &[f32]) -> Vec<u8> {
    vals.iter()
        .flat_map(|&v| half::f16::from_f32(v).to_le_bytes())
        .collect()
}

fn write_graph(out: &Path, d: &Data) -> Result<usize, String> {
    let kp = pad32(d.lanes);
    std::fs::create_dir_all(out).map_err(|e| format!("mkdir {}: {e}", out.display()))?;
    let mut w = vec![0f32; kp * kp];
    let mut i = 0;
    while i < d.lanes {
        let mut j = 0;
        while j < d.lanes {
            let v = d.matrix[i][j];
            if v.abs() > 1024 {
                return Err(format!("matrix entry {v} outside fp16 exact planning range"));
            }
            w[i * kp + j] = v as f32;
            j += 1;
        }
        i += 1;
    }
    std::fs::write(out.join("weight.bin"), f16_bytes(&w))
        .map_err(|e| format!("write weight.bin: {e}"))?;
    let mil = format!(
        "program(1.3)\n{{\n    func main<ios18>(tensor<fp16, [1, {kp}, 1, 1]> state) {{\n        tensor<fp16, [{kp}, {kp}, 1, 1]> W = const()[val = tensor<fp16, [{kp}, {kp}, 1, 1]>(BLOBFILE(path = string(\"weight.bin\"), offset = uint64(0)))];\n        tensor<fp16, [1, {kp}, 1, 1]> out = conv(weight = W, x = state)[name = string(\"out\")];\n    }} -> (out);\n}}\n"
    );
    std::fs::write(out.join("graph.mil"), mil).map_err(|e| format!("write graph.mil: {e}"))?;
    Ok(kp)
}

fn find_hwx(dir: &Path) -> Option<PathBuf> {
    let mut stack = vec![dir.to_path_buf()];
    let mut hwx: Option<PathBuf> = None;
    let mut macho: Option<PathBuf> = None;
    while let Some(p) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&p) {
            for e in rd.flatten() {
                let path = e.path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().map(|x| x == "hwx").unwrap_or(false) && hwx.is_none() {
                    hwx = Some(path);
                } else if path.extension().map(|x| x == "macho").unwrap_or(false) && macho.is_none() {
                    macho = Some(path);
                }
            }
        }
    }
    hwx.or(macho)
}

fn write_vec(rt: &mut mil_infer::graph::GraphRuntime, name: &str, vals: &[i64], pad_to: usize) {
    let v: Vec<i64> = vals.to_vec();
    rt.write_ext(name, move |b, desc| {
        for i in 0..pad_to as u64 {
            let val = if (i as usize) < v.len() { v[i as usize] } else { 0 };
            assert!(val.abs() < 2048, "input {val} outside fp16 exact range");
            let o = desc.offset(0, 0, i, 0, 0);
            b[o..o + 2].copy_from_slice(&half::f16::from_f32(val as f32).to_le_bytes());
        }
    });
}

fn read_vec(rt: &mil_infer::graph::GraphRuntime, node_name: &str, take: usize) -> Result<Vec<i64>, String> {
    let node = rt
        .out_node(node_name)
        .ok_or_else(|| format!("no output node {node_name}"))?;
    let desc = rt.out_desc(node);
    let buf = rt.output(node);
    let mut out = Vec::with_capacity(take);
    for i in 0..take {
        let o = desc.offset(0, 0, i as u64, 0, 0);
        let v = half::f16::from_bits(u16::from_le_bytes([buf[o], buf[o + 1]])).to_f32();
        if v.fract() != 0.0 {
            return Err(format!("non-integer ANE output {v} in {node_name} lane {i}"));
        }
        if v.abs() >= 2048.0 {
            return Err(format!("ANE output {v} outside fp16 exact range"));
        }
        out.push(v as i64);
    }
    Ok(out)
}

fn run(data_path: &str, out_dir: &str) -> Result<(), String> {
    use mil_infer::graph::{compile_graph, GraphRuntime};
    let d = parse_data(data_path)?;
    let out = Path::new(out_dir);
    let _ = std::fs::remove_dir_all(out);
    let kp = write_graph(out, &d)?;
    let cache = out.join("cache");
    let plan = compile_graph(
        out.join("graph.mil").to_str().unwrap(),
        cache.to_str().unwrap(),
    )
    .map_err(|e| format!("compile graph: {e:?}"))?;
    let mut rt = GraphRuntime::load(plan).map_err(|e| format!("load runtime: {e:?}"))?;
    let hwx = find_hwx(&cache).ok_or_else(|| format!("no .hwx emitted under {}", cache.display()))?;
    let hwx_dst = out.join(format!("{}.hwx", d.name));
    if hwx != hwx_dst {
        let _ = std::fs::copy(&hwx, &hwx_dst);
    }
    let hwx_bytes = std::fs::metadata(&hwx_dst).map(|m| m.len()).unwrap_or(0);
    if hwx_bytes == 0 {
        return Err("empty .hwx artifact".to_string());
    }

    let mut state = d.init.clone();
    let mut tick = 0;
    while tick < d.ticks {
        for v in &state {
            if v.abs() >= 2048 {
                return Err(format!("state {v} leaves fp16 exact range at tick {tick}"));
            }
        }
        write_vec(&mut rt, "state", &state, kp);
        rt.run().map_err(|e| format!("ane run: {e:?}"))?;
        let outs = read_vec(&rt, "out", d.lanes)?;
        state = outs;
        tick += 1;
    }

    println!("hwx_file {}", hwx_dst.display());
    println!("hwx_bytes {}", hwx_bytes);
    println!("ane_execution e5rt");
    println!("external_model_runtime 0");
    println!("coreml_used 0");
    println!("graph_lanes {} padded {}", d.lanes, kp);
    println!("ticks {}", d.ticks);
    let mut i = 0;
    while i < d.outputs {
        println!("{} {} {}", d.prefix, i, state[i]);
        i += 1;
    }
    println!("result ok");
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let res = match args.get(1).map(|s| s.as_str()) {
        Some("run") => {
            if args.len() != 4 {
                Err("usage: ane-cell run <data.txt> <outdir>".to_string())
            } else {
                run(&args[2], &args[3])
            }
        }
        _ => Err("usage: ane-cell run <data.txt> <outdir>".to_string()),
    };
    if let Err(e) = res {
        eprintln!("ane-cell: {e}");
        std::process::exit(1);
    }
}
