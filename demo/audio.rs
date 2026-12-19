// REV-GENESIS HQ film: procedural soundtrack (pure Rust, std only).
// 24 s, 48 kHz stereo 16-bit WAV. Dark organic electronica: sub drone,
// heartbeat kick, bubbling cell arpeggio, reverse rewind sweep, gate slam,
// glass chimes and a resolving final chord.
use std::f32::consts::TAU;
use std::fs::File;
use std::io::Write;

pub const SR: usize = 48000;
pub const DUR: f32 = 24.0;

fn midi(m: f32) -> f32 {
    440.0 * 2.0f32.powf((m - 69.0) / 12.0)
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).max(0.0).min(1.0);
    t * t * (3.0 - 2.0 * t)
}

struct Buf {
    l: Vec<f32>,
    r: Vec<f32>,
    seed: u32,
}

impl Buf {
    fn new() -> Buf {
        let n = (SR as f32 * DUR) as usize + 4800;
        Buf {
            l: vec![0.0; n],
            r: vec![0.0; n],
            seed: 0x51C3_7A19,
        }
    }
    fn noise(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        ((self.seed & 0xFFFFFF) as f32 / 0xFFFFFF as f32) * 2.0 - 1.0
    }
    #[inline]
    fn pan(&mut self, i: usize, v: f32, pan: f32) {
        if i >= self.l.len() {
            return;
        }
        let p = pan.max(-1.0).min(1.0);
        self.l[i] += v * (0.5 - 0.5 * p).sqrt();
        self.r[i] += v * (0.5 + 0.5 * p).sqrt();
    }
}

fn env_at(t: f32, t0: f32, dur: f32, atk: f32, rel: f32) -> f32 {
    if t < t0 || t > t0 + dur {
        return 0.0;
    }
    smoothstep(t0, t0 + atk, t) * (1.0 - smoothstep(t0 + dur - rel, t0 + dur, t))
}

fn add_drone(buf: &mut Buf, m: f32, t0: f32, dur: f32, amp: f32) {
    let f = midi(m);
    let i0 = (t0.max(0.0) * SR as f32) as usize;
    let i1 = (((t0 + dur).min(DUR) * SR as f32) as usize).min(buf.l.len());
    for i in i0..i1 {
        let t = i as f32 / SR as f32;
        let e = env_at(t, t0, dur, 1.2, 1.6) * amp;
        let beat = 1.0 + 0.06 * (TAU * 0.19 * t).sin();
        let ph = TAU * f * beat * t;
        let v = (ph.sin() + 0.35 * (2.0 * ph).sin() + 0.12 * (3.0 * ph).sin()) * e;
        buf.pan(i, v, 0.10 * (t * 0.13).sin());
    }
}

fn add_pad(buf: &mut Buf, notes: &[f32], t0: f32, dur: f32, amp: f32) {
    let i0 = (t0.max(0.0) * SR as f32) as usize;
    let i1 = (((t0 + dur).min(DUR) * SR as f32) as usize).min(buf.l.len());
    for (ni, &m) in notes.iter().enumerate() {
        let f = midi(m);
        let pan = if ni % 2 == 0 { -0.45 } else { 0.45 };
        for det in 0..2 {
            let df = 1.0 + if det == 0 { -0.0018 } else { 0.0018 };
            let pn = if det == 0 { pan } else { -pan };
            for i in i0..i1 {
                let t = i as f32 / SR as f32;
                let e = env_at(t, t0, dur, 1.0, 1.6) * amp;
                if e <= 0.0 {
                    continue;
                }
                let vib = 1.0 + 0.004 * (t * 0.17 + ni as f32 * 1.3).sin();
                let ph = TAU * f * df * vib * t;
                let v = (ph.sin() + 0.28 * (2.0 * ph).sin() + 0.08 * (3.01 * ph).sin()) * e;
                buf.pan(i, v, pn);
            }
        }
    }
}

