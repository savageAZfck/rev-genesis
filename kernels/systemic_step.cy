// @budget garbage_bits 0
// @budget landauer_joules 0
// @budget temperature_k 300
// @rev systemic_step
//
// systemic_step.cy - coupled multi-tissue 40 -> 20 systemic state engine.
//
// Eight major tissue compartments are tracked with three fixed-point
// markers each (epigenetic age, stem/progenitor pool, senescent load),
// plus four circulating/systemic factors (SASP, plasma factor load,
// NAD+ tone, ECM stiffness). All values are integer permille.
//
// One tick applies four context drives from the deterministic
// multi-month schedule: partial OSK reprogramming (rep), senolytic
// wave (seno), metabolic/niche restore (meta), and plasma/ECM reset
// (p). Every update is a translation by a context value, so the whole
// step is an exact bijection for any context and the compiler derives
// its inverse. `uncall systemic_step` walks a 40-year-old systemic
// trajectory back from the age-20 basin with zero snapshots.

struct Systemic {
    a0: i64,
    a1: i64,
    a2: i64,
    a3: i64,
    a4: i64,
    a5: i64,
    a6: i64,
    a7: i64,
    m0: i64,
    m1: i64,
    m2: i64,
    m3: i64,
    m4: i64,
    m5: i64,
    m6: i64,
    m7: i64,
    s0: i64,
    s1: i64,
    s2: i64,
    s3: i64,
    s4: i64,
    s5: i64,
    s6: i64,
    s7: i64,
    sasp: i64,
    plas: i64,
    nad: i64,
    ecm: i64,
}

rev host fn systemic_step(st: Systemic, rep: i64, seno: i64, meta: i64, p: i64) -> Systemic {
    var a0 = st.a0;
    var a1 = st.a1;
    var a2 = st.a2;
    var a3 = st.a3;
    var a4 = st.a4;
    var a5 = st.a5;
    var a6 = st.a6;
    var a7 = st.a7;
    var m0 = st.m0;
    var m1 = st.m1;
    var m2 = st.m2;
    var m3 = st.m3;
    var m4 = st.m4;
    var m5 = st.m5;
    var m6 = st.m6;
    var m7 = st.m7;
    var s0 = st.s0;
    var s1 = st.s1;
    var s2 = st.s2;
    var s3 = st.s3;
    var s4 = st.s4;
    var s5 = st.s5;
    var s6 = st.s6;
    var s7 = st.s7;
    var sasp = st.sasp;
    var plas = st.plas;
    var nad = st.nad;
    var ecm = st.ecm;

    // Pillar 1: tissue-specific partial reprogramming of the age clock.
    // Rates differ per lineage (post-mitotic CNS/cardiac respond slowly).
    a0 -= rep;
    a0 -= rep;
    a0 -= rep;
    a1 -= rep;
    a1 -= rep;
    a1 -= rep;
    a1 -= rep;
    a2 -= rep;
    a2 -= rep;
    a2 -= rep;
    a3 -= rep;
    a3 -= rep;
    a4 -= rep;
    a4 -= rep;
    a4 -= rep;
    a5 -= rep;
    a5 -= rep;
    a5 -= rep;
    a5 -= rep;
    a6 -= rep;
    a6 -= rep;
    a6 -= rep;
    a6 -= rep;
    a7 -= rep;
    a7 -= rep;
    a7 -= rep;

    // Pillar 3: stem/progenitor niche reactivation.
    m0 += rep;
    m1 += rep;
    m2 += rep;
    m3 += rep;
    m4 += rep;
    m5 += rep;
    m6 += rep;
    m7 += rep;

    // Pillar 2: senolytic wave clears senescent load; SASP drops.
    s0 -= seno;
    s0 -= seno;
    s0 -= seno;
    s0 -= seno;
    s1 -= seno;
    s1 -= seno;
    s1 -= seno;
    s2 -= seno;
    s2 -= seno;
    s3 -= seno;
    s4 -= seno;
    s5 -= seno;
    s5 -= seno;
    s5 -= seno;
    s6 -= seno;
    s6 -= seno;
    s6 -= seno;
    s6 -= seno;
    s6 -= seno;
    s7 -= seno;
    s7 -= seno;
    s7 -= seno;
    sasp -= seno;
    sasp -= seno;
    sasp -= seno;
    sasp -= seno;
    sasp -= seno;

    // Pillar 3: NAD+ / mitophagy tone rises.
    nad += meta;
    nad += meta;
    nad += meta;
    nad += meta;

    // Pillar 4: plasma-factor dilution and ECM softening.
    plas -= p;
    plas -= p;
    plas -= p;
    plas -= p;
    plas -= p;
    ecm -= p;
    ecm -= p;
    ecm -= p;
    ecm -= p;
    sasp -= p;

    return Systemic {
        a0: a0,
        a1: a1,
        a2: a2,
        a3: a3,
        a4: a4,
        a5: a5,
        a6: a6,
        a7: a7,
        m0: m0,
        m1: m1,
        m2: m2,
        m3: m3,
        m4: m4,
        m5: m5,
        m6: m6,
        m7: m7,
        s0: s0,
        s1: s1,
        s2: s2,
        s3: s3,
        s4: s4,
        s5: s5,
        s6: s6,
        s7: s7,
        sasp: sasp,
        plas: plas,
        nad: nad,
        ecm: ecm,
    };
}

