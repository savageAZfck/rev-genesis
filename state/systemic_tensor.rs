//! Systemic digital-twin state for rev-genesis.
//!
//! Encodes the 40-year-old baseline and the 20-year-old target across 14
//! human tissue compartments in deterministic fixed-point integer units
//! (permille). It also mirrors the first eight compartments plus the four
//! circulating systemic factors into the 28-lane vector executed by
//! `kernels/systemic_step.cy` and by the e5rt/HWX ANE graph.

pub const TISSUE_COUNT: usize = 14;
pub const KERNEL_TISSUES: usize = 8;
pub const KERNEL_MARKERS: usize = 28;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TissueSpec {
    pub id: &'static str,
    pub clock_40: i64,
    pub clock_20: i64,
    pub post_mitotic: bool,
    pub stem_floor: i64,
    pub stem_ceiling: i64,
    pub stem_40: i64,
    pub senescence_40: i64,
    pub senescence_20: i64,
    pub reprogram_rate: i64,
}

// Fourteen critical tissue compartments. Values are fixed-point permille.
// The first eight (0..7) match kernels/systemic_step.cy exactly.
pub const TISSUES: [TissueSpec; TISSUE_COUNT] = [
    TissueSpec {
        id: "hematopoietic_immune",
        clock_40: 420,
        clock_20: 200,
        post_mitotic: false,
        stem_floor: 140,
        stem_ceiling: 520,
        stem_40: 360,
        senescence_40: 180,
        senescence_20: 36,
        reprogram_rate: 3,
    },
    TissueSpec {
        id: "vascular_endothelium",
        clock_40: 450,
        clock_20: 210,
        post_mitotic: false,
        stem_floor: 160,
        stem_ceiling: 480,
        stem_40: 210,
        senescence_40: 120,
        senescence_20: 12,
        reprogram_rate: 4,
    },
    TissueSpec {
        id: "skeletal_muscle",
        clock_40: 430,
        clock_20: 210,
        post_mitotic: false,
        stem_floor: 140,
        stem_ceiling: 480,
        stem_40: 180,
        senescence_40: 90,
        senescence_20: 18,
        reprogram_rate: 3,
    },
    TissueSpec {
        id: "cns_neurons",
        clock_40: 400,
        clock_20: 250,
        post_mitotic: true,
        stem_floor: 80,
        stem_ceiling: 480,
        stem_40: 120,
        senescence_40: 60,
        senescence_20: 24,
        reprogram_rate: 2,
    },
    TissueSpec {
        id: "cardiomyocytes",
        clock_40: 410,
        clock_20: 190,
        post_mitotic: true,
        stem_floor: 40,
        stem_ceiling: 480,
        stem_40: 60,
        senescence_40: 50,
        senescence_20: 14,
        reprogram_rate: 3,
    },
    TissueSpec {
        id: "hepatic",
        clock_40: 440,
        clock_20: 150,
        post_mitotic: false,
        stem_floor: 140,
        stem_ceiling: 480,
        stem_40: 310,
        senescence_40: 140,
        senescence_20: 32,
        reprogram_rate: 4,
    },
    TissueSpec {
        id: "dermal_fibroblasts",
        clock_40: 460,
        clock_20: 170,
        post_mitotic: false,
        stem_floor: 140,
        stem_ceiling: 480,
        stem_40: 290,
        senescence_40: 200,
        senescence_20: 20,
        reprogram_rate: 4,
    },
    TissueSpec {
        id: "intestinal_epithelium",
        clock_40: 435,
        clock_20: 220,
        post_mitotic: false,
        stem_floor: 140,
        stem_ceiling: 500,
        stem_40: 340,
        senescence_40: 130,
        senescence_20: 22,
        reprogram_rate: 3,
    },
    TissueSpec {
        id: "renal",
        clock_40: 445,
        clock_20: 190,
        post_mitotic: false,
        stem_floor: 140,
        stem_ceiling: 480,
        stem_40: 240,
        senescence_40: 110,
        senescence_20: 20,
        reprogram_rate: 4,
    },
    TissueSpec {
        id: "pulmonary",
        clock_40: 455,
        clock_20: 205,
        post_mitotic: false,
        stem_floor: 140,
        stem_ceiling: 480,
        stem_40: 200,
        senescence_40: 160,
        senescence_20: 26,
        reprogram_rate: 4,
    },
    TissueSpec {
        id: "pancreatic",
        clock_40: 430,
        clock_20: 195,
        post_mitotic: false,
        stem_floor: 140,
        stem_ceiling: 480,
        stem_40: 180,
        senescence_40: 100,
        senescence_20: 18,
        reprogram_rate: 3,
    },
    TissueSpec {
        id: "osteochondral",
        clock_40: 425,
        clock_20: 215,
        post_mitotic: false,
        stem_floor: 120,
        stem_ceiling: 480,
        stem_40: 150,
        senescence_40: 85,
        senescence_20: 16,
        reprogram_rate: 3,
    },
    TissueSpec {
        id: "ocular",
        clock_40: 405,
        clock_20: 235,
        post_mitotic: true,
        stem_floor: 60,
        stem_ceiling: 460,
        stem_40: 80,
        senescence_40: 40,
        senescence_20: 12,
        reprogram_rate: 2,
    },
    TissueSpec {
        id: "adipose",
        clock_40: 450,
        clock_20: 200,
        post_mitotic: false,
        stem_floor: 120,
        stem_ceiling: 480,
        stem_40: 260,
        senescence_40: 150,
        senescence_20: 24,
        reprogram_rate: 4,
    },
];

