#!/usr/bin/env bash
# scripts/roadmap-lint.sh — valida o formato do docs/ROADMAP.md (INF-02).
# Falha em: estados inválidos, IDs duplicados, deps inexistentes, cancelados
# sem motivo/destino e tarefas [x] sem aceite.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT"

ROADMAP="${FW_ROADMAP:-docs/ROADMAP.md}"
[ -f "$ROADMAP" ] || { echo "roadmap-lint: $ROADMAP not found" >&2; exit 1; }

awk '
function trim(s) {
  sub(/^[[:space:]]+/, "", s)
  sub(/[[:space:]]+$/, "", s)
  return s
}
function add_error(msg) { errors[++ne] = msg }
BEGIN {
  for (i = 0; i <= 4; i++) known["G" i] = 1
  known["INF"] = 1
  known["HW"] = 1
  known["W11"] = 1
  known["M7-W"] = 1
}

/^##+ M[0-9]+(-W)? — / {
  header = $0
  sub(/^##+ /, "", header)
  split(header, parts, " — ")
  known[parts[1]] = 1
  next
}

/^- \[/ {
  if (!match($0, /^- \[[^]]*\]/)) {
    add_error("linha " NR ": marcação de estado inválida: " $0)
    next
  }
  marker = substr($0, 4, RLENGTH - 4)
  rest = substr($0, RLENGTH + 2)
  m = substr(marker, 1, 1)
  if (m == "") m = " "
  if (m != " " && m != "x" && m != "~" && m != "!" && m != "-") {
    add_error("linha " NR ": estado inventado \"" marker "\": " $0)
  }

  n = split(rest, fields, " · ")
  id = trim(fields[1])
  if (id !~ /^[A-Z][A-Z0-9-]*-[0-9]+$/) {
    add_error("linha " NR ": ID invalido \"" id "\"")
  }
  if (seen[id]++) {
    add_error("linha " NR ": ID duplicado: " id)
  }

  ids[++nt] = id
  mark[id] = m
  markers[id] = marker
  lines[id] = $0
  line_no[id] = NR
  deps[id] = (n >= 3 ? trim(fields[3]) : "")
  acceptance[id] = (n >= 4 ? trim(fields[4]) : "")
  next
}

END {
  # Conhecer todos os IDs antes de validar deps (deps podem apontar para frente).
  for (i = 1; i <= nt; i++) known[ids[i]] = 1

  for (i = 1; i <= nt; i++) {
    id = ids[i]
    m = mark[id]
    line = lines[id]

    if (m == "~" && markers[id] !~ /^~ @[A-Za-z0-9_-]+ [0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]$/) {
      add_error("linha " line_no[id] ": claim [~] sem @id e AAAA-MM-DD: " line)
    }
    # O motivo pode vir depois do marcador (- [!] motivo · ...) ou no campo aceite.
    if (m == "!" && length(markers[id]) < 2 && acceptance[id] == "") {
      add_error("linha " line_no[id] ": bloqueio [!] sem motivo: " line)
    }
    if (m == "-") {
      if (index(line, "→") == 0) {
        add_error("linha " line_no[id] ": cancelado [-] sem destino (→): " line)
      } else if (tolower(line) !~ /cancelad|adiad|motivo/) {
        add_error("linha " line_no[id] ": cancelado [-] sem motivo: " line)
      } else {
        tail = substr(line, index(line, "→") + 1)
        if (!match(tail, /[A-Z][A-Z0-9-]*-[0-9]+/)) {
          add_error("linha " line_no[id] ": cancelado [-] sem ID de destino: " line)
        } else {
          target = substr(tail, RSTART, RLENGTH)
          if (!(target in known)) {
            add_error("linha " line_no[id] ": destino inexistente " target ": " line)
          }
        }
      }
    }
    if (m == "x" && id !~ /^HW-/ && (acceptance[id] == "" || acceptance[id] == "...")) {
      add_error("linha " line_no[id] ": tarefa [x] sem aceite: " line)
    }

    nd = split(deps[id], dep, ",")
    for (j = 1; j <= nd; j++) {
      d = trim(dep[j])
      if (d == "" || d == "—") continue
      if (d in known) continue
      # Expressões literais usadas no ROADMAP ("todos W11", "todos os anteriores").
      if (d ~ /^todos/) continue
      add_error("linha " line_no[id] ": dep inexistente \"" d "\" em " id)
    }
  }

  if (ne > 0) {
    print "roadmap-lint: " ne " erro(s):" > "/dev/stderr"
    for (i = 1; i <= ne; i++) print "  ✗ " errors[i] > "/dev/stderr"
    exit 1
  }
  printf "roadmap-lint: OK (%d tarefas)\n", nt
}
' "$ROADMAP"
