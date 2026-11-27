# ADR-000 — Ambiente de desenvolvimento (Debian trixie)

- **Status:** aceito
- **Data:** 2026-11-26
- **Contexto:** M0-03 (substitui a incógnita levantada no JOURNAL inicial sobre os nomes de pacotes WebKit)

## Contexto

O `fast-wayland` depende de WebKit do sistema em Debian trixie, sem Electron/Chromium/CEF. O plano inicial não tinha os nomes reais dos pacotes WebKitGTK 6.0/WPE nem as versões de Mesa/libinput/Smithay-deps. Esta ADR registra o que foi **verificado** na máquina de desenvolvimento e a decisão de ambiente que orienta os spikes M0-04..M0-09.

## Decisão

1. Usar **WebKitGTK 6.0** (`libwebkitgtk-6.0-4` / `-dev`) como shell host padrão (hipótese B, ADR-001); manter **WPE WebKit 2.0** (`libwpewebkit-2.0-1` / `-dev`) apenas como alternativa a medir em M0-09.
2. Pinar toolchain Rust **1.85.1** (versão do trixie) em `rust-toolchain.toml`; Node **20.x** e pnpm **12.x** apenas em build/dev.
3. `scripts/bootstrap-trixie.sh` é a única forma suportada de preparar uma máquina limpa; ele instala apenas pacotes cujos nomes foram confirmados com `apt-cache policy` e oferece `--dry-run` (`apt-get -s`) para auditoria.
4. `fw doctor` (`crates/fw-cli`) é o diagnóstico read-only do ambiente; versões ausentes são reportadas como "não disponível", nunca como erro.

## Evidência — `apt-cache policy` (saída real, 2026-11-26)

```text
libwebkitgtk-6.0-4:
  Instalado: 2.52.6-1~deb13u1
  Candidato: 2.54.3-1~deb13u1
  Tabela de versão:
     2.54.3-1~deb13u1 500
        500 http://security.debian.org stable-security/main amd64 Packages
 *** 2.52.6-1~deb13u1 500
        500 http://mirror.ufscar.br/debian stable/main amd64 Packages
        100 /var/lib/dpkg/status
libwebkitgtk-6.0-dev:
  Instalado: (nenhum)
  Candidato: 2.54.3-1~deb13u1
libjavascriptcoregtk-6.0-1:
  Instalado: 2.52.6-1~deb13u1
  Candidato: 2.54.3-1~deb13u1
libwpewebkit-2.0-1:
  Instalado: (nenhum)
  Candidato: 2.48.3-1
libwpewebkit-2.0-dev:
  Instalado: (nenhum)
  Candidato: 2.48.3-1
libwpe-1.0-1:
  Instalado: (nenhum)
  Candidato: 1.16.2-1
libwpebackend-fdo-1.0-1:
  Instalado: (nenhum)
  Candidato: 1.16.0-1
libgtk-4-1:
  Instalado: 4.18.6+ds-2
  Candidato: 4.18.6+ds-2
```

Candidatos de dependências de build/Smithay (mesmo comando): `libdrm-dev 2.4.124-2`, `libgbm-dev 25.0.7-2+deb13u1`, `libinput-dev 1.28.1-1+deb13u1`, `libseat-dev 0.9.1-1`, `libxkbcommon-dev 1.7.0-2`, `libudev-dev 257.13-1~deb13u1`, `libwayland-dev 1.23.1-3`, `rustc/cargo/rustfmt 1.85.1`, `rust-clippy` (nome do pacote Debian; não é `clippy`), `nodejs 20.19.2`, `npm 9.2.0`. **pnpm não existe nos repositórios trixie** — instalar via `npm install -g pnpm@12.23.0`.

## Hardware e versões instaladas (medidos)

| Item | Valor |
|---|---|
| Sistema | Debian GNU/Linux 13.8 (trixie), kernel 6.12.118+deb13-amd64 |
| CPU | 16 threads (`nproc`) |
| GPU | NVIDIA GeForce RTX 3060 Lite Hash Rate (`GA106`, PCIe) |
| Driver / OpenGL | NVIDIA 620.70.10 (módulo kernel aberto via DKMS + userspace; origem: repositório CUDA da NVIDIA para Debian 13), OpenGL 4.6.0, `nvidia-drm.modeset=Y`; ICD Vulkan instalado (`vulkaninfo` ausente) |
| WebKitGTK 6.0 | 2.54.3-1~deb13u1 instalado (era 2.52.6 em 2026-11-26; upgrade via `stable-security` confirmado em 2026-11-27 por `dpkg-query -W`/`apt-cache policy`) |
| GTK4 | 4.18.6+ds-2 |
| Mesa / libgbm | 25.0.7-2+deb13u1 |
| libinput | 1.28.1-1+deb13u1 |
| libseat | 0.9.1-1 (candidato; não instalado) |
| Rust | 1.85.1 (apt), rustfmt 1.8.0, clippy 0.1.85 |
| Node / pnpm | 20.19.2 / 12.23.0 |

