// REV-GENESIS film 2026: 48-second 4K showcase renderer (pure Rust, std only).
// Art direction: cinematic bioluminescence -- real microscopy/DNA/silicon
// backplates, editorial typography, moving charts of the real Horvath 2013,
// GSE54848, GSE40279 and GSE41169 data, and a precise proof-receipt layer.
// Every number on screen is from the verified proof runs.
//
// Usage:
//   film [out.mp4] [width height fps seconds]
//   film stills <dir> [width height]
// Defaults: build/rev_genesis_film_4k60.mp4, 3840x2160, 60 fps, 48 s.
#[path = "gfx.rs"]
mod gfx;
#[path = "audio.rs"]
mod audio;

use gfx::*;
use std::collections::BTreeMap;
use std::f32::consts::{PI, TAU};
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Instant;

const FILM_LEN: f32 = 48.0;
const SCENES: usize = 9;
const STARTS: [f32; SCENES + 1] = [0.0, 5.0, 10.5, 16.0, 21.0, 27.0, 32.5, 38.0, 43.5, 48.0];
const CROSS: f32 = 0.55;

const SECTIONS: [(&str, &str); SCENES] = [
    ("00", "THE CLOCK"),
    ("01", "REAL DATA"),
    ("02", "EXTERNAL DATA"),
    ("03", "REVERSIBLE"),
    ("04", "TRAJECTORY"),
    ("05", "BARE SILICON"),
    ("06", "BLIND SCREEN"),
    ("07", "FAIL-CLOSED"),
    ("08", "THE BOUNDARY"),
];

// ------------------------------------------------------------------ palette

const JADE: Col = [0.224, 0.902, 0.690];
const JADE_HOT: Col = [0.660, 1.000, 0.860];
const AMBER: Col = [1.000, 0.784, 0.341];
const VERM: Col = [1.000, 0.353, 0.235];
const ROSE: Col = [1.000, 0.480, 0.600];
const CYAN: Col = [0.420, 0.860, 1.000];
const BONE: Col = [0.957, 0.925, 0.863];
const MUTED: Col = [0.500, 0.640, 0.640];
const INK: Col = [0.018, 0.038, 0.044];

// ------------------------------------------------------------------ real data

const GROUP_DAYS: [f32; 7] = [0.0, 3.0, 7.0, 11.0, 15.0, 20.0, 28.0];
const GROUP_MEANS_MILLI: [f32; 7] = [
    53547.0, 58156.0, 46892.0, 31604.0, 13854.0, -101.0, -428.0,
];
const DAY_YEARS: [f32; 7] = [53.547, 58.156, 46.892, 31.604, 13.854, -0.101, -0.428];

// 18 real day 0-28 sample ages from GSE54848 (milli-years).
const DAY_SAMPLES: [(f32, f32); 18] = [
    (0.0, 53406.0), (0.0, 55051.0), (0.0, 52185.0),
    (3.0, 56472.0), (3.0, 59839.0),
    (7.0, 44436.0), (7.0, 45418.0), (7.0, 50822.0),
    (11.0, 30730.0), (11.0, 35790.0), (11.0, 28291.0),
    (15.0, 4917.0), (15.0, 22791.0),
    (20.0, -346.0), (20.0, 144.0),
    (28.0, -546.0), (28.0, -436.0), (28.0, -303.0),
];
const IPSC_AGES: [f32; 9] = [-247.0, -380.0, -304.0, -265.0, -313.0, -314.0, -316.0, -331.0, -297.0];
const HESC_AGES: [f32; 3] = [208.0, 106.0, -211.0];

fn model_age(day: f32) -> f32 {
    let floor = -1.75f32;
    let top = 56.8f32;
    let k = 0.36f32;
    let t0 = 11.88f32;
    let logistic = floor + (top - floor) / (1.0 + (k * (day - t0)).exp());
    let transient = if day >= 3.0 && day < 7.0 {
        4.608 * (7.0 - day) / 4.0
    } else {
        0.0
    };
    logistic + transient
}

fn mean_age(day: f32) -> f32 {
    if day <= GROUP_DAYS[0] {
        return DAY_YEARS[0];
    }
    if day >= *GROUP_DAYS.last().unwrap() {
        return *DAY_YEARS.last().unwrap();
    }
    let mut i = 0usize;
    while i + 1 < GROUP_DAYS.len() && day > GROUP_DAYS[i + 1] {
        i += 1;
    }
    let d = GROUP_DAYS[i + 1] - GROUP_DAYS[i];
    let t = (day - GROUP_DAYS[i]) / d;
    let p0 = DAY_YEARS[i.saturating_sub(1)];
    let p1 = DAY_YEARS[i];
    let p2 = DAY_YEARS[i + 1];
    let p3 = DAY_YEARS[(i + 2).min(GROUP_DAYS.len() - 1)];
    let t2 = t * t;
    let t3 = t2 * t;
    0.5 * ((2.0 * p1) + (-p0 + p2) * t + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t2
        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t3)
}

// ------------------------------------------------------------------ backplates

struct Plate {
    w: usize,
    h: usize,
    data: Vec<f32>,
}

fn load_ppm(path: &str) -> Plate {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read plate {}: {}", path, e));
    let mut pos = 0usize;
    let mut token = || -> String {
        loop {
            while pos < bytes.len() && (bytes[pos] as char).is_ascii_whitespace() {
                pos += 1;
            }
            if pos < bytes.len() && bytes[pos] == b'#' {
                while pos < bytes.len() && bytes[pos] != b'\n' {
                    pos += 1;
                }
                continue;
            }
            break;
        }
        let start = pos;
        while pos < bytes.len() && !(bytes[pos] as char).is_ascii_whitespace() {
            pos += 1;
        }
        String::from_utf8_lossy(&bytes[start..pos]).to_string()
    };
    let magic = token();
    assert!(magic == "P6", "bad PPM magic in {}: {}", path, magic);
    let w: usize = token().parse().expect("ppm width");
    let h: usize = token().parse().expect("ppm height");
    let maxv: u32 = token().parse().expect("ppm maxval");
    assert_eq!(maxv, 255, "PPM maxval must be 255");
    if pos < bytes.len() && (bytes[pos] as char).is_ascii_whitespace() {
        pos += 1;
    }
    let need = w * h * 3;
    assert!(bytes.len() >= pos + need, "PPM data short in {}", path);
    let mut data = Vec::with_capacity(need);
    for &b in &bytes[pos..pos + need] {
        data.push(b as f32 / 255.0);
    }
    Plate { w, h, data }
}

struct Pre {
    plates: Vec<Plate>,
    f_display: Font,
    f_accent: Font,
    f_medium: Font,
    f_mono: Font,
    dust: Vec<[f32; 3]>,
    grain: Vec<f32>,
}

impl Pre {
    fn build() -> Pre {
        let font_dir = std::env::var("REV_FONTS").unwrap_or_else(|_| "demo/fonts".to_string());
        let asset_dir = std::env::var("REV_PLATES").unwrap_or_else(|_| "demo/assets".to_string());
        let names = ["d", "b", "j", "f", "h", "c", "e", "i", "g"];
        let plates = names
            .iter()
            .map(|n| load_ppm(&format!("{}/plate_{}.ppm", asset_dir, n)))
            .collect();
        let mut dust = Vec::new();
        let mut seed: u32 = 0x1D0C_5EED;
        let rnd = |s: &mut u32| -> f32 {
            *s ^= *s << 13;
            *s ^= *s >> 17;
            *s ^= *s << 5;
            (*s & 0xFFFFFF) as f32 / 0xFFFFFF as f32
        };
        for _ in 0..62 {
            dust.push([rnd(&mut seed) * 1920.0, rnd(&mut seed) * 1080.0, rnd(&mut seed)]);
        }
        let mut grain = vec![0.0f32; 512 * 512];
        let mut gs: u32 = 0x9E37_79B9;
        for v in grain.iter_mut() {
            gs ^= gs << 13;
            gs ^= gs >> 17;
            gs ^= gs << 5;
            *v = ((gs & 0xFFFF) as f32 / 32767.5) - 1.0;
        }
        Pre {
            plates,
            f_display: Font::load(&format!("{}/display.bin", font_dir)),
            f_accent: Font::load(&format!("{}/accent.bin", font_dir)),
            f_medium: Font::load(&format!("{}/medium.bin", font_dir)),
            f_mono: Font::load(&format!("{}/mono.bin", font_dir)),
            dust,
            grain,
        }
    }
}

// ------------------------------------------------------------------ camera and grading

#[derive(Clone, Copy)]
struct SceneCfg {
    exposure: f32,
    left_dark: f32,
    right_dark: f32,
    top_dark: f32,
    bottom_dark: f32,
    vig: f32,
    tint: Col,
    sat: f32,
    contrast: f32,
    zoom0: f32,
    zoom1: f32,
    pan0: (f32, f32),
    pan1: (f32, f32),
}

const CFGS: [SceneCfg; SCENES] = [
    SceneCfg { exposure: 0.86, left_dark: 0.88, right_dark: 0.0, top_dark: 0.22, bottom_dark: 0.22, vig: 0.46, tint: [1.00, 1.04, 1.03], sat: 1.08, contrast: 1.10, zoom0: 1.25, zoom1: 1.32, pan0: (-0.088, 0.015), pan1: (-0.100, -0.008) },
    SceneCfg { exposure: 0.74, left_dark: 0.82, right_dark: 0.0, top_dark: 0.25, bottom_dark: 0.25, vig: 0.42, tint: [0.97, 1.03, 1.04], sat: 1.08, contrast: 1.10, zoom0: 1.18, zoom1: 1.26, pan0: (0.000, 0.000), pan1: (0.020, -0.010) },
    SceneCfg { exposure: 0.78, left_dark: 0.80, right_dark: 0.0, top_dark: 0.20, bottom_dark: 0.24, vig: 0.44, tint: [1.00, 1.02, 1.03], sat: 1.08, contrast: 1.10, zoom0: 1.22, zoom1: 1.29, pan0: (-0.020, 0.010), pan1: (0.020, -0.010) },
    SceneCfg { exposure: 0.80, left_dark: 0.76, right_dark: 0.0, top_dark: 0.18, bottom_dark: 0.22, vig: 0.42, tint: [0.98, 1.03, 1.03], sat: 1.06, contrast: 1.10, zoom0: 1.20, zoom1: 1.27, pan0: (0.020, 0.000), pan1: (-0.040, 0.005) },
    SceneCfg { exposure: 0.80, left_dark: 0.62, right_dark: 0.0, top_dark: 0.22, bottom_dark: 0.22, vig: 0.42, tint: [1.02, 1.00, 0.98], sat: 1.08, contrast: 1.10, zoom0: 1.18, zoom1: 1.26, pan0: (-0.020, 0.000), pan1: (-0.050, 0.010) },
    SceneCfg { exposure: 0.84, left_dark: 0.62, right_dark: 0.0, top_dark: 0.22, bottom_dark: 0.22, vig: 0.44, tint: [1.00, 1.02, 1.02], sat: 1.08, contrast: 1.10, zoom0: 1.20, zoom1: 1.28, pan0: (-0.020, 0.020), pan1: (-0.060, 0.010) },
    SceneCfg { exposure: 0.78, left_dark: 0.84, right_dark: 0.0, top_dark: 0.22, bottom_dark: 0.22, vig: 0.44, tint: [0.98, 1.02, 1.04], sat: 1.10, contrast: 1.10, zoom0: 1.26, zoom1: 1.33, pan0: (-0.060, 0.010), pan1: (-0.090, -0.010) },
    SceneCfg { exposure: 0.82, left_dark: 0.66, right_dark: 0.0, top_dark: 0.45, bottom_dark: 0.28, vig: 0.44, tint: [0.98, 1.04, 1.01], sat: 1.08, contrast: 1.10, zoom0: 1.18, zoom1: 1.26, pan0: (-0.040, 0.000), pan1: (-0.080, 0.000) },
    SceneCfg { exposure: 0.68, left_dark: 0.0, right_dark: 0.0, top_dark: 0.32, bottom_dark: 0.38, vig: 0.50, tint: [1.03, 0.99, 0.96], sat: 1.04, contrast: 1.10, zoom0: 1.28, zoom1: 1.34, pan0: (0.000, -0.095), pan1: (-0.010, -0.020) },
];

