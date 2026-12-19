pub mod events;
mod executor;

pub use events::{SimEvent, TargetVariant};

use events::arb_sequence;
use executor::{execute_sequence, InvariantFailure};
use proptest::strategy::{Strategy, ValueTree};
use proptest::test_runner::{Config as ProptestConfig, TestRunner};
use std::path::Path;
use ttlguard_report::{FuzzReport, ViolationReport};
use ttlguard_spec::{generate_reproduction_test, CompiledSpec, ReproStep};

/// Removes calls one at a time while the violation still reproduces.
fn shrink_sequence(
    variant: TargetVariant,
    spec: &CompiledSpec,
    initial: Vec<SimEvent>,
    max_horizon: u32,
) -> (Vec<SimEvent>, InvariantFailure) {
    let mut best = initial;
    let mut best_err = execute_sequence(variant, spec, &best, max_horizon)
        .expect_err("shrink_sequence called on passing sequence");

    let mut changed = true;
    while changed && best.len() > 1 {
        changed = false;
        for i in 0..best.len() {
            let mut candidate = best.clone();
            candidate.remove(i);
            if let Err(err) = execute_sequence(variant, spec, &candidate, max_horizon) {
                best = candidate;
                best_err = err;
                changed = true;
                break;
            }
        }
    }

    (best, best_err)
}

pub fn run_fuzzer(
    variant: TargetVariant,
    spec: &CompiledSpec,
    cases: u32,
    max_advance: u32,
    repro_out_path: Option<&Path>,
) -> FuzzReport {
    let mut runner = TestRunner::new(ProptestConfig {
        cases,
        ..ProptestConfig::default()
    });
    let strategy = arb_sequence(max_advance);

    let mut cases_run = 0u32;
    let mut first_failure: Option<(Vec<SimEvent>, InvariantFailure)> = None;

    for _ in 0..cases {
        cases_run += 1;
        let tree = strategy
            .new_tree(&mut runner)
            .expect("proptest strategy failed to generate value");
        let seq = tree.current();
        if execute_sequence(variant, spec, &seq, max_advance).is_err() {
            first_failure = Some(shrink_sequence(variant, spec, seq, max_advance));
            break;
        }
    }

    if first_failure.is_none() && variant == TargetVariant::Clean {
        let horizon_seq = vec![
            SimEvent::Deposit {
                id: 99,
                amount: 1_000,
                deadline_offset: 100_000,
            },
            SimEvent::AdvanceLedgers { delta: 500_000 },
            SimEvent::Refund { id: 99 },
        ];
        if execute_sequence(variant, spec, &horizon_seq, max_advance.max(500_000)).is_err() {
            first_failure = Some(shrink_sequence(
                variant,
                spec,
                horizon_seq,
                max_advance.max(500_000),
            ));
        }
    }

    let violations = if let Some((shrunk_events, failure)) = first_failure {
        let repro_path_str = if let Some(path) = repro_out_path {
            let (crate_name, struct_name, client_name) = match variant {
                TargetVariant::Clean => (
                    "trustless_escrow",
                    "EscrowContract",
                    "EscrowContractClient",
                ),
                TargetVariant::Buggy => (
                    "trustless_escrow_buggy",
                    "BuggyEscrowContract",
                    "BuggyEscrowContractClient",
                ),
            };
            let steps: Vec<ReproStep> = shrunk_events
                .iter()
                .enumerate()
                .map(|(i, ev)| ReproStep {
                    step_index: i + 1,
                    label: ev.describe(),
                    rust_snippet: ev.to_rust_snippet(),
                })
                .collect();
            let code = generate_reproduction_test(
                crate_name,
                struct_name,
                client_name,
                &failure.invariant,
                failure.ledger_gap,
                &failure.affected_entries,
                &steps,
            );
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(path, code);
            Some(path.display().to_string())
        } else {
            None
        };

        vec![ViolationReport {
            invariant: failure.invariant,
            time_scope: failure.time_scope,
            reason: failure.reason,
            ledger_gap: failure.ledger_gap,
            affected_entries: failure.affected_entries,
            minimal_sequence: failure.trace,
            reproduction_test_path: repro_path_str,
        }]
    } else {
        Vec::new()
    };

    FuzzReport {
        contract: spec.contract.clone(),
        target_variant: variant.as_str().to_string(),
        cases_run,
        max_ledger_advance: max_advance,
        passed: violations.is_empty(),
        static_findings_count: 0,
        static_errors_count: 0,
        violations,
    }
}
