#!/usr/bin/env bash
source "$(dirname "$0")/lib.sh"
echo "== prove_kernels =="

# --- epigenome_ane.cy --------------------------------------------------------
check_kernel kernels/epigenome_ane.cy epigenome_ane
revcheck_kernel kernels/epigenome_ane.cy epigenome_ane
rev_emit_kernel kernels/epigenome_ane.cy epigenome_ane
therm_kernel kernels/epigenome_ane.cy epigenome_ane
run_kernel kernels/epigenome_ane.cy "$ART/logs/epigenome_vm.log"
log="$ART/logs/epigenome_vm.log"
assert_line "$log" "epigenome_cpg_sites 16"
assert_line "$log" "epigenome_ticks 32"
assert_line "$log" "epigenome_model lossless_cpg_shear"
assert_line "$log" "epi_clock_initial 778"
assert_line "$log" "cpg_max_abs 105"
assert_line "$log" "rewind_max_delta 0"
assert_line "$log" "recovered 1"
assert_line "$log" "uncall_rewind 1"
assert_line "$log" "result ok"
certify_kernel kernels/epigenome_ane.cy epigenome_ane
echo "PASS epigenome_ane: 16 CpG sites, 32 ticks, max|value| 105, rewind max|delta|=0"

# --- grn_rewind.cy -----------------------------------------------------------
check_kernel kernels/grn_rewind.cy grn_rewind
revcheck_kernel kernels/grn_rewind.cy grn_rewind
rev_emit_kernel kernels/grn_rewind.cy grn_rewind
therm_kernel kernels/grn_rewind.cy grn_rewind
run_kernel kernels/grn_rewind.cy "$ART/logs/grn_rewind.log"
log="$ART/logs/grn_rewind.log"
assert_line "$log" "grn_factors 8"
assert_line "$log" "grn_ticks 72"
assert_line "$log" "grn_pulse_ticks 12"
assert_line "$log" "grn_model cyclic_oskm_reversible"
assert_has "$log" "age_initial 780"
assert_line "$log" "age_final 336"
assert_line "$log" "age_delta 444"
assert_line "$log" "partial_window_held 1"
assert_line "$log" "rewind_max_delta 0"
assert_line "$log" "recovered 1"
assert_line "$log" "uncall_rewind 1"
assert_line "$log" "result ok"
certify_kernel kernels/grn_rewind.cy grn_rewind
echo "PASS grn_rewind: 72 ticks 12 pulses, age 780->336, partial window held, rewind max|delta|=0"

# --- teratoma_gate.cy --------------------------------------------------------
check_kernel kernels/teratoma_gate.cy teratoma_gate
revcheck_kernel kernels/teratoma_gate.cy teratoma_gate
rev_emit_kernel kernels/teratoma_gate.cy teratoma_gate
therm_kernel kernels/teratoma_gate.cy teratoma_gate
run_kernel kernels/teratoma_gate.cy "$ART/logs/teratoma_gate.log"
log="$ART/logs/teratoma_gate.log"
assert_line "$log" "gate_ticks 48"
assert_line "$log" "gate_somatic_floor 450"
assert_line "$log" "gate_pluripotency_ceiling 300"
assert_line "$log" "gate_p53_floor 320"
assert_line "$log" "gate_stress_ceiling 400"
assert_line "$log" "gate_violations 0"
assert_line "$log" "safe 1"
assert_line "$log" "teratoma_boundary_held 1"
assert_line "$log" "recovered 1"
assert_line "$log" "result ok"
certify_kernel kernels/teratoma_gate.cy teratoma_gate
echo "PASS teratoma_gate: 48 ticks, 0 violations, boundary held, rewind exact"

# --- ligand_screen.cy --------------------------------------------------------
check_kernel kernels/ligand_screen.cy ligand_screen
revcheck_kernel kernels/ligand_screen.cy ligand_screen
rev_emit_kernel kernels/ligand_screen.cy ligand_screen
therm_kernel kernels/ligand_screen.cy ligand_screen
run_kernel kernels/ligand_screen.cy "$ART/logs/ligand_screen.log"
log="$ART/logs/ligand_screen.log"
assert_line "$log" "screen_candidates 6"
assert_line "$log" "screen_best_score 456"
assert_line "$log" "screen_minimal_dose 10"
assert_line "$log" "screen_selectivity 90"
assert_line "$log" "dose_roundtrip 1"
assert_line "$log" "dose_rewind_max_delta 0"
assert_has "$log" "private_release "
assert_line "$log" "result ok"
"$COYOTE" dp kernels/ligand_screen.cy > "$ART/logs/ligand_dp.log" 2>&1 || fail "dp failed for ligand_screen.cy"
assert_has "$ART/logs/ligand_dp.log" "within the declared privacy budget"
assert_has "$ART/logs/ligand_dp.log" "composed ε=1.500000"
certify_kernel kernels/ligand_screen.cy ligand_screen
echo "PASS ligand_screen: 6 candidates, best score 456, DP eps=1.5<=2.0, rewind exact"