#[derive(Clone, Copy)]
struct Camera {
    zoom: f32,
    pan_x: f32,
    pan_y: f32,
}

#[derive(Clone, Copy)]
struct Layer {
    exposure: f32,
    tint: Col,
    sat: f32,
    contrast: f32,
    vig: f32,
    left_dark: f32,
    right_dark: f32,
    top_dark: f32,
    bottom_dark: f32,
}

fn scene_dur(scene: usize) -> f32 {
    STARTS[scene + 1] - STARTS[scene]
}

fn locate(t: f32) -> (usize, f32) {
    let mut scene = SCENES - 1;
    for i in 0..SCENES {
        if t >= STARTS[i] && t < STARTS[i + 1] {
            scene = i;
            break;
        }
    }
    (scene, (t - STARTS[scene]).max(0.0))
}

fn camera_at(scene: usize, u: f32, dur: f32) -> Camera {
    let cfg = &CFGS[scene];
    let s = clamp01(u / dur.max(0.001));
    let e = ease_in_out(s);
    Camera {
        zoom: lerp(cfg.zoom0, cfg.zoom1, e),
        pan_x: lerp(cfg.pan0.0, cfg.pan1.0, e),
        pan_y: lerp(cfg.pan0.1, cfg.pan1.1, e),
    }
}

fn layer_for(scene: usize, _cam: Camera) -> Layer {
    let c = &CFGS[scene];
    Layer {
        exposure: c.exposure,
        tint: c.tint,
        sat: c.sat,
        contrast: c.contrast,
        vig: c.vig,
        left_dark: c.left_dark,
        right_dark: c.right_dark,
        top_dark: c.top_dark,
        bottom_dark: c.bottom_dark,
    }
}

fn dest_from_src(cam: Camera, sx: f32, sy: f32) -> (f32, f32) {
    (
        0.5 + (sx - 0.5 - cam.pan_x) * cam.zoom,
        0.5 + (sy - 0.5 - cam.pan_y) * cam.zoom,
    )
}

struct SampleMap {
    layer: Layer,
    x0: Vec<usize>,
    x1: Vec<usize>,
    tx: Vec<f32>,
    y0: Vec<usize>,
    y1: Vec<usize>,
    ty: Vec<f32>,
    mx: Vec<f32>,
    my: Vec<f32>,
}

fn build_map(pre: &Pre, scene: usize, cam: Camera, w: usize, h: usize) -> SampleMap {
    let plate = &pre.plates[scene];
    let pw = plate.w;
    let ph = plate.h;
    let layer = layer_for(scene, cam);
    let invz = 1.0 / cam.zoom;
    let mut x0 = Vec::with_capacity(w);
    let mut x1 = Vec::with_capacity(w);
    let mut tx = Vec::with_capacity(w);
    let mut mx = Vec::with_capacity(w);
    for x in 0..w {
        let dx = x as f32 / (w - 1).max(1) as f32;
        let sx = (0.5 + (dx - 0.5) * invz + cam.pan_x).max(0.0).min(1.0);
        let fx = sx * (pw - 1) as f32;
        let i0 = fx.floor() as usize;
        let i1 = (i0 + 1).min(pw - 1);
        x0.push(i0);
        x1.push(i1);
        tx.push(fx - i0 as f32);
        let m = (1.0 - layer.left_dark * smoothstep(0.64, 0.04, dx))
            * (1.0 - layer.right_dark * smoothstep(0.36, 0.96, dx));
        mx.push(m);
    }
    let mut y0 = Vec::with_capacity(h);
    let mut y1 = Vec::with_capacity(h);
    let mut ty = Vec::with_capacity(h);
    let mut my = Vec::with_capacity(h);
    for y in 0..h {
        let dy = y as f32 / (h - 1).max(1) as f32;
        let sy = (0.5 + (dy - 0.5) * invz + cam.pan_y).max(0.0).min(1.0);
        let fy = sy * (ph - 1) as f32;
        let j0 = fy.floor() as usize;
        let j1 = (j0 + 1).min(ph - 1);
        y0.push(j0);
        y1.push(j1);
        ty.push(fy - j0 as f32);
        let m = (1.0 - layer.top_dark * smoothstep(0.26, 0.0, dy))
            * (1.0 - layer.bottom_dark * smoothstep(0.74, 1.0, dy));
        my.push(m);
    }
    SampleMap { layer, x0, x1, tx, y0, y1, ty, mx, my }
}

#[inline(always)]
fn sample_grade(plate: &Plate, map: &SampleMap, x: usize, y: usize, dx: f32, dy: f32) -> [f32; 3] {
    let pw = plate.w;
    let x0 = map.x0[x];
    let x1 = map.x1[x];
    let y0 = map.y0[y];
    let y1 = map.y1[y];
    let tx = map.tx[x];
    let ty = map.ty[y];
    let r0 = y0 * pw;
    let r1 = y1 * pw;
    let i00 = (r0 + x0) * 3;
    let i10 = (r0 + x1) * 3;
    let i01 = (r1 + x0) * 3;
    let i11 = (r1 + x1) * 3;
    let d = &plate.data;
    let mut c = [0.0f32; 3];
    for ch in 0..3 {
        let a = d[i00 + ch] + (d[i10 + ch] - d[i00 + ch]) * tx;
        let b = d[i01 + ch] + (d[i11 + ch] - d[i01 + ch]) * tx;
        c[ch] = a + (b - a) * ty;
    }
    let l = &map.layer;
    let lum = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let vx = dx - 0.5;
    let vy = dy - 0.5;
    let rr = (vx * vx * 1.02 + vy * vy * 1.28).sqrt();
    let vig = 1.0 - l.vig * smoothstep(0.36, 0.92, rr);
    let mask = map.mx[x] * map.my[y];
    for ch in 0..3 {
        let s = lum + (c[ch] - lum) * l.sat;
        let g = (s * l.tint[ch] * l.exposure - 0.03) * l.contrast + 0.03;
        c[ch] = g.max(0.0) * mask * vig;
    }
    c
}

fn paint_background(c: &mut Canvas, pre: &Pre, scene: usize, u: f32, t: f32) {
    let w = c.w;
    let h = c.h;
    let dur = scene_dur(scene);
    let cur = build_map(pre, scene, camera_at(scene, u, dur), w, h);
    let prev = if scene > 0 && u < CROSS {
        let pd = scene_dur(scene - 1);
        Some(build_map(pre, scene - 1, camera_at(scene - 1, pd, pd), w, h))
    } else {
        None
    };
    let blend = ease_in_out(smoothstep(0.0, CROSS, u));
    let p_cur = &pre.plates[scene];
    let p_prev = if scene > 0 { Some(&pre.plates[scene - 1]) } else { None };
    let inv_w = 1.0 / (w - 1).max(1) as f32;
    let inv_h = 1.0 / (h - 1).max(1) as f32;
    let dxs: Vec<f32> = (0..w).map(|x| x as f32 * inv_w).collect();
    let dys: Vec<f32> = (0..h).map(|y| y as f32 * inv_h).collect();
    let gox = ((t * 61.0) as usize) & 511;
    let goy = ((t * 37.0) as usize) & 511;
    let sweep_pos = (t * 0.17) % 1.9 - 0.35;
    c.clip = [0, 0, w as i32, h as i32];
    for y in 0..h {
        let dy = dys[y];
        let row = y * w;
        for x in 0..w {
            let dx = dxs[x];
            let mut col = sample_grade(p_cur, &cur, x, y, dx, dy);
            if let (Some(pm), Some(pp)) = (prev.as_ref(), p_prev) {
                let pc = sample_grade(pp, pm, x, y, dx, dy);
                col[0] = pc[0] + (col[0] - pc[0]) * blend;
                col[1] = pc[1] + (col[1] - pc[1]) * blend;
                col[2] = pc[2] + (col[2] - pc[2]) * blend;
            }
            let gn = pre.grain[(((y + goy) & 511) << 9) | ((x + gox) & 511)] * 0.026;
            let band = dx * 0.75 + dy * 0.25 - sweep_pos;
            let sw = if band.abs() < 0.085 {
                let q = 1.0 - band.abs() / 0.085;
                q * q * 0.016
            } else {
                0.0
            };
            let o = (row + x) * 3;
            c.px[o] = (col[0] + gn + sw).max(0.0);
            c.px[o + 1] = (col[1] + gn + sw * 0.86).max(0.0);
            c.px[o + 2] = (col[2] + gn + sw * 0.62).max(0.0);
        }
    }
}

// ------------------------------------------------------------------ shared UI helpers

fn dust_layer(c: &mut Canvas, pre: &Pre, t: f32, env: f32) {
    for &[dx, dy, ph] in &pre.dust {
        let x = (dx + t * (4.0 + 9.0 * ph)) % 1960.0 - 20.0;
        let y = (dy + 13.0 * (t * 0.17 + ph * 9.0).sin()) % 1120.0 - 20.0;
        let tw = 0.30 + 0.70 * (t * (0.45 + ph) + ph * 12.0).sin().abs();
        let col = if ph > 0.72 {
            AMBER
        } else if ph > 0.4 {
            JADE
        } else {
            BONE
        };
        c.dot(x, y, 1.1 + 1.5 * ph, col, 0.11 * tw * env);
    }
}

fn chrome(c: &mut Canvas, pre: &Pre, scene: usize, u: f32) {
    let a = 0.94;
    c.disc(72.0, 61.0, 3.0, JADE, 0.95 * a);
    c.text(88.0, 67.0, 13.0, &pre.f_mono, "REV-GENESIS", 3.1, BONE, 0.94 * a, Align::Left);
    c.text(272.0, 67.0, 12.0, &pre.f_mono, "/ REAL-DATA FILM / 2026", 1.9, MUTED, 0.88 * a, Align::Left);
    let (num, name) = SECTIONS[scene];
    let label = format!("{}  /  {}", num, name);
    c.text(1836.0, 67.0, 12.5, &pre.f_mono, &label, 2.1, if scene == 8 { JADE } else { AMBER }, 0.94 * a, Align::Right);
    c.hline(84.0, 88.0, 1752.0, 1.0, BONE, 0.14 * a);

    let x0 = 84.0f32;
    let rail_w = 1752.0f32;
    let y = 1018.0f32;
    let mut x = x0;
    for i in 0..SCENES {
        let sw = rail_w * scene_dur(i) / FILM_LEN;
        c.fill_rect(x, y, sw - 7.0, 2.0, BONE, 0.15 * a);
        if i == scene {
            let p = clamp01(u / scene_dur(i));
            c.fill_rect(x, y, (sw - 7.0) * p, 2.0, JADE, 0.94 * a);
            c.dot(x + (sw - 7.0) * p, y + 1.0, 3.4, JADE_HOT, 0.95 * a);
        } else if i < scene {
            c.fill_rect(x, y, sw - 7.0, 2.0, JADE, 0.42 * a);
        }
        x += sw;
    }
    c.text(84.0, 1045.0, 11.5, &pre.f_mono, "HORVATH 2013 / 3 PUBLIC DATASETS   /   REVERSIBLE .CY   /   HWX ANE   /   ENC_REV", 1.35, MUTED, 0.82 * a, Align::Left);
    c.text(1836.0, 1045.0, 11.5, &pre.f_mono, "3840 x 2160  /  60 FPS  /  PURE RUST", 1.5, MUTED, 0.82 * a, Align::Right);
}

