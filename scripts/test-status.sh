#!/usr/bin/env bash
# scripts/test-status.sh — regression tests for scripts/status.sh (INF-01).
# Uses synthetic ROADMAP/ADR fixtures so the assertions do not depend on the
# current state of the real ROADMAP.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
mkdir -p "$TMP/adr"

cat > "$TMP/adr/ADR-001-final.md" <<'EOF'
# ADR-001 — Processo do shell (aceita)
- **Status:** aceita (revisão final em M0-10)
EOF
cat > "$TMP/adr/ADR-002-aberta.md" <<'EOF'
# ADR-002 — GPU (rascunho)
- **Status:** rascunho (aguarda decisão)
EOF

write_roadmap() {
  local hw02="$1" out="$2"
  cat > "$out" <<EOF
## Gates
- **G0** arquitetura congelada · — · ...
- **G1** compositor usável: M1+M2+M3 **e HW-01..HW-08 concluídos** · — · ...
- **G2** north-star em hardware · — · ...

## INF — Infra
- [ ] INF-01 · primeira pendente · — · ...
- [ ] INF-02 · depende de INF-01 · INF-01 · ...
- [~ @opencode 2026-11-27] INF-03 · em andamento · — · ...
- [!] INF-04 · bloqueada com motivo · — · ...
- [-] INF-05 · cancelada/adiada · — · ...

## M0 — Fundações
- [x] M0-01 · concluída · — · ...

## M1 — Core
- [x] M1-01 · concluída · — · ...
- [-] M1-02 · cancelada → M9-08 · — · ...

## M2 — IPC
- [x] M2-01 · concluída · — · ...

## M3 — Shell
- [x] M3-01 · concluída · — · ...

## HW — Dívida de verificação
- [x] HW-01 · confirmada · — · ...
- [$hw02] HW-02 · pendente ou confirmada · — · ...
- [x] HW-03 · confirmada · — · ...
- [x] HW-04 · confirmada · — · ...
- [x] HW-05 · confirmada · — · ...
- [x] HW-06 · confirmada · — · ...
- [x] HW-07 · confirmada · — · ...
- [x] HW-08 · confirmada · — · ...
EOF
}

assert_contains() {
  local file="$1" text="$2"
  if ! grep -Fq -- "$text" "$file"; then
    echo "✗ test-status: '$text' não encontrado em $file" >&2
    grep -F -- '- **' "$file" >&2 || true
    exit 1
  fi
}

assert_not_contains() {
  local file="$1" text="$2"
  if grep -Fq -- "$text" "$file"; then
    echo "✗ test-status: '$text' não deveria estar em $file" >&2
    grep -F -- '- **' "$file" >&2 || true
    exit 1
  fi
}

write_roadmap ' ' "$TMP/roadmap-a.md"
FW_ROADMAP="$TMP/roadmap-a.md" FW_STATUS="$TMP/status-a.md" FW_ADR_DIR="$TMP/adr" \
  scripts/status.sh > /dev/null
assert_contains "$TMP/status-a.md" '**Gate atual:** G1'
assert_contains "$TMP/status-a.md" '**Próxima tarefa sugerida:** INF-01'
assert_contains "$TMP/status-a.md" '**Em andamento:** INF-03'
assert_contains "$TMP/status-a.md" '**Bloqueios:** INF-04'
assert_not_contains "$TMP/status-a.md" 'INF-05'
assert_contains "$TMP/status-a.md" '**Decisões abertas:** ADR-002 (rascunho (aguarda decisão))'
assert_not_contains "$TMP/status-a.md" 'ADR-001'
assert_contains "$TMP/status-a.md" '**Verificação em hardware pendente:** 1 item(ns) — HW-02'

# Com HW-01..HW-08 concluídos, G1 deixa de ser o gate atual.
write_roadmap 'x' "$TMP/roadmap-b.md"
FW_ROADMAP="$TMP/roadmap-b.md" FW_STATUS="$TMP/status-b.md" FW_ADR_DIR="$TMP/adr" \
  scripts/status.sh > /dev/null
assert_contains "$TMP/status-b.md" '**Gate atual:** G2'
assert_not_contains "$TMP/status-b.md" '**Gate atual:** G1'
assert_contains "$TMP/status-b.md" '**Verificação em hardware pendente:** nenhuma'

# No repositório real: ADRs finais não aparecem como decisões abertas.
FW_STATUS="$TMP/status-real.md" scripts/status.sh > /dev/null
assert_contains "$TMP/status-real.md" '**Verificação em hardware pendente:**'
assert_not_contains "$TMP/status-real.md" 'ADR-001 (modelo de processo do WebKit)'
assert_not_contains "$TMP/status-real.md" 'ADR-003 (sincronização de geometria)'
assert_not_contains "$TMP/status-real.md" 'ADR-004 (input/holes)'

echo "test-status.sh: OK"
