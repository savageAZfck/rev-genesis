// @budget garbage_bits 0
// @budget landauer_joules 0
// @budget temperature_k 300
// @rev epi_step
//
// epigenome_ane.cy - deterministic fixed-point CpG methylation and
// chromatin state evolution for the rev-genesis cellular reprogramming
// engine.
//
// The state is 16 CpG methylation deviations (permille around the
// somatic baseline, signed). One tick is a fixed sequence of lossless
// pairwise integer shears: a += b; b -= a. Each shear is an exact
// integer bijection, so the whole tick is a bijection whose inverse the
// compiler derives. `uncall epi_step` walks an aged epigenome backward
// with zero snapshots and zero floating-point drift.
//
// Three-plane parity: the same one-tick linear map is lowered to an
// e5rt/HWX graph (tools/ane_cell) and reimplemented as the Rust host
// reference (src/state_encoder.rs). Coyote VM, ANE and Rust host must
// agree bit-for-bit.

struct Epigenome {
    c0: i64,
    c1: i64,
    c2: i64,
    c3: i64,
    c4: i64,
    c5: i64,
    c6: i64,
    c7: i64,
    c8: i64,
    c9: i64,
    c10: i64,
    c11: i64,
    c12: i64,
    c13: i64,
    c14: i64,
    c15: i64,
}

// One remodeling tick: two alternating perfect matchings of CpG domains.
// All operations are add/sub only: exact integers, gate-lowerable, zero
// ancilla garbage.
rev host fn epi_step(st: Epigenome) -> Epigenome {
    var c0 = st.c0;
    var c1 = st.c1;
    var c2 = st.c2;
    var c3 = st.c3;
    var c4 = st.c4;
    var c5 = st.c5;
    var c6 = st.c6;
    var c7 = st.c7;
    var c8 = st.c8;
    var c9 = st.c9;
    var c10 = st.c10;
    var c11 = st.c11;
    var c12 = st.c12;
    var c13 = st.c13;
    var c14 = st.c14;
    var c15 = st.c15;

    // matching A: within-domain methylation coupling
    c0 += c1;
    c1 -= c0;
    c2 += c3;
    c3 -= c2;
    c4 += c5;
    c5 -= c4;
    c6 += c7;
    c7 -= c6;
    c8 += c9;
    c9 -= c8;
    c10 += c11;
    c11 -= c10;
    c12 += c13;
    c13 -= c12;
    c14 += c15;
    c15 -= c14;

    // matching B: cross-boundary chromatin coupling (wraps 15 <-> 0)
    c1 += c2;
    c2 -= c1;
    c3 += c4;
    c4 -= c3;
    c5 += c6;
    c6 -= c5;
    c7 += c8;
    c8 -= c7;
    c9 += c10;
    c10 -= c9;
    c11 += c12;
    c12 -= c11;
    c13 += c14;
    c14 -= c13;
    c15 += c0;
    c0 -= c15;

    return Epigenome {
        c0: c0,
        c1: c1,
        c2: c2,
        c3: c3,
        c4: c4,
        c5: c5,
        c6: c6,
        c7: c7,
        c8: c8,
        c9: c9,
        c10: c10,
        c11: c11,
        c12: c12,
        c13: c13,
        c14: c14,
        c15: c15,
    };
}

host fn iabs(a: i64) -> i64 {
    if a < 0 { return -a; }
    return a;
}

// Epigenetic clock: weighted linear readout of the 16 CpG sites.
// Weights are frozen per-site age loadings in permille.
host fn epi_clock(st: Epigenome) -> i64 {
    var a = 0;
    a += st.c0 * 64;
    a += st.c1 * 34;
    a += st.c2 * 21;
    a += st.c3 * 13;
    a += st.c4 * 8;
    a += st.c5 * 5;
    a += st.c6 * 3;
    a += st.c7 * 2;
    a -= st.c8 * 2;
    a -= st.c9 * 3;
    a -= st.c10 * 5;
    a -= st.c11 * 8;
    a -= st.c12 * 13;
    a -= st.c13 * 21;
    a -= st.c14 * 34;
    a -= st.c15 * 64;
    return a;
}

host fn initial() -> Epigenome {
    return Epigenome {
        c0: 18,
        c1: -14,
        c2: 11,
        c3: -9,
        c4: 7,
        c5: -6,
        c6: 5,
        c7: -4,
        c8: 3,
        c9: -2,
        c10: 2,
        c11: -1,
        c12: 1,
        c13: 0,
        c14: -1,
        c15: 1,
    };
}

