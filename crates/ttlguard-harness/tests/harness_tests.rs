use ttlguard_analyzer::analyze_source;
use ttlguard_harness::{run_fuzzer, TargetVariant};
use ttlguard_spec::{compile_and_validate, parse_spec};

#[test]
fn clean_escrow_passes_500k_ledgers() {
    let yaml = include_str!("../../../specs/escrow.yaml");
    let spec = parse_spec(yaml).unwrap();
    let src = include_str!("../../../contracts/escrow/src/lib.rs");
    let analysis = analyze_source(src, "contracts/escrow/src/lib.rs").unwrap();
    let compiled = compile_and_validate(&spec, &analysis).unwrap();

    let report = run_fuzzer(TargetVariant::Clean, &compiled, 32, 500_000, None);
    assert!(
        report.passed,
        "clean escrow should pass: {:?}",
        report.violations
    );
}

#[test]
fn buggy_escrow_finds_and_shrinks_violation() {
    let yaml = include_str!("../../../specs/escrow.yaml");
    let spec = parse_spec(yaml).unwrap();
    let src = include_str!("../../../contracts/escrow-buggy/src/lib.rs");
    let analysis = analyze_source(src, "contracts/escrow-buggy/src/lib.rs").unwrap();
    let compiled = compile_and_validate(&spec, &analysis).unwrap();

    let report = run_fuzzer(TargetVariant::Buggy, &compiled, 64, 100_000, None);
    assert!(!report.passed, "buggy escrow should fail");
    let v = &report.violations[0];
    assert_eq!(v.invariant, "no_stranded_funds");
    assert!(
        v.minimal_sequence.len() <= 5,
        "expected shrunk sequence <= 5 steps, got {}",
        v.minimal_sequence.len()
    );
}