# --- senolytic_clear.cy ------------------------------------------------------
check_kernel kernels/senolytic_clear.cy senolytic_clear
revcheck_kernel kernels/senolytic_clear.cy senolytic_clear
rev_emit_kernel kernels/senolytic_clear.cy senolytic_clear
therm_kernel kernels/senolytic_clear.cy senolytic_clear
run_kernel kernels/senolytic_clear.cy "$ART/logs/senolytic_clear.log"
log="$ART/logs/senolytic_clear.log"
assert_line "$log" "clear_ticks 48"
assert_line "$log" "clear_waves 4"
assert_line "$log" "clear_violations 0"
assert_line "$log" "clearance_gate_held 1"
assert_line "$log" "recovered 1"
assert_line "$log" "rewind_max_delta 0"
assert_line "$log" "result ok"
certify_kernel kernels/senolytic_clear.cy senolytic_clear
echo "PASS senolytic_clear: 48 ticks 4 waves, clearance gate held, rewind exact"

# --- systemic_step.cy --------------------------------------------------------
check_kernel kernels/systemic_step.cy systemic_step
revcheck_kernel kernels/systemic_step.cy systemic_step
rev_emit_kernel kernels/systemic_step.cy systemic_step
therm_kernel kernels/systemic_step.cy systemic_step
run_kernel kernels/systemic_step.cy "$ART/logs/systemic_step.log"
log="$ART/logs/systemic_step.log"
assert_line "$log" "systemic_tissues 8"
assert_line "$log" "systemic_ticks 48"
assert_line "$log" "systemic_markers 28"
assert_line "$log" "sen_sum_initial 970"
assert_line "$log" "sen_sum_final 178"
assert_line "$log" "sasp_final 12"
assert_line "$log" "plasma_final 180"
assert_line "$log" "nad_final 684"
assert_line "$log" "ecm_final 188"
assert_line "$log" "systemic_safe 1"
assert_line "$log" "systemic_target_reached 1"
assert_line "$log" "recovered 1"
assert_line "$log" "rewind_max_delta 0"
assert_line "$log" "result ok"
certify_kernel kernels/systemic_step.cy systemic_step
echo "PASS systemic_step: 28 markers 48 ticks, target reached, safe, rewind exact"

# --- organ_invariants.cy -----------------------------------------------------
check_kernel kernels/organ_invariants.cy organ_invariants
revcheck_kernel kernels/organ_invariants.cy organ_invariants
rev_emit_kernel kernels/organ_invariants.cy organ_invariants
therm_kernel kernels/organ_invariants.cy organ_invariants
run_kernel kernels/organ_invariants.cy "$ART/logs/organ_invariants.log"
log="$ART/logs/organ_invariants.log"
assert_line "$log" "organ_result 3 0 1"
assert_line "$log" "organ_result 4 0 1"
assert_line "$log" "inv_ticks 48"
assert_line "$log" "inv_tissues 8"
assert_line "$log" "inv_postmitotic_tissues 2"
assert_line "$log" "inv_postmitotic_cycle_entries 0"
assert_line "$log" "inv_teratoma_risk 0"
assert_line "$log" "inv_depletion_events 0"
assert_line "$log" "inv_hyperplasia_events 0"
assert_line "$log" "inv_violations 0"
assert_line "$log" "organ_gate_held true"
assert_line "$log" "result ok"
certify_kernel kernels/organ_invariants.cy organ_invariants
echo "PASS organ_invariants: 8 tissues 48 ticks, 0 cycle entries, 0 teratoma risk, 0 depletion"

# --- protocol_solver.cy ------------------------------------------------------
check_kernel kernels/protocol_solver.cy protocol_solver
revcheck_kernel kernels/protocol_solver.cy protocol_solver
rev_emit_kernel kernels/protocol_solver.cy protocol_solver
therm_kernel kernels/protocol_solver.cy protocol_solver
run_kernel kernels/protocol_solver.cy "$ART/logs/protocol_solver.log"
log="$ART/logs/protocol_solver.log"
assert_line "$log" "solver_candidates 4"
assert_line "$log" "solver_staggered 1"
assert_line "$log" "solver_pillars 4"
assert_line "$log" "solver_age_initial 440"
assert_line "$log" "solver_age_final 200"
assert_line "$log" "solver_sen_final 30"
assert_line "$log" "solver_nad_final 636"
assert_line "$log" "solver_plasma_final 200"
assert_line "$log" "solver_ecm_final 120"
assert_line "$log" "solver_rewind_max_delta 0"
assert_line "$log" "solver_rewind 1"
assert_line "$log" "solver_backward_exact 1"
assert_line "$log" "solver_target_reached 1"
assert_line "$log" "result ok"
certify_kernel kernels/protocol_solver.cy protocol_solver
echo "PASS protocol_solver: 4 staggered candidates, age 440->200, rewound backward exact"

echo "== prove_kernels PASS =="
