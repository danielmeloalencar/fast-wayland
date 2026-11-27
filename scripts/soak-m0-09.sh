#!/usr/bin/env bash
# scripts/soak-m0-09.sh — soak de 30 min do shell B (host WebKitGTK separado).
# Uso: scripts/soak-m0-09.sh [duração_em_segundos] [arquivo_de_log]
set -uo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT"

DURATION="${1:-1800}"
LOG="${2:-/tmp/opencode/soak-m0-09.log}"

cargo build --workspace >/dev/null || exit 1

echo "soak M0-09: ${DURATION}s, log=$LOG"
RUST_LOG=info timeout "$DURATION" ./target/debug/fw-compositor \
  ./target/debug/fw-shell-host gnome-calculator >"$LOG" 2>&1
STATUS=$?
echo "compositor exit=$STATUS (124 = timeout normal após ${DURATION}s)"

python3 - "$LOG" <<'PY'
import re
import statistics
import sys

path = sys.argv[1]
rss, fps, problems = [], [], []
try:
    with open(path, encoding="utf-8", errors="replace") as handle:
        for line in handle:
            match = re.search(r"RSS: (\d+) kB", line)
            if match:
                rss.append(int(match.group(1)))
            match = re.search(r"FPS \(frame clock\): (\d+) frames/s", line)
            if match:
                fps.append(int(match.group(1)))
            if "WARN" in line or "ERROR" in line or "falhou" in line:
                problems.append(line.strip())
except OSError as error:
    print(f"erro ao ler log: {error}")
    raise SystemExit(1)

print(f"amostras: RSS={len(rss)}, FPS={len(fps)}, problemas={len(problems)}")
if rss:
    print(f"RSS kB: min={min(rss)} mediana={statistics.median(rss):.0f} max={max(rss)}")
if fps:
    print(f"FPS: min={min(fps)} mediana={statistics.median(fps):.0f} max={max(fps)}")
for line in problems[:20]:
    print(f"problema: {line}")
PY