fn arrow(c: &mut Canvas, x0: f32, x1: f32, y: f32, col: Col, alpha: f32, th: f32) {
    if alpha <= 0.0 || x1 <= x0 + 2.0 {
        return;
    }
    c.aline(x0, y, x1, y, col, alpha, th);
    let head = (th * 1.7).max(8.0);
    c.aline(x1 - head, y - head * 0.78, x1, y, col, alpha, th);
    c.aline(x1 - head, y + head * 0.78, x1, y, col, alpha, th);
}

fn kicker(c: &mut Canvas, pre: &Pre, num: &str, title: &str, col: Col, x: f32, y: f32, a: f32) {
    if a <= 0.0 {
        return;
    }
    let tag = format!("{}  /  {}", num, title);
    c.text(x, y, 15.0, &pre.f_mono, &tag, 2.5, col, a, Align::Left);
    let tw = pre.f_mono.width(15.0, &tag, 2.5);
    c.hline(x + tw + 22.0, y - 5.0, 86.0, 1.6, col, 0.55 * a);
}

fn glass_panel(c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, a: f32, col: Col) {
    if a <= 0.0 {
        return;
    }
    c.fill_rect(x, y, w, h, INK, 0.74 * a);
    c.hline(x + 2.0, y + 1.5, w - 4.0, 1.0, BONE, 0.16 * a);
    c.brackets(x, y, w, h, 26.0, 2.2, col, 0.72 * a);
}

fn check_mark(c: &mut Canvas, x: f32, y: f32, s: f32, col: Col, a: f32) {
    c.aline(x - s * 0.52, y, x - s * 0.12, y + s * 0.38, col, a, s * 0.20);
    c.aline(x - s * 0.12, y + s * 0.38, x + s * 0.58, y - s * 0.42, col, a, s * 0.20);
}

fn cross_mark(c: &mut Canvas, x: f32, y: f32, s: f32, col: Col, a: f32) {
    c.aline(x - s * 0.42, y - s * 0.42, x + s * 0.42, y + s * 0.42, col, a, s * 0.20);
    c.aline(x - s * 0.42, y + s * 0.42, x + s * 0.42, y - s * 0.42, col, a, s * 0.20);
}

fn callout(c: &mut Canvas, pre: &Pre, x: f32, y: f32, text: &str, col: Col, a: f32, align: Align) {
    c.text(x, y, 13.5, &pre.f_mono, text, 1.5, col, a, align);
}

// ------------------------------------------------------------------ scene 00: hook

fn scene_hook(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    let cam = camera_at(0, u, scene_dur(0));
    let (dcx, dcy) = dest_from_src(cam, 0.50, 0.49);
    let cx = dcx * 1920.0;
    let cy = dcy * 1080.0;
    let hud = env;
    c.glow(cx, cy, 390.0, JADE, 0.09 * hud);
    c.glow(cx + 40.0, cy + 160.0, 230.0, AMBER, 0.06 * hud);
    c.ring_a(cx, cy, 356.0, 1.5, BONE, 0.17 * hud);
    c.ring_a(cx, cy, 300.0, 1.1, JADE, 0.20 * hud);
    c.ring_a(cx, cy, 242.0, 1.0, AMBER, 0.16 * hud);
    // 353 lane-marks orbiting the dish.
    for i in 0..353 {
        let ang = -PI * 0.5 + i as f32 * TAU / 353.0 + t * 0.085;
        let tw = 0.32 + 0.68 * (t * 1.9 + i as f32 * 0.37).sin().abs();
        let col = if i % 29 == 0 {
            VERM
        } else if i % 7 == 0 {
            AMBER
        } else {
            JADE
        };
        let rr = 328.0;
        c.dot(cx + rr * ang.cos(), cy + rr * ang.sin(), 1.5 + 1.3 * tw, col, (0.22 + 0.62 * tw) * hud);
    }
    for i in 0..12 {
        let ang = i as f32 * TAU / 12.0 - t * 0.11;
        let rr = 356.0;
        c.dot(cx + rr * ang.cos(), cy + rr * ang.sin(), 4.4, if i % 3 == 0 { AMBER } else { JADE }, 0.9 * hud);
    }
    callout(c, pre, cx, cy - 380.0, "353 CpGs / ONE CLOCK", AMBER, 0.92 * env * smoothstep(0.6, 1.0, u), Align::Center);
    callout(c, pre, cx, cy + 398.0, "GSE54848 / 30 REAL SAMPLES", MUTED, 0.9 * env * smoothstep(1.2, 1.6, u), Align::Center);

    let k = env * smoothstep(0.08, 0.50, u);
    kicker(c, pre, "00", "THE CLOCK", AMBER, 98.0, 190.0, k);
    let a1 = env * smoothstep(0.20, 0.66, u);
    let a2 = env * smoothstep(0.36, 0.82, u);
    c.text(94.0, 334.0 + (1.0 - ease_out_cubic(smoothstep(0.20, 0.82, u))) * 24.0, 130.0, &pre.f_display, "AGE HAS", 0.0, BONE, a1, Align::Left);
    c.text(94.0, 456.0 + (1.0 - ease_out_cubic(smoothstep(0.36, 0.98, u))) * 24.0, 130.0, &pre.f_display, "A CLOCK.", 0.0, JADE_HOT, a2, Align::Left);

    let m1 = env * smoothstep(0.88, 1.30, u);
    let msize = 104.0f32;
    let w1 = pre.f_display.width(msize, "53.55", 0.0);
    let ax0 = 96.0 + w1 + 30.0;
    let ax1 = ax0 + 82.0;
    let mx2 = ax1 + 30.0;
    c.text(96.0, 614.0, msize, &pre.f_display, "53.55", 0.0, BONE, m1, Align::Left);
    arrow(c, ax0, ax0 + (ax1 - ax0) * ease_out_cubic(smoothstep(1.18, 1.72, u)), 578.0, AMBER, 0.95 * env * smoothstep(1.12, 1.40, u), 5.5);
    let m2 = env * smoothstep(1.60, 1.95, u);
    if m2 > 0.0 {
        c.glow(mx2 + 150.0, 570.0, 190.0, JADE, 0.16 * m2);
    }
    c.text(mx2, 614.0 + (1.0 - ease_out_cubic(smoothstep(1.58, 2.08, u))) * 20.0, msize, &pre.f_display, "-0.43", 0.0, JADE_HOT, m2, Align::Left);
    c.text(98.0, 652.0, 14.0, &pre.f_mono, "MEASURED DNAm AGE / YEARS / DAY 0 -> DAY 28", 1.65, AMBER, env * smoothstep(1.05, 1.55, u), Align::Left);

    let ta = env * smoothstep(2.28, 2.76, u);
    let ty = 796.0 - (1.0 - ease_out_cubic(smoothstep(2.28, 2.95, u))) * 26.0;
    c.text(92.0, ty, 120.0, &pre.f_accent, "Rev-Genesis", 0.0, BONE, ta, Align::Left);
    let tw = pre.f_accent.width(120.0, "Rev-Genesis", 0.0);
    let up = ease_out_cubic(smoothstep(2.55, 3.25, u));
    c.fill_rect(100.0, ty + 18.0, tw * up, 4.5, VERM, 0.95 * env);
    c.text(100.0, 857.0, 28.0, &pre.f_medium, "Cellular reprogramming, made reversible.", 0.3, BONE, env * smoothstep(2.78, 3.25, u), Align::Left);
    c.text(100.0, 899.0, 14.5, &pre.f_mono, "REAL DATA  /  EXTERNAL COHORTS  /  REVERSIBLE .CY  /  HWX ANE", 1.45, MUTED, 0.95 * env * smoothstep(3.05, 3.50, u), Align::Left);
}

// ------------------------------------------------------------------ scene 01: real clock

fn draw_real_chart(c: &mut Canvas, pre: &Pre, u: f32, env: f32) {
    let pa = env * smoothstep(0.20, 0.65, u);
    if pa <= 0.0 {
        return;
    }
    glass_panel(c, 820.0, 340.0, 1004.0, 512.0, pa, JADE);
    c.text(856.0, 383.0, 13.5, &pre.f_mono, "DNAm AGE / YEARS", 2.0, AMBER, pa, Align::Left);
    c.text(1786.0, 383.0, 12.0, &pre.f_mono, "30 SAMPLES / 353 CpGs", 1.4, MUTED, 0.9 * pa, Align::Right);
    let gx0 = 916.0f32;
    let gx1 = 1774.0f32;
    let gy0 = 424.0f32;
    let gy1 = 786.0f32;
    let day_x0 = 916.0f32;
    let day_x1 = 1482.0f32;
    let sep_x = 1514.0f32;
    let ipsc_x = 1602.0f32;
    let hesc_x = 1730.0f32;
    let vy = |v: f32| -> f32 { gy1 - ((v + 8.0) / 76.0) * (gy1 - gy0) };
    let dx_day = |d: f32| -> f32 { lerp(day_x0, day_x1, d / 28.0) };
    for &v in &[60.0f32, 40.0, 20.0, 0.0] {
        let y = vy(v);
        c.hline(gx0, y, gx1 - gx0, if v == 0.0 { 1.4 } else { 1.0 }, BONE, if v == 0.0 { 0.30 } else { 0.13 } * pa);
        c.text(898.0, y + 4.0, 11.5, &pre.f_mono, &format!("{:.0}", v), 0.6, MUTED, 0.9 * pa, Align::Right);
    }
    c.dashed_a(sep_x, gy0, sep_x, gy1, MUTED, 0.42 * pa, 1.4, 7.0, 7.0);
    let p = ease_in_out(smoothstep(0.65, 3.15, u));
    let mut prev: Option<(f32, f32)> = None;
    let n = 220usize;
    for i in 0..=n {
        let frac = i as f32 / n as f32;
        if frac > p + 0.0001 {
            break;
        }
        let day = frac * 28.0;
        let x = dx_day(day);
        let y = vy(mean_age(day));
        if let Some((px, py)) = prev {
            c.aline(px, py, x, y, JADE_HOT, 0.95 * pa, 3.8);
        }
        prev = Some((x, y));
    }
    let counts = [3i32, 2, 3, 3, 2, 2, 3];
    let mut seen = [0i32; 7];
    for &(day, milli) in DAY_SAMPLES.iter() {
        let gi = GROUP_DAYS.iter().position(|&d| (d - day).abs() < 0.01).unwrap_or(0);
        let idx = seen[gi];
        seen[gi] += 1;
        let spread = (idx as f32 - (counts[gi] - 1) as f32 * 0.5) * 0.55;
        let frac = day / 28.0;
        let a = pa * smoothstep(frac - 0.02, frac + 0.05, p);
        if a > 0.01 {
            let x = dx_day(day + spread);
            let y = vy(milli / 1000.0);
            let col = if gi == 1 { AMBER } else { JADE };
            c.dot(x, y, 4.6, col, 0.50 * a);
        }
    }
    if p > 0.80 {
        let ea = pa * smoothstep(0.82, 0.98, p);
        for (i, &milli) in IPSC_AGES.iter().enumerate() {
            let x = ipsc_x + (i % 3) as f32 * 11.0 - 11.0;
            let y = vy(milli / 1000.0);
            c.dot(x, y, 4.6, CYAN, 0.58 * ea);
        }
        for (i, &milli) in HESC_AGES.iter().enumerate() {
            let x = hesc_x + (i as f32 - 1.0) * 11.0;
            let y = vy(milli / 1000.0);
            c.dot(x, y, 4.6, AMBER, 0.62 * ea);
        }
    }
    for (i, &day) in GROUP_DAYS.iter().enumerate() {
        let frac = day / 28.0;
        let a = pa * smoothstep(frac - 0.025, frac + 0.04, p);
        if a <= 0.01 {
            continue;
        }
        let x = dx_day(day);
        let mean = GROUP_MEANS_MILLI[i] / 1000.0;
        let y = vy(mean);
        let col = if i == 1 { AMBER } else { JADE_HOT };
        c.glow(x, y, 36.0, col, 0.18 * a);
        c.dot(x, y, 8.0, col, 0.98 * a);
        c.ring_a(x, y, 14.0, 1.4, col, 0.50 * a);
        let label = format!("{:.2}", mean);
        let ly = if i == 1 { y - 24.0 } else { y - 22.0 };
        c.text(x, ly, 11.5, &pre.f_mono, &label, 0.6, if i == 1 { AMBER } else { BONE }, 0.94 * a, Align::Center);
    }
    if let Some((tx, ty)) = prev {
        c.glow(tx, ty, 34.0, JADE, 0.25 * pa);
        c.dot(tx, ty, 5.2, BONE, 0.96 * pa);
    }
    for (i, &day) in GROUP_DAYS.iter().enumerate() {
        c.text(dx_day(day), gy1 + 23.0, 11.5, &pre.f_mono, &format!("{:.0}", day), 0.6, MUTED, 0.92 * pa, Align::Center);
        let _ = i;
    }
    c.text(ipsc_x, gy1 + 23.0, 11.5, &pre.f_mono, "iPSC", 0.8, CYAN, 0.92 * pa, Align::Center);
    c.text(hesc_x, gy1 + 23.0, 11.5, &pre.f_mono, "hESC", 0.8, AMBER, 0.92 * pa, Align::Center);
    if p > 0.84 {
        c.text(ipsc_x, vy(0.0) - 30.0, 11.5, &pre.f_mono, "-0.31", 0.8, CYAN, 0.9 * pa * smoothstep(0.84, 0.98, p), Align::Center);
        c.text(hesc_x, vy(0.0) - 30.0, 11.5, &pre.f_mono, "0.03", 0.8, AMBER, 0.9 * pa * smoothstep(0.84, 0.98, p), Align::Center);
    }
    c.text(856.0, 828.0, 11.5, &pre.f_mono, "SAMPLE DOTS: REAL GSE54848 DNAm AGES", 1.0, MUTED, 0.78 * pa, Align::Left);
    c.text(1786.0, 828.0, 11.5, &pre.f_mono, "GROUP MEANS: DAY 0 -> DAY 28", 1.0, MUTED, 0.78 * pa, Align::Right);
}

