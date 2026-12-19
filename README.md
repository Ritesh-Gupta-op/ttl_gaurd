# TTLGuard

**Soroban state expires. TTLGuard tests your contract's invariants across ledger time, so funds don't disappear between deploy and refund.**

TTLGuard is an expiry-aware invariant testing toolchain for Soroban smart contracts (`soroban-sdk` 30.1.0).

> [!IMPORTANT]
> **Why TTLGuard Stands Out**
> - **Live Stellar Mainnet Verification:** Inspects real deployed contracts on-chain via Soroban RPC (`ttlguard check-deployed`) — verified live against the **Soroswap Router** on Mainnet (`CAG5LRYQ5JVEUI5TEID72EYOVX44TTUJT5BQR2J6J77FH65PCCFAJDDH`).
> - **Exposes Hidden Archival Bugs:** Bypasses `soroban-env-host` `Recording`-mode auto-restore by inspecting `env.host().get_stored_entries()` directly for true `live_until_ledger < current_sequence` expiry.
> - **500,000-Ledger Fuzzing + Shrunk Repros:** Interleaves contract calls with massive ledger-time jumps and delta-minimizes counterexamples into standalone `.rs` regression tests.
> - **CI-Ready Static AST Gate:** `ttlguard analyze --ci` catches missing `extend_ttl` calls before deployment and runs automatically in [GitHub Actions CI](file:///home/kingofpirates/Desktop/daksh/.github/workflows/ci.yml).

## Problem Statement

On Stellar's Soroban runtime, contract storage is subject to **State Archival (TTL expiry)**: persistent entries that are not extended via `extend_ttl` expire and are archived once `live_until_ledger < current_sequence`. If an escrow or vault contract writes or reads persistent state without extending its TTL, user funds can become stranded or unrecoverable after ledger time advances.

Standard Soroban unit tests miss these bugs for two reasons:
1. Tests rarely simulate long ledger-time gaps (tens or hundreds of thousands of ledgers) interleaved with contract calls.
2. `soroban-env-host` in `Recording` test mode silently auto-restores expired persistent entries during `get`/`set` calls, masking archival failures that would happen on-chain.

## Solution We Offer

TTLGuard combines static analysis, declarative invariant specs, ledger-time fuzzing, and live RPC inspection:

1. **Static TTL Analyzer (`ttlguard-analyzer`)** — Parses contract ASTs with `syn` and flags three diagnostic rule IDs:
   - `PersistentWriteWithoutExtendTtl` (Error): persistent key written without `extend_ttl` on that path.
   - `PersistentReadBeforeTtlCheck` (Error): persistent key read before its TTL is extended/checked on a mutating path.
   - `DynamicStorageKeyUncovered` (Warning): dynamic key that cannot be resolved statically and must be exercised by the fuzzer.
2. **YAML Invariant Spec & Repro Generator (`ttlguard-spec`)** — Validates storage classes and compiles time-scoped invariants (for example: `funds_conserved`, `no_stranded_funds`, `release_gated_by_approval` in [specs/escrow.yaml](file:///home/kingofpirates/Desktop/daksh/specs/escrow.yaml)) and emits standalone `.rs` reproduction tests.
3. **Ledger-Time Fuzzer & Shrinker (`ttlguard-harness`)** — Interleaves contract calls with `LedgerAdvance`, `ArchivalEvent`, and `RestoreOp`, inspects `env.host().get_stored_entries()` directly to detect true `live_until_ledger < current_sequence` archival, and delta-minimizes counterexamples.
4. **Live Deployed Contract Check (`ttlguard check-deployed`)** — Queries Soroban RPC (`getLatestLedger`, `getLedgerEntries`) for any deployed `--contract-id <CONTRACT_ID>` to verify live instance/WASM TTLs against a configurable `--warn-threshold`.

## Proofs & Verification

- **Static Analysis Proof:** Running `ttlguard analyze` against [contracts/escrow-buggy/src/lib.rs](file:///home/kingofpirates/Desktop/daksh/contracts/escrow-buggy/src/lib.rs) flags 3 errors (`PersistentWriteWithoutExtendTtl` in `deposit` at line 90 and `refund` at line 182; `PersistentReadBeforeTtlCheck` in `refund` at line 170). Running against [contracts/escrow/src/lib.rs](file:///home/kingofpirates/Desktop/daksh/contracts/escrow/src/lib.rs) reports 0 errors.
- **500,000-Ledger Clean Pass Proof:** [reports/clean_report.md](file:///home/kingofpirates/Desktop/daksh/reports/clean_report.md) ([JSON](file:///home/kingofpirates/Desktop/daksh/reports/clean_report.json)) — 64 fuzz cases executed across 500,000 simulated ledgers with 0 static findings and 0 invariant violations.
- **Buggy Violation & Shrunk Reproduction Proof:** [reports/buggy_report.md](file:///home/kingofpirates/Desktop/daksh/reports/buggy_report.md) ([JSON](file:///home/kingofpirates/Desktop/daksh/reports/buggy_report.json)) and [reports/buggy_repro.rs](file:///home/kingofpirates/Desktop/daksh/reports/buggy_repro.rs) — minimal counterexample violating `no_stranded_funds` on `Escrow(3)`: `deposit(id=3, amount=9688, deadline=+1539 ledgers)` at ledger `100`, followed by `advance_ledgers(+19803 ledgers)` to ledger `19903`, archiving `Escrow(3)` and stranding `9688` held funds.
- **Workspace Test Suite Proof:** `cargo test --workspace` passes all 5 integration tests (`analyzer_tests`: 2 passed, `harness_tests`: 2 passed including `clean_escrow_passes_500k_ledgers` and `buggy_escrow_finds_and_shrinks_violation`, `spec_tests`: 1 passed).

## Workflow

TTLGuard verifies Soroban contracts through a four-stage pipeline, which also runs automatically in CI via [ci.yml](file:///home/kingofpirates/Desktop/daksh/.github/workflows/ci.yml) on every push and pull request to `master`/`main`:

```mermaid
flowchart LR
    A["Contract Source (.rs)"] --> B["1. Static TTL Analyzer\n(ttlguard analyze --ci)"]
    C["Invariant Spec (.yaml)"] --> D["2. Spec Validator\n(ttlguard validate)"]
    B --> D
    D --> E["3. Ledger-Time Fuzzer & Shrinker\n(ttlguard fuzz)"]
    E --> F["4. Reports & Repro Tests\n(.md / .json / _repro.rs)"]
    G["Deployed Contract ID"] --> H["Live RPC TTL Check\n(ttlguard check-deployed)"]
```

1. **Workspace Tests:** `cargo test --workspace` runs unit and integration tests across the analyzer, spec compiler, and fuzzer harness.
2. **Static Analysis:** `ttlguard analyze <contract> --ci` parses contract ASTs and fails on unextended persistent writes or reads.
3. **Spec Validation:** `ttlguard validate <contract> <spec.yaml>` ensures all declared storage keys and time-scoped invariants match the contract.
4. **Ledger-Time Fuzzing:** `ttlguard fuzz` interleaves contract calls with large ledger advances, detects `live_until_ledger < current_sequence` archival via `env.host().get_stored_entries()`, shrinks counterexamples, and writes `.md`, `.json`, and `.rs` reproduction outputs.

## Program Structure

```text
.
├── .github/workflows/
│   └── ci.yml                  # GitHub Actions CI (tests, analyze, validate, 500k fuzz)
├── contracts/
│   ├── escrow/                 # Clean Trustless Work escrow contract (500k-ledger pass)
│   │   └── src/
│   │       ├── lib.rs
│   │       └── types.rs
│   └── escrow-buggy/           # Planted-bug escrow contract missing extend_ttl calls
│       └── src/lib.rs
├── crates/
│   ├── ttlguard-analyzer/      # syn-based AST static analyzer & TTL rule checks
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── visitor.rs
│   │       ├── checks.rs
│   │       └── types.rs
│   ├── ttlguard-spec/          # YAML invariant parser, validator & .rs repro generator
│   │   └── src/
│   │       ├── lib.rs
│   │       └── repro.rs
│   ├── ttlguard-harness/       # proptest ledger-time fuzzer, archival detector & shrinker
│   │   └── src/
│   │       ├── lib.rs
│   │       ├── events.rs
│   │       └── executor.rs
│   ├── ttlguard-report/        # Markdown & JSON report formatter
│   │   └── src/lib.rs
│   └── ttlguard-cli/           # CLI entrypoint (analyze, validate, fuzz, demo, check-deployed)
│       └── src/
│           ├── main.rs
│           └── deployed.rs
├── specs/
│   └── escrow.yaml             # Declarative storage & invariant specification
├── reports/                    # Sample clean/buggy reports and shrunk repro test
├── docs/
│   └── architecture.md         # Detailed architecture notes
├── scripts/
│   └── demo.sh                 # End-to-end demo script
└── LICENSE                     # MIT License
```

## Architecture Diagram

```mermaid
flowchart TB
    CLI["ttlguard-cli\n(analyze | validate | fuzz | demo | check-deployed)"]

    subgraph Core["TTLGuard Core Crates"]
        Analyzer["ttlguard-analyzer\n(syn AST visitor + TTL checks)"]
        Spec["ttlguard-spec\n(YAML parser, validator & repro.rs)"]
        Harness["ttlguard-harness\n(proptest fuzzer, executor & shrinker)"]
        Report["ttlguard-report\n(Markdown & JSON formatter)"]
    end

    subgraph Inputs["Inputs"]
        Contracts["Soroban Contracts\n(contracts/escrow, escrow-buggy)"]
        YamlSpec["Invariant Spec\n(specs/escrow.yaml)"]
    end

    subgraph Runtime["Execution & RPC"]
        Host["soroban-env-host\n(get_stored_entries() TTL inspection)"]
        RPC["Soroban Live RPC\n(getLatestLedger / getLedgerEntries)"]
    end

    subgraph Outputs["Artifacts"]
        OutFiles["reports/*_report.md, .json, _repro.rs"]
    end

    Contracts --> Analyzer
    YamlSpec --> Spec
    Analyzer --> Spec
    CLI --> Analyzer
    CLI --> Spec
    CLI --> Harness
    CLI --> RPC
    Spec --> Harness
    Harness <--> Host
    Harness --> Report
    Report --> OutFiles
    Spec --> OutFiles
```

## Real-World Examples

### 1. Inspecting a Live Stellar Mainnet Contract (`check-deployed`)

Query live on-chain instance and WASM code TTLs for any deployed Soroban contract on Stellar Mainnet or Testnet — for example, the **Soroswap Router** on Stellar Mainnet (`CAG5LRYQ5JVEUI5TEID72EYOVX44TTUJT5BQR2J6J77FH65PCCFAJDDH`):

```bash
cargo run -p ttlguard-cli -- check-deployed \
  --contract-id CAG5LRYQ5JVEUI5TEID72EYOVX44TTUJT5BQR2J6J77FH65PCCFAJDDH \
  --rpc-url https://mainnet.sorobanrpc.com \
  --warn-threshold 100000 \
  --ci
```

Observed live output:

```text
TTLGuard Deployed Contract Check
  Contract ID:    CAG5LRYQ5JVEUI5TEID72EYOVX44TTUJT5BQR2J6J77FH65PCCFAJDDH
  RPC URL:        https://mainnet.sorobanrpc.com
  Latest Ledger:  66072730
  Instance TTL:   1182520 ledgers (~68.4 days, liveUntil=67255250) [OK]
  WASM Code TTL:  1182520 ledgers (~68.4 days, liveUntil=67255250) [OK]
```

Pass `--ci` to exit non-zero in CI/CD or cron monitoring whenever a deployed contract's TTL drops below `--warn-threshold`.

### 2. Auditing a Trustless Work Escrow Contract Across 500,000 Ledgers

Run static TTL analysis, spec validation, and ledger-time fuzzing against a real-world milestone/approval escrow contract ([contracts/escrow/src/lib.rs](file:///home/kingofpirates/Desktop/daksh/contracts/escrow/src/lib.rs)) and its unextended counterpart ([contracts/escrow-buggy/src/lib.rs](file:///home/kingofpirates/Desktop/daksh/contracts/escrow-buggy/src/lib.rs)):

```bash
# Static TTL check in CI mode (exits non-zero if any persistent read/write lacks extend_ttl)
cargo run -p ttlguard-cli -- analyze contracts/escrow/src/lib.rs --ci

# Validate storage classes and time-scoped invariants against the contract AST
cargo run -p ttlguard-cli -- validate contracts/escrow/src/lib.rs specs/escrow.yaml

# Fuzz across 500,000 simulated ledgers (~29 days of Stellar mainnet ledger time)
cargo run -p ttlguard-cli -- fuzz \
  --contract clean \
  --source contracts/escrow/src/lib.rs \
  --spec specs/escrow.yaml \
  --cases 64 \
  --max-advance 500000
```

## Quickstart

Run static TTL analysis on any Soroban contract:

```bash
cargo run -p ttlguard-cli -- analyze <path/to/contract.rs> --ci
```

Run the fuzzer with Markdown, JSON, and standalone `.rs` reproduction test outputs:

```bash
cargo run -p ttlguard-cli -- fuzz --contract buggy --out-md reports/buggy_report.md --out-json reports/buggy_report.json --repro-out reports/buggy_repro.rs
```

Run all workspace tests:

```bash
cargo test --workspace
```

## Limitations

- **Dynamic storage keys:** Static analysis cannot resolve keys constructed dynamically at runtime; TTLGuard emits a warning for dynamic keys and relies on the ledger-time fuzzer to exercise them.
- **Soroban `testutils` archival:** `soroban-env-host` in `Recording` mode silently auto-restores expired persistent entries during `get`/`set` calls. TTLGuard bypasses this by inspecting `env.host().get_stored_entries()` directly to detect true `live_until_ledger < current_sequence` archival events.
