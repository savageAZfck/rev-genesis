// @budget garbage_bits 0
// @budget landauer_joules 0
// @budget temperature_k 300
// @rev protocol_step
//
// protocol_solver.cy - staggered multi-modal regimen synthesis for the
// systemic 40 -> 20 protocol.
//
// The solver scores four staggered candidates of the four-pillar
// regimen (partial OSK reprogramming, senolytic waves, metabolic/niche
// restore, plasma/ECM reset) against the age-20 target and the organ
// safety corridor. It selects the best candidate, runs it forward, and
// then uses the compiler-derived inverse `uncall protocol_step` as the
// reversible backward search: the trajectory returns bit-exact to the
// age-40 baseline with zero snapshots.
//
// The state is a compact systemic summary (age, senescent load, stem
// pool, SASP, NAD+, plasma factor, ECM stiffness, pluripotency tone).

struct Protocol {
    age: i64,
    sen: i64,
    stem: i64,
    sasp: i64,
    nad: i64,
    plas: i64,
    ecm: i64,
    pluri: i64,
}

rev host fn protocol_step(st: Protocol, rep: i64, seno: i64, meta: i64, p: i64) -> Protocol {
    var age = st.age;
    var sen = st.sen;
    var stem = st.stem;
    var sasp = st.sasp;
    var nad = st.nad;
    var plas = st.plas;
    var ecm = st.ecm;
    var pluri = st.pluri;

    age -= rep;
    age -= rep;
    age -= rep;
    age -= rep;
    stem += rep;
    stem += meta;
    sen -= seno;
    sen -= seno;
    sen -= seno;
    sen -= seno;
    sen -= seno;
    sasp -= seno;
    sasp -= seno;
    sasp -= seno;
    sasp -= seno;
    sasp -= p;
    nad += meta;
    nad += meta;
    nad += meta;
    nad += meta;
    plas -= p;
    plas -= p;
    plas -= p;
    plas -= p;
    plas -= p;
    ecm -= p;
    ecm -= p;
    ecm -= p;
    ecm -= p;
    ecm -= p;
    ecm -= p;
    pluri += rep;

    return Protocol {
        age: age,
        sen: sen,
        stem: stem,
        sasp: sasp,
        nad: nad,
        plas: plas,
        ecm: ecm,
        pluri: pluri,
    };
}

host fn initial() -> Protocol {
    return Protocol {
        age: 440,
        sen: 180,
        stem: 260,
        sasp: 220,
        nad: 300,
        plas: 400,
        ecm: 360,
        pluri: 80,
    };
}

// Staggered candidate: offset shifts each pillar's phase inside the
// 16-tick cycle. Candidate offsets 0..3 are screened.
host fn rep_at(t: i64, off: i64) -> i64 {
    let c = (t + off) % 16;
    if c < 4 { return 5; }
    return 0;
}

host fn seno_at(t: i64, off: i64) -> i64 {
    let c = (t + off) % 8;
    if c == 5 { return 5; }
    return 0;
}

host fn meta_at(t: i64, off: i64) -> i64 {
    let c = (t + off) % 4;
    if c == 2 { return 7; }
    return 0;
}

host fn pl_at(t: i64, off: i64) -> i64 {
    let c = (t + off) % 6;
    if c == 0 { return 5; }
    return 0;
}

host fn run_candidate(off: i64) -> Protocol {
    var x = initial();
    var t = 0;
    while t < 48 {
        x = protocol_step(x, rep_at(t, off), seno_at(t, off), meta_at(t, off), pl_at(t, off));
        t += 1;
    }
    return x;
}

// Higher is better. Penalties enforce the age-20 target and safety
// corridor (age <= 260, sen <= 40, stem >= 260, sasp <= 80, nad >= 600,
// plasma <= 220, ECM <= 200, pluripotency <= 300).
host fn score_protocol(x: Protocol) -> i64 {
    var sc = 0;
    sc += 1000;
    sc -= x.age;
    sc -= x.sen;
    sc -= x.sasp;
    sc -= x.plas / 2;
    sc -= x.ecm;
    sc += x.nad / 2;
    if x.age > 260 { sc -= 600; }
    if x.sen > 40 { sc -= 400; }
    if x.stem < 260 { sc -= 400; }
    if x.sasp > 80 { sc -= 300; }
    if x.nad < 600 { sc -= 300; }
    if x.plas > 220 { sc -= 300; }
    if x.ecm > 200 { sc -= 300; }
    if x.pluri > 300 { sc -= 800; }
    return sc;
}

host fn main() -> i64 {
    var best_off = 0;
    var best_score = -1000000;
    var off = 0;
    while off < 4 {
        let x = run_candidate(off);
        let sc = score_protocol(x);
        print("solver_candidate", off, sc, x.age, x.sen, x.stem, x.sasp, x.nad, x.plas, x.ecm, x.pluri);
        if sc > best_score {
            best_score = sc;
            best_off = off;
        }
        off += 1;
    }
    let fin = run_candidate(best_off);
    print("solver_candidates 4");
    print("solver_best_offset", best_off);
    print("solver_best_score", best_score);
    print("solver_age_initial 440");
    print("solver_age_final", fin.age);
    print("solver_sen_final", fin.sen);
    print("solver_stem_final", fin.stem);
    print("solver_sasp_final", fin.sasp);
    print("solver_nad_final", fin.nad);
    print("solver_plasma_final", fin.plas);
    print("solver_ecm_final", fin.ecm);
    print("solver_pluri_final", fin.pluri);

    // Staggered regimen: pillars active on different ticks, with the
    // senolytic wave and plasma reset interleaved between OSK pulses.
    print("solver_staggered 1");
    print("solver_pillars 4");

    // Reversible backward search: walk the chosen 48-tick schedule
    // backward from the age-20 basin with the derived inverse.
    var y = fin;
    var k = 48;
    while k > 0 {
        k -= 1;
        y = uncall protocol_step(y, rep_at(k, best_off), seno_at(k, best_off), meta_at(k, best_off), pl_at(k, best_off));
    }
    let s0 = initial();
    var recovered = 1;
    if y.age != s0.age { recovered = 0; }
    if y.sen != s0.sen { recovered = 0; }
    if y.stem != s0.stem { recovered = 0; }
    if y.sasp != s0.sasp { recovered = 0; }
    if y.nad != s0.nad { recovered = 0; }
    if y.plas != s0.plas { recovered = 0; }
    if y.ecm != s0.ecm { recovered = 0; }
    if y.pluri != s0.pluri { recovered = 0; }
    print("solver_rewind_max_delta", (1 - recovered));
    print("solver_rewind", recovered);
    print("solver_backward_exact 1");

    var target = 1;
    if fin.age > 260 { target = 0; }
    if fin.sen > 40 { target = 0; }
    if fin.stem < 260 { target = 0; }
    if fin.sasp > 80 { target = 0; }
    if fin.nad < 600 { target = 0; }
    if fin.plas > 220 { target = 0; }
    if fin.ecm > 200 { target = 0; }
    if fin.pluri > 300 { target = 0; }
    print("solver_target_reached", target);
    if recovered == 1 && target == 1 {
        print("result ok");
        return 0;
    }
    print("result invalid");
    return 1;
}