fn add_kick(buf: &mut Buf, t0: f32, amp: f32) {
    let i0 = (t0 * SR as f32) as usize;
    if i0 >= buf.l.len() {
        return;
    }
    for k in 0..(SR / 4) {
        if i0 + k >= buf.l.len() {
            break;
        }
        let dt = k as f32 / SR as f32;
        let e = (-dt / 0.13).exp() * smoothstep(0.0, 0.004, dt);
        let sweep = 64.0 * (-dt * 7.0).exp() + 42.0;
        let v = (TAU * sweep * dt).sin() * e * amp;
        buf.l[i0 + k] += v * 0.62;
        buf.r[i0 + k] += v * 0.62;
    }
}

fn add_pluck(buf: &mut Buf, m: f32, t0: f32, amp: f32, pan: f32, decay: f32) {
    let f = midi(m);
    let i0 = (t0 * SR as f32) as usize;
    if i0 >= buf.l.len() {
        return;
    }
    let i1 = (((t0 + 1.4) * SR as f32) as usize).min(buf.l.len());
    for i in i0..i1 {
        let dt = i as f32 / SR as f32 - t0;
        let att = smoothstep(0.0, 0.004, dt);
        let e = (-dt / decay).exp() * att;
        let ph = TAU * f * dt;
        let v = (ph.sin()
            + 0.36 * (2.01 * ph).sin() * (-dt / (decay * 0.5)).exp()
            + 0.14 * (3.99 * ph).sin() * (-dt / (decay * 0.26)).exp())
            * e
            * amp;
        buf.pan(i, v, pan);
    }
}

fn add_tick(buf: &mut Buf, t0: f32, amp: f32, pan: f32, hz: f32) {
    let i0 = (t0 * SR as f32) as usize;
    if i0 >= buf.l.len() {
        return;
    }
    for k in 0..(SR / 30) {
        if i0 + k >= buf.l.len() {
            break;
        }
        let dt = k as f32 / SR as f32;
        let e = (-dt / 0.010).exp();
        let n = buf.noise();
        let v = (n * 0.55 + (TAU * hz * dt).sin() * 0.45) * e * amp;
        buf.pan(i0 + k, v, pan);
    }
}

fn add_boom(buf: &mut Buf, t0: f32, amp: f32) {
    let i0 = (t0 * SR as f32) as usize;
    if i0 >= buf.l.len() {
        return;
    }
    for k in 0..(SR as usize * 2) {
        if i0 + k >= buf.l.len() {
            break;
        }
        let dt = k as f32 / SR as f32;
        let e = (-dt / 0.65).exp() * smoothstep(0.0, 0.02, dt);
        let sweep = 88.0 * (-dt * 1.6).exp() + 30.0;
        let n = buf.noise();
        let v = ((TAU * sweep * dt).sin() * 0.9 + n * 0.16 * (-dt / 0.10).exp()) * e * amp;
        buf.l[i0 + k] += v * 0.68;
        buf.r[i0 + k] += v * 0.68;
    }
}

fn add_swell(buf: &mut Buf, t0: f32, t1: f32, amp: f32, pan_swing: f32) {
    let i0 = (t0 * SR as f32) as usize;
    let i1 = ((t1 * SR as f32) as usize).min(buf.l.len());
    let dur = (t1 - t0).max(0.01);
    for i in i0..i1 {
        let x = (i - i0) as f32 / SR as f32 / dur;
        let e = smoothstep(0.0, 0.72, x) * (1.0 - smoothstep(0.93, 1.0, x));
        let f = 240.0 + 2400.0 * x * x;
        let t = i as f32 / SR as f32;
        let v = ((TAU * f * t).sin() * 0.26 + buf.noise() * 0.18) * e * amp;
        buf.pan(i, v, pan_swing * (x * 2.0 - 1.0));
    }
}

fn add_whoosh(buf: &mut Buf, t0: f32, dur: f32, amp: f32, reverse: bool) {
    let i0 = (t0 * SR as f32) as usize;
    let n = (dur * SR as f32) as usize;
    let mut lp = 0.0f32;
    for k in 0..n {
        if i0 + k >= buf.l.len() {
            break;
        }
        let x = k as f32 / n as f32;
        let xx = if reverse { 1.0 - x } else { x };
        let e = smoothstep(0.0, 0.32, x) * (1.0 - smoothstep(0.84, 1.0, x));
        let cut = 0.018 + 0.24 * xx * xx;
        let nz = buf.noise();
        lp += (nz - lp) * cut;
        let v = lp * e * amp;
        let p = if reverse { 0.7 - 1.4 * x } else { -0.7 + 1.4 * x };
        buf.pan(i0 + k, v, p);
    }
}

