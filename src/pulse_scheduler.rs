//! Deterministic cyclic dosing and staggered multi-modal scheduling.
//!
//! Mirrors the tick-indexed schedule functions used by the reversible
//! kernels so the Rust host, Coyote VM and ANE execute the same beats.

pub fn rep_at(t: i64) -> i64 {
    if t % 16 < 4 {
        6
    } else {
        0
    }
}

pub fn seno_at(t: i64) -> i64 {
    if t % 8 == 5 {
        6
    } else {
        0
    }
}

pub fn meta_at(t: i64) -> i64 {
    if t % 4 == 2 {
        8
    } else {
        0
    }
}

pub fn plasma_at(t: i64) -> i64 {
    if t % 6 == 0 {
        6
    } else {
        0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Schedule {
    pub period: i64,
    pub on_start: i64,
    pub on_len: i64,
}

impl Schedule {
    pub fn pulse_at(&self, t: i64) -> i64 {
        let c = t % self.period;
        if c >= self.on_start && c < self.on_start + self.on_len {
            1
        } else {
            0
        }
    }

    pub fn vector(&self, ticks: i64) -> Vec<i64> {
        let mut out = Vec::with_capacity(ticks as usize);
        let mut t = 0;
        while t < ticks {
            out.push(self.pulse_at(t));
            t += 1;
        }
        out
    }
}

// Compact host reference of the protocol_solver pilot state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pilot {
    pub age: i64,
    pub sen: i64,
    pub stem: i64,
    pub sasp: i64,
    pub nad: i64,
    pub plas: i64,
    pub ecm: i64,
    pub pluri: i64,
}

pub fn pilot_initial() -> Pilot {
    Pilot {
        age: 440,
        sen: 180,
        stem: 260,
        sasp: 220,
        nad: 300,
        plas: 400,
        ecm: 360,
        pluri: 80,
    }
}

pub fn pilot_step(st: Pilot, rep: i64, seno: i64, meta: i64, p: i64) -> Pilot {
    Pilot {
        age: st.age - 4 * rep,
        sen: st.sen - 5 * seno,
        stem: st.stem + rep + meta,
        sasp: st.sasp - 4 * seno - p,
        nad: st.nad + 4 * meta,
        plas: st.plas - 5 * p,
        ecm: st.ecm - 6 * p,
        pluri: st.pluri + rep,
    }
}

pub fn pilot_target_met(x: &Pilot) -> bool {
    x.age <= 260
        && x.sen <= 40
        && x.stem >= 260
        && x.sasp <= 80
        && x.nad >= 600
        && x.plas <= 220
        && x.ecm <= 200
        && x.pluri <= 300
}

// Minimal pulse-window search: scan on-window lengths 1..=12 for the
// shortest cyclic pulse that clears senescence and reaches the age-20
// basin while keeping tissue identity inside the safety corridor.
pub fn minimal_window_search() -> (i64, Vec<(i64, bool, Pilot)>) {
    let mut rows = Vec::new();
    let mut best = 0i64;
    let mut found = false;
    let mut w = 1i64;
    while w <= 12 {
        let sched = Schedule {
            period: 16,
            on_start: 0,
            on_len: w,
        };
        let mut x = pilot_initial();
        let mut t = 0;
        while t < 48 {
            let rep = if sched.pulse_at(t) == 1 { 5 } else { 0 };
            let seno = seno_at(t).min(5);
            let meta = if meta_at(t) > 0 { 7 } else { 0 };
            let pl = if plasma_at(t) > 0 { 5 } else { 0 };
            x = pilot_step(x, rep, seno, meta, pl);
            t += 1;
        }
        let ok = pilot_target_met(&x);
        rows.push((w, ok, x));
        if ok && !found {
            best = w;
            found = true;
        }
        w += 1;
    }
    (if found { best } else { -1 }, rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_vectors_are_deterministic() {
        let s = Schedule {
            period: 16,
            on_start: 0,
            on_len: 4,
        };
        let v = s.vector(16);
        assert_eq!(v, vec![1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn minimal_window_found_and_deterministic() {
        let (w, rows) = minimal_window_search();
        assert!(w >= 1 && w <= 12);
        assert_eq!(rows.len(), 12);
        let (w2, _) = minimal_window_search();
        assert_eq!(w, w2);
    }
}
