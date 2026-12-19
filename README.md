# TTLGuard

**Soroban state expires. TTLGuard tests your contract's invariants across ledger time, so funds don't disappear between deploy and refund.**

TTLGuard is an expiry-aware invariant testing toolchain for Soroban smart contracts (`soroban-sdk` 30.1.0).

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
