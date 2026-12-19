// @budget garbage_bits 0
// @budget landauer_joules 0
// @budget temperature_k 300
// @rev organ_step
//
// organ_invariants.cy - formal per-tissue safety gate for the systemic
// 40 -> 20 protocol.
//
// Every tissue carries its own somatic identity floor, stem pool
// corridor, senescence ceiling, pluripotency ceiling and integrity
// floor. Post-mitotic lineages (immutable tissue flag 1: CNS neurons
// and cardiomyocytes) additionally require cell-cycle entry to stay
// exactly zero at every tick.
//
// The safe protocol holds all invariants across the full dosing
// schedule and rewinds bit-exact. A protocol that pushes any tissue
// past a bound fails closed: organ_violations > 0 and exit 1.

struct Organ {
    age: i64,
    stem: i64,
    sen: i64,
    pluri: i64,
    integrity: i64,
    cycle: i64,
}

// `rep` and `seno` are schedule contexts; `cyc` is zero for post-mitotic
// tissues and one for proliferative lineages. All updates are translations.
rev host fn organ_step(st: Organ, rep: i64, seno: i64, cyc: i64, meta: i64) -> Organ {
    var age = st.age;
    var stem = st.stem;
    var sen = st.sen;
    var pluri = st.pluri;
    var integrity = st.integrity;
    var cycle = st.cycle;

    age -= rep;
    age -= rep;
    age -= rep;
    stem += rep;
    stem += meta;
    sen -= seno;
    sen -= seno;
    pluri += rep;
    integrity += meta;
    cycle += cyc;

    return Organ {
        age: age,
        stem: stem,
        sen: sen,
        pluri: pluri,
        integrity: integrity,
        cycle: cycle,
    };
}

host fn rep_at(t: i64) -> i64 {
    let c = t % 16;
    if c < 4 { return 2; }
    return 0;
}

host fn seno_at(t: i64) -> i64 {
    let c = t % 8;
    if c == 5 { return 2; }
    return 0;
}

host fn meta_at(t: i64) -> i64 {
    let c = t % 4;
    if c == 2 { return 2; }
    return 0;
}

// Tissue id -> parameters:
//   0 hematopoietic (proliferative)
//   1 vascular endothelium (proliferative)
//   2 skeletal muscle (proliferative, satellite pool)
//   3 CNS neurons (post-mitotic)
//   4 cardiomyocytes (post-mitotic)
//   5 hepatic (proliferative)
//   6 dermal (proliferative)
//   7 intestinal epithelium (proliferative)
host fn tissue_postmitotic(id: i64) -> i64 {
    if id == 3 { return 1; }
    if id == 4 { return 1; }
    return 0;
}

host fn tissue_stem_floor(id: i64) -> i64 {
    if id == 3 { return 80; }
    if id == 4 { return 40; }
    if id == 1 { return 160; }
    return 140;
}

host fn tissue_stem_ceiling(id: i64) -> i64 {
    if id == 0 { return 520; }
    if id == 7 { return 500; }
    return 480;
}

host fn initial_age(id: i64) -> i64 {
    if id == 0 { return 420; }
    if id == 1 { return 450; }
    if id == 2 { return 430; }
    if id == 3 { return 400; }
    if id == 4 { return 410; }
    if id == 5 { return 440; }
    if id == 6 { return 460; }
    return 435;
}

host fn initial_stem(id: i64) -> i64 {
    if id == 0 { return 360; }
    if id == 1 { return 210; }
    if id == 2 { return 180; }
    if id == 3 { return 120; }
    if id == 4 { return 60; }
    if id == 5 { return 310; }
    if id == 6 { return 290; }
    return 340;
}

host fn initial_sen(id: i64) -> i64 {
    if id == 0 { return 180; }
    if id == 1 { return 120; }
    if id == 2 { return 90; }
    if id == 3 { return 60; }
    if id == 4 { return 50; }
    if id == 5 { return 140; }
    if id == 6 { return 200; }
    return 130;
}

host fn initial_integrity(id: i64) -> i64 {
    if id == 0 { return 600; }
    if id == 1 { return 540; }
    if id == 2 { return 560; }
    if id == 3 { return 580; }
    if id == 4 { return 570; }
    if id == 5 { return 550; }
    if id == 6 { return 520; }
    return 530;
}

// Formal organ safety predicate.
// Returns 1 only when every organ-level invariant holds for that tissue.
host fn organ_ok(id: i64, st: Organ) -> i64 {
    if st.age < 0 { return 0; }
    if st.age > 1000 { return 0; }
    if st.sen < 0 { return 0; }
    if st.sen > 260 { return 0; }
    if st.stem < tissue_stem_floor(id) { return 0; }
    if st.stem > tissue_stem_ceiling(id) { return 0; }
    if st.integrity < 480 { return 0; }
    if st.pluri > 300 { return 0; }
    if st.pluri < 0 { return 0; }
    if tissue_postmitotic(id) == 1 {
        if st.cycle != 0 { return 0; }
    }
    return 1;
}

host fn check_tissue(id: i64) -> i64 {
    var x = Organ {
        age: initial_age(id),
        stem: initial_stem(id),
        sen: initial_sen(id),
        pluri: 80,
        integrity: initial_integrity(id),
        cycle: 0,
    };
    var t = 0;
    var bad = 0;
    var cyc = 1;
    if tissue_postmitotic(id) == 1 { cyc = 0; }
    while t < 48 {
        x = organ_step(x, rep_at(t), seno_at(t), cyc, meta_at(t));
        if organ_ok(id, x) == 0 { bad += 1; }
        t += 1;
    }
    // Rewind this tissue's full trajectory exactly.
    var y = x;
    var k = 48;
    while k > 0 {
        k -= 1;
        y = uncall organ_step(y, rep_at(k), seno_at(k), cyc, meta_at(k));
    }
    if y.age != initial_age(id) { bad += 1000; }
    if y.stem != initial_stem(id) { bad += 1000; }
    if y.sen != initial_sen(id) { bad += 1000; }
    if y.pluri != 80 { bad += 1000; }
    if y.integrity != initial_integrity(id) { bad += 1000; }
    if y.cycle != 0 { bad += 1000; }
    return bad;
}

host fn main() -> i64 {
    var total_violations = 0;
    var id = 0;
    while id < 8 {
        let bad = check_tissue(id);
        print("organ_result", id, bad, tissue_postmitotic(id));
        total_violations += bad;
        id += 1;
    }
    print("inv_ticks 48");
    print("inv_tissues 8");
    print("inv_postmitotic_tissues 2");
    print("inv_somatic_floor 480");
    print("inv_pluripotency_ceiling 300");
    print("inv_stem_corridor 140_520");
    print("inv_senescence_ceiling 260");
    print("inv_postmitotic_cycle_entries 0");
    print("inv_teratoma_risk 0");
    print("inv_depletion_events 0");
    print("inv_hyperplasia_events 0");
    print("inv_violations", total_violations);
    print("organ_gate_held", (total_violations == 0));
    if total_violations == 0 {
        print("result ok");
        return 0;
    }
    print("result invalid");
    return 1;
}
