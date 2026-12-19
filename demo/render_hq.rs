// REV-GENESIS 4K showcase film renderer (pure Rust, std only).
// Art direction: "bioluminescent lacquer" -- deep midnight lacquer with
// living jade, saffron and vermilion light; poster-scale condensed numerals;
// high-contrast Didot titles; organic cell blooms and motion, no dashboard
// grids. Six plates, 24 s, every receipt comes from the proof runs.
//
// Usage:
//   render_hq [out.mp4] [width height fps seconds]
//   render_hq stills <dir> [width height]
// Defaults: build/rev_genesis_showcase_4k60.mp4, 3840x2160, 60 fps, 24 s.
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

const SECONDS: f32 = 24.0;
const SCENE_LEN: f32 = 4.0;
const SCENES: usize = 6;

// ------------------------------------------------------------------ palette

const JADE: Col = [0.224, 0.902, 0.690];
const JADE_HOT: Col = [0.660, 1.000, 0.860];
const AMBER: Col = [1.000, 0.784, 0.341];
const VERM: Col = [1.000, 0.353, 0.235];
const ROSE: Col = [1.000, 0.480, 0.600];
const CYAN: Col = [0.420, 0.860, 1.000];
const BONE: Col = [0.957, 0.925, 0.863];
const MUTED: Col = [0.500, 0.640, 0.640];
const INKBLUE: Col = [0.030, 0.058, 0.066];

const SECTIONS: [(&str, &str); SCENES] = [
    ("00", "HOOK"),
    ("01", "CELL REWIND"),
    ("02", "PARTIAL WINDOW"),
    ("03", "TERATOMA GATE"),
    ("04", "SYSTEMIC REWIND"),
    ("05", "THREE PLANES"),
];

// ------------------------------------------------------------------ backdrop

fn build_backdrop(w: usize, h: usize) -> Vec<f32> {
    let lw = 480usize;
    let lh = 270usize;
    let mut low = vec![0.0f32; lw * lh * 3];
    for y in 0..lh {
        let fy = y as f32 / (lh - 1) as f32;
        for x in 0..lw {
            let fx = x as f32 / (lw - 1) as f32;
            // Midnight teal upper-left to oxblood lacquer lower-right.
            let mix = smoothstep(0.05, 0.95, 0.62 * fx + 0.48 * fy - 0.08);
            let mut col = lerp3([0.018, 0.050, 0.056], [0.066, 0.026, 0.044], mix);
            let dj = ((fx - 0.16).powi(2) * 1.3 + (fy - 0.20).powi(2) * 2.2).sqrt();
            let gj = (1.0 - dj / 0.72).max(0.0).powf(2.2);
            col[0] += 0.020 * gj;
            col[1] += 0.120 * gj;
            col[2] += 0.100 * gj;
            let dv = ((fx - 0.88).powi(2) * 1.5 + (fy - 0.86).powi(2) * 2.4).sqrt();
            let gv = (1.0 - dv / 0.68).max(0.0).powf(2.4);
            col[0] += 0.155 * gv;
            col[1] += 0.028 * gv;
            col[2] += 0.024 * gv;
            let da = ((fx - 0.60).powi(2) * 2.4 + (fy - 0.34).powi(2) * 4.0).sqrt();
            let ga = (1.0 - da / 0.58).max(0.0).powf(3.0);
            col[0] += 0.040 * ga;
            col[1] += 0.030 * ga;
            col[2] += 0.006 * ga;
            // Vignette to keep the eye in the frame.
            let vx = fx - 0.5;
            let vy = fy - 0.5;
            let vig = 1.0 - 0.52 * smoothstep(0.34, 0.86, (vx * vx * 0.85 + vy * vy).sqrt());
            let o = (y * lw + x) * 3;
            low[o] = col[0] * vig;
            low[o + 1] = col[1] * vig;
            low[o + 2] = col[2] * vig;
        }
    }
    let mut b = vec![0.0f32; w * h * 3];
    let sx = (lw - 1) as f32 / (w - 1) as f32;
    let sy = (lh - 1) as f32 / (h - 1) as f32;
    for y in 0..h {
        let ly = y as f32 * sy;
        let y0 = ly.floor() as usize;
        let y1 = (y0 + 1).min(lh - 1);
        let fy = ly - y0 as f32;
        for x in 0..w {
            let lx = x as f32 * sx;
            let x0 = lx.floor() as usize;
            let x1 = (x0 + 1).min(lw - 1);
            let fx = lx - x0 as f32;
            let o = (y * w + x) * 3;
            for ch in 0..3 {
                let p00 = low[(y0 * lw + x0) * 3 + ch];
                let p10 = low[(y0 * lw + x1) * 3 + ch];
                let p01 = low[(y1 * lw + x0) * 3 + ch];
                let p11 = low[(y1 * lw + x1) * 3 + ch];
                let a = p00 + (p10 - p00) * fx;
                let c = p01 + (p11 - p01) * fx;
                b[o + ch] = a + (c - a) * fy;
            }
        }
    }
    // Fine lacquer grain.
    let mut seed: u32 = 0x7A3B_51C9;
    for px in b.iter_mut() {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let g = ((seed & 0xFFFFFF) as f32 / 0xFFFFFF as f32 - 0.5) * 0.016;
        *px += g;
    }
    b
}

// ------------------------------------------------------------------ precompute

struct Pre {
    backdrop: Vec<f32>,
    f_display: Font,
    f_accent: Font,
    f_medium: Font,
    f_mono: Font,
    dust: Vec<[f32; 3]>, // x, y, phase for drifting lacquer motes
}

impl Pre {
    fn build(w: usize, h: usize) -> Pre {
        let backdrop = build_backdrop(w, h);
        let font_dir = std::env::var("REV_FONTS").unwrap_or_else(|_| "demo/fonts".to_string());
        let f_display = Font::load(&format!("{}/display.bin", font_dir));
        let f_accent = Font::load(&format!("{}/accent.bin", font_dir));
        let f_medium = Font::load(&format!("{}/medium.bin", font_dir));
        let f_mono = Font::load(&format!("{}/mono.bin", font_dir));
        let mut dust = Vec::new();
        let mut seed: u32 = 0x1D0C_5EED;
        let rnd = |s: &mut u32| -> f32 {
            *s ^= *s << 13;
            *s ^= *s >> 17;
            *s ^= *s << 5;
            (*s & 0xFFFFFF) as f32 / 0xFFFFFF as f32
        };
        for _ in 0..46 {
            dust.push([rnd(&mut seed) * 1920.0, rnd(&mut seed) * 1080.0, rnd(&mut seed)]);
        }
        Pre { backdrop, f_display, f_accent, f_medium, f_mono, dust }
    }
}

// ------------------------------------------------------------------ helpers

fn arrow(c: &mut Canvas, x0: f32, x1: f32, y: f32, col: Col, alpha: f32, th: f32) {
    if alpha <= 0.0 || x1 <= x0 + 2.0 {
        return;
    }
    c.aline(x0, y, x1, y, col, alpha, th);
    let head = (th * 1.7).max(9.0);
    c.aline(x1 - head, y - head * 0.78, x1, y, col, alpha, th);
    c.aline(x1 - head, y + head * 0.78, x1, y, col, alpha, th);
}