pub fn baseline_40() -> [i64; TISSUE_COUNT] {
    let mut out = [0i64; TISSUE_COUNT];
    let mut i = 0;
    while i < TISSUE_COUNT {
        out[i] = TISSUES[i].clock_40;
        i += 1;
    }
    out
}

pub fn target_20() -> [i64; TISSUE_COUNT] {
    let mut out = [0i64; TISSUE_COUNT];
    let mut i = 0;
    while i < TISSUE_COUNT {
        out[i] = TISSUES[i].clock_20;
        i += 1;
    }
    out
}

pub fn mean_fixed(values: &[i64; TISSUE_COUNT]) -> i64 {
    let mut sum = 0i64;
    let mut i = 0;
    while i < TISSUE_COUNT {
        sum += values[i];
        i += 1;
    }
    sum / TISSUE_COUNT as i64
}

// 28-lane kernel initial state: 8 ages, 8 stem pools, 8 senescent loads,
// then SASP, plasma factor, NAD+, ECM stiffness.
pub fn kernel_initial_28() -> [i64; KERNEL_MARKERS] {
    let mut out = [0i64; KERNEL_MARKERS];
    let mut i = 0;
    while i < KERNEL_TISSUES {
        out[i] = TISSUES[i].clock_40;
        out[8 + i] = TISSUES[i].stem_40;
        out[16 + i] = TISSUES[i].senescence_40;
        i += 1;
    }
    out[24] = 240; // SASP
    out[25] = 420; // plasma factor load
    out[26] = 300; // NAD+ tone
    out[27] = 380; // ECM stiffness
    out
}

// Host reference for one pure partial-reprogramming pulse tick
// (rep = 6, seno = 0, meta = 0, plasma = 0). Must match
// `systemic_step(st, 6, 0, 0, 0)` in kernels/systemic_step.cy.
pub fn systemic_pulse_step(state: &[i64; KERNEL_MARKERS]) -> [i64; KERNEL_MARKERS] {
    let mut out = *state;
    let mut i = 0;
    while i < KERNEL_TISSUES {
        out[i] -= 6 * TISSUES[i].reprogram_rate;
        out[8 + i] += 6;
        i += 1;
    }
    out
}

pub fn table_lines() -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(format!(
        "systemic_tissues {}",
        TISSUE_COUNT
    ));
    lines.push("fixed_point_scale 1000".to_string());
    lines.push(format!(
        "mean_clock_40 {}",
        mean_fixed(&baseline_40())
    ));
    lines.push(format!(
        "mean_clock_20 {}",
        mean_fixed(&target_20())
    ));
    let mut i = 0;
    while i < TISSUE_COUNT {
        let t = &TISSUES[i];
        lines.push(format!(
            "tissue {} {} clock40={} clock20={} post_mitotic={} stem=[{},{}] sen40={} sen20={}",
            i,
            t.id,
            t.clock_40,
            t.clock_20,
            if t.post_mitotic { 1 } else { 0 },
            t.stem_floor,
            t.stem_ceiling,
            t.senescence_40,
            t.senescence_20
        ));
        i += 1;
    }
    let k = kernel_initial_28();
    let mut lanes = String::new();
    let mut j = 0;
    while j < KERNEL_MARKERS {
        if j > 0 {
            lanes.push(' ');
        }
        lanes.push_str(&k[j].to_string());
        j += 1;
    }
    lines.push(format!("kernel_initial_28 {}", lanes));
    lines
}