fn scene_real(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    let _ = t;
    kicker(c, pre, "01", "REAL DATA", JADE, 98.0, 190.0, env * smoothstep(0.08, 0.50, u));
    c.text(96.0, 294.0 - (1.0 - ease_out_cubic(smoothstep(0.16, 0.78, u))) * 20.0, 74.0, &pre.f_display, "THE REAL CLOCK.", 0.0, BONE, env * smoothstep(0.16, 0.66, u), Align::Left);
    c.text(100.0, 342.0, 22.0, &pre.f_medium, "353-CpG Horvath clock on real human data.", 0.2, BONE, env * smoothstep(0.30, 0.78, u), Align::Left);
    c.text(100.0, 374.0, 14.0, &pre.f_mono, "GSE54848 / DERMAL FIBROBLASTS + OSKM / 30 SAMPLES", 1.1, MUTED, 0.94 * env * smoothstep(0.38, 0.84, u), Align::Left);
    let am = env * smoothstep(0.78, 1.28, u);
    c.glow(260.0, 520.0, 210.0, JADE, 0.09 * am);
    c.text(94.0, 566.0, 152.0, &pre.f_display, "53.98", 0.0, JADE_HOT, am, Align::Left);
    c.text(100.0, 606.0, 14.5, &pre.f_mono, "YEARS LOST / DAY 0 -> DAY 28", 2.0, AMBER, env * smoothstep(0.98, 1.42, u), Align::Left);
    c.text(100.0, 636.0, 14.5, &pre.f_mono, "53.55 -> -0.43 YEARS / GROUP MEANS", 1.3, MUTED, 0.9 * env * smoothstep(1.08, 1.5, u), Align::Left);
    let rows = [
        ("30 / 30 samples exact", JADE),
        ("353 / 353 CpGs matched", JADE),
        ("max |DELTA| = 0 milli-years vs f64", AMBER),
        ("5 missing CpGs skipped, never imputed", ROSE),
    ];
    for (i, &(line, col)) in rows.iter().enumerate() {
        let ts = 1.15 + i as f32 * 0.17;
        let a = env * smoothstep(ts, ts + 0.30, u);
        let y = 698.0 + i as f32 * 40.0;
        c.disc(106.0, y - 6.0, 3.6, col, 0.95 * a);
        c.text(122.0, y, 17.5, &pre.f_mono, line, 0.5, BONE, 0.94 * a, Align::Left);
    }
    c.text(100.0, 946.0, 25.0, &pre.f_medium, "Every sample matches f64 to 0 milli-years.", 0.3, BONE, env * smoothstep(1.85, 2.35, u), Align::Left);
    draw_real_chart(c, pre, u, env);
}

// ------------------------------------------------------------------ scene 02: external cohorts

fn scene_external(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    let _ = t;
    kicker(c, pre, "02", "EXTERNAL DATA", JADE, 98.0, 190.0, env * smoothstep(0.08, 0.50, u));
    c.text(94.0, 298.0 - (1.0 - ease_out_cubic(smoothstep(0.16, 0.78, u))) * 20.0, 82.0, &pre.f_display, "TWO COHORTS.", 0.0, BONE, env * smoothstep(0.16, 0.66, u), Align::Left);
    c.text(100.0, 344.0, 22.0, &pre.f_medium, "The same clock on two more whole-blood studies.", 0.2, BONE, env * smoothstep(0.30, 0.78, u), Align::Left);
    c.text(100.0, 378.0, 13.5, &pre.f_mono, "GSE40279 + GSE41169 / 450K / 353 CpGs / NO IMPUTATION", 1.15, MUTED, 0.94 * env * smoothstep(0.38, 0.84, u), Align::Left);
    let am = env * smoothstep(0.72, 1.22, u);
    c.glow(248.0, 524.0, 205.0, JADE, 0.10 * am);
    c.text(94.0, 566.0, 148.0, &pre.f_display, "732", 0.0, JADE_HOT, am, Align::Left);
    c.text(100.0, 606.0, 14.5, &pre.f_mono, "COMPLETE PROFILES / 353 CpGs / 0 IMPUTED", 1.8, AMBER, env * smoothstep(0.95, 1.40, u), Align::Left);
    c.text(100.0, 634.0, 13.0, &pre.f_mono, "EXTERNAL PUBLIC COHORTS / GROUP-LEVEL VALIDATION", 1.15, MUTED, 0.9 * env * smoothstep(1.05, 1.48, u), Align::Left);
    let rows = [
        ("GSE40279: n 656 / r 0.918 / MAE 4.77 y", JADE),
        ("GSE41169: n 76 complete / r 0.942 / MAE 2.90 y", JADE),
        ("19 incomplete profiles excluded, never filled", AMBER),
        ("GSE50660 rejected: 2 missing Horvath probes", ROSE),
    ];
    for (i, &(line, col)) in rows.iter().enumerate() {
        let ts = 1.18 + i as f32 * 0.17;
        let a = env * smoothstep(ts, ts + 0.30, u);
        let y = 694.0 + i as f32 * 38.0;
        c.disc(106.0, y - 6.0, 3.6, col, 0.95 * a);
        c.text(122.0, y, 17.0, &pre.f_mono, line, 0.5, BONE, 0.94 * a, Align::Left);
    }
    c.text(100.0, 946.0, 24.0, &pre.f_medium, "Group signal reproduced. Per-person error is still years.", 0.3, BONE, env * smoothstep(2.05, 2.55, u), Align::Left);

    let pa = env * smoothstep(0.22, 0.68, u);
    if pa <= 0.0 {
        return;
    }
    glass_panel(c, 1020.0, 330.0, 800.0, 572.0, pa, JADE);
    c.text(1058.0, 366.0, 13.5, &pre.f_mono, "CALIBRATION / PREDICTED vs TRUE AGE", 1.55, AMBER, pa, Align::Left);
    c.text(1782.0, 366.0, 11.5, &pre.f_mono, "2 COHORTS / 732 PROFILES", 1.2, MUTED, 0.9 * pa, Align::Right);
    let gx0 = 1112.0f32;
    let gx1 = 1774.0f32;
    let gy0 = 430.0f32;
    let gy1 = 744.0f32;
    let xv = |v: f32| -> f32 { lerp(gx0, gx1, ((v - 15.0) / 80.0).max(0.0).min(1.0)) };
    let yv = |v: f32| -> f32 { gy1 - ((v - 15.0) / 80.0).max(0.0).min(1.0) * (gy1 - gy0) };
    for &v in &[20.0f32, 40.0, 60.0, 80.0] {
        c.hline(gx0, yv(v), gx1 - gx0, 1.0, BONE, 0.11 * pa);
        c.fill_rect(xv(v), gy0, 1.0, gy1 - gy0, BONE, 0.11 * pa);
        c.text(gx0 - 18.0, yv(v) + 4.0, 11.0, &pre.f_mono, &format!("{:.0}", v), 0.5, MUTED, 0.85 * pa, Align::Right);
        c.text(xv(v), gy1 + 22.0, 11.0, &pre.f_mono, &format!("{:.0}", v), 0.5, MUTED, 0.85 * pa, Align::Center);
    }
    c.dashed_a(xv(15.0), yv(15.0), xv(95.0), yv(95.0), BONE, 0.34 * pa, 1.4, 6.0, 6.0);
    c.text(gx1, gy1 + 46.0, 10.5, &pre.f_mono, "TRUE AGE / YEARS / IDENTITY DASHED", 1.0, MUTED, 0.78 * pa, Align::Right);

    // GSE40279: measured calibration slope 0.79658, intercept 10.6833 years.
    let p1 = smoothstep(0.55, 1.55, u);
    let n1 = 64usize;
    let mut prev1: Option<(f32, f32)> = None;
    for i in 0..=n1 {
        let frac = i as f32 / n1 as f32;
        if frac > p1 + 0.0001 {
            break;
        }
        let age = 19.0 + frac * 76.0;
        let pred = 0.79658 * age + 10.6833;
        let pt = (xv(age), yv(pred));
        if let Some((px, py)) = prev1 {
            c.aline(px, py, pt.0, pt.1, JADE_HOT, 0.96 * pa, 3.6);
        }
        prev1 = Some(pt);
    }
    if let Some((px, py)) = prev1 {
        c.glow(px, py, 28.0, JADE, 0.20 * pa);
        c.dot(px, py, 6.0, JADE_HOT, 0.98 * pa);
    }
    // GSE41169: measured calibration slope 1.03566, intercept -0.6244 years.
    let p2 = smoothstep(0.95, 1.95, u);
    let n2 = 48usize;
    let mut prev2: Option<(f32, f32)> = None;
    for i in 0..=n2 {
        let frac = i as f32 / n2 as f32;
        if frac > p2 + 0.0001 {
            break;
        }
        let age = 18.0 + frac * 47.0;
        let pred = 1.03566 * age - 0.6244;
        let pt = (xv(age), yv(pred));
        if let Some((px, py)) = prev2 {
            c.aline(px, py, pt.0, pt.1, CYAN, 0.96 * pa, 3.6);
        }
        prev2 = Some(pt);
    }
    if let Some((px, py)) = prev2 {
        c.glow(px, py, 28.0, CYAN, 0.20 * pa);
        c.dot(px, py, 6.0, CYAN, 0.98 * pa);
    }
    c.aline(1058.0, 790.0, 1108.0, 790.0, JADE_HOT, 0.95 * pa, 3.4);
    c.text(1120.0, 795.0, 12.5, &pre.f_mono, "GSE40279  n 656  r 0.918  MAE 4.77 y", 1.15, BONE, 0.94 * pa, Align::Left);
    c.aline(1058.0, 826.0, 1108.0, 826.0, CYAN, 0.95 * pa, 3.4);
    c.text(1120.0, 831.0, 12.5, &pre.f_mono, "GSE41169  n 76 complete  r 0.942  MAE 2.90 y", 1.15, BONE, 0.94 * pa, Align::Left);
    c.text(1058.0, 872.0, 11.5, &pre.f_mono, "SLOPE 0.797 vs 1.036 / SEVERAL-YEAR INDIVIDUAL ERROR", 1.05, MUTED, 0.84 * pa, Align::Left);
}