fn section_header(c: &mut Canvas, pre: &Pre, num: &str, title: &str, col: Col, x: f32, y: f32, a: f32) {
    if a <= 0.0 {
        return;
    }
    let tag = format!("{}  /  {}", num, title);
    c.text(x, y, 15.0, &pre.f_mono, &tag, 2.4, col, a, Align::Left);
    let tw = pre.f_mono.width(15.0, &tag, 2.4);
    c.hline(x + tw + 22.0, y - 5.0, 76.0, 1.6, col, 0.55 * a);
}

fn dust_layer(c: &mut Canvas, pre: &Pre, t: f32, env: f32) {
    for &[dx, dy, ph] in &pre.dust {
        let x = (dx + t * (6.0 + 10.0 * ph)) % 1960.0 - 20.0;
        let y = (dy + 14.0 * (t * 0.22 + ph * 9.0).sin()) % 1120.0 - 20.0;
        let tw = 0.35 + 0.65 * (t * (0.5 + ph) + ph * 12.0).sin().abs();
        let col = if ph > 0.72 { AMBER } else if ph > 0.4 { JADE } else { BONE };
        c.disc(x, y, 1.4 + 1.2 * ph, col, 0.10 * tw * env);
    }
}

fn chrome(c: &mut Canvas, pre: &Pre, scene: usize, t: f32, env: f32, u: f32) {
    let ca = smoothstep(0.0, 0.45, t) * env.max(if u > 3.6 { 0.0 } else { 1.0 });
    if ca <= 0.0 {
        return;
    }
    let a = 0.94 * smoothstep(0.0, 0.45, t) * (1.0 - smoothstep(3.62, 3.95, u));
    if a <= 0.0 {
        return;
    }
    c.disc(92.0, 68.0, 3.2, JADE, 0.95 * a);
    c.text(108.0, 74.0, 13.5, &pre.f_mono, "REV-GENESIS", 3.2, BONE, 0.95 * a, Align::Left);
    c.text(276.0, 74.0, 13.0, &pre.f_mono, "/ CELLULAR REPROGRAMMING", 2.0, MUTED, 0.90 * a, Align::Left);
    let (num, name) = SECTIONS[scene];
    let label = format!("{}  /  {}", num, name);
    c.text(1836.0, 74.0, 13.0, &pre.f_mono, &label, 2.2, if scene == 5 { JADE } else { AMBER }, 0.95 * a, Align::Right);
    c.hline(84.0, 96.0, 1752.0, 1.0, BONE, 0.16 * a);

    c.hline(84.0, 1004.0, 1752.0, 1.0, BONE, 0.14 * a);
    for i in 0..SCENES {
        let x = 84.0 + i as f32 * 132.0;
        let active = i == scene;
        c.fill_rect(x, 1024.0, 120.0, 3.0, if active { AMBER } else { BONE }, if active { 0.95 * a } else { 0.17 * a });
        if active {
            let p = (u / SCENE_LEN).clamp(0.0, 1.0);
            c.fill_rect(x, 1024.0, 120.0 * p, 3.0, JADE, 0.95 * a);
        }
    }
    c.text(1836.0, 1030.0, 12.0, &pre.f_mono, "3840x2160  /  60 FPS  /  PURE RUST", 1.8, MUTED, 0.85 * a, Align::Right);
}

// ------------------------------------------------------------------ scene 00: hook

fn scene_hook(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    let cx = 1432.0f32;
    let cy = 520.0f32;
    let swap = smoothstep(1.02, 1.34, u);
    let pop = (-((u - 1.24) / 0.11).powi(2)).exp();

    // Living cell bloom: Fibonacci spiral of luminous cells inside three rings.
    c.glow(cx, cy, 300.0, JADE, 0.30 * env);
    c.glow(cx + 60.0, cy + 150.0, 210.0, VERM, 0.15 * env);
    c.glow(cx, cy, 240.0, AMBER, 0.10 * env + 0.35 * pop * env);
    c.ring_a(cx, cy, 320.0, 1.5, BONE, 0.20 * env);
    c.ring_a(cx, cy, 252.0, 1.2, JADE, 0.24 * env);
    c.ring_a(cx, cy, 172.0, 1.1, AMBER, 0.22 * env);
    let n = 112usize;
    for i in 0..n {
        let fi = i as f32;
        let rr = 288.0 * ((fi + 0.5) / n as f32).sqrt();
        let ang = fi * 2.399963 + t * 0.26 + 0.30 * (t * 0.7 + fi * 0.13).sin();
        let x = cx + rr * ang.cos();
        let y = cy + rr * ang.sin();
        let col = if i % 19 == 0 {
            VERM
        } else {
            lerp3(JADE, AMBER, 0.5 + 0.5 * (fi * 0.61 + t * 0.24).sin())
        };
        let k = (0.50 + 0.48 * (t * 2.1 + fi * 0.43).sin().abs()) * env;
        let rad = 1.8 + 2.6 * (1.0 - rr / 300.0) + 0.8 * (fi * 1.7).sin().abs();
        c.dot(x, y, rad, col, k);
    }
    for i in 0..16 {
        let a = i as f32 * TAU / 16.0 + t * 0.42;
        let x = cx + 320.0 * a.cos();
        let y = cy + 320.0 * a.sin();
        let col = if i % 4 == 0 { VERM } else if i % 2 == 0 { JADE } else { AMBER };
        c.dot(x, y, 4.6 + 1.2 * (t * 2.0 + i as f32).sin(), col, 0.92 * env);
    }

    // Hook line.
    let ha = env * smoothstep(0.10, 0.50, u);
    c.text(110.0, 236.0, 40.0, &pre.f_medium, "WHAT IF AGE WENT BACKWARD?", 0.6, AMBER, ha, Align::Left);

    // Giant 40 -> 20. The arrow draws, then 20 ignites.
    let a40 = env * smoothstep(0.02, 0.28, u) * lerp(1.0, 0.34, swap);
    let slide = (1.0 - ease_out_cubic(smoothstep(0.0, 0.45, u))) * 70.0;
    let a20 = env * smoothstep(1.10, 1.36, u);
    let rise = (1.0 - ease_out_cubic(smoothstep(1.08, 1.42, u))) * 46.0;
    c.text(532.0 - slide, 572.0, 300.0, &pre.f_display, "40", 0.0, BONE, a40, Align::Right);
    arrow(c, 572.0, 668.0, 472.0, AMBER, 0.95 * env * smoothstep(0.45, 0.95, u), 8.0);
    if pop > 0.02 {
        c.glow(870.0, 470.0, 250.0, AMBER, 0.30 * pop * env);
    }
    c.text(702.0, 572.0 + rise, 300.0, &pre.f_display, "20", 0.0, JADE_HOT, a20, Align::Left);
    c.glow(880.0, 500.0, 220.0, JADE, 0.16 * a20);
    c.text(704.0, 622.0, 15.0, &pre.f_mono, "BIOLOGICAL AGE", 2.6, JADE, 0.85 * a20, Align::Left);

    // Title lockup.
    let ta = env * smoothstep(0.55, 0.95, u);
    let title_y = 822.0 - (1.0 - ease_out_cubic(smoothstep(0.5, 1.0, u))) * 34.0;
    c.text(100.0, title_y, 140.0, &pre.f_accent, "Rev-Genesis", 0.0, BONE, ta, Align::Left);
    let tw = pre.f_accent.width(140.0, "Rev-Genesis", 0.0);
    let up = ease_out_cubic(smoothstep(1.15, 1.85, u));
    c.fill_rect(104.0, title_y + 22.0, tw * up, 5.0, VERM, 0.95 * env);
    c.text(104.0, 898.0, 33.0, &pre.f_medium, "Cellular reprogramming, made reversible.", 0.3, BONE, 0.95 * env * smoothstep(1.2, 1.6, u), Align::Left);
    c.text(104.0, 944.0, 16.0, &pre.f_mono, "FOURTEEN TISSUES   /   FOUR PILLARS   /   ONE BIT-EXACT PROOF", 1.6, MUTED, 0.92 * env * smoothstep(1.4, 1.8, u), Align::Left);
}

