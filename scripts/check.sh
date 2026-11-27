#!/usr/bin/env bash
# scripts/check.sh — full project check (fmt, clippy, tests Rust, typecheck + tests JS)
# Exit on first failure.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT"

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
BLUE='\033[0;34m'
NC='\033[0m' # No Color

step() {
  echo -e "\n${BLUE}▸ $1${NC}"
}

ok() {
  echo -e "${GREEN}✓ $1${NC}"
}

fail() {
  echo -e "${RED}✗ $1${NC}"
  exit 1
}

# ── Repo ──────────────────────────────────────────────

step "Repo: status.sh (regressão INF-01)"
scripts/test-status.sh || fail "status.sh regression failed"
ok "status.sh"

step "Repo: roadmap-lint (INF-02)"
scripts/roadmap-lint.sh || fail "roadmap lint failed"
scripts/test-roadmap-lint.sh || fail "roadmap lint regression failed"
ok "roadmap-lint"

# ── Rust ──────────────────────────────────────────────

step "Rust: cargo fmt --check"
cargo fmt --all -- --check || fail "cargo fmt found formatting issues"
ok "fmt"

step "Rust: cargo clippy -D warnings"
cargo clippy --workspace --all-targets -- -D warnings || fail "clippy found warnings"
ok "clippy"

step "Rust: cargo test"
cargo test --workspace || fail "Rust tests failed"
ok "tests"

step "Rust: generated TS types are up to date"
if ! git diff --quiet HEAD -- packages/core/src/generated; then
  git diff HEAD -- packages/core/src/generated
  fail "generated TS types are stale; run 'cargo test -p fw-ipc' and commit packages/core/src/generated"
fi
ok "generated types"

# ── JavaScript/TypeScript ─────────────────────────────

if command -v pnpm &>/dev/null; then
  step "JS: pnpm install --frozen-lockfile"
  pnpm install --frozen-lockfile || fail "pnpm lockfile is out of date; run pnpm install"
  ok "install"

  step "JS: typecheck"
  pnpm run typecheck || fail "TypeScript typecheck failed"
  ok "typecheck"

  step "JS: build (for tests)"
  pnpm -r run build || fail "TypeScript build failed"
  ok "build"

  step "Repo: north-star conformance (M4-10)"
  scripts/conformance.sh || fail "north-star conformance failed"
  ok "conformance"

  step "JS: test"
  pnpm run test || fail "JS tests failed"
  ok "test"
else
  echo -e "${RED}⚠ pnpm not found — skipping JS checks${NC}"
  echo "Install pnpm: npm install -g pnpm"
  fail "pnpm is required"
fi

# ── Done ──────────────────────────────────────────────
echo -e "\n${GREEN}══════════════════════════════════════${NC}"
echo -e "${GREEN}  All checks passed ✓${NC}"
echo -e "${GREEN}══════════════════════════════════════${NC}"