// ------------------------------------------------------------------ scene 03: reversible kernel

fn scene_reversible(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    kicker(c, pre, "03", "REVERSIBLE KERNEL", JADE, 98.0, 190.0, env * smoothstep(0.08, 0.50, u));
    c.text(94.0, 302.0 - (1.0 - ease_out_cubic(smoothstep(0.14, 0.74, u))) * 20.0, 86.0, &pre.f_display, "REWIND", 0.0, BONE, env * smoothstep(0.14, 0.62, u), Align::Left);
    c.text(94.0, 396.0 - (1.0 - ease_out_cubic(smoothstep(0.28, 0.88, u))) * 20.0, 86.0, &pre.f_display, "THE CLOCK.", 0.0, JADE_HOT, env * smoothstep(0.28, 0.76, u), Align::Left);
    c.text(98.0, 446.0, 14.5, &pre.f_mono, "src/horvath_rev.cy / score_horvath_353", 1.2, AMBER, env * smoothstep(0.42, 0.88, u), Align::Left);
    let rows = [
        ("3,430,529 gates emitted", JADE),
        ("0 garbage bits / 0.0 J Landauer", AMBER),
        ("353 / 353 CpGs restored", JADE),
        ("2022 signed-digit shift-adds", MUTED),
        ("revcheck max |DELTA| 0.000000", JADE),
    ];
    for (i, &(line, col)) in rows.iter().enumerate() {
        let ts = 0.75 + i as f32 * 0.16;
        let a = env * smoothstep(ts, ts + 0.30, u);
        let y = 552.0 + i as f32 * 40.0;
        c.disc(106.0, y - 6.0, 3.6, col, 0.95 * a);
        c.text(122.0, y, 17.5, &pre.f_mono, line, 0.5, BONE, 0.94 * a, Align::Left);
    }
    let pa = env * smoothstep(0.22, 0.68, u);
    glass_panel(c, 840.0, 340.0, 984.0, 560.0, pa, JADE);
    c.text(880.0, 383.0, 13.5, &pre.f_mono, "353-CpG STATE VECTOR / FORWARD <-> UNCALL", 1.7, AMBER, pa, Align::Left);
    let cols = 118usize;
    let cw = 6.4f32;
    let pitch = 7.55f32;
    let mat_x0 = 887.0f32;
    let mat_y0 = 424.0f32;
    let is_rew = u >= 2.30;
    let fwd = smoothstep(0.55, 2.25, u);
    let rew = smoothstep(2.35, 4.05, u);
    let front = if !is_rew { fwd * 353.0 } else { (1.0 - rew) * 353.0 };
    for i in 0..353usize {
        let r = i / cols;
        let cc = i % cols;
        let x = mat_x0 + cc as f32 * pitch;
        let y = mat_y0 + r as f32 * 38.0;
        let lit = (i as f32) < front;
        let near = (i as f32 - front).abs() < 2.6;
        let col = if near {
            if is_rew { VERM } else { JADE_HOT }
        } else if lit {
            JADE
        } else {
            BONE
        };
        let pul = 0.34 + 0.46 * (t * 3.1 + i as f32 * 0.27).sin().abs();
        let a = if near {
            1.0
        } else if lit {
            pul
        } else {
            0.085
        };
        c.fill_rect(x, y, cw, 26.0, col, a * pa);
    }
    let wave_x = mat_x0 + (front / 353.0) * (117.0 * pitch + cw);
    if pa > 0.0 {
        let wc = if is_rew { VERM } else { JADE_HOT };
        c.glow(wave_x.min(1770.0).max(890.0), mat_y0 + 64.0, 90.0, wc, 0.16 * pa);
        c.aline(wave_x.min(1770.0).max(890.0), mat_y0 - 8.0, wave_x.min(1770.0).max(890.0), mat_y0 + 126.0, wc, 0.75 * pa, 2.4);
    }
    let bx0 = 887.0f32;
    let bx1 = 1777.0f32;
    let by = 594.0f32;
    c.aline(bx0, by, bx1, by, BONE, 0.20 * pa, 2.4);
    let prog = (front / 353.0).max(0.0).min(1.0);
    let wc = if is_rew { VERM } else { JADE };
    c.aline(bx0, by, lerp(bx0, bx1, prog), by, wc, 0.9 * pa, 3.6);
    c.dot(lerp(bx0, bx1, prog), by, 6.0, wc, 0.98 * pa);
    for i in 0..=4 {
        let x = lerp(bx0, bx1, i as f32 / 4.0);
        c.hline(x, by, 1.4, 13.0, BONE, 0.22 * pa);
    }
    c.text(bx0, by + 32.0, 13.0, &pre.f_mono, "FORWARD / 353 CpGs", 1.6, if !is_rew { JADE } else { MUTED }, 0.95 * pa, Align::Left);
    c.text(bx1, by + 32.0, 13.0, &pre.f_mono, "REWIND / UNCALL", 1.6, if is_rew { VERM } else { MUTED }, 0.95 * pa, Align::Right);
    c.text(880.0, 682.0, 13.5, &pre.f_mono, "MAX |DELTA| / FORWARD vs UNCALL", 1.8, AMBER, pa, Align::Left);
    c.text(874.0, 814.0, 132.0, &pre.f_display, "0.000000", 0.0, JADE_HOT, pa, Align::Left);
    c.brackets(1500.0, 704.0, 280.0, 76.0, 18.0, 2.0, JADE, 0.8 * pa);
    c.text(1640.0, 738.0, 17.0, &pre.f_mono, "REVCHECK PASS", 1.8, JADE_HOT, pa, Align::Center);
    c.text(1640.0, 762.0, 11.5, &pre.f_mono, "1 PAIR / 0.000000", 1.2, MUTED, 0.92 * pa, Align::Center);
    c.text(100.0, 950.0, 25.0, &pre.f_medium, "Every step has a compiler-derived inverse.", 0.3, BONE, env * smoothstep(1.2, 1.7, u), Align::Left);
}

// ------------------------------------------------------------------ scene 04: OSKM trajectory

fn draw_oskm_chart(c: &mut Canvas, pre: &Pre, u: f32, env: f32) {
    let pa = env * smoothstep(0.20, 0.65, u);
    if pa <= 0.0 {
        return;
    }
    glass_panel(c, 790.0, 340.0, 1034.0, 520.0, pa, AMBER);
    c.text(828.0, 383.0, 13.5, &pre.f_mono, "MODEL AGE / YEARS", 2.0, AMBER, pa, Align::Left);
    c.text(1788.0, 383.0, 12.0, &pre.f_mono, "FITTED LOGISTIC + DAY-3 TRANSIENT", 1.3, MUTED, 0.9 * pa, Align::Right);
    let gx0 = 872.0f32;
    let gx1 = 1774.0f32;
    let gy0 = 424.0f32;
    let gy1 = 780.0f32;
    let day_x0 = 910.0f32;
    let day_x1 = 1736.0f32;
    let vy = |v: f32| -> f32 { gy1 - ((v + 8.0) / 76.0) * (gy1 - gy0) };
    let dx_day = |d: f32| -> f32 { lerp(day_x0, day_x1, d / 28.0) };
    for &v in &[60.0f32, 40.0, 20.0, 0.0] {
        let y = vy(v);
        c.hline(gx0, y, gx1 - gx0, if v == 0.0 { 1.4 } else { 1.0 }, BONE, if v == 0.0 { 0.30 } else { 0.13 } * pa);
        c.text(854.0, y + 4.0, 11.5, &pre.f_mono, &format!("{:.0}", v), 0.6, MUTED, 0.9 * pa, Align::Right);
    }
    for &d in &[0.0f32, 7.0, 14.0, 21.0, 28.0] {
        let x = dx_day(d);
        c.hline(x, gy0, 1.0, gy1 - gy0, BONE, 0.06 * pa);
    }
    let p = ease_in_out(smoothstep(0.55, 3.35, u));
    // Real day samples as faint scatter under the fitted curve.
    let counts = [3i32, 2, 3, 3, 2, 2, 3];
    let mut seen = [0i32; 7];
    for &(day, milli) in DAY_SAMPLES.iter() {
        let gi = GROUP_DAYS.iter().position(|&d| (d - day).abs() < 0.01).unwrap_or(0);
        let idx = seen[gi];
        seen[gi] += 1;
        let spread = (idx as f32 - (counts[gi] - 1) as f32 * 0.5) * 0.38;
        let frac = day / 28.0;
        let a = pa * smoothstep(frac - 0.03, frac + 0.04, p);
        if a > 0.01 {
            c.dot(dx_day(day + spread), vy(milli / 1000.0), 3.8, MUTED, 0.42 * a);
        }
    }
    let mut prev: Option<(f32, f32)> = None;
    let n = 300usize;
    for i in 0..=n {
        let frac = i as f32 / n as f32;
        if frac > p + 0.0001 {
            break;
        }
        let day = frac * 28.0;
        let x = dx_day(day);
        let y = vy(model_age(day));
        if let Some((px, py)) = prev {
            c.aline(px, py, x, y, JADE_HOT, 0.95 * pa, 3.8);
        }
        prev = Some((x, y));
    }
    for (i, &day) in GROUP_DAYS.iter().enumerate() {
        let frac = day / 28.0;
        let a = pa * smoothstep(frac - 0.025, frac + 0.04, p);
        if a <= 0.01 {
            continue;
        }
        let x = dx_day(day);
        let mean = GROUP_MEANS_MILLI[i] / 1000.0;
        let y = vy(mean);
        let col = if i == 1 { AMBER } else { JADE_HOT };
        c.glow(x, y, 34.0, col, 0.16 * a);
        c.dot(x, y, 7.8, col, 0.98 * a);
        c.ring_a(x, y, 13.0, 1.3, col, 0.48 * a);
        if i != 1 {
            let ly = if i == 0 { y - 22.0 } else { y - 18.0 };
            c.text(x, ly, 11.0, &pre.f_mono, &format!("{:.2}", mean), 0.5, BONE, 0.86 * a, Align::Center);
        }
    }
    if p > 0.10 {
        let x3 = dx_day(3.0);
        let y3 = vy(58.156);
        let ca = pa * smoothstep(0.35, 0.70, p) * smoothstep(0.10, 0.25, p);
        c.text(x3 + 44.0, y3 - 20.0, 13.0, &pre.f_mono, "DAY 3 / +4.608 y TRANSIENT", 1.3, AMBER, ca, Align::Left);
        c.aline(x3 + 27.0, y3 - 25.0, x3 + 8.0, y3 - 8.0, AMBER, 0.65 * ca, 1.6);
    }
    if let Some((tx, ty)) = prev {
        c.glow(tx, ty, 34.0, JADE, 0.26 * pa);
        c.dot(tx, ty, 5.4, BONE, 0.96 * pa);
    }
    for &day in &GROUP_DAYS {
        c.text(dx_day(day), gy1 + 22.0, 11.5, &pre.f_mono, &format!("{:.0}", day), 0.6, MUTED, 0.92 * pa, Align::Center);
    }
    c.text(828.0, 839.0, 11.0, &pre.f_mono, "f(d) = floor + (top - floor) / (1 + exp(k*(d - t0))) + day3 transient", 0.9, MUTED, 0.78 * pa, Align::Left);
    c.text(1788.0, 839.0, 11.0, &pre.f_mono, "FLOOR -1.750 / TOP 56.800 / k 0.360 / t0 11.88 d", 0.9, MUTED, 0.78 * pa, Align::Right);
}