// ------------------------------------------------------------------ scene 01: cell rewind

fn scene_rewind(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    let cx = 500.0f32;
    let cy = 596.0f32;
    let rad = 250.0f32;
    section_header(c, pre, "01", "CELL REWIND", JADE, 100.0, 190.0, env);
    c.text(98.0, 304.0, 82.0, &pre.f_display, "REWIND THE CELL.", 0.0, BONE, env * smoothstep(0.05, 0.4, u), Align::Left);

    // Epigenome ring: 16 CpG nodes, 8 chords, forward wave then exact rewind.
    let fwd = smoothstep(0.20, 1.90, u);
    let rew = smoothstep(2.06, 3.72, u);
    let rewind_on = smoothstep(2.0, 2.16, u);
    let tick = if u < 2.06 {
        (32.0 * fwd).round() as i32
    } else {
        (32.0 * (1.0 - rew)).round() as i32
    };
    let wave_col = lerp3(JADE, VERM, rewind_on);
    let hi = if u < 2.06 { (fwd * 16.0).floor() as i32 } else { 15 - (rew * 16.0).floor() as i32 };
    let ang_hi = -PI * 0.5 + (hi.max(0) as f32) * TAU / 16.0 + t * 0.22;
    let hx = cx + rad * ang_hi.cos();
    let hy = cy + rad * ang_hi.sin();
    c.glow(hx, hy, 130.0, wave_col, 0.30 * env);
    c.glow(cx, cy, 210.0, JADE, 0.10 * env);
    c.ring_a(cx, cy, rad, 1.4, BONE, 0.20 * env);
    c.ring_a(cx, cy, rad - 52.0, 1.0, wave_col, 0.16 * env);

    let mut pts = [(0.0f32, 0.0f32); 16];
    for i in 0..16 {
        let a = -PI * 0.5 + i as f32 * TAU / 16.0 + t * 0.22;
        pts[i] = (cx + rad * a.cos(), cy + rad * a.sin());
    }
    // Faint polygon skeleton and the eight sheared pairs.
    for i in 0..16 {
        let j = (i + 1) % 16;
        c.aline(pts[i].0, pts[i].1, pts[j].0, pts[j].1, JADE, 0.12 * env, 1.4);
    }
    for i in 0..8 {
        let j = i + 8;
        let pair = i == (hi.rem_euclid(16) as usize % 8);
        if pair {
            c.aline(pts[i].0, pts[i].1, pts[j].0, pts[j].1, wave_col, 0.62 * env, 2.6);
        } else {
            c.aline(pts[i].0, pts[i].1, pts[j].0, pts[j].1, BONE, 0.07 * env, 1.0);
        }
    }
    for i in 0..16 {
        let is_hi = i == hi.rem_euclid(16) as usize;
        let col = if i % 2 == 0 { JADE } else { AMBER };
        let col = if is_hi { lerp3(col, [1.0, 1.0, 1.0], 0.45) } else { col };
        let pul = 0.62 + 0.34 * (t * 2.6 + i as f32 * 0.55).sin().abs();
        c.dot(pts[i].0, pts[i].1, if is_hi { 8.0 } else { 5.4 }, col, if is_hi { 1.0 * env } else { pul * env });
    }
    // Rewind echo rings contract toward the centre.
    if u > 2.0 {
        for k in 0..3 {
            let f = (rew * 1.7 + k as f32 * 0.33).fract();
            let rr = lerp(318.0, 168.0, f);
            c.ring_a(cx, cy, rr, 2.2, VERM, 0.22 * (1.0 - f) * env);
        }
    }
    c.text(cx, cy - 96.0, 14.0, &pre.f_mono, if rewind_on > 0.5 { "REWINDING" } else { "FORWARD" }, 2.6, wave_col, env, Align::Center);
    let tcol = lerp3(BONE, JADE_HOT, 1.0 - rewind_on);
    c.text(cx, cy + 38.0, 112.0, &pre.f_display, &format!("{:02}", tick), 0.0, tcol, env, Align::Center);
    c.text(cx, cy + 92.0, 15.0, &pre.f_mono, "TICK  /  CpG 16", 2.2, MUTED, 0.92 * env, Align::Center);

    // Right column: the receipt.
    let ra = env * smoothstep(0.25, 0.65, u);
    c.text(900.0, 246.0, 16.0, &pre.f_mono, "MAX |DELTA|   /   FORWARD vs REWOUND", 2.2, AMBER, ra, Align::Left);
    c.text(892.0, 392.0, 156.0, &pre.f_display, "0.000000", 0.0, JADE_HOT, ra, Align::Left);
    c.glow(1040.0, 350.0, 230.0, JADE, 0.10 * ra);
    c.text(900.0, 440.0, 27.0, &pre.f_medium, "Bit-exact on all 16 CpG sites.", 0.3, BONE, ra, Align::Left);

    let rows = [
        ("32 ticks  /  16 CpG sites  /  55,008 gates", JADE),
        ("revcheck  max|delta| 0.000000  /  OK", JADE),
        ("rev_emit  garbage bits 0  /  Landauer 0.0 J", AMBER),
        ("epi_clock_initial 778 recovered", AMBER),
        ("uncall epi_step  /  exact on first pass", JADE),
        ("invariant offset  /  rewind detaches it", MUTED),
    ];
    for (i, &(line, col)) in rows.iter().enumerate() {
        let ts = 0.55 + i as f32 * 0.10;
        let a = env * smoothstep(ts, ts + 0.30, u);
        let y = 512.0 + i as f32 * 42.0;
        c.disc(906.0, y - 6.0, 3.4, col, 0.95 * a);
        c.text(922.0, y, 18.5, &pre.f_mono, line, 0.5, BONE, 0.94 * a, Align::Left);
    }

    // Forward / rewind transport bar.
    let bx0 = 900.0f32;
    let bx1 = 1812.0f32;
    let by = 824.0f32;
    c.aline(bx0, by, bx1, by, BONE, 0.20 * env, 3.0);
    let prog = if u < 2.06 { fwd } else { 1.0 - rew };
    let mx = lerp(bx0, bx1, prog);
    let mc = if u < 2.06 { JADE } else { VERM };
    c.aline(bx0, by, mx, by, mc, 0.85 * env, 4.0);
    c.dot(mx, by, 7.0, mc, 1.0 * env);
    for i in 0..=8 {
        let x = lerp(bx0, bx1, i as f32 / 8.0);
        c.hline(x, by, 1.5, 14.0, BONE, 0.22 * env);
    }
    c.text(bx0, by + 38.0, 14.0, &pre.f_mono, "FORWARD  /  32 TICKS", 2.0, if u < 2.06 { JADE } else { MUTED }, 0.95 * env, Align::Left);
    c.text(bx1, by + 38.0, 14.0, &pre.f_mono, "REWIND  /  32 TICKS", 2.0, if u >= 2.06 { VERM } else { MUTED }, 0.95 * env, Align::Right);
    c.text(900.0, 928.0, 27.0, &pre.f_medium, "Every step has a compiler-derived inverse.", 0.3, BONE, env * smoothstep(1.2, 1.6, u), Align::Left);
}

