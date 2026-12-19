// @budget garbage_bits 0
// @budget landauer_joules 0
// @budget temperature_k 300
// @rev grn_step
//
// grn_rewind.cy - reversible gene regulatory network engine for partial
// OSKM (Oct4, Sox2, Klf4, c-Myc) reprogramming pulses.
//
// State is eight fixed-point transcription-factor levels in permille
// (0..1000): OSKM, a somatic lineage marker, p53 tumor-suppressor
// tone, cellular stress, and the epigenetic age clock.
//
// Each tick is a bijection: the pulse branch drives OSKM up and the age
// clock down; the maintenance branch lets OSKM decay and the clock
// drift. The pulse schedule is a deterministic function of tick index,
// so the derived inverse `uncall grn_step` replays the same context
// backward with zero stored snapshots and recovers the aged state
// bit-for-bit.

struct Grn {
    o: i64,
    s: i64,
    k: i64,
    m: i64,
    somatic: i64,
    p53: i64,
    stress: i64,
    age: i64,
}

rev host fn grn_step(st: Grn, pulse: i64) -> Grn {
    var o = st.o;
    var s = st.s;
    var k = st.k;
    var m = st.m;
    var somatic = st.somatic;
    var p53 = st.p53;
    var stress = st.stress;
    var age = st.age;

    if pulse == 1 {
        // OSKM induction pulse: bounded additive drive (each update is
        // a translation, hence a bijection).
        o += 14;
        s += 9;
        k += 7;
        m += 8;
        somatic += 2;
        p53 += 2;
        stress += 3;
        age -= 42;
    } else {
        // Maintenance window: bounded decay, somatic preservation and
        // clock drift.
        o -= 1;
        s -= 1;
        k -= 1;
        m -= 1;
        somatic += 3;
        p53 += 2;
        stress += 1;
        age += 1;
    } fi (pulse == 1);

    return Grn {
        o: o,
        s: s,
        k: k,
        m: m,
        somatic: somatic,
        p53: p53,
        stress: stress,
        age: age,
    };
}

// Cyclic pulse schedule: period 24 ticks, induction on ticks 4..7
// (inclusive), off for the remaining 20 ticks.
host fn pulse_at(t: i64) -> i64 {
    let c = t % 24;
    if c >= 4 {
        if c < 8 {
            return 1;
        }
    }
    return 0;
}

host fn initial() -> Grn {
    return Grn {
        o: 120,
        s: 110,
        k: 100,
        m: 90,
        somatic: 640,
        p53: 480,
        stress: 160,
        age: 780,
    };
}

host fn main() -> i64 {
    let ticks = 72;
    let s0 = initial();
    var x = s0;
    var t = 0;
    var somatic_min = 100000;
    var p53_min = 100000;
    var stress_max = 0;
    var oskm_max = 0;
    var pulse_count = 0;
    while t < ticks {
        let p = pulse_at(t);
        if p == 1 { pulse_count += 1; }
        x = grn_step(x, p);
        print("trace", t, x.o, x.s, x.k, x.m, x.somatic, x.p53, x.stress, x.age);
        if x.somatic < somatic_min { somatic_min = x.somatic; }
        if x.p53 < p53_min { p53_min = x.p53; }
        if x.stress > stress_max { stress_max = x.stress; }
        if x.o > oskm_max { oskm_max = x.o; }
        if x.s > oskm_max { oskm_max = x.s; }
        if x.k > oskm_max { oskm_max = x.k; }
        if x.m > oskm_max { oskm_max = x.m; }
        t += 1;
    }
    print("grn_factors 8");
    print("grn_ticks", ticks);
    print("grn_pulse_ticks", pulse_count);
    print("grn_model cyclic_oskm_reversible");
    print("age_initial", s0.age);
    print("age_final", x.age);
    print("age_delta", s0.age - x.age);
    print("somatic_initial", s0.somatic);
    print("somatic_final", x.somatic);
    print("somatic_min", somatic_min);
    print("p53_min", p53_min);
    print("stress_max", stress_max);
    print("oskm_peak", oskm_max);

    // Partial-reprogramming window: youthful attractor, somatic identity
    // retained, pluripotency/oncogenic markers under ceiling.
    var safe = 1;
    if x.age >= s0.age { safe = 0; }
    if x.age > 400 { safe = 0; }
    if somatic_min < 450 { safe = 0; }
    if p53_min < 320 { safe = 0; }
    if stress_max > 400 { safe = 0; }
    if oskm_max > 350 { safe = 0; }
    print("partial_window_held", safe);

    // Exact rewind: no stored snapshots, same deterministic schedule.
    var y = x;
    var k = ticks;
    while k > 0 {
        k -= 1;
        y = uncall grn_step(y, pulse_at(k));
    }
    var ok = 1;
    if y.o != s0.o { ok = 0; }
    if y.s != s0.s { ok = 0; }
    if y.k != s0.k { ok = 0; }
    if y.m != s0.m { ok = 0; }
    if y.somatic != s0.somatic { ok = 0; }
    if y.p53 != s0.p53 { ok = 0; }
    if y.stress != s0.stress { ok = 0; }
    if y.age != s0.age { ok = 0; }
    print("rewind_max_delta", (1 - ok));
    print("recovered", ok);
    print("uncall_rewind 1");
    if ok == 1 && safe == 1 {
        print("result ok");
        return 0;
    }
    print("result invalid");
    return 1;
}
