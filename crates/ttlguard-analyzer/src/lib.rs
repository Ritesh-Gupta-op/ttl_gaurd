mod checks;
pub mod types;
mod visitor;

use checks::run_static_ttl_checks;
use std::path::Path;
use syn::visit::Visit;
use syn::File;
pub use types::{
    AccessKind, AnalysisReport, AnalyzerError, FindingKind, FindingSeverity, MethodSummary,
    StaticFinding, StorageAccessSite, StorageClass,
};
use visitor::ContractVisitor;

pub fn analyze_file(path: impl AsRef<Path>) -> Result<AnalysisReport, AnalyzerError> {
    let path_ref = path.as_ref();
    let src = std::fs::read_to_string(path_ref).map_err(|e| AnalyzerError::Io {
        path: path_ref.display().to_string(),
        source: e,
    })?;
    analyze_source(&src, &path_ref.display().to_string())
}

pub fn analyze_source(source: &str, source_path: &str) -> Result<AnalysisReport, AnalyzerError> {
    let file: File = syn::parse_file(source)?;
    let mut visitor = ContractVisitor::default();
    visitor.visit_file(&file);

    let contract_name = visitor
        .contract_struct
        .unwrap_or_else(|| "UnknownContract".to_string());

    let findings = run_static_ttl_checks(&visitor.methods);

    Ok(AnalysisReport {
        contract_name,
        source_path: source_path.to_string(),
        declared_keys: visitor.declared_keys,
        methods: visitor.methods,
        findings,
    })
}
