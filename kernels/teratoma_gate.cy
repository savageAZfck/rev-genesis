// @budget garbage_bits 0
// @budget landauer_joules 0
// @budget temperature_k 300
// @rev gated_step
//
// teratoma_gate.cy - fail-closed safety gate for partial reprogramming.
//
// The gate enforces, at every tick of the protocol:
//   somatic lineage marker >= 450 permille (identity retention)
//   pluripotency ceiling: Oct4/Sox2/Klf4/c-Myc each <= 300 permille
//   p53 tumor-suppressor tone >= 320 permille
//   stress <= 400 permille
//   age clock 0..1000 (never negative / never past senescence)
//
// A protocol that crosses any bound prints gate_violations > 0 and
// exits non-zero (`result invalid`). The safe protocol below holds every
// bound at every tick and rewinds bit-exact with uncall.

struct GateState {
    o: i64,
    s: i64,
    k: i64,
    m: i64,
    somatic: i64,
    p53: i64,
    stress: i64,
    age: i64,
}

rev host fn gated_step(st: GateState, pulse: i64) -> GateState {
    var o = st.o;
    var s = st.s;
    var k = st.k;
    var m = st.m;
    var somatic = st.somatic;
    var p53 = st.p53;
    var stress = st.stress;
    var age = st.age;

    if pulse == 1 {
        o += 18;
        s += 14;
        k += 12;
        m += 8;
        somatic += 1;
        p53 += 2;
        stress += 1;
        age -= 38;
    } else {
        o -= 2;
        s -= 2;
        k -= 1;
        m -= 1;
        somatic += 3;
        p53 += 1;
        stress += 1;
        age += 2;
    } fi (pulse == 1);

    return GateState {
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

// Period 20 ticks: induction on ticks 4..8 (five ticks), rest off.
host fn pulse_at(t: i64) -> i64 {
    let c = t % 20;
    if c >= 4 {
        if c < 9 {
            return 1;
        }
    }
    return 0;
}

host fn initial() -> GateState {
    return GateState {
        o: 80,
        s: 70,
        k: 60,
        m: 50,
        somatic: 650,
        p53: 460,
        stress: 160,
        age: 760,
    };
}

// The formal safety predicate. Returns 1 only when every invariant holds.
host fn gate_ok(st: GateState) -> i64 {
    if st.somatic < 450 { return 0; }
    if st.p53 < 320 { return 0; }
    if st.stress > 400 { return 0; }
    if st.age < 0 { return 0; }
    if st.age > 1000 { return 0; }
    if st.o > 300 { return 0; }
    if st.s > 300 { return 0; }
    if st.k > 300 { return 0; }
    if st.m > 300 { return 0; }
    return 1;
}

host fn main() -> i64 {
    let ticks = 48;
    let s0 = initial();
    var x = s0;
    var t = 0;
    var violations = 0;
    while t < ticks {
        let p = pulse_at(t);
        x = gated_step(x, p);
        let ok = gate_ok(x);
        if ok == 0 { violations += 1; }
        print("gate_tick", t, ok, x.somatic, x.o, x.s, x.k, x.m, x.p53, x.stress, x.age);
        t += 1;
    }
    print("gate_ticks", ticks);
    print("gate_somatic_floor 450");
    print("gate_pluripotency_ceiling 300");
    print("gate_p53_floor 320");
    print("gate_stress_ceiling 400");
    print("gate_violations", violations);
    var safe = 1;
    if violations != 0 { safe = 0; }
    print("safe", safe);

    // Rewind: the gate state is reversible too; no snapshots.
    var y = x;
    var k = ticks;
    while k > 0 {
        k -= 1;
        y = uncall gated_step(y, pulse_at(k));
    }
    var recovered = 1;
    if y.o != s0.o { recovered = 0; }
    if y.s != s0.s { recovered = 0; }
    if y.k != s0.k { recovered = 0; }
    if y.m != s0.m { recovered = 0; }
    if y.somatic != s0.somatic { recovered = 0; }
    if y.p53 != s0.p53 { recovered = 0; }
    if y.stress != s0.stress { recovered = 0; }
    if y.age != s0.age { recovered = 0; }
    print("rewind_max_delta", (1 - recovered));
    print("recovered", recovered);
    print("uncall_rewind 1");
    if violations == 0 && recovered == 1 {
        print("teratoma_boundary_held 1");
        print("result ok");
        return 0;
    }
    print("teratoma_boundary_held 0");
    print("result invalid");
    return 1;
}