Sessão atual: `XDG_SESSION_TYPE=wayland`, `WAYLAND_DISPLAY=wayland-0`. `scripts/bootstrap-trixie.sh --dry-run` simulou 150 pacotes sem erros/avisos apt — a instalação real numa máquina limpa ainda não foi executada nesta máquina (não é necessário: os pacotes já estão disponíveis).

## Auditoria do driver NVIDIA (INF-04, 2026-11-27)

O valor antigo (550.163.01) vinha do Debian stable e hoje só sobrevive como resíduo de configuração (`rc`) no `dpkg -l`. Medições coletadas nas fontes pedidas pela tarefa:

| Fonte | Valor observado |
|---|---|
| `nvidia-smi` | `NVIDIA-SMI 620.70.10`, `KMD Version: 620.70.10`, `CUDA UMD Version: 13.5` |
| `/proc/driver/nvidia/version` | `NVRM version: NVIDIA UNIX Open Kernel Module for x86_64 620.70.10 Release Build (root@daniel-pc) 27 nov 2026 10:08:45 -03` |
| `/sys/module/nvidia/version` | `620.70.10` |
| `modinfo nvidia \| grep ^version` | indisponível (pacote `kmod` ausente); equivalência lida de `/sys/module/nvidia/version` e `/proc/driver/nvidia/version` |
| `dpkg -l \| grep -i nvidia` | `nvidia-driver`, `nvidia-open`, `nvidia-kernel-open-dkms`, `libnvidia-glcore` etc. em `620.70.10-1`; resíduos `rc` de `550.163.01-2` |
| `apt-cache policy nvidia-driver` | instalado/candidato `620.70.10-1` de `https://developer.download.nvidia.com/compute/cuda/repos/debian13/x86_64`; `550.163.01-2` disponível em `mirror.ufscar.br/debian stable/non-free` |
| `/sys/module/nvidia_drm/parameters/modeset` | `Y` |
| `glxinfo -B` | OpenGL 4.6.0 NVIDIA 620.70.10; renderer `NVIDIA GeForce RTX 3060/PCIe/SSE2` |
| `vulkaninfo --summary` | indisponível (`vulkaninfo` não instalado); ICD `nvidia-vulkan-icd 620.70.10-1` presente |

**Origem:** pacotes Debian do repositório CUDA da NVIDIA (não o instalador `.run`, não o `non-free` do Debian stable), com **módulo de kernel aberto compilado por DKMS** (`/usr/src/nvidia-620.70.10`, módulos em `/lib/modules/6.12.118+deb13-amd64/updates/dkms`). A string de build `root@daniel-pc` indica compilação local do módulo via DKMS, não um binário pré-compilado.

**Divergência userspace × kernel:** nenhuma — `nvidia-smi`, `/sys/module/nvidia/version`, `/proc/driver/nvidia/version` e os pacotes concordam em `620.70.10`. `fw doctor` agora lê a versão do módulo carregado (com fallback para `/proc`) e avisa se ela divergir da versão reportada por `nvidia-smi`.

**Consequência:** a tabela de capacidades (GBM/dmabuf, explicit sync, EGL external platform — `libnvidia-egl-gbm1 1.1.4-2` e `libnvidia-egl-wayland21 1.0.2-1` instalados) continua a ser medida em M1-12/ADR-005; a versão do driver não presume suporte. `vulkaninfo` deve ser instalado antes de usar Vulkan como evidência em ADR-005.

## Consequências

- A API GTK4/WebKitGTK usada nos spikes deve ser a 6.0 (não `webkit2gtk-4.1`); o upgrade para 2.54.3 (confirmado em 2026-11-27) precisa ser considerado ao medir alpha/estabilidade em M3/M9-03.
- WPE fica como plano B documentado para M0-09.
- Hardware NVIDIA é um caso especial a registrar em M9-05 (HiDPI/multi-GPU/VRR).
- Atualizações de WebKit via `stable-security` devem ser aplicadas com `apt upgrade` e revalidadas em M0-05/M0-09.
- Smithay está pinado em `=0.7.0` (última release com `rust-version` ≤ 1.85.1; `master` exige 1.88 e edition 2024). `.cargo/config.toml` usa `incompatible-rust-versions = "fallback"` para que o `Cargo.lock` não puxe transitivas mais novas que o rustc. O linker exige `libxkbcommon-dev` (presente na lista do bootstrap); nesta máquina, sem sudo, a verificação usou um symlink temporário em `/tmp` apontando para `libxkbcommon.so.0`.
