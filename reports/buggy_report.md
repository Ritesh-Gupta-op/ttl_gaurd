# TTLGuard Report: `escrow` (buggy)

**Status:** FAILED (1 invariant violation(s) found)

## Run Summary

- **Fuzz cases executed:** 2
- **Max simulated ledger advance:** 100000 ledgers
- **Static TTL findings:** 3 (3 error(s))

## Static TTL Analysis

- **[ERROR]** `deposit` (line 90, key `Escrow (id)`): Persistent key `Escrow (id)` is written in `deposit` (line 90) without any `extend_ttl` call on this path.
  - *Fix:* Call `env.storage().persistent().extend_ttl(&DataKey::Escrow (id), threshold, extend_to)` in `deposit`.
- **[ERROR]** `refund` (line 182, key `Escrow (id)`): Persistent key `Escrow (id)` is written in `refund` (line 182) without any `extend_ttl` call on this path.
  - *Fix:* Call `env.storage().persistent().extend_ttl(&DataKey::Escrow (id), threshold, extend_to)` in `refund`.
- **[ERROR]** `refund` (line 170, key `Escrow (id)`): Persistent key `Escrow (id)` is read in `refund` (line 170) before its TTL is extended/checked.
  - *Fix:* Extend TTL for `Escrow (id)` before reading or ensure TTL is extended on every state-transition path.

## Invariant Violations

### Violation 1: `no_stranded_funds`

- **Time scope:** `advance 500000 ledgers`
- **Failure reason:** Escrow(3) with 9355 held funds was archived after 27099 ledgers, stranding funds past deadline
- **Ledger gap causing failure:** `27099` ledgers
- **Storage entries affected:** `Escrow(3)`
- **Reproduction test:** `reports/buggy_repro.rs`

**Minimal failing sequence:**

1. `[ledger 100]` **ContractCall::deposit** — deposit(id=3, amount=9355, deadline=+3752 ledgers)
2. `[ledger 27199]` **LedgerAdvance** — advance_ledgers(+27099 ledgers)
2. `[ledger 27199]` **ArchivalEvent** — Escrow(3) expired and archived (TTL exhausted at ledger 27199)