host fn epi_max_abs(i0: i64, i1: i64, i2: i64, i3: i64, i4: i64, i5: i64, i6: i64, i7: i64, i8: i64, i9: i64, i10: i64, i11: i64, i12: i64, i13: i64, i14: i64, i15: i64) -> i64 {
    var m = 0;
    if iabs(i0) > m { m = iabs(i0); }
    if iabs(i1) > m { m = iabs(i1); }
    if iabs(i2) > m { m = iabs(i2); }
    if iabs(i3) > m { m = iabs(i3); }
    if iabs(i4) > m { m = iabs(i4); }
    if iabs(i5) > m { m = iabs(i5); }
    if iabs(i6) > m { m = iabs(i6); }
    if iabs(i7) > m { m = iabs(i7); }
    if iabs(i8) > m { m = iabs(i8); }
    if iabs(i9) > m { m = iabs(i9); }
    if iabs(i10) > m { m = iabs(i10); }
    if iabs(i11) > m { m = iabs(i11); }
    if iabs(i12) > m { m = iabs(i12); }
    if iabs(i13) > m { m = iabs(i13); }
    if iabs(i14) > m { m = iabs(i14); }
    if iabs(i15) > m { m = iabs(i15); }
    return m;
}

host fn main() -> i64 {
    let ticks = 32;
    let s0 = initial();
    var x = s0;
    var t = 0;
    while t < ticks {
        x = epi_step(x);
        t += 1;
    }
    print("epigenome_cpg_sites 16");
    print("epigenome_ticks", ticks);
    print("epigenome_model lossless_cpg_shear");
    print("epi_clock_initial", epi_clock(s0));
    print("epi_clock_final", epi_clock(x));
    print("cpg_initial 0", s0.c0);
    print("cpg_initial 1", s0.c1);
    print("cpg_initial 2", s0.c2);
    print("cpg_initial 3", s0.c3);
    print("cpg_initial 4", s0.c4);
    print("cpg_initial 5", s0.c5);
    print("cpg_initial 6", s0.c6);
    print("cpg_initial 7", s0.c7);
    print("cpg_initial 8", s0.c8);
    print("cpg_initial 9", s0.c9);
    print("cpg_initial 10", s0.c10);
    print("cpg_initial 11", s0.c11);
    print("cpg_initial 12", s0.c12);
    print("cpg_initial 13", s0.c13);
    print("cpg_initial 14", s0.c14);
    print("cpg_initial 15", s0.c15);
    print("cpg_final 0", x.c0);
    print("cpg_final 1", x.c1);
    print("cpg_final 2", x.c2);
    print("cpg_final 3", x.c3);
    print("cpg_final 4", x.c4);
    print("cpg_final 5", x.c5);
    print("cpg_final 6", x.c6);
    print("cpg_final 7", x.c7);
    print("cpg_final 8", x.c8);
    print("cpg_final 9", x.c9);
    print("cpg_final 10", x.c10);
    print("cpg_final 11", x.c11);
    print("cpg_final 12", x.c12);
    print("cpg_final 13", x.c13);
    print("cpg_final 14", x.c14);
    print("cpg_final 15", x.c15);
    print("cpg_max_abs", epi_max_abs(x.c0, x.c1, x.c2, x.c3, x.c4, x.c5, x.c6, x.c7, x.c8, x.c9, x.c10, x.c11, x.c12, x.c13, x.c14, x.c15));

    // Exact inverse sweep: no snapshots, compiler-derived inverse.
    var y = x;
    var k = ticks;
    while k > 0 {
        y = uncall epi_step(y);
        k -= 1;
    }
    var ok = 1;
    if y.c0 != s0.c0 { ok = 0; }
    if y.c1 != s0.c1 { ok = 0; }
    if y.c2 != s0.c2 { ok = 0; }
    if y.c3 != s0.c3 { ok = 0; }
    if y.c4 != s0.c4 { ok = 0; }
    if y.c5 != s0.c5 { ok = 0; }
    if y.c6 != s0.c6 { ok = 0; }
    if y.c7 != s0.c7 { ok = 0; }
    if y.c8 != s0.c8 { ok = 0; }
    if y.c9 != s0.c9 { ok = 0; }
    if y.c10 != s0.c10 { ok = 0; }
    if y.c11 != s0.c11 { ok = 0; }
    if y.c12 != s0.c12 { ok = 0; }
    if y.c13 != s0.c13 { ok = 0; }
    if y.c14 != s0.c14 { ok = 0; }
    if y.c15 != s0.c15 { ok = 0; }
    print("rewind_max_delta", (1 - ok));
    print("recovered", ok);
    print("uncall_rewind 1");
    if ok == 1 {
        print("result ok");
        return 0;
    }
    print("result invalid");
    return 1;
}