fn add_chime(buf: &mut Buf, t0: f32, notes: &[f32], amp: f32) {
    for (ni, &m) in notes.iter().enumerate() {
        let f = midi(m);
        let i0 = ((t0 + ni as f32 * 0.07) * SR as f32) as usize;
        if i0 >= buf.l.len() {
            continue;
        }
        let dur = 3.0f32;
        for k in 0..(dur * SR as f32) as usize {
            if i0 + k >= buf.l.len() {
                break;
            }
            let dt = k as f32 / SR as f32;
            let e = (-dt / 1.35).exp() * smoothstep(0.0, 0.006, dt);
            let ph = TAU * f * dt;
            let v = (ph.sin()
                + 0.32 * (2.76 * ph).sin() * (-dt / 0.55).exp()
                + 0.12 * (5.40 * ph).sin() * (-dt / 0.25).exp())
                * e
                * amp;
            buf.pan(i0 + k, v, if ni % 2 == 0 { -0.35 } else { 0.35 });
        }
    }
}

pub fn write_wav(path: &str) {
    let mut buf = Buf::new();

    // Continuous low drone through the whole film.
    add_drone(&mut buf, 38.0, 0.0, 24.0, 0.050);
    add_drone(&mut buf, 45.0, 0.0, 24.0, 0.030);

    // Scene pads: Dm(add9) -> Bb(add9) -> Gm9 -> Dm/F -> A7sus -> Dmaj.
    add_pad(&mut buf, &[50.0, 57.0, 62.0, 64.0, 69.0], 0.0, 4.4, 0.052);
    add_pad(&mut buf, &[46.0, 53.0, 58.0, 62.0, 65.0], 3.8, 4.4, 0.054);
    add_pad(&mut buf, &[43.0, 50.0, 55.0, 58.0, 62.0, 69.0], 7.8, 4.4, 0.056);
    add_pad(&mut buf, &[41.0, 48.0, 53.0, 57.0, 60.0, 64.0], 11.8, 4.4, 0.060);
    add_pad(&mut buf, &[45.0, 52.0, 57.0, 62.0, 66.0, 69.0], 15.8, 4.4, 0.058);
    add_pad(&mut buf, &[50.0, 57.0, 62.0, 66.0, 69.0, 74.0], 19.8, 4.2, 0.062);

    // Heartbeat pulse: soft double kick every 0.75 s, accent on scene cuts.
    let mut t = 0.20f32;
    while t < 23.4 {
        add_kick(&mut buf, t, 0.26);
        add_kick(&mut buf, t + 0.17, 0.13);
        t += 0.75;
    }
    for &tc in &[4.0f32, 8.0, 12.0, 16.0, 20.0] {
        add_boom(&mut buf, tc, 0.20);
    }

    // Bubbling cell arpeggio: D minor pentatonic plucks, denser per scene.
    let notes = [74.0f32, 69.0, 72.0, 77.0, 74.0, 81.0, 76.0, 72.0, 77.0, 74.0];
    let mut k = 0usize;
    t = 0.35;
    while t < 21.8 {
        let amp = if t < 4.0 { 0.060 } else if t < 16.0 { 0.075 } else { 0.085 };
        let m = notes[k % notes.len()];
        let pan = if k % 2 == 0 { -0.40 } else { 0.40 };
        add_pluck(&mut buf, m, t, amp, pan, 0.36);
        if k % 4 == 3 {
            add_pluck(&mut buf, m - 12.0, t + 0.10, amp * 0.7, -pan, 0.45);
        }
        t += 0.28;
        k += 1;
    }

    // Cell ticks: rapid clustered clicks in the reprogramming scenes.
    for i in 0..48 {
        let tt = 4.4 + i as f32 * 0.052;
        add_tick(&mut buf, tt, 0.050, if i % 2 == 0 { -0.5 } else { 0.5 }, 2400.0 + (i % 5) as f32 * 310.0);
    }
    for i in 0..28 {
        let tt = 16.3 + i as f32 * 0.085;
        add_tick(&mut buf, tt, 0.045, if i % 2 == 0 { 0.6 } else { -0.6 }, 1700.0 + (i % 4) as f32 * 420.0);
    }

    // Rewind sweep backward in scene 1, final sweep in scene 4.
    add_swell(&mut buf, 5.4, 6.6, 0.10, -0.5);
    add_whoosh(&mut buf, 5.7, 1.15, 0.22, true);
    add_chime(&mut buf, 6.75, &[74.0, 69.0, 62.0], 0.055);

    // Gate slam at scene 3: pulse tries to cross, gate blocks.
    add_swell(&mut buf, 12.15, 12.95, 0.12, 0.5);
    add_boom(&mut buf, 12.95, 0.52);
    add_tick(&mut buf, 12.95, 0.20, 0.0, 520.0);
    add_chime(&mut buf, 13.7, &[62.0, 57.0, 50.0], 0.035);
    add_chime(&mut buf, 15.15, &[69.0, 74.0, 81.0], 0.050);

    // Systemic bloom at scene 4 and glass chimes into the close.
    add_swell(&mut buf, 15.5, 16.2, 0.09, -0.4);
    add_chime(&mut buf, 16.15, &[62.0, 69.0, 74.0, 81.0], 0.048);
    add_chime(&mut buf, 17.1, &[66.0, 74.0, 78.0], 0.040);

    // Scene 5 three-plane shimmer and final resolve.
    add_swell(&mut buf, 19.5, 20.2, 0.08, 0.4);
    add_chime(&mut buf, 20.1, &[69.0, 74.0, 78.0], 0.050);
    add_chime(&mut buf, 21.55, &[74.0, 81.0, 86.0], 0.050);
    add_boom(&mut buf, 22.05, 0.24);
    add_chime(&mut buf, 22.10, &[50.0, 57.0, 62.0, 66.0, 69.0, 74.0], 0.060);
    add_whoosh(&mut buf, 22.0, 1.2, 0.10, false);

    // Stereo feedback delay for liquid space.
    let n = buf.l.len();
    let mut dl = vec![0.0f32; n];
    let mut dr = vec![0.0f32; n];
    let taps: [(usize, f32); 4] = [(6247, 0.24), (9239, 0.15), (13297, 0.09), (17713, 0.05)];
    for i in 0..n {
        let mut sl = 0.0;
        let mut sr = 0.0;
        for &(d, g) in taps.iter() {
            if i >= d {
                sl += buf.r[i - d] * g;
                sr += buf.l[i - d] * g;
            }
        }
        dl[i] = sl;
        dr[i] = sr;
    }

    let total = (SR as f32 * DUR) as usize;
    let mut out = Vec::with_capacity(total * 4 + 44);
    let mut fade_in = 0.0f32;
    for i in 0..total {
        let t = i as f32 / SR as f32;
        let l = buf.l[i] + dl[i];
        let r = buf.r[i] + dr[i];
        let g_in = (t / 0.12).max(0.0).min(1.0);
        if g_in > fade_in {
            fade_in = g_in;
        }
        let g_out = 1.0 - smoothstep(DUR - 1.0, DUR - 0.05, t);
        let mut vl = (l * fade_in * g_out * 1.20).tanh() * 0.94;
        let mut vr = (r * fade_in * g_out * 1.20).tanh() * 0.94;
        if !vl.is_finite() {
            vl = 0.0;
        }
        if !vr.is_finite() {
            vr = 0.0;
        }
        let il = (vl.max(-1.0).min(1.0) * 32767.0) as i16;
        let ir = (vr.max(-1.0).min(1.0) * 32767.0) as i16;
        out.extend_from_slice(&il.to_le_bytes());
        out.extend_from_slice(&ir.to_le_bytes());
    }
    let data_len = out.len() as u32;
    let mut wav = Vec::with_capacity(44 + out.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&(SR as u32).to_le_bytes());
    wav.extend_from_slice(&((SR as u32) * 4).to_le_bytes());
    wav.extend_from_slice(&4u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_len.to_le_bytes());
    wav.extend_from_slice(&out);
    let mut f = File::create(path).unwrap_or_else(|e| panic!("create {}: {}", path, e));
    f.write_all(&wav).expect("write wav");
}