fn scene_oskm(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    let _ = t;
    kicker(c, pre, "04", "OSKM TRAJECTORY", AMBER, 98.0, 190.0, env * smoothstep(0.08, 0.50, u));
    c.text(94.0, 296.0 - (1.0 - ease_out_cubic(smoothstep(0.16, 0.78, u))) * 20.0, 72.0, &pre.f_display, "THE TRAJECTORY.", 0.0, BONE, env * smoothstep(0.16, 0.66, u), Align::Left);
    c.text(100.0, 344.0, 22.0, &pre.f_medium, "Real-fitted OSKM dynamics.", 0.2, BONE, env * smoothstep(0.30, 0.78, u), Align::Left);
    c.text(100.0, 376.0, 14.0, &pre.f_mono, "GSE54848 / DAY 0-28 / 7 REAL GROUP MEANS", 1.2, MUTED, 0.94 * env * smoothstep(0.38, 0.84, u), Align::Left);
    let am = env * smoothstep(0.75, 1.25, u);
    c.glow(250.0, 510.0, 200.0, AMBER, 0.09 * am);
    c.text(94.0, 556.0, 132.0, &pre.f_display, "1.925", 0.0, JADE_HOT, am, Align::Left);
    c.text(100.0, 594.0, 14.5, &pre.f_mono, "YEARS RMSE / REAL LOGISTIC FIT", 2.0, AMBER, env * smoothstep(0.95, 1.38, u), Align::Left);
    c.text(100.0, 624.0, 13.0, &pre.f_mono, "FLOOR -1.750 / TOP 56.800 / k 0.360 / t0 11.88 d", 1.1, MUTED, 0.9 * env * smoothstep(1.05, 1.48, u), Align::Left);
    let rows = [
        ("28 daily steps / 353 CpGs", JADE),
        ("357 state fields / 2,856 bytes live", AMBER),
        ("0 stored checkpoints", JADE),
        ("revtrain inv^N o f^N = id", AMBER),
        ("358,394 gates / 0 garbage bits", JADE),
    ];
    for (i, &(line, col)) in rows.iter().enumerate() {
        let ts = 1.20 + i as f32 * 0.17;
        let a = env * smoothstep(ts, ts + 0.30, u);
        let y = 682.0 + i as f32 * 37.0;
        c.disc(106.0, y - 6.0, 3.6, col, 0.95 * a);
        c.text(122.0, y, 17.0, &pre.f_mono, line, 0.5, BONE, 0.94 * a, Align::Left);
    }
    c.text(100.0, 946.0, 25.0, &pre.f_medium, "It learns forward. It unlearns to birth, bit-exactly.", 0.3, BONE, env * smoothstep(1.9, 2.4, u), Align::Left);
    draw_oskm_chart(c, pre, u, env);
}

// ------------------------------------------------------------------ scene 05: bare silicon

fn scene_silicon(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    kicker(c, pre, "05", "BARE SILICON", AMBER, 98.0, 190.0, env * smoothstep(0.08, 0.50, u));
    c.text(94.0, 298.0 - (1.0 - ease_out_cubic(smoothstep(0.16, 0.78, u))) * 20.0, 84.0, &pre.f_display, "BARE SILICON.", 0.0, BONE, env * smoothstep(0.16, 0.66, u), Align::Left);
    c.text(100.0, 348.0, 22.0, &pre.f_medium, "The 353-CpG step on Apple Neural Engine.", 0.2, BONE, env * smoothstep(0.30, 0.78, u), Align::Left);
    c.text(100.0, 380.0, 14.0, &pre.f_mono, "e5rt / HWX / NO COREML / FORWARD + ADJOINT", 1.2, MUTED, 0.94 * env * smoothstep(0.38, 0.84, u), Align::Left);

    let cam = camera_at(5, u, scene_dur(5));
    let (dcx, dcy) = dest_from_src(cam, 0.50, 0.46);
    let cx = dcx * 1920.0;
    let cy = dcy * 1080.0;
    let pa = env * smoothstep(0.22, 0.70, u);
    c.glow(cx, cy, 340.0, JADE, 0.10 * pa);
    c.glow(cx, cy, 220.0, AMBER, 0.07 * pa);
    c.ring_a(cx, cy, 336.0, 1.2, BONE, 0.16 * pa);
    c.ring_a(cx, cy, 300.0, 1.0, AMBER, 0.15 * pa);
    c.ring_a(cx, cy, 212.0, 0.9, JADE, 0.12 * pa);
    let wave = (u * 0.55) % 1.0;
    for i in 0..512usize {
        let ang = -PI * 0.5 + i as f32 * TAU / 512.0 + t * 0.05;
        let rr = if i < 354 { 318.0 } else { 336.0 };
        let x = cx + rr * ang.cos();
        let y = cy + rr * ang.sin();
        if i < 354 {
            let q = i as f32 / 354.0;
            let d = (q - wave).abs();
            let dmin = d.min(1.0 - d);
            let hi = (1.0 - dmin / 0.10).max(0.0);
            let col = if i % 37 == 0 { AMBER } else { JADE };
            let tw = 0.28 + 0.25 * (t * 2.6 + i as f32 * 0.17).sin().abs();
            c.dot(x, y, 1.9 + 1.5 * hi, col, (tw + 0.68 * hi) * pa);
        } else {
            c.dot(x, y, 1.3, BONE, 0.10 * pa);
        }
    }
    for i in 0..4 {
        let ang = t * 0.16 + i as f32 * TAU / 4.0;
        let x = cx + 318.0 * ang.cos();
        let y = cy + 318.0 * ang.sin();
        c.dot(x, y, 5.0, if i % 2 == 0 { AMBER } else { JADE_HOT }, 0.9 * pa);
    }
    c.fill_rect(cx - 312.0, cy + 386.0, 624.0, 32.0, INK, 0.40 * pa);
    c.text_sh(cx, cy + 408.0, 13.8, &pre.f_mono, "FORWARD 28 TICKS / ADJOINT 1 TICK / 354 LANES -> PADDED 512", 1.30, AMBER, 0.96 * pa, Align::Center);

    let am = env * smoothstep(0.75, 1.25, u);
    c.text(94.0, 560.0, 108.0, &pre.f_display, "354 / 354", 0.0, JADE_HOT, am, Align::Left);
    c.text(100.0, 598.0, 14.5, &pre.f_mono, "LANES MATCH CPU VM / MAX |DELTA| 0", 1.9, AMBER, env * smoothstep(0.95, 1.38, u), Align::Left);
    let rows = [
        ("e5rt / HWX / 573,440 hwx bytes", JADE),
        ("coreml_used 0 / external runtime 0", AMBER),
        ("28 forward ticks / 1 adjoint tick", JADE),
        ("graph lanes 354 / padded 512", AMBER),
        ("354 x 512 matrix / fp16 exact", JADE),
    ];
    for (i, &(line, col)) in rows.iter().enumerate() {
        let ts = 1.18 + i as f32 * 0.16;
        let a = env * smoothstep(ts, ts + 0.30, u);
        let y = 664.0 + i as f32 * 37.0;
        c.disc(106.0, y - 6.0, 3.6, col, 0.95 * a);
        c.text(122.0, y, 17.0, &pre.f_mono, line, 0.5, BONE, 0.94 * a, Align::Left);
    }
    c.text(100.0, 950.0, 25.0, &pre.f_medium, "Same integers on Coyote VM, Rust host, and Apple silicon.", 0.3, BONE, env * smoothstep(1.85, 2.35, u), Align::Left);
}

// ------------------------------------------------------------------ scene 06: blind screening

