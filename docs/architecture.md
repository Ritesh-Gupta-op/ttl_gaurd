# TTLGuard Architecture

TTLGuard tests Soroban smart contract invariants across simulated ledger time, including persistent entry expiry, archival, and restoration.

## Components

1. **Static TTL Analyzer (`ttlguard-analyzer`)**
   - Uses `syn` AST traversal (`visitor.rs`) to extract `DataKey` variants, `persistent()`/`instance()`/`temporary()` access sites, and `extend_ttl` calls.
   - Flags `PersistentWriteWithoutExtendTtl`, `PersistentReadBeforeTtlCheck`, and `DynamicStorageKeyUncovered` (`checks.rs`).

2. **YAML Spec Compiler & Repro Generator (`ttlguard-spec`)**
   - Validates `specs/*.yaml` storage classes against analyzer output and parses time scopes (`any`, `advance N ledgers`, `after <event>`).
   - Emits standalone `.rs` reproduction tests (`repro.rs`) from shrunk failure traces.

3. **Ledger-Time Fuzzer & Shrinker (`ttlguard-harness`)**
   - Interleaves contract calls, `LedgerAdvance`, `ArchivalEvent`, and `RestoreOp` (`events.rs`).
   - Bypasses `soroban-env-host` `Recording`-mode auto-restore by inspecting `env.host().get_stored_entries()` directly (`executor.rs`).
   - Delta-minimizes failing sequences to minimal reproductions (`lib.rs`).

4. **Report Generator & CLI (`ttlguard-report`, `ttlguard-cli`)**
   - Produces Markdown and JSON violation reports and provides `analyze`, `validate`, `fuzz`, and `demo` subcommands.
