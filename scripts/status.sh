#!/usr/bin/env bash
# scripts/status.sh — regenerate docs/STATUS.md from docs/ROADMAP.md.
# The ROADMAP is the single source of truth; never hand-edit STATUS.md.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT"

ROADMAP="${FW_ROADMAP:-docs/ROADMAP.md}"
OUTPUT="${FW_STATUS:-docs/STATUS.md}"
ADR_DIR="${FW_ADR_DIR:-docs/adr}"
[ -f "$ROADMAP" ] || { echo "status.sh: $ROADMAP not found" >&2; exit 1; }

TMP="$(mktemp)"
trap 'rm -f "$TMP"' EXIT

# Emit PHASE/GATE/TASK records (tab-separated) from the ROADMAP.
awk -F ' · ' '
/^##+ M[0-9]+(-W)? — / {
  line = $0
  sub(/^##+ /, "", line)
  split(line, parts, " — ")
  phases[++nphases] = parts[1]
  phase_name[parts[1]] = parts[2]
  next
}

/^- \[/ {
  n = split($0, parts, "] ")
  state = parts[1]
  sub(/^- \[/, "", state)
  split(parts[2], fields, " · ")
  id = fields[1]
  phase = id
  sub(/-[0-9]+$/, "", phase)
  if (phase == "W11") phase = "M7-W"
  ids[++ntasks] = id
  mark[id] = substr(state, 1, 1)
  # "[ ]" yields a single space; treat it as pending (otherwise substr is empty).
  if (mark[id] == "") mark[id] = " "
  # "[- ...]" is resolved (cancelado/adiado): it must not block a phase/gate
  # nor appear as pending. "[! ...]" stays blocked and is reported separately.
  if (mark[id] == "-") mark[id] = "x"
  state_full[id] = state
  phase_of[id] = phase
  deps_of[id] = fields[3]
  next
}

/^- \*\*G[0-9]\*\*/ {
  n = split($0, chunks, " · ")
  for (i = 1; i <= n; i++) {
    gid = chunks[i]
    if (gid !~ /\*\*G[0-9]\*\*/) continue
    sub(/^[[:space:]]*-[ ]*/, "", gid)
    sub(/^[[:space:]]*\*\*/, "", gid)
    sub(/\*\*.*/, "", gid)
    desc = chunks[i]
    sub(/^.*\*\* /, "", desc)
    gates[++ngates] = gid
    gate_desc[gid] = desc
  }
  next
}

END {
  for (i = 1; i <= nphases; i++)
    printf "PHASE\t%s\t%s\n", phases[i], phase_name[phases[i]]
  for (i = 1; i <= ngates; i++)
    printf "GATE\t%s\t%s\n", gates[i], gate_desc[gates[i]]
  for (i = 1; i <= ntasks; i++)
    printf "TASK\t%s\t%s\t%s\t%s\t%s\n", ids[i], mark[ids[i]], state_full[ids[i]], phase_of[ids[i]], deps_of[ids[i]]
}
' "$ROADMAP" > "$TMP"

declare -A MARK STATE PHASE DEPS PHASE_NAME GATE_DESC
PHASES=()
GATES=()
TASKS=()

while IFS=$'\t' read -r kind a b c d e; do
  case "$kind" in
    PHASE) PHASES+=("$a"); PHASE_NAME[$a]="$b" ;;
    GATE)  GATES+=("$a"); GATE_DESC[$a]="$b" ;;
    TASK)  TASKS+=("$a"); MARK[$a]="$b"; STATE[$a]="$c"; PHASE[$a]="$d"; DEPS[$a]="$e" ;;
  esac
done < "$TMP"

phase_done() {
  local phase="$1" task found=0
  for task in "${TASKS[@]}"; do
    if [ "${PHASE[$task]}" = "$phase" ]; then
      found=1
      [ "${MARK[$task]}" = "x" ] || return 1
    fi
  done
  [ "$found" -eq 1 ]
}

gate_done() {
  local gate="$1" groups need_hw=0 phase n
  case "$gate" in
    G0) groups="M0" ;;
    G1) groups="M1 M2 M3"; need_hw=1 ;;
    G2) groups="M4 M5" ;;
    G3) groups="M7 M7-W" ;;
    G4) groups="M6 M7 M7-W M8 M9" ;;
    *) return 1 ;;
  esac
  # G1 also requires the hardware checks HW-01..HW-08 to be confirmed by a human.
  if [ "$need_hw" -eq 1 ]; then
    for n in 01 02 03 04 05 06 07 08; do
      [ "${MARK[HW-$n]:-?}" = "x" ] || return 1
    done
  fi
  for phase in $groups; do
    phase_done "$phase" || return 1
  done
}

deps_done() {
  local id="$1" field="${DEPS[$1]//,/ }" dep
  for dep in $field; do
    case "$dep" in
      "—"|"") continue ;;
      G[0-9]) gate_done "$dep" || return 1 ;;
      W11) phase_done "M7-W" || return 1 ;;
      M[0-9]|M[0-9]-W) phase_done "$dep" || return 1 ;;
      *-*) [ "${MARK[$dep]:-?}" = "x" ] || return 1 ;;
      *) continue ;;
    esac
  done
}

current_phase="concluído (todas as fases)"
current_phase_id=""
for p in "${PHASES[@]}"; do
  if ! phase_done "$p"; then
    current_phase="${p} — ${PHASE_NAME[$p]%% (*}"
    current_phase_id="$p"
    break
  fi
done