fn scene_blind(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    kicker(c, pre, "06", "BLIND SCREENING", JADE, 98.0, 190.0, env * smoothstep(0.08, 0.50, u));
    c.text(94.0, 298.0 - (1.0 - ease_out_cubic(smoothstep(0.16, 0.78, u))) * 20.0, 84.0, &pre.f_display, "BLIND SCREEN.", 0.0, BONE, env * smoothstep(0.16, 0.66, u), Align::Left);
    c.text(100.0, 348.0, 22.0, &pre.f_medium, "Yao-garbled Horvath scoring.", 0.2, BONE, env * smoothstep(0.30, 0.78, u), Align::Left);
    c.text(100.0, 380.0, 14.0, &pre.f_mono, "RAW CpGs STAY ENCRYPTED / score_horvath_353", 1.2, MUTED, 0.94 * env * smoothstep(0.38, 0.84, u), Align::Left);
    let am = env * smoothstep(0.72, 1.22, u);
    c.glow(150.0, 540.0, 190.0, JADE, 0.11 * am);
    c.text(94.0, 618.0, 188.0, &pre.f_display, "0", 0.0, JADE_HOT, am, Align::Left);
    c.text(232.0, 540.0, 14.0, &pre.f_mono, "WRONG-KEY COLLISIONS", 2.0, AMBER, env * smoothstep(0.92, 1.32, u), Align::Left);
    c.text(232.0, 576.0, 24.0, &pre.f_medium, "Every wrong key fails closed.", 0.3, BONE, env * smoothstep(1.0, 1.42, u), Align::Left);
    c.text(232.0, 606.0, 13.0, &pre.f_mono, "128-bit labels / bilateral tables", 1.2, MUTED, 0.9 * env * smoothstep(1.08, 1.48, u), Align::Left);
    let rows = [
        ("37,701,444 table entries", JADE),
        ("faithful = true / inverse_labels = true", AMBER),
        ("3 x randomized response / eps = 0.5", JADE),
        ("DP budget eps = 1.5 <= 2.0", JADE),
        ("enc_rev score_horvath_353", MUTED),
    ];
    for (i, &(line, col)) in rows.iter().enumerate() {
        let ts = 1.28 + i as f32 * 0.16;
        let a = env * smoothstep(ts, ts + 0.30, u);
        let y = 686.0 + i as f32 * 37.0;
        c.disc(106.0, y - 6.0, 3.6, col, 0.95 * a);
        c.text(122.0, y, 17.0, &pre.f_mono, line, 0.5, BONE, 0.94 * a, Align::Left);
    }
    c.text(100.0, 948.0, 24.0, &pre.f_medium, "The raw methylation profile never leaves the garbled labels.", 0.3, BONE, env * smoothstep(1.95, 2.45, u), Align::Left);

    let pa = env * smoothstep(0.28, 0.78, u);
    let cam = camera_at(6, u, scene_dur(6));
    let (pcx, pcy) = dest_from_src(cam, 0.50, 0.50);
    let cx = pcx * 1920.0;
    let cy = pcy * 1080.0;
    c.ring_a(cx, cy, 250.0, 1.0, JADE, 0.13 * pa);
    c.ring_a(cx, cy, 292.0, 1.0, AMBER, 0.11 * pa);
    for i in 0..24 {
        let ang = i as f32 * TAU / 24.0 + t * 0.14;
        let rr = if i % 2 == 0 { 250.0 } else { 292.0 };
        c.dot(cx + rr * ang.cos(), cy + rr * ang.sin(), 2.8, if i % 3 == 0 { AMBER } else { JADE }, (0.45 + 0.35 * (t * 1.7 + i as f32).sin().abs()) * pa);
    }

    // Garbled 128-bit label lattice.
    let gx0 = 1436.0f32;
    let gy0 = 426.0f32;
    let pitch = 19.0f32;
    let cell = 14.0f32;
    c.fill_rect(1408.0, 400.0, 330.0, 196.0, INK, 0.38 * pa);
    c.brackets(1408.0, 400.0, 330.0, 196.0, 18.0, 1.8, JADE, 0.52 * pa);
    for i in 0..128usize {
        let r = i / 16;
        let cc = i % 16;
        let x = gx0 + cc as f32 * pitch;
        let y = gy0 + r as f32 * pitch;
        let tw = (t * 2.8 + i as f32 * 0.41).sin().abs();
        let col = if (i * 7 + (t * 2.0) as usize) % 19 == 0 {
            AMBER
        } else if i % 11 == 0 {
            CYAN
        } else {
            JADE
        };
        let a = (0.18 + 0.66 * tw * tw) * pa;
        c.fill_rect(x, y, cell, cell, col, a);
    }
    c.text(1740.0, 388.0, 12.5, &pre.f_mono, "128-BIT GARBLED LABELS", 1.4, AMBER, 0.95 * pa, Align::Right);
    c.text(1740.0, 618.0, 11.5, &pre.f_mono, "37.7M TABLE ENTRIES", 1.2, MUTED, 0.9 * pa, Align::Right);

    // DP release badge.
    let da = pa * smoothstep(1.15, 1.60, u);
    c.fill_rect(1358.0, 636.0, 390.0, 72.0, INK, 0.62 * da);
    c.brackets(1358.0, 636.0, 390.0, 72.0, 18.0, 2.0, AMBER, 0.80 * da);
    c.disc(1386.0, 666.0, 4.0, JADE, 0.95 * da);
    c.text(1553.0, 669.0, 15.0, &pre.f_mono, "DP RELEASE / eps 1.5 <= 2.0", 1.5, JADE_HOT, 0.96 * da, Align::Center);
    c.text(1553.0, 691.0, 11.0, &pre.f_mono, "3 x RANDOMIZED RESPONSE / eps 0.5", 1.1, MUTED, 0.9 * da, Align::Center);

    // Encryption flow.
    let fa = pa * smoothstep(0.75, 1.25, u);
    let bw = 196.0f32;
    let bh = 64.0f32;
    let by = 772.0f32;
    let xs = [1070.0f32, 1320.0f32, 1570.0f32];
    let titles = ["353 CpGs", "enc_rev", "AGE LABEL"];
    let subs = ["RAW BETA", "GARBLED CIRCUIT", "STAYS SEALED"];
    for i in 0..3 {
        let x = xs[i];
        let col = if i == 1 { AMBER } else { JADE };
        c.fill_rect(x, by, bw, bh, INK, 0.66 * fa);
        c.brackets(x, by, bw, bh, 16.0, 1.8, col, 0.75 * fa);
        c.text(x + bw * 0.5, by + 28.0, 16.0, &pre.f_mono, titles[i], 1.4, BONE, 0.96 * fa, Align::Center);
        c.text(x + bw * 0.5, by + 48.0, 10.5, &pre.f_mono, subs[i], 1.0, col, 0.9 * fa, Align::Center);
        if i < 2 {
            let ax0 = x + bw + 8.0;
            let ax1 = xs[i + 1] - 8.0;
            arrow(c, ax0, ax1, by + 32.0, col, 0.72 * fa, 2.4);
            let pk = ((u * 1.1 + i as f32 * 0.4) % 1.0).clamp(0.0, 1.0);
            c.dot(lerp(ax0, ax1, pk), by + 32.0, 3.8, JADE_HOT, 0.95 * fa);
        }
    }
}

// ------------------------------------------------------------------ scene 07: fail-closed proof

fn scene_closed(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    let _ = t;
    kicker(c, pre, "07", "FAIL-CLOSED PROOF", AMBER, 98.0, 190.0, env * smoothstep(0.08, 0.50, u));
    c.text(94.0, 298.0 - (1.0 - ease_out_cubic(smoothstep(0.16, 0.78, u))) * 20.0, 84.0, &pre.f_display, "FAIL-CLOSED.", 0.0, BONE, env * smoothstep(0.16, 0.66, u), Align::Left);
    c.text(100.0, 348.0, 22.0, &pre.f_medium, "One bad value stops the answer.", 0.2, BONE, env * smoothstep(0.30, 0.78, u), Align::Left);
    c.text(100.0, 380.0, 14.0, &pre.f_mono, "make prove / 30 OSKM samples + 732 external profiles", 1.2, MUTED, 0.94 * env * smoothstep(0.38, 0.84, u), Align::Left);
    let pa = env * smoothstep(0.24, 0.68, u);
    glass_panel(c, 96.0, 436.0, 850.0, 394.0, pa, JADE);
    c.text(128.0, 470.0, 12.0, &pre.f_mono, "REV@GENESIS / proof harness / fail-closed", 1.4, AMBER, 0.9 * pa, Align::Left);
    let rows = [
        (true, "raw SHA-256 verified / 4 public sources"),
        (true, "30 / 30 OSKM samples match real_clock.rs"),
        (true, "GSE40279 656 / 656 / r 0.918 / MAE 4.77 y"),
        (true, "GSE41169 76 complete / r 0.942 / MAE 2.90 y"),
        (false, "beta 1.5 outside 0..1 -> REJECTED"),
        (false, "matrix 351 / 353 CpGs -> REJECTED"),
        (true, "make prove -> ALL REV-GENESIS PROOFS PASS"),
    ];
    for (i, &(pass, line)) in rows.iter().enumerate() {
        let ts = 0.42 + i as f32 * 0.31;
        let a = pa * smoothstep(ts, ts + 0.26, u);
        if a <= 0.005 {
            continue;
        }
        let y = 516.0 + i as f32 * 42.0;
        let col = if pass { JADE } else { VERM };
        if !pass {
            c.fill_rect(116.0, y - 23.0, 810.0, 34.0, VERM, 0.055 * a);
            c.hline(116.0, y - 23.0, 810.0, 1.0, VERM, 0.22 * a);
            c.hline(116.0, y + 11.0, 810.0, 1.0, VERM, 0.22 * a);
        }
        if pass {
            check_mark(c, 132.0, y - 5.0, 18.0, col, 0.95 * a);
        } else {
            cross_mark(c, 132.0, y - 5.0, 17.0, col, 0.95 * a);
        }
        c.text(160.0, y, 16.5, &pre.f_mono, line, 0.4, BONE, 0.94 * a, Align::Left);
        c.text(910.0, y, 12.5, &pre.f_mono, if pass { "PASS" } else { "REJECT" }, 1.5, col, 0.95 * a, Align::Right);
    }

    let sa = env * smoothstep(0.38, 0.88, u);
    c.fill_rect(1270.0, 408.0, 530.0, 410.0, INK, 0.48 * sa);
    c.brackets(1270.0, 408.0, 530.0, 410.0, 26.0, 2.2, JADE, 0.72 * sa);
    c.text(1535.0, 458.0, 13.5, &pre.f_mono, "VERIFICATION / RESULT", 2.0, AMBER, 0.95 * sa, Align::Center);
    c.text(1535.0, 572.0, 110.0, &pre.f_display, "30 / 30", 0.0, JADE_HOT, sa, Align::Center);
    c.text(1535.0, 608.0, 13.5, &pre.f_mono, "SAMPLES MATCH / 0 MILLI-YEAR TOLERANCE", 1.15, BONE, 0.92 * sa, Align::Center);
    c.hline(1310.0, 636.0, 450.0, 1.0, BONE, 0.18 * sa);
    c.text(1535.0, 730.0, 104.0, &pre.f_display, "PASS", 0.0, JADE_HOT, sa, Align::Center);
    c.text(1535.0, 766.0, 13.5, &pre.f_mono, "ALL PROOFS EXIT 0", 1.8, BONE, 0.92 * sa, Align::Center);
    c.text(1535.0, 792.0, 12.5, &pre.f_mono, "3 NEGATIVE TESTS REJECTED", 1.4, VERM, 0.9 * sa, Align::Center);
    c.text(100.0, 950.0, 24.0, &pre.f_medium, "Missing probes or a bad beta stop the answer. No person is diagnosed.", 0.3, BONE, env * smoothstep(1.9, 2.4, u), Align::Left);
}

// ------------------------------------------------------------------ scene 08: boundary and close