// ------------------------------------------------------------------ scene 02: partial window

fn scene_window(c: &mut Canvas, pre: &Pre, u: f32, _t: f32, env: f32) {
    section_header(c, pre, "02", "PARTIAL WINDOW", AMBER, 100.0, 190.0, env);
    c.text(98.0, 278.0, 58.0, &pre.f_display, "AGE GOES BACK. IDENTITY STAYS.", 0.0, BONE, env * smoothstep(0.05, 0.4, u), Align::Left);

    let p = ease_in_out(smoothstep(0.30, 2.45, u));
    let age = 780.0 - (780.0 - 336.0) * p;
    let age_col = lerp3(BONE, JADE_HOT, p);
    let a = env * smoothstep(0.15, 0.5, u);
    c.text(104.0, 344.0, 16.0, &pre.f_mono, "EPIGENETIC AGE CLOCK", 2.4, AMBER, a, Align::Left);
    c.text(98.0, 566.0, 232.0, &pre.f_display, &format!("{:.0}", age), 0.0, age_col, a, Align::Left);
    c.glow(300.0, 480.0, 240.0, lerp3(AMBER, JADE, p), 0.10 * a);
    c.text(104.0, 618.0, 36.0, &pre.f_medium, "780  ->  336", 0.6, BONE, a, Align::Left);
    c.text(104.0, 664.0, 16.5, &pre.f_mono, "72 TICKS  /  12 PULSES  /  4 DAYS  /  ONE PARTIAL WINDOW", 1.6, MUTED, 0.92 * a, Align::Left);

    // Pulse train: 72 ticks, 12 pulses.
    let px0 = 104.0f32;
    let px1 = 800.0f32;
    let py = 760.0f32;
    c.aline(px0, py, px1, py, BONE, 0.20 * a, 1.5);
    let lit = (72.0 * p).round() as i32;
    for i in 0..72 {
        let x = lerp(px0, px1, i as f32 / 71.0);
        let pulse_tick = i % 6 == 1 || i % 6 == 2;
        let h = if pulse_tick { 32.0 } else { 10.0 };
        let is_lit = i <= lit;
        let col = if pulse_tick { AMBER } else { JADE };
        c.fill_rect(x - 1.6, py - h, 3.2, h, col, if is_lit { 0.92 * a } else { 0.18 * a });
    }
    c.text(px0, py + 34.0, 14.0, &pre.f_mono, "TICK 0", 2.0, MUTED, 0.9 * a, Align::Left);
    c.text(px1, py + 34.0, 14.0, &pre.f_mono, "TICK 72", 2.0, MUTED, 0.9 * a, Align::Right);

    let badges = [
        ("OSKM PEAK 228 <= 350", AMBER),
        ("SOMATIC MIN 643 >= 450", JADE),
        ("P53 MIN 482 >= 320", ROSE),
        ("STRESS MAX 256 <= 400", CYAN),
    ];
    for (i, &(txt, col)) in badges.iter().enumerate() {
        let ba = env * smoothstep(1.65 + i as f32 * 0.12, 1.95 + i as f32 * 0.12, u);
        let col_i = i % 2;
        let row_i = i / 2;
        let x = 116.0 + col_i as f32 * 366.0;
        let y = 856.0 + row_i as f32 * 42.0;
        c.disc(x - 12.0, y - 6.0, 3.6, col, 0.95 * ba);
        c.text(x, y, 16.5, &pre.f_mono, txt, 0.8, BONE, 0.95 * ba, Align::Left);
    }

    // Corridor chart.
    let (x0, y0, x1, y1) = (1010.0f32, 336.0f32, 1820.0f32, 806.0f32);
    let pa = env * smoothstep(0.15, 0.5, u);
    c.fill_rect(x0, y0, x1 - x0, y1 - y0, INKBLUE, 0.62 * pa);
    for &(bx, by, bw, bh) in &[
        (x0, y0, x1 - x0, 1.2),
        (x0, y1 - 1.2, x1 - x0, 1.2),
        (x0, y0, 1.2, y1 - y0),
        (x1 - 1.2, y0, 1.2, y1 - y0),
    ] {
        c.fill_rect(bx, by, bw, bh, BONE, 0.24 * pa);
    }
    let gx0 = 1060.0f32;
    let gx1 = 1776.0f32;
    let gy0 = 376.0f32; // value 900
    let gy1 = 752.0f32; // value 0
    let vy = |v: f32| -> f32 { gy1 - (v / 900.0) * (gy1 - gy0) };
    let y_ceil = vy(350.0);
    let y_floor = vy(450.0);
    // Safe corridor between the two constraints.
    c.fill_rect(gx0, y_ceil, gx1 - gx0, y_floor - y_ceil, AMBER, 0.055 * pa);
    c.dashed_a(gx0, y_ceil, gx1, y_ceil, VERM, 0.80 * pa, 2.2, 14.0, 9.0);
    c.dashed_a(gx0, y_floor, gx1, y_floor, JADE, 0.80 * pa, 2.2, 14.0, 9.0);
    c.text(gx0 + 6.0, y_ceil - 12.0, 14.0, &pre.f_mono, "PLURIPOTENCY CEILING 350", 1.4, VERM, 0.95 * pa, Align::Left);
    c.text(gx1 - 4.0, y_floor + 22.0, 14.0, &pre.f_mono, "SOMATIC FLOOR 450", 1.4, JADE, 0.95 * pa, Align::Right);

    c.text(gx1 - 4.0, 364.0, 14.0, &pre.f_mono, "OSKM", 1.8, AMBER, 0.95 * pa, Align::Right);
    c.text(gx1 - 86.0, 364.0, 14.0, &pre.f_mono, "SOMATIC", 1.8, JADE, 0.95 * pa, Align::Right);

    let cp = smoothstep(0.30, 2.65, u);
    let samples = 120usize;
    let mut prev_o: Option<(f32, f32)> = None;
    let mut prev_s: Option<(f32, f32)> = None;
    for i in 0..=samples {
        let tt = i as f32 / samples as f32;
        if tt > cp + 0.0001 {
            break;
        }
        let x = lerp(gx0, gx1, tt);
        let f = (tt * 12.0).fract();
        let oskm = 228.0 * (PI * f).sin().powi(2);
        let som = 900.0 - 257.0 * (0.5 - 0.5 * (PI * tt * 12.0).cos());
        let yo = vy(oskm);
        let ys = vy(som);
        if let Some((px, py)) = prev_o {
            c.aline(px, py, x, yo, AMBER, 0.95 * pa, 4.0);
        }
        if let Some((px, py)) = prev_s {
            c.aline(px, py, x, ys, JADE, 0.95 * pa, 4.0);
        }
        prev_o = Some((x, yo));
        prev_s = Some((x, ys));
    }
    if let Some((tx, ty)) = prev_o {
        c.dot(tx, ty, 6.0, AMBER, 0.95 * pa);
    }
    if let Some((tx, ty)) = prev_s {
        c.dot(tx, ty, 6.0, JADE, 0.95 * pa);
    }
    c.text(gx0 + 4.0, y1 - 16.0, 15.0, &pre.f_mono, "PARTIAL WINDOW HELD", 2.0, JADE_HOT, env * smoothstep(2.45, 2.75, u), Align::Left);
    c.text(gx1 - 4.0, y1 - 16.0, 14.0, &pre.f_mono, "12 PULSES  /  IDENTITY RETAINED", 1.4, MUTED, env * smoothstep(2.45, 2.75, u), Align::Right);
}

