use crate::types::{
    AccessKind, FindingKind, FindingSeverity, MethodSummary, StaticFinding, StorageAccessSite,
    StorageClass,
};
use std::collections::BTreeSet;

pub(crate) fn run_static_ttl_checks(methods: &[MethodSummary]) -> Vec<StaticFinding> {
    let mut findings = Vec::new();

    for method in methods {
        let mut persistent_keys_seen: BTreeSet<String> = BTreeSet::new();
        for a in &method.accesses {
            if a.storage_class == StorageClass::Persistent {
                persistent_keys_seen.insert(a.key_name.clone());
            }
            if a.is_dynamic_key {
                findings.push(StaticFinding {
                    kind: FindingKind::DynamicStorageKeyUncovered,
                    severity: FindingSeverity::Warning,
                    method: method.name.clone(),
                    key_name: a.key_name.clone(),
                    line: a.line,
                    message: format!(
                        "Dynamic storage key `{}` in `{}` cannot be fully verified statically; rely on the ledger-time fuzzer.",
                        a.key_name, method.name
                    ),
                    recommendation: "Verify this key with TTLGuard's proptest ledger-time fuzzer."
                        .to_string(),
                });
            }
        }

        for key in persistent_keys_seen {
            let key_accesses: Vec<&StorageAccessSite> = method
                .accesses
                .iter()
                .filter(|a| a.storage_class == StorageClass::Persistent && a.key_name == key)
                .collect();

            let first_read = key_accesses
                .iter()
                .find(|a| a.access_kind == AccessKind::Read);
            let first_write = key_accesses
                .iter()
                .find(|a| a.access_kind == AccessKind::Write);
            let first_extend = key_accesses
                .iter()
                .find(|a| a.access_kind == AccessKind::ExtendTtl);

            if let Some(write_site) = first_write {
                if first_extend.is_none() {
                    findings.push(StaticFinding {
                        kind: FindingKind::PersistentWriteWithoutExtendTtl,
                        severity: FindingSeverity::Error,
                        method: method.name.clone(),
                        key_name: key.clone(),
                        line: write_site.line,
                        message: format!(
                            "Persistent key `{}` is written in `{}` (line {}) without any `extend_ttl` call on this path.",
                            key, method.name, write_site.line
                        ),
                        recommendation: format!(
                            "Call `env.storage().persistent().extend_ttl(&DataKey::{}, threshold, extend_to)` in `{}`.",
                            key, method.name
                        ),
                    });
                }
            }

            if method.has_writes {
                if let Some(read_site) = first_read {
                    let read_before_extend = match first_extend {
                        None => true,
                        Some(ext_site) => read_site.order_in_method < ext_site.order_in_method,
                    };
                    if read_before_extend {
                        findings.push(StaticFinding {
                            kind: FindingKind::PersistentReadBeforeTtlCheck,
                            severity: FindingSeverity::Error,
                            method: method.name.clone(),
                            key_name: key.clone(),
                            line: read_site.line,
                            message: format!(
                                "Persistent key `{}` is read in `{}` (line {}) before its TTL is extended/checked.",
                                key, method.name, read_site.line
                            ),
                            recommendation: format!(
                                "Extend TTL for `{}` before reading or ensure TTL is extended on every state-transition path.",
                                key
                            ),
                        });
                    }
                }
            }
        }
    }

    findings
}
