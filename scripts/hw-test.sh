#!/usr/bin/env bash
# scripts/hw-test.sh — inventário dos testes que exigem hardware real/TTY.
# Por padrão APENAS lista: testes de DRM/KMS nunca são disparados automaticamente.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT"

usage() {
  cat <<'USAGE'
Uso: scripts/hw-test.sh [--list|--help]

  --list   lista os testes que exigem hardware (padrão)
  --help   mostra esta ajuda

Nenhum teste é executado por este script. Execute manualmente, um de cada vez,
seguindo os pré-requisitos de segurança impressos na lista.
USAGE
}

case "${1:---list}" in
  --help|-h) usage; exit 0 ;;
  --list) ;;
  *) echo "hw-test.sh: opção desconhecida: $1" >&2; usage >&2; exit 2 ;;
esac

echo "Testes de hardware (fora do scripts/check.sh) — $(date +%F)"
echo
echo "SEGURANÇA (AGENTS.md): antes de qualquer teste em TTY/DRM, garanta SSH de"
echo "outra máquina OU o atalho Ctrl+Alt+Shift+Esc e o watchdog ativos. Nunca"
echo "teste DRM/KMS novo sem caminho de volta para o TTY."
echo

while IFS='|' read -r id title command prereq; do
  printf '%-8s %s\n' "$id" "$title"
  printf '         comando:  %s\n' "$command"
  printf '         pré-req:   %s\n\n' "$prereq"
done <<'TESTS'
M0-04|Spike S1: compositor winit + clientes xdg (foco, mover)|cargo run -p fw-compositor -- --selftest gnome-calculator gnome-calculator|sessão aninhada X11/Wayland; 2 clientes xdg; libxkbcommon-dev
M0-05|Spike S2: shell WebKitGTK fullscreen com alpha sobre cliente|cargo run -p fw-compositor -- ./target/debug/fw-shell-host gnome-calculator|libwebkitgtk-6.0-dev/GTK4 dev instalados; 1 cliente xdg; logs medem alpha/input-region/FPS/RSS
M0-06|Spike S3: holes, oclusão e hit-test com 3 janelas|cargo run -p fw-compositor -- --holes-test ./target/debug/fw-shell-host gnome-calculator gnome-calculator gnome-calculator|M0-05; logs de hit-test e z-order; captura visual ainda pendente
M0-07|Spike S4: transação de geometria (ack) em arrasto contínuo|cargo run -p fw-compositor -- --geometry-test ./target/debug/fw-shell-host gnome-calculator|M0-06; logs request/ack/apply e latência; captura em câmera lenta pendente
M0-08|Spike S5: DRM/KMS + libseat + libinput no TTY|fw run|TTY real; SSH de outra máquina OU Ctrl+Alt+Shift+Esc + watchdog (M1-09)
M0-09|Spike S6: soak de 30 min do shell B (host separado)|scripts/soak-m0-09.sh 1800|30 min sem interferir na máquina; comparar com A (WPE embutido, não implementada)
M1-02a|Simulação determinística de hotplug/escala (sem GPU/TTY)|RUST_LOG=info target/debug/fw-compositor --output-test|nenhum; verifica adições/remoções, layout e escala fracionária
M1-02b|Multi-output/hotplug real em TTY|cargo run -p fw-compositor -- --drm --watchdog-seconds=30 e conectar/desconectar monitores|TTY real; SSH ou Ctrl+Alt+Shift+Esc + watchdog; conferir logs "hotplug DRM" e "output DRM ... criado/removido", sem panic
M1-05|Captura de mouse por jogo/Blender (pointer-lock + relative-pointer)|RUST_LOG=info fw run e abrir jogo/Blender; conferir logs "pointer constraint ativada" e movimento relativo do cliente|TTY real ou sessão aninhada com libinput; SSH ou Ctrl+Alt+Shift+Esc + watchdog; sem perda de foco
M1-05b|Validação sintética de ativação e movimento relativo|RUST_LOG=info target/debug/fw-compositor --selftest --relative-test --watchdog-seconds=5 foot|nenhum; verifica "xdg-activation: ativando", "foco aplicado" e "relative motion sintético"
M1-06|Copiar/colar entre 2 apps e DnD (data-device)|fw run + abrir 2 apps (ex.: foot e editor) + Ctrl+C/Ctrl+V e arrastar texto/arquivo|sessão com 2 clientes; ver logs "seleção ... oferecida por cliente", "servindo seleção", "DnD de cliente iniciado/solto"
M1-07|Vídeo/GL em cliente sem artefatos (dmabuf + viewporter + presentation-time)|fw run + player de vídeo/acelerado (Firefox/MPV) em TTY|GPU com dmabuf; ver logs "protocolos dmabuf/viewporter/... registrados" e "dmabuf aceito"; comparar capture visual (M3-03)
M1-10|CPU/GPU ociosos sem mudanças|`fw run` em TTY com desktop parado, 60 s|`htop`/`nvidia-smi` próximos de 0%; log "damage tracking" com `frames_skipped` crescendo e nenhum redraw contínuo
M1-08|Painel externo (waybar) ancorado no topo com exclusive-zone|fw run + `waybar` em TTY|waybar aparece no topo e clientes não sobrepõem a área exclusiva; ver log "layer-shell: mapeado"
M1-08|Bloqueio de sessão (swaylock)|fw run + `swaylock -f -c 000000` em TTY|tela bloqueada sem vazar janelas; desbloqueio por senha; ver logs "ext-session-lock: sessão bloqueada/desbloqueada"
M1-08|Idle-notify em cliente real|fw run + cliente usando ext-idle-notify (ex.: `swayidle`)|após N segundos sem input, cliente recebe `idled`; com input, `resumed`
M1-09|Sessão systemd --user via display manager|`fw install-session` + login no GDM/SDDM/greetd|.desktop em `wayland-sessions/` e unidade em `systemd/user/`; `systemctl --user status fast-wayland` ativo; Ctrl+Alt+Shift+Esc encerra com código 0 (sem restart)
M1-09|Watchdog e crash handler em TTY|`fw run` com `FW_WATCHDOG_SECONDS=1` (watchdog) e `--crash-test` (panic)|watchdog → código 70 e log "limite ... atingido"; panic → código 72 e log "panic no compositor"; VT/restauração conferidos após cada caso
M5-06|Gate G2: north-star-demo em hardware real|fw run (examples/north-star-demo)|G2; demonstração gravada no JOURNAL
W11-15|Gate G3: uso diário do examples/win11 por uma semana|fw run (examples/win11) por 7 dias|todas as tarefas W11; lista de bugs zerada ou registrada
M9-05|Matriz HiDPI misto, multi-GPU, VRR, tearing|fw run em cada combinação de hardware|múltiplos monitores/GPUs; notas sobre NVIDIA
TESTS

echo "Fim da lista. Registre evidência (saída/medição/foto) no tasks/<ID>.md e no JOURNAL."
