mod deployed;

use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;
use std::process::ExitCode;
use ttlguard_analyzer::{analyze_file, FindingSeverity};
use ttlguard_harness::{run_fuzzer, TargetVariant};
use ttlguard_spec::{compile_and_validate, load_spec};

#[derive(Parser)]
#[command(
    name = "ttlguard",
    about = "Expiry-aware invariant testing for Soroban smart contracts"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Clone, Copy, ValueEnum)]
enum ContractTarget {
    Clean,
    Buggy,
}

impl From<ContractTarget> for TargetVariant {
    fn from(value: ContractTarget) -> Self {
        match value {
            ContractTarget::Clean => TargetVariant::Clean,
            ContractTarget::Buggy => TargetVariant::Buggy,
        }
    }
}

#[derive(Subcommand)]
enum Commands {
    /// Run static TTL analysis on a Soroban contract source file
    Analyze {
        source: PathBuf,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        ci: bool,
    },
    /// Validate a YAML invariant spec against a contract source file
    Validate {
        source: PathBuf,
        spec: PathBuf,
    },
    /// Run the ledger-time proptest fuzzer, shrinker, and report generator
    Fuzz {
        #[arg(long, value_enum, default_value = "buggy")]
        contract: ContractTarget,
        #[arg(long, default_value = "contracts/escrow-buggy/src/lib.rs")]
        source: PathBuf,
        #[arg(long, default_value = "specs/escrow.yaml")]
        spec: PathBuf,
        #[arg(long, default_value_t = 64)]
        cases: u32,
        #[arg(long, default_value_t = 500_000)]
        max_advance: u32,
        #[arg(long)]
        out_md: Option<PathBuf>,
        #[arg(long)]
        out_json: Option<PathBuf>,
        #[arg(long)]
        repro_out: Option<PathBuf>,
    },
    /// Run the 3-minute end-to-end Trustless Work escrow demo
    Demo {
        #[arg(long, default_value = "reports")]
        out_dir: PathBuf,
    },
    /// Inspect live TTLs of a deployed Soroban contract via Soroban RPC
    CheckDeployed {
        #[arg(long)]
        contract_id: String,
        #[arg(long, default_value = "https://soroban-testnet.stellar.org")]
        rpc_url: String,
        #[arg(long, default_value_t = 100_000)]
        warn_threshold: u32,
        #[arg(long)]
        ci: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();

    match cli.command {
        Commands::Analyze { source, json, ci } => {
            let report = match analyze_file(&source) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("Error analyzing {}: {e}", source.display());
                    return ExitCode::from(2);
                }
            };
            if json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).unwrap_or_default()
                );
            } else {
                println!(
                    "TTLGuard Static Analysis: {} ({})",
                    report.contract_name, report.source_path
                );
                println!("  Declared keys: {:?}", report.declared_keys);
                println!("  Methods analyzed: {}", report.methods.len());
                if report.findings.is_empty() {
                    println!("  Result: 0 TTL findings (clean)");
                } else {
                    for f in &report.findings {
                        let sev = match f.severity {
                            FindingSeverity::Error => "ERROR",
                            FindingSeverity::Warning => "WARN",
                        };
                        println!(
                            "  [{sev}] {} (line {}, key `{}`): {}",
                            f.method, f.line, f.key_name, f.message
                        );
                        println!("         Fix: {}", f.recommendation);
                    }
                }
            }
            if ci && report.has_errors() {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Commands::Validate { source, spec } => {
            let analysis = match analyze_file(&source) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("Error analyzing {}: {e}", source.display());
                    return ExitCode::from(2);
                }
            };
            let spec_file = match load_spec(&spec) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Error loading {}: {e}", spec.display());
                    return ExitCode::from(2);
                }
            };
            match compile_and_validate(&spec_file, &analysis) {
                Ok(compiled) => {
                    println!(
                        "Spec `{}` validated against `{}` ({} storage entries, {} invariants).",
                        compiled.contract,
                        analysis.contract_name,
                        compiled.storage.len(),
                        compiled.invariants.len()
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::from(1)
                }
            }
        }
        Commands::Fuzz {
            contract,
            source,
            spec,
            cases,
            max_advance,
            out_md,
            out_json,
            repro_out,
        } => {
            let analysis = match analyze_file(&source) {
                Ok(r) => r,
                Err(e) => {
                    eprintln!("Error analyzing {}: {e}", source.display());
                    return ExitCode::from(2);
                }
            };
            let spec_file = match load_spec(&spec) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Error loading {}: {e}", spec.display());
                    return ExitCode::from(2);
                }
            };
            let compiled = match compile_and_validate(&spec_file, &analysis) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(2);
                }
            };

            let mut report = run_fuzzer(
                contract.into(),
                &compiled,
                cases,
                max_advance,
                repro_out.as_deref(),
            );
            report.static_findings_count = analysis.findings.len();
            report.static_errors_count = analysis
                .findings
                .iter()
                .filter(|f| f.severity == FindingSeverity::Error)
                .count();

            let md = report.to_markdown(Some(&analysis));
            println!("{md}");

            if let Some(md_path) = out_md {
                if let Some(parent) = md_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Err(e) = std::fs::write(&md_path, &md) {
                    eprintln!("Failed to write {}: {e}", md_path.display());
                }
            }
            if let Some(json_path) = out_json {
                if let Some(parent) = json_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                if let Ok(json_str) = report.to_json() {
                    if let Err(e) = std::fs::write(&json_path, json_str) {
                        eprintln!("Failed to write {}: {e}", json_path.display());
                    }
                }
            }

            if report.passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Commands::Demo { out_dir } => run_demo(&out_dir),
        Commands::CheckDeployed {
            contract_id,
            rpc_url,
            warn_threshold,
            ci,
        } => deployed::run_check_deployed(&contract_id, &rpc_url, warn_threshold, ci),
    }
}

