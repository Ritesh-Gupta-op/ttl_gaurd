# TTLGuard

**Soroban state expires. TTLGuard tests your contract's invariants across ledger time, so funds don't disappear between deploy and refund.**

TTLGuard is an expiry-aware invariant testing toolchain for Soroban smart contracts (`soroban-sdk` 30.1.0).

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

## Workspace Layout

- [crates/ttlguard-analyzer](file:///home/kingofpirates/Desktop/daksh/crates/ttlguard-analyzer/src/lib.rs) — `syn`-based static TTL analyzer flagging persistent keys written without `extend_ttl` or read before TTL extension.
- [crates/ttlguard-spec](file:///home/kingofpirates/Desktop/daksh/crates/ttlguard-spec/src/lib.rs) — YAML invariant spec parser, validator against analyzer output, time-scope compiler (`any`, `advance N ledgers`, `after <event>`), and standalone `.rs` reproduction test generator.
- [crates/ttlguard-harness](file:///home/kingofpirates/Desktop/daksh/crates/ttlguard-harness/src/lib.rs) — `proptest` ledger-time fuzzer, raw-host archival detector (`env.host().get_stored_entries()`), invariant checker, and delta-minimizing shrinker.
- [crates/ttlguard-report](file:///home/kingofpirates/Desktop/daksh/crates/ttlguard-report/src/lib.rs) — Markdown and JSON violation report generator.
- [crates/ttlguard-cli](file:///home/kingofpirates/Desktop/daksh/crates/ttlguard-cli/src/main.rs) — `ttlguard` CLI (`analyze`, `validate`, `fuzz`, `demo`).
- [contracts/escrow](file:///home/kingofpirates/Desktop/daksh/contracts/escrow/src/lib.rs) — Clean Trustless Work escrow contract passing across 500,000 simulated ledgers.
- [contracts/escrow-buggy](file:///home/kingofpirates/Desktop/daksh/contracts/escrow-buggy/src/lib.rs) — Planted-bug escrow contract missing TTL extensions on `deposit` and `refund`.
- [specs/escrow.yaml](file:///home/kingofpirates/Desktop/daksh/specs/escrow.yaml) — YAML invariant spec for the escrow contract.

## Quickstart

Run the 4-step demo (clean 500k-ledger pass -> static analysis -> fuzzer + shrinker -> fix verification):

```bash
cargo run -p ttlguard-cli -- demo
```

Run static TTL analysis (with `--ci` to exit non-zero on errors):

```bash
cargo run -p ttlguard-cli -- analyze contracts/escrow-buggy/src/lib.rs --ci
cargo run -p ttlguard-cli -- analyze contracts/escrow/src/lib.rs --ci
```

Validate the YAML spec against a contract:

```bash
cargo run -p ttlguard-cli -- validate contracts/escrow/src/lib.rs specs/escrow.yaml
```

Run the fuzzer directly with Markdown/JSON/repro outputs:

```bash
cargo run -p ttlguard-cli -- fuzz --contract buggy --out-md reports/buggy_report.md --out-json reports/buggy_report.json --repro-out reports/buggy_repro.rs
```

Run all tests:

```bash
cargo test --workspace
```

## Limitations

- **Dynamic storage keys:** Static analysis cannot resolve keys constructed dynamically at runtime; TTLGuard emits a warning for dynamic keys and relies on the ledger-time fuzzer to exercise them.
- **Soroban `testutils` archival:** `soroban-env-host` in `Recording` mode silently auto-restores expired persistent entries during `get`/`set` calls. TTLGuard bypasses this by inspecting `env.host().get_stored_entries()` directly to detect true `live_until_ledger < current_sequence` archival events.
