#!/usr/bin/env bash
set -euo pipefail

echo "=== 1. Clean Escrow (500,000 simulated ledgers) ==="
cargo run -p ttlguard-cli -- fuzz \
  --contract clean \
  --source contracts/escrow/src/lib.rs \
  --spec specs/escrow.yaml \
  --cases 64 \
  --max-advance 500000

echo ""
echo "=== 2. Static TTL Analyzer (planted-bug escrow) ==="
cargo run -p ttlguard-cli -- analyze contracts/escrow-buggy/src/lib.rs || true

echo ""
echo "=== 3. Fuzzer + Shrinker (planted-bug escrow) ==="
cargo run -p ttlguard-cli -- fuzz \
  --contract buggy \
  --source contracts/escrow-buggy/src/lib.rs \
  --spec specs/escrow.yaml \
  --cases 64 \
  --max-advance 100000 \
  --out-md reports/buggy_report.md \
  --out-json reports/buggy_report.json \
  --repro-out reports/buggy_repro.rs || true

echo ""
echo "=== 4. Rerun Clean Escrow ==="
cargo run -p ttlguard-cli -- demo