fn run_demo(out_dir: &PathBuf) -> ExitCode {
    let _ = std::fs::create_dir_all(out_dir);
    let spec_path = PathBuf::from("specs/escrow.yaml");
    let clean_src = PathBuf::from("contracts/escrow/src/lib.rs");
    let buggy_src = PathBuf::from("contracts/escrow-buggy/src/lib.rs");

    let spec_file = match load_spec(&spec_path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("Demo failed loading spec: {e}");
            return ExitCode::from(2);
        }
    };

    println!("=== Step 1: Clean Escrow Across 500,000 Simulated Ledgers ===");
    let clean_analysis = analyze_file(&clean_src).expect("clean source");
    let clean_compiled = compile_and_validate(&spec_file, &clean_analysis).expect("clean spec");
    let mut clean_report = run_fuzzer(TargetVariant::Clean, &clean_compiled, 64, 500_000, None);
    clean_report.static_findings_count = clean_analysis.findings.len();
    clean_report.static_errors_count = 0;
    println!(
        "Clean escrow: passed={} ({} cases, max {} ledgers)",
        clean_report.passed, clean_report.cases_run, clean_report.max_ledger_advance
    );

    println!("\n=== Step 2: Static TTL Analyzer on Planted-Bug Escrow ===");
    let buggy_analysis = analyze_file(&buggy_src).expect("buggy source");
    for f in &buggy_analysis.findings {
        println!(
            "  [ERROR] {} (line {}, key `{}`): {}",
            f.method, f.line, f.key_name, f.message
        );
    }

    println!("\n=== Step 3: Ledger-Time Fuzzer & Shrinker on Planted-Bug Escrow ===");
    let buggy_compiled = compile_and_validate(&spec_file, &buggy_analysis).expect("buggy spec");
    let repro_path = out_dir.join("buggy_repro.rs");
    let mut buggy_report = run_fuzzer(
        TargetVariant::Buggy,
        &buggy_compiled,
        64,
        100_000,
        Some(&repro_path),
    );
    buggy_report.static_findings_count = buggy_analysis.findings.len();
    buggy_report.static_errors_count = buggy_analysis
        .findings
        .iter()
        .filter(|f| f.severity == FindingSeverity::Error)
        .count();

    if let Some(v) = buggy_report.violations.first() {
        println!(
            "  Violation: `{}` (ledger gap: {} ledgers, affected: {:?})",
            v.invariant, v.ledger_gap, v.affected_entries
        );
        println!("  Shrunk to {} steps:", v.minimal_sequence.len());
        for s in &v.minimal_sequence {
            println!("    {}. [ledger {}] {} — {}", s.step, s.ledger_sequence, s.event_kind, s.description);
        }
        println!("  Standalone reproduction test written to: {}", repro_path.display());
    }

    let _ = std::fs::write(
        out_dir.join("buggy_report.md"),
        buggy_report.to_markdown(Some(&buggy_analysis)),
    );
    if let Ok(j) = buggy_report.to_json() {
        let _ = std::fs::write(out_dir.join("buggy_report.json"), j);
    }

    println!("\n=== Step 4: Verify Fix & Rerun Clean Escrow ===");
    let _ = std::fs::write(
        out_dir.join("clean_report.md"),
        clean_report.to_markdown(Some(&clean_analysis)),
    );
    if let Ok(j) = clean_report.to_json() {
        let _ = std::fs::write(out_dir.join("clean_report.json"), j);
    }
    println!(
        "Clean escrow rerun: passed={} | Reports saved in `{}/`",
        clean_report.passed,
        out_dir.display()
    );

    if clean_report.passed && !buggy_report.passed {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