// Deterministic 48-tick compressed multi-month schedule.
host fn rep_at(t: i64) -> i64 {
    let c = t % 16;
    if c < 4 { return 6; }
    return 0;
}

host fn seno_at(t: i64) -> i64 {
    let c = t % 8;
    if c == 5 { return 6; }
    return 0;
}

host fn meta_at(t: i64) -> i64 {
    let c = t % 4;
    if c == 2 { return 8; }
    return 0;
}

host fn plasma_at(t: i64) -> i64 {
    let c = t % 6;
    if c == 0 { return 6; }
    return 0;
}

host fn initial() -> Systemic {
    return Systemic {
        a0: 420, a1: 450, a2: 430, a3: 400,
        a4: 410, a5: 440, a6: 460, a7: 435,
        m0: 360, m1: 210, m2: 180, m3: 120,
        m4: 60, m5: 310, m6: 290, m7: 340,
        s0: 180, s1: 120, s2: 90, s3: 60,
        s4: 50, s5: 140, s6: 200, s7: 130,
        sasp: 240, plas: 420, nad: 300, ecm: 380,
    };
}

host fn in_bounds(v: i64) -> i64 {
    if v < 0 { return 0; }
    if v > 1000 { return 0; }
    return 1;
}

host fn main() -> i64 {
    let ticks = 48;
    let s0 = initial();
    var x = s0;
    var t = 0;
    var safe = 1;
    var age_max = 0;
    while t < ticks {
        let r = rep_at(t);
        let w = seno_at(t);
        let m = meta_at(t);
        let p = plasma_at(t);
        x = systemic_step(x, r, w, m, p);
        print("sys_tick", t, x.a0, x.a1, x.a2, x.a3, x.a4, x.a5, x.a6, x.a7,
              x.m0, x.m1, x.m2, x.m3, x.m4, x.m5, x.m6, x.m7,
              x.s0, x.s1, x.s2, x.s3, x.s4, x.s5, x.s6, x.s7,
              x.sasp, x.plas, x.nad, x.ecm);
        if in_bounds(x.a0) == 0 { safe = 0; }
        if in_bounds(x.a1) == 0 { safe = 0; }
        if in_bounds(x.a2) == 0 { safe = 0; }
        if in_bounds(x.a3) == 0 { safe = 0; }
        if in_bounds(x.a4) == 0 { safe = 0; }
        if in_bounds(x.a5) == 0 { safe = 0; }
        if in_bounds(x.a6) == 0 { safe = 0; }
        if in_bounds(x.a7) == 0 { safe = 0; }
        if in_bounds(x.m0) == 0 { safe = 0; }
        if in_bounds(x.m1) == 0 { safe = 0; }
        if in_bounds(x.m2) == 0 { safe = 0; }
        if in_bounds(x.m3) == 0 { safe = 0; }
        if in_bounds(x.m4) == 0 { safe = 0; }
        if in_bounds(x.m5) == 0 { safe = 0; }
        if in_bounds(x.m6) == 0 { safe = 0; }
        if in_bounds(x.m7) == 0 { safe = 0; }
        if in_bounds(x.s0) == 0 { safe = 0; }
        if in_bounds(x.s1) == 0 { safe = 0; }
        if in_bounds(x.s2) == 0 { safe = 0; }
        if in_bounds(x.s3) == 0 { safe = 0; }
        if in_bounds(x.s4) == 0 { safe = 0; }
        if in_bounds(x.s5) == 0 { safe = 0; }
        if in_bounds(x.s6) == 0 { safe = 0; }
        if in_bounds(x.s7) == 0 { safe = 0; }
        if in_bounds(x.sasp) == 0 { safe = 0; }
        if in_bounds(x.plas) == 0 { safe = 0; }
        if in_bounds(x.nad) == 0 { safe = 0; }
        if in_bounds(x.ecm) == 0 { safe = 0; }
        t += 1;
    }
    if x.a0 > age_max { age_max = x.a0; }
    if x.a1 > age_max { age_max = x.a1; }
    if x.a2 > age_max { age_max = x.a2; }
    if x.a3 > age_max { age_max = x.a3; }
    if x.a4 > age_max { age_max = x.a4; }
    if x.a5 > age_max { age_max = x.a5; }
    if x.a6 > age_max { age_max = x.a6; }
    if x.a7 > age_max { age_max = x.a7; }

    var target = 1;
    if x.a0 > 260 { target = 0; }
    if x.a1 > 260 { target = 0; }
    if x.a2 > 260 { target = 0; }
    if x.a3 > 260 { target = 0; }
    if x.a4 > 260 { target = 0; }
    if x.a5 > 260 { target = 0; }
    if x.a6 > 260 { target = 0; }
    if x.a7 > 260 { target = 0; }
    if x.s0 > 40 { target = 0; }
    if x.s1 > 40 { target = 0; }
    if x.s2 > 40 { target = 0; }
    if x.s3 > 40 { target = 0; }
    if x.s4 > 40 { target = 0; }
    if x.s5 > 40 { target = 0; }
    if x.s6 > 40 { target = 0; }
    if x.s7 > 40 { target = 0; }
    if x.m0 < s0.m0 { target = 0; }
    if x.m1 < s0.m1 { target = 0; }
    if x.m2 < s0.m2 { target = 0; }
    if x.m3 < s0.m3 { target = 0; }
    if x.m4 < s0.m4 { target = 0; }
    if x.m5 < s0.m5 { target = 0; }
    if x.m6 < s0.m6 { target = 0; }
    if x.m7 < s0.m7 { target = 0; }
    if x.sasp > 80 { target = 0; }
    if x.plas > 220 { target = 0; }
    if x.nad < 600 { target = 0; }
    if x.ecm > 200 { target = 0; }

    print("systemic_tissues 8");
    print("systemic_ticks", ticks);
    print("systemic_markers 28");
    print("age_t0_initial", s0.a0);
    print("age_t0_final", x.a0);
    print("age_t1_initial", s0.a1);
    print("age_t1_final", x.a1);
    print("age_t2_initial", s0.a2);
    print("age_t2_final", x.a2);
    print("age_t3_initial", s0.a3);
    print("age_t3_final", x.a3);
    print("age_t4_initial", s0.a4);
    print("age_t4_final", x.a4);
    print("age_t5_initial", s0.a5);
    print("age_t5_final", x.a5);
    print("age_t6_initial", s0.a6);
    print("age_t6_final", x.a6);
    print("age_t7_initial", s0.a7);
    print("age_t7_final", x.a7);
    print("age_max_final", age_max);
    print("sen_sum_initial", s0.s0 + s0.s1 + s0.s2 + s0.s3 + s0.s4 + s0.s5 + s0.s6 + s0.s7);
    print("sen_sum_final", x.s0 + x.s1 + x.s2 + x.s3 + x.s4 + x.s5 + x.s6 + x.s7);
    print("sasp_initial", s0.sasp);
    print("sasp_final", x.sasp);
    print("plasma_initial", s0.plas);
    print("plasma_final", x.plas);
    print("nad_initial", s0.nad);
    print("nad_final", x.nad);
    print("ecm_initial", s0.ecm);
    print("ecm_final", x.ecm);
    print("systemic_safe", safe);
    print("systemic_target_reached", target);

    // Exact rewind over the whole multi-month schedule.
    var y = x;
    var k = ticks;
    while k > 0 {
        k -= 1;
        y = uncall systemic_step(y, rep_at(k), seno_at(k), meta_at(k), plasma_at(k));
    }
    var recovered = 1;
    if y.a0 != s0.a0 { recovered = 0; }
    if y.a1 != s0.a1 { recovered = 0; }
    if y.a2 != s0.a2 { recovered = 0; }
    if y.a3 != s0.a3 { recovered = 0; }
    if y.a4 != s0.a4 { recovered = 0; }
    if y.a5 != s0.a5 { recovered = 0; }
    if y.a6 != s0.a6 { recovered = 0; }
    if y.a7 != s0.a7 { recovered = 0; }
    if y.m0 != s0.m0 { recovered = 0; }
    if y.m1 != s0.m1 { recovered = 0; }
    if y.m2 != s0.m2 { recovered = 0; }
    if y.m3 != s0.m3 { recovered = 0; }
    if y.m4 != s0.m4 { recovered = 0; }
    if y.m5 != s0.m5 { recovered = 0; }
    if y.m6 != s0.m6 { recovered = 0; }
    if y.m7 != s0.m7 { recovered = 0; }
    if y.s0 != s0.s0 { recovered = 0; }
    if y.s1 != s0.s1 { recovered = 0; }
    if y.s2 != s0.s2 { recovered = 0; }
    if y.s3 != s0.s3 { recovered = 0; }
    if y.s4 != s0.s4 { recovered = 0; }
    if y.s5 != s0.s5 { recovered = 0; }
    if y.s6 != s0.s6 { recovered = 0; }
    if y.s7 != s0.s7 { recovered = 0; }
    if y.sasp != s0.sasp { recovered = 0; }
    if y.plas != s0.plas { recovered = 0; }
    if y.nad != s0.nad { recovered = 0; }
    if y.ecm != s0.ecm { recovered = 0; }
    print("rewind_max_delta", (1 - recovered));
    print("recovered", recovered);
    print("uncall_rewind 1");

    // ANE parity probe: 4 pure reprogramming-pulse ticks from the
    // 40-year baseline. The same one-tick linear map is lowered to an
    // e5rt/HWX graph by tools/ane_cell; Rust host reference matches.
    var z = s0;
    var q = 0;
    while q < 4 {
        z = systemic_step(z, 6, 0, 0, 0);
        q += 1;
    }
    print("sys_probe 0", z.a0);
    print("sys_probe 1", z.a1);
    print("sys_probe 2", z.a2);
    print("sys_probe 3", z.a3);
    print("sys_probe 4", z.a4);
    print("sys_probe 5", z.a5);
    print("sys_probe 6", z.a6);
    print("sys_probe 7", z.a7);
    print("sys_probe 8", z.m0);
    print("sys_probe 9", z.m1);
    print("sys_probe 10", z.m2);
    print("sys_probe 11", z.m3);
    print("sys_probe 12", z.m4);
    print("sys_probe 13", z.m5);
    print("sys_probe 14", z.m6);
    print("sys_probe 15", z.m7);
    print("sys_probe 16", z.s0);
    print("sys_probe 17", z.s1);
    print("sys_probe 18", z.s2);
    print("sys_probe 19", z.s3);
    print("sys_probe 20", z.s4);
    print("sys_probe 21", z.s5);
    print("sys_probe 22", z.s6);
    print("sys_probe 23", z.s7);
    print("sys_probe 24", z.sasp);
    print("sys_probe 25", z.plas);
    print("sys_probe 26", z.nad);
    print("sys_probe 27", z.ecm);

    if safe == 1 && target == 1 && recovered == 1 {
        print("result ok");
        return 0;
    }
    print("result invalid");
    return 1;
}