strip_md() {
  printf '%s' "$1" | sed -E 's/\*\*//g; s/^[[:space:]]+//'
}

current_gate="todos atingidos"
for g in "${GATES[@]}"; do
  if ! gate_done "$g"; then
    current_gate="${g} ($(strip_md "${GATE_DESC[$g]%% (*}")) — não atingido"
    break
  fi
done

# First eligible task in ROADMAP order (protocolo do AGENTS.md), not merely
# in the current phase — infraestrutura e fases futuras podem ser o caminho crítico.
next_task="nenhuma tarefa elegível"
for t in "${TASKS[@]}"; do
  [ "${MARK[$t]}" = " " ] || continue
  if deps_done "$t"; then
    next_task="$t"
    break
  fi
done

in_progress=()
blocked=()
for t in "${TASKS[@]}"; do
  info="${STATE[$t]:1}"
  info="$(printf '%s' "$info" | sed 's/^[[:space:]]*//')"
  case "${MARK[$t]}" in
    "~") in_progress+=("${t}${info:+ ($info)}") ;;
    "!") blocked+=("${t}${info:+ ($info)}") ;;
  esac
done

# "Decisões abertas" vem do campo Status: dos ADRs. ADRs aceitos/finais não
# são listados como decisão em aberto.
adrs_final=()
adrs_open=()
if [ -d "$ADR_DIR" ]; then
  for f in "$ADR_DIR"/*.md; do
    [ -e "$f" ] || continue
    id="$(basename "$f" .md | grep -oE 'ADR-[0-9]{3}' || true)"
    [ -n "$id" ] || continue
    line="$(grep -im1 -E '^[[:space:]]*([-*][[:space:]]*)?\*{0,2}Status[\*:]*' "$f" || true)"
    value=""
    if [ -n "$line" ]; then
      # Aceita tanto "Status: valor" quanto "**Status:** valor".
      value="$(printf '%s' "$line" | sed -E 's/^[[:space:]]*([-*][[:space:]]*)?\*{0,2}Status[\*:]*[[:space:]]*//I' | sed 's/[[:space:]]*$//')"
    fi
    if printf '%s' "$value" | grep -qiE 'aceit|aprovad|final'; then
      adrs_final+=("$id")
    else
      adrs_open+=("$id (${value:-sem campo Status:})")
    fi
  done
fi
if [ ${#adrs_open[@]} -eq 0 ]; then
  if [ ${#adrs_final[@]} -eq 0 ]; then
    decisions="nenhuma ADR encontrada"
  else
    decisions="nenhuma ADR em aberto (finais: $(printf '%s\n' "${adrs_final[@]}" | sort -u | paste -sd, - | sed 's/,/, /g'))"
  fi
else
  decisions="$(printf '%s\n' "${adrs_open[@]}" | paste -sd, - | sed 's/,/, /g')"
fi

# Verificações em hardware ainda não confirmadas por humano.
hw_pending=()
for t in "${TASKS[@]}"; do
  [ "${PHASE[$t]}" = "HW" ] || continue
  [ "${MARK[$t]}" = "x" ] || hw_pending+=("$t")
done
if [ ${#hw_pending[@]} -eq 0 ]; then
  hardware_pending="nenhuma"
else
  hardware_pending="${#hw_pending[@]} item(ns) — $(printf '%s\n' "${hw_pending[@]}" | paste -sd, - | sed 's/,/, /g')"
fi

hardware="Debian trixie, máquina real — registrar GPU/driver/versões em M0-03"
ADR_ENV="$ADR_DIR/ADR-000-ambiente.md"
if [ -f "$ADR_ENV" ]; then
  field() {
    grep -m1 -F "| $1 |" "$ADR_ENV" | awk -F'|' '{gsub(/^ +| +$/, "", $3); print $3}' || true
  }
  hw_parts=()
  value="$(field 'Sistema')"; [ -z "$value" ] || hw_parts+=("$value")
  value="$(field 'GPU')"; [ -z "$value" ] || hw_parts+=("GPU: $value")
  value="$(field 'Driver / OpenGL')"; [ -z "$value" ] || hw_parts+=("$value")
  if [ ${#hw_parts[@]} -gt 0 ]; then
    hardware="$(printf '%s\n' "${hw_parts[@]}" | paste -sd';' - | sed 's/;/; /g') (ver $ADR_ENV)"
  fi
fi

{
  echo "# STATUS (gerado por scripts/status.sh a partir de docs/ROADMAP.md e docs/adr/ — não editar à mão)"
  echo
  printf -- '- **Fase atual:** %s\n' "$current_phase"
  printf -- '- **Gate atual:** %s\n' "$current_gate"
  printf -- '- **Próxima tarefa sugerida:** %s\n' "$next_task"
  if [ ${#in_progress[@]} -eq 0 ]; then
    echo '- **Em andamento:** nada'
  else
    printf -- '- **Em andamento:** %s\n' "$(printf '%s\n' "${in_progress[@]}" | paste -sd, -)"
  fi
  if [ ${#blocked[@]} -eq 0 ]; then
    echo '- **Bloqueios:** nenhum'
  else
    printf -- '- **Bloqueios:** %s\n' "$(printf '%s\n' "${blocked[@]}" | paste -sd, -)"
  fi
  printf -- '- **Decisões abertas:** %s\n' "$decisions"
  printf -- '- **Verificação em hardware pendente:** %s\n' "$hardware_pending"
  printf -- '- **Hardware de dev:** %s\n' "$hardware"
} > "$OUTPUT"

echo "status.sh: $OUTPUT atualizado"
