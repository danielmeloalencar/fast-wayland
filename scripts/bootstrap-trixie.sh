#!/usr/bin/env bash
# scripts/bootstrap-trixie.sh — prepara um Debian trixie limpo para develop/build do fast-wayland.
# Uso: sudo ./scripts/bootstrap-trixie.sh [--dry-run] [--yes]
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT"

DRY_RUN=0
YES=0

usage() {
  cat <<'USAGE'
Uso: scripts/bootstrap-trixie.sh [--dry-run] [--yes]

  --dry-run  simula a instalação (apt-get -s), sem alterar o sistema
  --yes      não pede confirmação (para CI/máquina limpa)
USAGE
}

while [ "$#" -gt 0 ]; do
  case "$1" in
    --dry-run) DRY_RUN=1 ;;
    --yes) YES=1 ;;
    --help|-h) usage; exit 0 ;;
    *) echo "bootstrap-trixie.sh: opção desconhecida: $1" >&2; usage >&2; exit 2 ;;
  esac
  shift
done

if ! grep -q '^VERSION_CODENAME=trixie' /etc/os-release; then
  echo "bootstrap-trixie.sh: este script só suporta Debian 13 (trixie)" >&2
  exit 1
fi

# Nomes verificados com `apt-cache policy` numa trixie 13.8 (ver ADR-000).
PACKAGES=(
  build-essential pkg-config
  rustc cargo rustfmt rust-clippy
  nodejs npm
  libgtk-4-dev
  libwebkitgtk-6.0-dev libjavascriptcoregtk-6.0-dev
  libwpewebkit-2.0-dev libwpe-1.0-dev libwpebackend-fdo-1.0-dev
  libdrm-dev libgbm-dev libinput-dev libseat-dev libxkbcommon-dev libudev-dev
  libwayland-dev libdbus-1-dev libpam0g-dev libsystemd-dev
  seatd libseat-dev libinput-dev
  mesa-utils weston foot
)

if [ "$DRY_RUN" -eq 1 ]; then
  echo "Simulação (nenhuma alteração no sistema):"
  echo "apt-get install --no-install-recommends ${PACKAGES[*]}"
  apt-get -s install --no-install-recommends "${PACKAGES[@]}"
  exit 0
fi

if [ "$(id -u)" -ne 0 ]; then
  exec sudo "$0" "$@"
fi

if [ "$YES" -ne 1 ]; then
  printf 'Instalar %d pacotes via apt? [y/N] ' "${#PACKAGES[@]}"
  read -r answer
  case "$answer" in
    y|Y|yes|YES) ;;
    *) echo "Instalação cancelada."; exit 1 ;;
  esac
fi

apt-get update
DEBIAN_FRONTEND=noninteractive apt-get install --no-install-recommends -y "${PACKAGES[@]}"

if ! command -v pnpm >/dev/null 2>&1; then
  echo "pnpm não existe nos repositórios trixie; instale com:"
  echo "  npm install -g pnpm@12.23.0"
fi

echo
echo "Bootstrap concluído. Diagnóstico: cargo run -p fw-cli -- doctor"
