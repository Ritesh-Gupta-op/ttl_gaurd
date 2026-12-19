use ttlguard_analyzer::analyze_source;

#[test]
fn clean_escrow_has_no_errors() {
    let src = include_str!("../../../contracts/escrow/src/lib.rs");
    let report = analyze_source(src, "contracts/escrow/src/lib.rs").unwrap();
    assert_eq!(report.contract_name, "EscrowContract");
    assert!(
        !report.has_errors(),
        "expected no errors in clean escrow, got: {:?}",
        report.findings
    );
}

#[test]
fn buggy_escrow_flags_deposit_and_refund() {
    let src = include_str!("../../../contracts/escrow-buggy/src/lib.rs");
    let report = analyze_source(src, "contracts/escrow-buggy/src/lib.rs").unwrap();
    assert!(report.has_errors());
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.method == "refund" && f.key_name.starts_with("Escrow")),
        "expected refund finding, got: {:?}",
        report.findings
    );
}
