use ttlguard_analyzer::analyze_source;
use ttlguard_spec::{compile_and_validate, parse_spec, TimeScope};

#[test]
fn validates_escrow_yaml_against_contract() {
    let yaml = include_str!("../../../specs/escrow.yaml");
    let spec = parse_spec(yaml).unwrap();
    let src = include_str!("../../../contracts/escrow/src/lib.rs");
    let analysis = analyze_source(src, "contracts/escrow/src/lib.rs").unwrap();
    let compiled = compile_and_validate(&spec, &analysis).unwrap();
    assert_eq!(compiled.contract, "escrow");
    assert_eq!(compiled.invariants.len(), 3);
    assert_eq!(
        compiled.invariants[1].scope,
        TimeScope::AdvanceLedgers(500_000)
    );
}
