#!/usr/bin/env bash
# scripts/test-roadmap-lint.sh — testes de regressão do roadmap-lint (INF-02).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

cat > "$TMP/valid.md" <<'EOF'
## Gates
- **G0** arquitetura congelada · — · ...

## INF — Infra
- [ ] INF-01 · tarefa pendente · — · aceite
- [ ] INF-02 · deps livres · todos os anteriores · aceite

## M0 — Fundações
- [x] M0-01 · concluída · G0 · aceite

## M1 — Core
- [~ @opencode 2026-11-27] M1-01 · em andamento · M0-01 · aceite
- [!] M1-02 · bloqueada com motivo · M0-01 · aceite
- [-] M1-03 · cancelada · M0-01 · cancelado pelo usuário; **adiado → M9-08**

## M9 — Endurecimento
- [ ] M9-08 · destino do cancelamento · — · aceite

## HW — Dívida de verificação
- [ ] HW-01 · confirmar em hardware
EOF

assert_ok() {
  local fixture="$1"
  if ! output="$(FW_ROADMAP="$fixture" scripts/roadmap-lint.sh 2>&1)"; then
    echo "✗ test-roadmap-lint: $fixture deveria passar" >&2
    printf '%s\n' "$output" >&2
    exit 1
  fi
}

assert_fail() {
  local fixture="$1" expected="$2" output
  if output="$(FW_ROADMAP="$fixture" scripts/roadmap-lint.sh 2>&1)"; then
    echo "✗ test-roadmap-lint: $fixture deveria falhar" >&2
    printf '%s\n' "$output" >&2
    exit 1
  fi
  if ! printf '%s' "$output" | grep -Fq "$expected"; then
    echo "✗ test-roadmap-lint: erro esperado '$expected' não apareceu em $fixture" >&2
    printf '%s\n' "$output" >&2
    exit 1
  fi
}

assert_ok "$TMP/valid.md"
assert_ok docs/ROADMAP.md

sed 's/^- \[ \] INF-01 /- [?] INF-01 /' "$TMP/valid.md" > "$TMP/bad-state.md"
assert_fail "$TMP/bad-state.md" 'estado inventado'

sed 's/^- \[ \] INF-01 /- [~ opencode 2026-11-27] INF-01 /' "$TMP/valid.md" > "$TMP/bad-claim.md"
assert_fail "$TMP/bad-claim.md" 'claim [~] sem'

{ cat "$TMP/valid.md"; echo '- [ ] INF-01 · ID repetido · — · aceite'; } > "$TMP/duplicate.md"
assert_fail "$TMP/duplicate.md" 'ID duplicado'

sed 's/^- \[ \] INF-01 · tarefa pendente · — /- [ ] INF-01 · tarefa pendente · M9-99 /' \
  "$TMP/valid.md" > "$TMP/bad-dep.md"
assert_fail "$TMP/bad-dep.md" 'dep inexistente'

{ cat "$TMP/valid.md"; echo '- [-] INF-02 · cancelada sem destino · — · cancelado pelo usuário'; } > "$TMP/no-target.md"
assert_fail "$TMP/no-target.md" 'sem destino'

{ cat "$TMP/valid.md"; echo '- [x] INF-03 · sem aceite · — ·    '; } > "$TMP/no-acceptance.md"
assert_fail "$TMP/no-acceptance.md" 'sem aceite'

echo "test-roadmap-lint.sh: OK"