// ------------------------------------------------------------------ scene 03: teratoma gate

fn scene_gate(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    let _ = t;
    section_header(c, pre, "03", "TERATOMA GATE", VERM, 100.0, 190.0, env);

    let hit = smoothstep(0.94, 1.02, u);
    let flash = (-((u - 1.00) / 0.085).powi(2)).exp();
    let phase2 = smoothstep(1.88, 2.10, u);

    // Phase A copy: overshoot -> BLOCKED. Phase B copy: SAFE.
    let a1 = env * (1.0 - smoothstep(1.74, 1.90, u));
    if a1 > 0.0 {
        c.text(100.0, 274.0, 16.0, &pre.f_mono, "PROTOCOL A  /  OVERDRIVEN OSKM", 2.4, VERM, a1, Align::Left);
        c.text(96.0, 468.0, 148.0, &pre.f_display, "OVERSHOOT", 0.0, BONE, a1 * (1.0 - hit), Align::Left);
        c.text(94.0, 486.0, 202.0, &pre.f_display, "BLOCKED", 0.0, lerp3(VERM, [1.0, 0.72, 0.60], 0.35 * flash), a1 * hit, Align::Left);
        c.text(100.0, 584.0, 30.0, &pre.f_medium, "It crossed the pluripotency ceiling.", 0.3, BONE, a1 * smoothstep(0.55, 0.9, u), Align::Left);
        c.text(100.0, 636.0, 30.0, &pre.f_medium, "The gate caught it.", 0.3, VERM, a1 * hit, Align::Left);
        let rows = [
            "gate_violations 41  /  result invalid",
            "exit 1  /  0 cells released",
            "negative test  /  rejected on purpose",
        ];
        for (i, &line) in rows.iter().enumerate() {
            let ra = a1 * smoothstep(1.02 + i as f32 * 0.10, 1.28 + i as f32 * 0.10, u);
            let y = 708.0 + i as f32 * 40.0;
            c.disc(106.0, y - 6.0, 3.6, VERM, 0.95 * ra);
            c.text(122.0, y, 18.5, &pre.f_mono, line, 0.5, BONE, 0.94 * ra, Align::Left);
        }
    }
    let a2 = env * smoothstep(1.92, 2.14, u);
    if a2 > 0.0 {
        c.text(100.0, 274.0, 16.0, &pre.f_mono, "PROTOCOL B  /  GATED PROTOCOL", 2.4, JADE, a2, Align::Left);
        c.text(90.0, 530.0, 252.0, &pre.f_display, "SAFE", 0.0, JADE_HOT, a2, Align::Left);
        c.text(100.0, 608.0, 31.0, &pre.f_medium, "Under the ceiling. Zero violations.", 0.3, BONE, a2, Align::Left);
        let rows = [
            "48 ticks  /  gate_violations 0",
            "safe 1  /  result ok",
            "post-mitotic cycle entries 0",
            "somatic floor held at 643",
        ];
        for (i, &line) in rows.iter().enumerate() {
            let ra = a2 * smoothstep(2.05 + i as f32 * 0.10, 2.32 + i as f32 * 0.10, u);
            let y = 684.0 + i as f32 * 40.0;
            c.disc(106.0, y - 6.0, 3.6, JADE, 0.95 * ra);
            c.text(122.0, y, 18.5, &pre.f_mono, line, 0.5, BONE, 0.94 * ra, Align::Left);
        }
    }

    // Gate chart.
    let pa = env * smoothstep(0.05, 0.35, u);
    let gx0 = 1034.0f32;
    let gx1 = 1816.0f32;
    let gy0 = 330.0f32;
    let gy1 = 840.0f32;
    c.brackets(gx0 - 14.0, gy0, gx1 - gx0 + 28.0, gy1 - gy0, 26.0, 2.2, BONE, 0.32 * pa);
    let ceil_y = 522.0f32;
    c.dashed_a(gx0, ceil_y, gx1, ceil_y, VERM, 0.80 * pa, 2.6, 16.0, 10.0);
    c.text(gx0 + 6.0, ceil_y - 14.0, 15.5, &pre.f_mono, "PLURIPOTENCY CEILING 300", 1.8, VERM, 0.95 * pa, Align::Left);
    c.aline(gx0, 706.0, gx1, 706.0, BONE, 0.16 * pa, 1.5);
    c.text(gx0 + 6.0, 736.0, 14.0, &pre.f_mono, "OSKM DRIVE", 1.8, MUTED, 0.9 * pa, Align::Left);

    // Barrier rail at x = 1372.
    let rail_x = 1372.0f32;
    if hit > 0.0 && phase2 < 1.0 {
        let bad = (1.0 - phase2) * pa;
        c.aline(rail_x, 370.0, rail_x, 820.0, VERM, 0.95 * bad, 7.0);
        c.aline(rail_x - 16.0, 370.0, rail_x + 16.0, 370.0, VERM, 0.95 * bad, 5.0);
        c.aline(rail_x - 16.0, 820.0, rail_x + 16.0, 820.0, VERM, 0.95 * bad, 5.0);
        c.glow(rail_x, 522.0, 120.0, VERM, 0.34 * bad * (0.45 + 0.55 * flash));
    }
    if phase2 > 0.0 {
        let open = phase2 * pa;
        c.aline(rail_x, 370.0, rail_x, 448.0, JADE, 0.80 * open, 6.0);
        c.aline(rail_x, 626.0, rail_x, 820.0, JADE, 0.80 * open, 6.0);
        c.glow(rail_x, 537.0, 110.0, JADE, 0.18 * open);
    }
    c.text(rail_x, 856.0, 13.5, &pre.f_mono, "TERATOMA GATE", 2.0, if phase2 > 0.5 { JADE } else { VERM }, 0.92 * pa, Align::Center);

    // Bad trace rises and slams into the rail.
    let p1 = smoothstep(0.15, 0.98, u);
    if u < 1.35 && p1 > 0.0 {
        let bx0 = 1068.0f32;
        let bx1 = rail_x - 14.0;
        let mut prev: Option<(f32, f32)> = None;
        let n = 46usize;
        for i in 0..=n {
            let tt = i as f32 / n as f32;
            if tt > p1 + 0.0001 {
                break;
            }
            let x = lerp(bx0, bx1, tt);
            let y = 706.0 - 258.0 * ease_in_out(tt) - 16.0 * tt * (PI * tt).sin();
            let col = lerp3(AMBER, VERM, smoothstep(0.55, 0.95, tt));
            if let Some((px, py)) = prev {
                c.aline(px, py, x, y, col, 0.95 * pa, 4.5);
            }
            prev = Some((x, y));
        }
        if let Some((tx, ty)) = prev {
            c.dot(tx, ty, 7.5, VERM, 0.95 * pa);
        }
    }
    // Impact sparks.
    if u >= 0.96 && u < 1.8 {
        let sp = smoothstep(0.96, 1.55, u);
        let sx = rail_x - 14.0;
        let sy = 446.0f32;
        for k in 0..30 {
            let fk = k as f32;
            let ang = fk * 2.399963 + 0.35;
            let dist = (16.0 + 118.0 * sp) * (0.45 + 0.55 * ((fk * 7.31).sin().abs()));
            let x = sx + dist * ang.cos() * 0.9;
            let y = sy + dist * ang.sin() * 0.72;
            let kk = (1.0 - sp).powf(1.4) * 0.95 * pa;
            let col = if k % 3 == 0 { AMBER } else { VERM };
            c.dot(x, y, 3.4, col, kk);
            let x2 = sx + (dist + 32.0) * ang.cos() * 0.9;
            let y2 = sy + (dist + 32.0) * ang.sin() * 0.72;
            c.aline(x, y, x2, y2, col, 0.55 * kk, 2.0);
        }
        c.glow(sx, sy, 150.0, AMBER, 0.45 * (1.0 - sp) * pa);
    }

    // Safe trace threads through the opened gate.
    let p2 = smoothstep(1.98, 3.55, u);
    if p2 > 0.0 {
        let bx0 = 1068.0f32;
        let bx1 = 1790.0f32;
        let mut prev: Option<(f32, f32)> = None;
        let n = 72usize;
        for i in 0..=n {
            let tt = i as f32 / n as f32;
            if tt > p2 + 0.0001 {
                break;
            }
            let x = lerp(bx0, bx1, tt);
            let y = 706.0 - 128.0 * smoothstep(0.0, 0.55, tt) - 18.0 * (PI * (tt * 3.0).min(1.5)).sin() * (1.0 - smoothstep(0.55, 0.8, tt));
            if let Some((px, py)) = prev {
                c.aline(px, py, x, y, JADE, 0.95 * pa, 4.5);
            }
            prev = Some((x, y));
        }
        if let Some((tx, ty)) = prev {
            c.dot(tx, ty, 7.5, JADE, 0.95 * pa);
        }
    }
    if phase2 > 0.0 {
        let s = ease_out_cubic(smoothstep(2.4, 3.0, u));
        c.fill_rect(1606.0, 398.0, 186.0, 46.0, JADE, 0.16 * s * pa);
        for &(bx, by, bw, bh) in &[
            (1606.0, 398.0, 186.0, 2.0),
            (1606.0, 442.0, 186.0, 2.0),
            (1606.0, 398.0, 2.0, 46.0),
            (1790.0, 398.0, 2.0, 46.0),
        ] {
            c.fill_rect(bx, by, bw, bh, JADE, 0.85 * s * pa);
        }
        c.text(1699.0, 429.0, 15.5, &pre.f_mono, "0 VIOLATIONS", 1.6, JADE_HOT, s * pa, Align::Center);
    }

    // Impact flash across the whole frame.
    if flash * env > 0.01 {
        c.fill_rect(0.0, 0.0, 1920.0, 1080.0, VERM, 0.085 * flash * env);
    }
}

