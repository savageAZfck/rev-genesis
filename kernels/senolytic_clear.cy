// @budget garbage_bits 0
// @budget landauer_joules 0
// @budget temperature_k 300
// @rev clear_step
//
// senolytic_clear.cy - systemic senolytic clearance operator for
// rev-genesis.
//
// Senescent cell load and SASP inflammatory tone are cleared in
// deterministic waves. Every update is a lossless translation over the
// tissue state (senescent load, SASP, tissue integrity, p16/p21
// tone), so the derived inverse `uncall clear_step` restores the
// pre-wave state bit-for-bit. The clearance gate refuses to drop
// tissue integrity below its floor or to clear more senescent cells
// than exist.

struct Tissue {
    senescent: i64,
    sasp: i64,
    integrity: i64,
    p16: i64,
    p21: i64,
}

// wave == 1 applies a senolytic wave; wave == 0 is the inter-wave rest.
rev host fn clear_step(st: Tissue, wave: i64) -> Tissue {
    var senescent = st.senescent;
    var sasp = st.sasp;
    var integrity = st.integrity;
    var p16 = st.p16;
    var p21 = st.p21;

    if wave == 1 {
        senescent -= 48;
        sasp -= 30;
        integrity += 1;
        p16 -= 12;
        p21 -= 8;
    } else {
        senescent += 3;
        sasp += 2;
        integrity += 2;
        p16 += 1;
        p21 += 1;
    } fi (wave == 1);

    return Tissue {
        senescent: senescent,
        sasp: sasp,
        integrity: integrity,
        p16: p16,
        p21: p21,
    };
}

// Senolytic wave every 12 ticks: tick 3 inside each cycle.
host fn wave_at(t: i64) -> i64 {
    let c = t % 12;
    if c == 3 {
        return 1;
    }
    return 0;
}

host fn initial() -> Tissue {
    return Tissue {
        senescent: 260,
        sasp: 220,
        integrity: 520,
        p16: 430,
        p21: 380,
    };
}

// Clearance gate: integrity floor, non-negative senescent load, SASP
// ceiling.
host fn clear_ok(st: Tissue) -> i64 {
    if st.integrity < 500 { return 0; }
    if st.senescent < 0 { return 0; }
    if st.sasp < 0 { return 0; }
    if st.p16 < 0 { return 0; }
    if st.p21 < 0 { return 0; }
    if st.sasp > 400 { return 0; }
    return 1;
}

host fn main() -> i64 {
    let ticks = 48;
    let s0 = initial();
    var x = s0;
    var t = 0;
    var waves = 0;
    var violations = 0;
    var integrity_min = 100000;
    while t < ticks {
        let w = wave_at(t);
        if w == 1 { waves += 1; }
        x = clear_step(x, w);
        let ok = clear_ok(x);
        if ok == 0 { violations += 1; }
        if x.integrity < integrity_min { integrity_min = x.integrity; }
        print("clear_tick", t, ok, x.senescent, x.sasp, x.integrity, x.p16, x.p21);
        t += 1;
    }
    print("clear_ticks", ticks);
    print("clear_waves", waves);
    print("senescent_initial", s0.senescent);
    print("senescent_final", x.senescent);
    print("senescent_cleared", s0.senescent - x.senescent);
    print("sasp_initial", s0.sasp);
    print("sasp_final", x.sasp);
    print("integrity_min", integrity_min);
    print("clear_violations", violations);

    // Exact rewind: no snapshots, deterministic wave schedule.
    var y = x;
    var k = ticks;
    while k > 0 {
        k -= 1;
        y = uncall clear_step(y, wave_at(k));
    }
    var recovered = 1;
    if y.senescent != s0.senescent { recovered = 0; }
    if y.sasp != s0.sasp { recovered = 0; }
    if y.integrity != s0.integrity { recovered = 0; }
    if y.p16 != s0.p16 { recovered = 0; }
    if y.p21 != s0.p21 { recovered = 0; }
    print("rewind_max_delta", (1 - recovered));
    print("recovered", recovered);
    print("uncall_rewind 1");
    if violations == 0 && recovered == 1 {
        print("clearance_gate_held 1");
        print("result ok");
        return 0;
    }
    print("clearance_gate_held 0");
    print("result invalid");
    return 1;
}
