use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AnalyzerError {
    #[error("failed to read contract source {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse Rust source: {0}")]
    Parse(#[from] syn::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StorageClass {
    Persistent,
    Instance,
    Temporary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessKind {
    Read,
    Write,
    ExtendTtl,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageAccessSite {
    pub method: String,
    pub storage_class: StorageClass,
    pub access_kind: AccessKind,
    pub key_name: String,
    pub is_dynamic_key: bool,
    pub line: usize,
    pub order_in_method: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MethodSummary {
    pub name: String,
    pub line: usize,
    pub accesses: Vec<StorageAccessSite>,
    pub has_writes: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingKind {
    PersistentWriteWithoutExtendTtl,
    PersistentReadBeforeTtlCheck,
    DynamicStorageKeyUncovered,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaticFinding {
    pub kind: FindingKind,
    pub severity: FindingSeverity,
    pub method: String,
    pub key_name: String,
    pub line: usize,
    pub message: String,
    pub recommendation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalysisReport {
    pub contract_name: String,
    pub source_path: String,
    pub declared_keys: Vec<String>,
    pub methods: Vec<MethodSummary>,
    pub findings: Vec<StaticFinding>,
}

impl AnalysisReport {
    pub fn has_errors(&self) -> bool {
        self.findings
            .iter()
            .any(|f| f.severity == FindingSeverity::Error)
    }

    pub fn discovered_keys_by_class(&self) -> BTreeMap<String, BTreeSet<StorageClass>> {
        let mut map: BTreeMap<String, BTreeSet<StorageClass>> = BTreeMap::new();
        for m in &self.methods {
            for a in &m.accesses {
                map.entry(a.key_name.clone())
                    .or_default()
                    .insert(a.storage_class);
            }
        }
        map
    }
}