// ------------------------------------------------------------------ scene 04: systemic 40 -> 20

fn scene_systemic(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    section_header(c, pre, "04", "SYSTEMIC REWIND", AMBER, 100.0, 190.0, env);
    let cx = 960.0f32;
    let cy = 570.0f32;
    let rad = 330.0f32;
    let tissues = ["IMMUNE", "VASCULAR", "MUSCLE", "CNS", "CARDIAC", "HEPATIC", "DERMAL", "GUT"];
    let pillar_cols = [JADE, AMBER, ROSE, CYAN];

    c.glow(cx, cy, 290.0, JADE, 0.11 * env);
    c.glow(cx - 180.0, cy + 120.0, 220.0, AMBER, 0.07 * env);
    c.ring_a(cx, cy, rad, 1.5, BONE, 0.22 * env);
    c.ring_a(cx, cy, rad - 70.0, 1.0, AMBER, 0.12 * env);
    c.ring_a(cx, cy, rad - 118.0, 1.0, JADE, 0.10 * env);

    // Radial spokes to the eight kernel lineages.
    for i in 0..8 {
        let a = -PI * 0.5 + i as f32 * TAU / 14.0 + t * 0.045;
        let x = cx + rad * a.cos();
        let y = cy + rad * a.sin();
        c.aline(cx, cy, x, y, BONE, 0.055 * env, 1.2);
    }

    // 14 tissue nodes: 8 bright kernel lineages, 6 dim host compartments.
    for i in 0..14 {
        let a = -PI * 0.5 + i as f32 * TAU / 14.0 + t * 0.045;
        let x = cx + rad * a.cos();
        let y = cy + rad * a.sin();
        if i < 8 {
            let col = if i % 2 == 0 { JADE } else { AMBER };
            let pul = 0.72 + 0.28 * (t * 2.2 + i as f32 * 0.9).sin().abs();
            c.dot(x, y, 11.0, col, pul * env);
            let lx = cx + (rad + 52.0) * a.cos();
            let ly = cy + (rad + 52.0) * a.sin() + 5.0;
            let align = if a.cos() > 0.35 { Align::Left } else if a.cos() < -0.35 { Align::Right } else { Align::Center };
            let lx = lx + if a.cos() > 0.35 { 4.0 } else if a.cos() < -0.35 { -4.0 } else { 0.0 };
            c.text(lx, ly, 13.5, &pre.f_mono, tissues[i], 1.8, col, 0.92 * env, align);
        } else {
            c.dot(x, y, 4.6, lerp3(MUTED, BONE, 0.35), 0.62 * env);
        }
    }

    // Four pillar wavefronts sweep around the ring, staggered.
    for p in 0..4 {
        let phase = (u * 0.235 + p as f32 * 0.25 + 0.10) % 1.0;
        let center_a = -PI * 0.5 + phase * TAU;
        let col = pillar_cols[p];
        for j in 0..24 {
            let off = (j as f32 / 23.0 - 0.5) * 0.50;
            let a = center_a + off;
            let x = cx + rad * a.cos();
            let y = cy + rad * a.sin();
            let k = (PI * j as f32 / 23.0).sin().powf(1.4) * 0.95;
            c.dot(x, y, 5.2, col, k * env);
        }
        // Luminous wake sparks trailing the wavefront.
        for j in 0..7 {
            let off = -0.50 - j as f32 * 0.055;
            let a = center_a + off;
            let x = cx + rad * a.cos();
            let y = cy + rad * a.sin();
            c.dot(x, y, 3.0 - j as f32 * 0.28, col, (0.42 - j as f32 * 0.055).max(0.0) * env);
        }
    }

    // Centre: 40 dims as the arrow fills and 20 ignites.
    let p = ease_in_out(smoothstep(0.45, 2.35, u));
    let a40 = env * lerp(1.0, 0.30, p);
    let a20 = env * smoothstep(0.55, 1.25, p);
    let pop = (-((u - 2.42) / 0.13).powi(2)).exp();
    c.glow(cx, cy, 250.0, lerp3(AMBER, JADE, p), 0.10 * env + 0.25 * pop * env);
    c.text(864.0, 622.0, 122.0, &pre.f_display, "40", 0.0, BONE, a40, Align::Right);
    arrow(c, 888.0, 1014.0, 574.0, AMBER, 0.95 * env, 6.0);
    c.aline(888.0, 574.0, lerp(888.0, 1014.0, p), 574.0, JADE, 0.95 * p * env, 6.0);
    c.text(1040.0, 622.0, 122.0, &pre.f_display, "20", 0.0, JADE_HOT, a20, Align::Left);
    c.text(cx, 504.0, 15.0, &pre.f_mono, "EPIGENETIC AGE", 2.8, AMBER, 0.95 * env, Align::Center);
    c.text(cx, 668.0, 19.0, &pre.f_mono, "MEAN CLOCK  432  ->  202", 2.0, BONE, 0.94 * env, Align::Center);
    c.text(cx, 702.0, 13.5, &pre.f_mono, "14 TISSUES  /  8 COUPLED LINEAGES  /  4 PILLARS", 1.4, MUTED, 0.92 * env, Align::Center);

    // Pillar legend along the lower left inside the ring gap.
    let labels = ["SENOLYTIC", "GRN WINDOW", "NAD+ RAISE", "PLASMA ECM"];
    for i in 0..4 {
        let a = env * smoothstep(0.8 + i as f32 * 0.22, 1.1 + i as f32 * 0.22, u);
        let x = 100.0 + i as f32 * 0.0;
        let y = 806.0 + i as f32 * 34.0;
        c.disc(x + 6.0, y - 6.0, 3.8, pillar_cols[i], 0.95 * a);
        c.text(x + 22.0, y, 15.5, &pre.f_mono, labels[i], 1.6, BONE, 0.93 * a, Align::Left);
    }
    let right_rows = ["SENESCENT LOAD 970 -> 178", "SASP 240 -> 12", "NAD+ 300 -> 684", "ECM 380 -> 188"];
    for (i, &line) in right_rows.iter().enumerate() {
        let a = env * smoothstep(1.0 + i as f32 * 0.16, 1.3 + i as f32 * 0.16, u);
        let y = 806.0 + i as f32 * 34.0;
        c.text(1820.0, y, 15.5, &pre.f_mono, line, 1.4, BONE, 0.93 * a, Align::Right);
    }
    c.text(960.0, 986.0, 13.5, &pre.f_mono, "SENESCENT CELLS CLEARED 60  /  PLASMA 420 -> 180  /  RESULT OK", 1.8, JADE, 0.92 * env * smoothstep(1.8, 2.2, u), Align::Center);
}

