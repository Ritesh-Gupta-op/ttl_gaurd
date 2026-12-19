use serde::{Deserialize, Serialize};
use ttlguard_analyzer::{AnalysisReport, FindingSeverity};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceStepReport {
    pub step: usize,
    pub event_kind: String,
    pub description: String,
    pub ledger_sequence: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViolationReport {
    pub invariant: String,
    pub time_scope: String,
    pub reason: String,
    pub ledger_gap: u32,
    pub affected_entries: Vec<String>,
    pub minimal_sequence: Vec<SequenceStepReport>,
    pub reproduction_test_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FuzzReport {
    pub contract: String,
    pub target_variant: String,
    pub cases_run: u32,
    pub max_ledger_advance: u32,
    pub passed: bool,
    pub static_findings_count: usize,
    pub static_errors_count: usize,
    pub violations: Vec<ViolationReport>,
}

impl FuzzReport {
    pub fn to_markdown(&self, analysis: Option<&AnalysisReport>) -> String {
        let mut md = String::new();
        md.push_str(&format!("# TTLGuard Report: `{}` ({})\n\n", self.contract, self.target_variant));

        if self.passed {
            md.push_str("**Status:** PASSED (0 invariant violations across simulated ledger time)\n\n");
        } else {
            md.push_str(&format!(
                "**Status:** FAILED ({} invariant violation(s) found)\n\n",
                self.violations.len()
            ));
        }

        md.push_str("## Run Summary\n\n");
        md.push_str(&format!("- **Fuzz cases executed:** {}\n", self.cases_run));
        md.push_str(&format!("- **Max simulated ledger advance:** {} ledgers\n", self.max_ledger_advance));
        md.push_str(&format!(
            "- **Static TTL findings:** {} ({} error(s))\n\n",
            self.static_findings_count, self.static_errors_count
        ));

        if let Some(a) = analysis {
            md.push_str("## Static TTL Analysis\n\n");
            if a.findings.is_empty() {
                md.push_str("No static TTL issues detected.\n\n");
            } else {
                for f in &a.findings {
                    let sev = match f.severity {
                        FindingSeverity::Error => "ERROR",
                        FindingSeverity::Warning => "WARN",
                    };
                    md.push_str(&format!(
                        "- **[{}]** `{}` (line {}, key `{}`): {}\n  - *Fix:* {}\n",
                        sev, f.method, f.line, f.key_name, f.message, f.recommendation
                    ));
                }
                md.push('\n');
            }
        }

        md.push_str("## Invariant Violations\n\n");
        if self.violations.is_empty() {
            md.push_str("No invariant violations detected.\n");
        } else {
            for (idx, v) in self.violations.iter().enumerate() {
                md.push_str(&format!("### Violation {}: `{}`\n\n", idx + 1, v.invariant));
                md.push_str(&format!("- **Time scope:** `{}`\n", v.time_scope));
                md.push_str(&format!("- **Failure reason:** {}\n", v.reason));
                md.push_str(&format!("- **Ledger gap causing failure:** `{}` ledgers\n", v.ledger_gap));
                md.push_str(&format!(
                    "- **Storage entries affected:** {}\n",
                    v.affected_entries
                        .iter()
                        .map(|e| format!("`{e}`"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
                if let Some(path) = &v.reproduction_test_path {
                    md.push_str(&format!("- **Reproduction test:** `{}`\n", path));
                }
                md.push_str("\n**Minimal failing sequence:**\n\n");
                for s in &v.minimal_sequence {
                    md.push_str(&format!(
                        "{}. `[ledger {}]` **{}** — {}\n",
                        s.step, s.ledger_sequence, s.event_kind, s.description
                    ));
                }
                md.push('\n');
            }
        }

        md
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}
