pub mod repro;

pub use repro::{generate_reproduction_test, ReproStep};

use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;
use ttlguard_analyzer::{AnalysisReport, StorageClass};

#[derive(Debug, Error)]
pub enum SpecError {
    #[error("failed to read spec file {path}: {source}")]
    Io {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse YAML spec: {0}")]
    Yaml(#[from] serde_yaml::Error),
    #[error("invalid time scope `{0}` (expected `any`, `advance <N> ledgers`, or `after <event>`)")]
    InvalidTimeScope(String),
    #[error("spec validation failed:\n{}", .0.join("\n"))]
    Validation(Vec<String>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpecFile {
    pub contract: String,
    pub storage: Vec<StorageEntrySpec>,
    pub invariants: Vec<InvariantSpec>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageEntrySpec {
    pub key: String,
    pub class: StorageClass,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InvariantSpec {
    pub name: String,
    pub predicate: String,
    pub time: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeScope {
    Any,
    AdvanceLedgers(u32),
    AfterEvent(String),
}

impl TimeScope {
    pub fn parse(raw: &str) -> Result<Self, SpecError> {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("any") {
            return Ok(Self::Any);
        }
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("advance ") {
            let parts: Vec<&str> = rest.split_whitespace().collect();
            if parts.len() == 2 && (parts[1] == "ledgers" || parts[1] == "ledger") {
                if let Ok(n) = parts[0].parse::<u32>() {
                    return Ok(Self::AdvanceLedgers(n));
                }
            }
        }
        if lower.starts_with("after ") {
            return Ok(Self::AfterEvent(trimmed.to_string()));
        }
        Err(SpecError::InvalidTimeScope(raw.to_string()))
    }

    pub fn horizon_ledgers(&self) -> Option<u32> {
        match self {
            Self::AdvanceLedgers(n) => Some(*n),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompiledInvariant {
    pub name: String,
    pub predicate: String,
    pub scope: TimeScope,
    pub raw_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompiledSpec {
    pub contract: String,
    pub storage: Vec<StorageEntrySpec>,
    pub invariants: Vec<CompiledInvariant>,
}

pub fn load_spec(path: impl AsRef<Path>) -> Result<SpecFile, SpecError> {
    let path_ref = path.as_ref();
    let content = std::fs::read_to_string(path_ref).map_err(|e| SpecError::Io {
        path: path_ref.display().to_string(),
        source: e,
    })?;
    parse_spec(&content)
}

pub fn parse_spec(yaml: &str) -> Result<SpecFile, SpecError> {
    Ok(serde_yaml::from_str(yaml)?)
}

pub fn compile_and_validate(
    spec: &SpecFile,
    analysis: &AnalysisReport,
) -> Result<CompiledSpec, SpecError> {
    let mut errors = Vec::new();
    let discovered = analysis.discovered_keys_by_class();

    for entry in &spec.storage {
        let base = entry.key.split('(').next().unwrap_or(&entry.key).trim();
        let matched = discovered.iter().find(|(k, _)| {
            let k_base = k.split('(').next().unwrap_or(k).trim();
            k_base == base
        });

        match matched {
            None => {
                let declared_match = analysis
                    .declared_keys
                    .iter()
                    .any(|dk| dk.split('(').next().unwrap_or(dk).trim() == base);
                if !declared_match {
                    errors.push(format!(
                        "storage key `{}` declared in spec was not found in `{}`",
                        entry.key, analysis.source_path
                    ));
                }
            }
            Some((_k, classes)) => {
                if !classes.contains(&entry.class) {
                    errors.push(format!(
                        "storage key `{}` has class `{:?}` in spec, but contract accesses it as `{:?}`",
                        entry.key, entry.class, classes
                    ));
                }
            }
        }
    }

    let mut compiled_invariants = Vec::with_capacity(spec.invariants.len());
    for inv in &spec.invariants {
        if inv.name.trim().is_empty() {
            errors.push("invariant name cannot be empty".to_string());
            continue;
        }
        if inv.predicate.trim().is_empty() {
            errors.push(format!("invariant `{}` has an empty predicate", inv.name));
            continue;
        }
        match TimeScope::parse(&inv.time) {
            Ok(scope) => compiled_invariants.push(CompiledInvariant {
                name: inv.name.clone(),
                predicate: inv.predicate.clone(),
                scope,
                raw_time: inv.time.clone(),
            }),
            Err(e) => errors.push(format!("invariant `{}`: {}", inv.name, e)),
        }
    }

    if !errors.is_empty() {
        return Err(SpecError::Validation(errors));
    }

    Ok(CompiledSpec {
        contract: spec.contract.clone(),
        storage: spec.storage.clone(),
        invariants: compiled_invariants,
    })
}