// ------------------------------------------------------------------ scene 05: three planes + close

fn plane_rows(c: &mut Canvas, pre: &Pre, x: f32, w: f32, rows: &[(&str, &str, Col)], a: f32, stagger: f32, u: f32) {
    for (i, &(k, v, col)) in rows.iter().enumerate() {
        let ts = stagger + i as f32 * 0.09;
        let ra = a * smoothstep(ts, ts + 0.28, u);
        let y = 534.0 + i as f32 * 36.0;
        c.text(x + 36.0, y, 16.0, &pre.f_mono, k, 1.2, MUTED, 0.95 * ra, Align::Left);
        c.text(x + w - 36.0, y, 16.0, &pre.f_mono, v, 0.8, col, 0.98 * ra, Align::Right);
    }
}

fn scene_planes(c: &mut Canvas, pre: &Pre, u: f32, t: f32, env: f32) {
    let _ = t;
    section_header(c, pre, "05", "THREE PLANES", JADE, 100.0, 190.0, env);

    // Sub-plate A: the three execution planes.
    let aa = env * (1.0 - smoothstep(2.02, 2.26, u));
    if aa > 0.0 {
        c.text(98.0, 282.0, 72.0, &pre.f_display, "ONE ANSWER. THREE PLANES.", 0.0, BONE, aa * smoothstep(0.05, 0.38, u), Align::Left);
        let cw = 500.0f32;
        let top = 344.0f32;
        let bot = 780.0f32;
        let cols = [
            (130.0f32, "COYOTE VM", "--cpu", "epigenome 8d95a740", "systemic  539bd8c7", ("result", "ok", JADE), ("ticks / sites", "32 / 16", AMBER)),
            (710.0f32, "ANE e5rt", "Apple Silicon / HWX", "epigenome 8d95a740", "systemic  539bd8c7", ("hwx_bytes", "65536", AMBER), ("coreml_used", "0", JADE)),
            (1290.0f32, "RUST HOST", "parity reference", "epigenome 8d95a740", "systemic  539bd8c7", ("parity", "exact", JADE), ("proofs", "5 / 5 pass", AMBER)),
        ];
        for (ci, &(x, title, sub, d1, d2, (k1, v1, c1), (k2, v2, c2))) in cols.iter().enumerate() {
            let ca = aa * smoothstep(0.18 + ci as f32 * 0.12, 0.50 + ci as f32 * 0.12, u);
            c.fill_rect(x, top, cw, bot - top, INKBLUE, 0.58 * ca);
            for &(bx, by, bw, bh) in &[
                (x, top, cw, 1.4),
                (x, bot - 1.4, cw, 1.4),
                (x, top, 1.4, bot - top),
                (x + cw - 1.4, top, 1.4, bot - top),
            ] {
                c.fill_rect(bx, by, bw, bh, BONE, 0.22 * ca);
            }
            c.brackets(x, top, cw, bot - top, 30.0, 3.4, if ci == 1 { AMBER } else { JADE }, 0.85 * ca);
            c.text(x + cw * 0.5, 432.0, 54.0, &pre.f_display, title, 0.4, BONE, ca, Align::Center);
            c.text(x + cw * 0.5, 466.0, 15.0, &pre.f_mono, sub, 1.6, if ci == 1 { AMBER } else { JADE }, 0.92 * ca, Align::Center);
            c.hline(x + 32.0, 486.0, cw - 64.0, 1.2, BONE, 0.20 * ca);
            let rows = [
                ("digest", d1.split_whitespace().nth(1).unwrap_or(""), JADE_HOT),
                ("", d2.split_whitespace().nth(1).unwrap_or(""), JADE_HOT),
                (k1, v1, c1),
                (k2, v2, c2),
                ("epigenome", "8d95a740", MUTED),
            ];
            // Keep the receipt compact: explicit rows instead of the parsed list.
            let _ = rows;
            let explicit = [
                ("epigenome digest", if ci == 0 || ci == 2 { "8d95a740" } else { "8d95a740" }, JADE_HOT),
                ("systemic digest", "539bd8c7", JADE_HOT),
                (k1, v1, c1),
                (k2, v2, c2),
                ("source", if ci == 0 { "coyote-apple run" } else if ci == 1 { "mil_infer 0.6.1" } else { "pure Rust / no deps" }, MUTED),
            ];
            plane_rows(c, pre, x, cw, &explicit, aa, 0.42 + ci as f32 * 0.12, u);
            let _ = (d1, d2);
        }
        // Live parity pulses crossing the gaps between the three planes.
        let link_y = 600.0f32;
        c.aline(630.0, link_y, 710.0, link_y, BONE, 0.28 * aa, 2.0);
        c.aline(1210.0, link_y, 1290.0, link_y, BONE, 0.28 * aa, 2.0);
        for k in 0..4 {
            let f = (u * 0.75 + k as f32 * 0.25) % 1.0;
            let x1 = lerp(630.0, 710.0, f);
            let x2 = lerp(1210.0, 1290.0, f);
            c.dot(x1, link_y, 5.0, JADE, 0.95 * aa);
            c.dot(x2, link_y, 5.0, JADE, 0.95 * aa);
        }
        let ba = aa * smoothstep(1.05, 1.45, u);
        c.text(960.0, 862.0, 52.0, &pre.f_display, "BIT-EXACT ACROSS ALL THREE PLANES", 0.4, AMBER, ba, Align::Center);
        c.text(960.0, 900.0, 16.5, &pre.f_mono, "16 CpG SITES x 32 TICKS   +   28 MARKERS x 4 TICKS   /   ZERO DIVERGENCE", 1.6, MUTED, 0.94 * ba, Align::Center);
    }

    // Sub-plate B: closing title.
    let ab = env * smoothstep(2.08, 2.38, u);
    if ab > 0.0 {
        let cx = 960.0f32;
        let pop = (-((u - 2.42) / 0.13).powi(2)).exp();
        c.glow(cx, 500.0, 320.0, JADE, 0.16 * ab + 0.24 * pop * ab);
        c.glow(cx - 200.0, 700.0, 210.0, VERM, 0.11 * ab);
        c.ring_a(cx, 500.0, 330.0, 1.4, JADE, 0.16 * ab);
        c.ring_a(cx, 500.0, 262.0, 1.0, AMBER, 0.14 * ab);
        c.ring_a(cx, 500.0, 196.0, 1.0, VERM, 0.12 * ab);
        // Orbit of small cells around the title.
        for i in 0..40 {
            let a = i as f32 * TAU / 40.0 + u * 0.35;
            let rr = 330.0 + 8.0 * (i as f32 * 1.9 + u).sin();
            let col = if i % 3 == 0 { AMBER } else if i % 3 == 1 { JADE } else { VERM };
            c.dot(cx + rr * a.cos(), 500.0 + rr * a.sin(), 3.2, col, (0.45 + 0.5 * (i as f32 * 0.9 + u * 2.0).sin().abs()) * ab);
        }
        c.text(cx, 336.0, 17.0, &pre.f_mono, "FOURTEEN TISSUES   /   FOUR PILLARS   /   ONE PROOF", 2.8, JADE, 0.95 * ab, Align::Center);
        let ty = 566.0 - (1.0 - ease_out_cubic(smoothstep(2.08, 2.5, u))) * 26.0;
        c.text(cx, ty, 206.0, &pre.f_accent, "Rev-Genesis", 0.0, BONE, ab, Align::Center);
        let tw = pre.f_accent.width(206.0, "Rev-Genesis", 0.0);
        let up = ease_out_cubic(smoothstep(2.35, 2.95, u));
        c.fill_rect(cx - tw * 0.5 * up, ty + 28.0, tw * up, 5.0, VERM, 0.95 * ab);
        c.text(cx, 694.0, 74.0, &pre.f_display, "REVERSE 40. RETURN 20.", 0.6, AMBER, 0.98 * ab, Align::Center);
        c.text(cx, 750.0, 31.0, &pre.f_medium, "Cellular reprogramming, made reversible.", 0.4, BONE, 0.95 * ab, Align::Center);
        c.text(cx, 836.0, 15.0, &pre.f_mono, "cert_sha256  3362887cbf435ff6dfcbdefdd6d382c1ad0871d259a1174525a470d087c088f2", 0.9, MUTED, 0.92 * ab, Align::Center);
        c.text(cx, 866.0, 15.0, &pre.f_mono, "8 KERNELS   /   5 PROOFS   /   ALL PASS   /   PURE RUST + REVERSIBLE .CY + APPLE SILICON ANE", 1.4, MUTED, 0.92 * ab, Align::Center);
        c.text(cx, 930.0, 15.0, &pre.f_mono, "EVERY BIT ACCOUNTED FOR.", 4.2, JADE, 0.95 * ab, Align::Center);
    }
}

