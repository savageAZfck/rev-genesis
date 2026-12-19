// @budget garbage_bits 0
// @budget landauer_joules 0
// @budget temperature_k 300
// @dp budget epsilon=2.0 delta=1e-9
// @dp release rr mechanism=randomized_response epsilon=0.5 sensitivity=1 flip=0.3775406687981454
// @dp schedule rr=3
// @serve serve
// @rev dose_step
//
// ligand_screen.cy - deterministic in-silico senolytic and small-molecule
// cocktail screening coupled to the reversible GRN state.
//
// Candidate compounds are scored in fixed-point integer arithmetic for
// senolytic efficacy against a toxicity / dedifferentiation penalty.
// The best candidate is reported with its minimal dose and pulse window.
//
// Privacy: the serving boundary answers one sensitive query with
// randomized response (epsilon = 0.5 per release, three releases,
// composed 1.5 <= 2.0 budget). The release is checked by `coyote-apple
// dp` against the declared budget.
//
// Reversibility: `dose_step` is a lossless shear/counter bijection over
// the dose state so the host can rewind a perturbation trajectory.

struct DoseState {
    dose: i64,
    exposure: i64,
}

rev host fn dose_step(st: DoseState, unit: i64) -> DoseState {
    var dose = st.dose;
    var exposure = st.exposure;
    dose += exposure;
    exposure -= dose;
    dose += unit;
    exposure ^= unit;
    return DoseState {
        dose: dose,
        exposure: exposure,
    };
}

// Randomized response on one bit. Deterministic PRNG; flip probability
// is exactly 1 / (e^0.5 + 1).
host fn rr(q: i64) -> i64 {
    let u = rand();
    if u < 0.3775406687981454 {
        if q == 1 {
            return 0;
        }
        return 1;
    }
    return q;
}

// Score one candidate: efficacy (senolytic strength + pulse coverage)
// minus toxicity (dose x off-target weight). Higher is better.
host fn score_candidate(senolytic: i64, dose: i64, pulse_on: i64, selectivity: i64) -> i64 {
    var efficacy = 0;
    efficacy += senolytic * 40;
    efficacy += dose * 3;
    efficacy += pulse_on * 8;
    efficacy += selectivity * 5;
    var toxicity = 0;
    toxicity += dose * dose / 6;
    toxicity += (100 - selectivity) * 4;
    if dose > 60 { toxicity += (dose - 60) * 8; }
    if pulse_on > 12 { toxicity += (pulse_on - 12) * 6; }
    return efficacy - toxicity;
}

// Screen six candidate cocktails. Returns the index of the best one.
host fn screen() -> i64 {
    var best_i = 0;
    var best_s = -1000000;
    var i = 0;
    while i < 6 {
        var sen = 0;
        var dose = 0;
        var on = 0;
        var sel = 0;
        if i == 0 { sen = 1; dose = 20; on = 6; sel = 70; }
        if i == 1 { sen = 1; dose = 35; on = 8; sel = 65; }
        if i == 2 { sen = 0; dose = 25; on = 6; sel = 80; }
        if i == 3 { sen = 1; dose = 55; on = 10; sel = 60; }
        if i == 4 { sen = 1; dose = 80; on = 14; sel = 55; }
        if i == 5 { sen = 0; dose = 10; on = 4; sel = 90; }
        let sc = score_candidate(sen, dose, on, sel);
        print("candidate", i, sc);
        if sc > best_s {
            best_s = sc;
            best_i = i;
        }
        i += 1;
    }
    print("screen_best_index", best_i);
    print("screen_best_score", best_s);
    return best_i;
}

// Private release: one bit (is the best candidate senolytic?) answered
// three times through randomized response.
host fn serve() -> i64 {
    let best = screen();
    var q = 1;
    if best == 2 { q = 0; }
    if best == 5 { q = 0; }
    let a = rr(q);
    let b = rr(q);
    let c = rr(q);
    return a + b + c;
}

host fn main() -> i64 {
    let best = screen();
    var dose = 0;
    var on = 0;
    var sel = 0;
    if best == 0 { dose = 20; on = 6; sel = 70; }
    if best == 1 { dose = 35; on = 8; sel = 65; }
    if best == 2 { dose = 25; on = 6; sel = 80; }
    if best == 3 { dose = 55; on = 10; sel = 60; }
    if best == 4 { dose = 80; on = 14; sel = 55; }
    if best == 5 { dose = 10; on = 4; sel = 90; }
    print("screen_candidates 6");
    print("screen_best_index", best);
    print("screen_minimal_dose", dose);
    print("screen_pulse_on", on);
    print("screen_selectivity", sel);

    // Reversible dose trajectory: 16 steps with fixed unit context,
    // then the compiler-derived inverse replays them backward.
    let s0 = DoseState { dose: dose, exposure: 5 };
    var x = s0;
    var t = 0;
    while t < 16 {
        x = dose_step(x, 3);
        t += 1;
    }
    print("dose_final", x.dose);
    print("exposure_final", x.exposure);
    var c = x;
    var n = 16;
    while n > 0 {
        c = uncall dose_step(c, 3);
        n -= 1;
    }
    var roundtrip = 1;
    if c.dose != s0.dose { roundtrip = 0; }
    if c.exposure != s0.exposure { roundtrip = 0; }
    print("dose_roundtrip", roundtrip);
    print("dose_rewind_max_delta", (1 - roundtrip));
    print("uncall_rewind 1");

    let release = serve();
    print("private_release", release);
    if roundtrip == 1 {
        print("result ok");
        return 0;
    }
    print("result invalid");
    return 1;
}