fn scene_boundary(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    let dur = scene_dur(8);
    let phase_a = env * smoothstep(0.08, 0.55, u) * (1.0 - smoothstep(2.05, 2.45, u));
    let phase_b = env * smoothstep(2.25, 2.78, u);
    let cam = camera_at(8, u, dur);
    let (dcx, dcy) = dest_from_src(cam, 0.50, 0.46);
    let cx = dcx * 1920.0;
    let cy = dcy * 1080.0;
    if phase_b > 0.0 {
        c.glow(cx, cy, 360.0, JADE, 0.11 * phase_b);
        c.ring_a(cx, cy, 304.0, 1.1, BONE, 0.10 * phase_b);
        c.ring_a(cx, cy, 250.0, 1.0, JADE, 0.12 * phase_b);
        for i in 0..48 {
            let ang = i as f32 * TAU / 48.0 + t * 0.18;
            let rr = 304.0 + 8.0 * (i as f32 * 1.7 + t).sin();
            let col = if i % 3 == 0 { AMBER } else if i % 3 == 1 { JADE } else { VERM };
            c.dot(cx + rr * ang.cos(), cy + rr * ang.sin(), 2.5, col, (0.22 + 0.30 * (i as f32 * 0.9 + t * 1.8).sin().abs()) * phase_b);
        }
    }
    if phase_a > 0.0 {
        c.text(960.0, 172.0, 15.0, &pre.f_mono, "08  /  THE BOUNDARY", 2.5, AMBER, 0.95 * phase_a, Align::Center);
        c.text(960.0, 208.0, 13.0, &pre.f_mono, "GSE54848: human dermal fibroblasts + OSKM, measured in vitro", 1.0, MUTED, 0.9 * phase_a, Align::Center);
        let size = 106.0f32;
        let font = &pre.f_display;
        let s1 = "IN VITRO IS ";
        let s2 = "NOT";
        let s3 = " IN VIVO.";
        let w1 = font.width(size, s1, 0.0);
        let w2 = font.width(size, s2, 0.0);
        let w3 = font.width(size, s3, 0.0);
        let total = w1 + w2 + w3;
        let x = 960.0 - total * 0.5;
        let y = 310.0 + (1.0 - ease_out_cubic(smoothstep(0.10, 0.70, u))) * 22.0;
        c.text_sh(x, y, size, font, s1, 0.0, BONE, phase_a, Align::Left);
        c.text_sh(x + w1, y, size, font, s2, 0.0, VERM, phase_a, Align::Left);
        c.text_sh(x + w1 + w2, y, size, font, s3, 0.0, BONE, phase_a, Align::Left);
        c.text(960.0, 402.0, 28.0, &pre.f_medium, "Cultured fibroblasts in a dish are not a clinical treatment.", 0.2, BONE, 0.95 * phase_a * smoothstep(0.35, 0.85, u), Align::Center);
        c.text(960.0, 446.0, 25.0, &pre.f_medium, "External cohorts validate the clock, not a therapy.", 0.2, BONE, 0.92 * phase_a * smoothstep(0.55, 1.05, u), Align::Center);
        let ba = phase_a * smoothstep(0.80, 1.25, u);
        c.hline(430.0, 504.0, 150.0, 1.2, AMBER, 0.65 * ba);
        c.hline(1340.0, 504.0, 150.0, 1.2, AMBER, 0.65 * ba);
        c.text(960.0, 510.0, 15.0, &pre.f_mono, "RESEARCH BIOMARKER / NOT A THERAPY", 2.4, AMBER, 0.96 * ba, Align::Center);
        c.text(960.0, 550.0, 12.5, &pre.f_mono, "WET LAB  ->  ANIMAL SAFETY  ->  HUMAN TRIALS  ->  REGULATORY REVIEW", 1.7, MUTED, 0.92 * ba, Align::Center);
    }
    if phase_b > 0.0 {
        c.text_sh(960.0, 158.0, 14.0, &pre.f_mono, "REV-GENESIS / REAL-DATA FILM 2026", 2.2, JADE, 0.95 * phase_b, Align::Center);
        let ty = 512.0 - (1.0 - ease_out_cubic(smoothstep(2.25, 2.95, u))) * 26.0;
        c.text_sh(960.0, ty, 186.0, &pre.f_accent, "Rev-Genesis", 0.0, BONE, phase_b, Align::Center);
        let tw = pre.f_accent.width(186.0, "Rev-Genesis", 0.0);
        let up = ease_out_cubic(smoothstep(2.60, 3.25, u));
        c.fill_rect(960.0 - tw * 0.5 * up, ty + 28.0, tw * up, 5.0, VERM, 0.95 * phase_b);
        c.text_sh(960.0, ty + 104.0, 52.0, &pre.f_display, "EVERY BIT ACCOUNTED FOR.", 0.6, JADE_HOT, phase_b, Align::Center);
        c.text_sh(960.0, ty + 156.0, 22.0, &pre.f_medium, "30 OSKM + 732 EXTERNAL PROFILES / 353 CpGs / 0 GARBAGE BITS / 0 COLLISIONS", 0.2, BONE, 0.95 * phase_b, Align::Center);
        c.text_sh(960.0, ty + 208.0, 20.0, &pre.f_mono, "github.com/savageAZfck/rev-genesis", 1.4, JADE_HOT, 0.95 * phase_b, Align::Center);
        c.text_sh(960.0, ty + 248.0, 14.5, &pre.f_mono, "IN VITRO RESEARCH ONLY / NOT A CLINICAL TREATMENT", 1.8, BONE, 0.96 * phase_b, Align::Center);
    }
}

// ------------------------------------------------------------------ frame assembly

fn render_frame(c: &mut Canvas, pre: &Pre, t: f32) -> f32 {
    let (scene, u) = locate(t);
    let dur = scene_dur(scene);
    paint_background(c, pre, scene, u, t);
    let env = (0.18 + 0.82 * ease_out_cubic(smoothstep(0.0, 0.42, u)))
        * (1.0 - smoothstep(dur - 0.42, dur - 0.04, u));
    dust_layer(c, pre, t, 0.85 * env.max(0.25));
    match scene {
        0 => scene_hook(c, pre, u, t, env),
        1 => scene_real(c, pre, u, t, env),
        2 => scene_external(c, pre, u, t, env),
        3 => scene_reversible(c, pre, u, t, env),
        4 => scene_oskm(c, pre, u, t, env),
        5 => scene_silicon(c, pre, u, t, env),
        6 => scene_blind(c, pre, u, t, env),
        7 => scene_closed(c, pre, u, t, env),
        _ => scene_boundary(c, pre, u, t, env),
    }
    chrome(c, pre, scene, u);
    let fade_in = smoothstep(0.0, 0.70, t);
    let fade_out = 1.0 - smoothstep(FILM_LEN - 1.30, FILM_LEN - 0.08, t);
    fade_in * fade_out
}

// ------------------------------------------------------------------ render driver

fn find_ffmpeg() -> String {
    if let Ok(p) = std::env::var("FFMPEG") {
        if !p.is_empty() {
            return p;
        }
    }
    for p in ["/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg", "/usr/bin/ffmpeg"] {
        if std::path::Path::new(p).exists() {
            return p.to_string();
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        if let Ok(rd) = std::fs::read_dir(format!("{}/Library/Python", home)) {
            for v in rd.flatten() {
                let base = v.path().join("lib/python/site-packages/imageio_ffmpeg/binaries");
                if let Ok(rd3) = std::fs::read_dir(base) {
                    for f in rd3.flatten() {
                        let p = f.path();
                        if p.is_file() && p.file_name().map(|n| n.to_string_lossy().starts_with("ffmpeg")).unwrap_or(false) {
                            return p.to_string_lossy().to_string();
                        }
                    }
                }
            }
        }
    }
    "ffmpeg".to_string()
}

fn write_ppm(path: &str, w: usize, h: usize, rgb: &[u8]) {
    let mut f = std::fs::File::create(path).expect("create ppm");
    f.write_all(format!("P6\n{} {}\n255\n", w, h).as_bytes()).expect("ppm header");
    f.write_all(rgb).expect("ppm body");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let t_start = Instant::now();

    if args.len() >= 2 && args[1] == "stills" {
        let dir = if args.len() >= 3 { args[2].clone() } else { "build/film_stills".to_string() };
        let w: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(3840);
        let h: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(2160);
        std::fs::create_dir_all(&dir).expect("create stills dir");
        let pre = Pre::build();
        eprintln!("precompute done in {:.2}s", t_start.elapsed().as_secs_f32());
        let mut c = Canvas::new(w, h);
        let mut out = vec![0u8; w * h * 3];
        let dither = build_dither();
        let times = [
            2.0f32, 4.3, 7.9, 9.9, 12.9, 15.0, 18.6, 20.4, 24.2, 26.2, 29.6, 31.6, 34.6, 36.6, 40.6, 42.8, 45.2, 47.2,
        ];
        for &t in &times {
            let t0 = Instant::now();
            let fade = render_frame(&mut c, &pre, t);
            frame_to_rgb(&c, fade, &dither, &mut out);
            let path = format!("{}/still_{:05.1}.ppm", dir, t);
            write_ppm(&path, w, h, &out);
            eprintln!("still t={:.1}s -> {} ({:.2}s)", t, path, t0.elapsed().as_secs_f32());
        }
        return;
    }

    let out = args.get(1).cloned().unwrap_or_else(|| "build/rev_genesis_film_4k60.mp4".to_string());
    let w: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3840);
    let h: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(2160);
    let fps: u32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(60);
    let seconds: f32 = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(FILM_LEN);
    let total = (seconds * fps as f32).round() as usize;

    let pre = Arc::new(Pre::build());
    eprintln!("precompute done in {:.2}s ({} x {} @ {} fps, {} frames)", t_start.elapsed().as_secs_f32(), w, h, fps, total);

    std::fs::create_dir_all("build").expect("build dir");
    let wav_path = format!("build/revgenesis_film_audio_{}x{}.wav", w, h);
    audio::write_wav(&wav_path);
    let ffmpeg = find_ffmpeg();
    let mut child = Command::new(&ffmpeg)
        .args([
            "-y", "-loglevel", "error",
            "-f", "rawvideo", "-pix_fmt", "rgb24",
            "-s", &format!("{}x{}", w, h), "-r", &fps.to_string(), "-i", "-",
            "-i", &wav_path,
            "-vf", "scale=out_color_matrix=bt709:out_range=tv",
            "-c:v", "libx264", "-preset", "medium", "-crf", "15", "-profile:v", "high",
            "-pix_fmt", "yuv420p", "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709",
            "-c:a", "aac", "-b:a", "256k", "-ar", "48000", "-ac", "2",
            "-shortest", "-movflags", "+faststart", &out,
        ])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap_or_else(|e| panic!("spawn ffmpeg ({}): {}", ffmpeg, e));
    let mut stdin = child.stdin.take().unwrap();

    let dither = Arc::new(build_dither());
    let next = Arc::new(AtomicUsize::new(0));
    let cpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
    let workers = cpus.saturating_sub(2).max(1).min(6);
    let frame_bytes = w * h * 3;
    let (tx, rx) = mpsc::sync_channel::<(usize, Vec<u8>)>(workers * 2);
    let (free_tx, free_rx) = mpsc::sync_channel::<Vec<u8>>(workers * 3);
    for _ in 0..workers * 2 {
        let _ = free_tx.send(vec![0u8; frame_bytes]);
    }
    let free_rx = Arc::new(Mutex::new(free_rx));
    let t_render = Instant::now();
    let mut handles = Vec::new();
    for _ in 0..workers {
        let pre = pre.clone();
        let dither = dither.clone();
        let next = next.clone();
        let tx = tx.clone();
        let free_rx = free_rx.clone();
        handles.push(std::thread::spawn(move || {
            let mut canvas = Canvas::new(w, h);
            loop {
                let f = next.fetch_add(1, Ordering::Relaxed);
                if f >= total {
                    break;
                }
                let t = f as f32 / fps as f32;
                let fade = render_frame(&mut canvas, &pre, t);
                let mut buf = loop {
                    match free_rx.lock().unwrap().recv() {
                        Ok(b) => break b,
                        Err(_) => break vec![0u8; frame_bytes],
                    }
                };
                frame_to_rgb(&canvas, fade, &dither, &mut buf);
                if tx.send((f, buf)).is_err() {
                    break;
                }
            }
        }));
    }
    drop(tx);
    let mut pending: BTreeMap<usize, Vec<u8>> = BTreeMap::new();
    let mut next_write = 0usize;
    for (f, data) in rx {
        pending.insert(f, data);
        while let Some(frame) = pending.remove(&next_write) {
            stdin.write_all(&frame).expect("write frame to ffmpeg");
            let _ = free_tx.send(frame);
            next_write += 1;
            if next_write % 60 == 0 || next_write == total {
                let el = t_render.elapsed().as_secs_f32();
                let rate = next_write as f32 / el.max(0.001);
                eprintln!(
                    "frame {}/{} ({:.1}%)  {:.1} fps  eta {:.0}s",
                    next_write,
                    total,
                    100.0 * next_write as f32 / total as f32,
                    rate,
                    (total - next_write) as f32 / rate.max(0.01)
                );
            }
        }
    }
    for hnd in handles {
        let _ = hnd.join();
    }
    drop(stdin);
    let status = child.wait().expect("wait ffmpeg");
    if !status.success() {
        eprintln!("ffmpeg failed: {}", status);
        std::process::exit(1);
    }
    println!(
        "wrote {} ({} frames, {} fps, {}x{}, {} workers) in {:.1}s",
        out,
        total,
        fps,
        w,
        h,
        workers,
        t_start.elapsed().as_secs_f32()
    );
}