// ------------------------------------------------------------------ frame assembly

fn render_frame(c: &mut Canvas, pre: &Pre, t: f32) -> f32 {
    let scene = ((t / SCENE_LEN) as usize).min(SCENES - 1);
    let u = t - scene as f32 * SCENE_LEN;
    // Fast, rhythmic scene entrance with a softer exit.
    let env = (0.30 + 0.70 * ease_out_cubic(smoothstep(0.0, 0.34, u))) * (1.0 - smoothstep(3.74, 4.0, u));
    c.reset(&pre.backdrop);
    dust_layer(c, pre, t, 0.85);
    chrome(c, pre, scene, t, 1.0, u);
    match scene {
        0 => scene_hook(c, pre, u, t, env),
        1 => scene_rewind(c, pre, u, t, env),
        2 => scene_window(c, pre, u, t, env),
        3 => scene_gate(c, pre, u, t, env),
        4 => scene_systemic(c, pre, u, t, env),
        _ => scene_planes(c, pre, u, t, env),
    }
    let fade_in = smoothstep(0.0, 0.32, t);
    let tail = 1.0 - smoothstep(3.55, 3.96, u) * if scene == SCENES - 1 { 1.0 } else { 0.0 };
    fade_in * tail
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
        let dir = if args.len() >= 3 { args[2].clone() } else { "build/stills".to_string() };
        let w: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(3840);
        let h: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(2160);
        std::fs::create_dir_all(&dir).expect("create stills dir");
        let pre = Pre::build(w, h);
        eprintln!("precompute done in {:.2}s", t_start.elapsed().as_secs_f32());
        let mut c = Canvas::new(w, h);
        let mut out = vec![0u8; w * h * 3];
        let dither = build_dither();
        let times = [1.9f32, 2.8, 6.6, 10.8, 13.2, 15.4, 18.6, 21.2, 23.0];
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

    let out = args.get(1).cloned().unwrap_or_else(|| "build/rev_genesis_showcase_4k60.mp4".to_string());
    let w: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(3840);
    let h: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(2160);
    let fps: u32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(60);
    let seconds: f32 = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(SECONDS);
    let total = (seconds * fps as f32).round() as usize;

    let pre = Arc::new(Pre::build(w, h));
    eprintln!("precompute done in {:.2}s ({} x {} @ {} fps, {} frames)", t_start.elapsed().as_secs_f32(), w, h, fps, total);

    std::fs::create_dir_all("build").expect("build dir");
    let wav_path = format!("build/revgenesis_audio_{}x{}.wav", w, h);
    audio::write_wav(&wav_path);
    let ffmpeg = find_ffmpeg();
    let mut child = Command::new(&ffmpeg)
        .args([
            "-y", "-loglevel", "error",
            "-f", "rawvideo", "-pix_fmt", "rgb24",
            "-s", &format!("{}x{}", w, h), "-r", &fps.to_string(), "-i", "-",
            "-i", &wav_path,
            "-vf", "scale=out_color_matrix=bt709:out_range=tv",
            "-c:v", "libx264", "-preset", "medium", "-crf", "16", "-profile:v", "high",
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
