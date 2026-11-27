---
id: INF-04
title: ADR-000 com driver NVIDIA real e fw doctor lendo o módulo do kernel
status: done
owner: "@opencode"
started: 2026-11-27
deps: [M0-03]
---
## Contexto
`docs/adr/ADR-000-ambiente.md` registra "NVIDIA 550.163.01" (versão do Debian stable que sobrou como resíduo `rc` no dpkg), mas a máquina roda 620.70.10. `fw doctor` reporta apenas GPU (lspci) e renderer OpenGL — não a versão do módulo do kernel, que é o que importa para decidir suporte a GBM/dmabuf/explicit sync em M1-12/ADR-005.

Referências: `docs/adr/ADR-000-ambiente.md` (tabela "Hardware e versões"), `crates/fw-cli/src/lib.rs` (`doctor::collect`/`render`), `docs/ROADMAP.md` M1-12.

## Critérios de aceite (copiados do ROADMAP)
- [x] ADR-000 com versões reais e origem do driver.
- [x] `fw doctor` passa a ler a versão do módulo de kernel (não só do pacote).

## Plano
1. Coletar `nvidia-smi`, `/proc/driver/nvidia/version`, `/sys/module/nvidia/version`, `/sys/module/nvidia_drm/parameters/modeset`, `dpkg -l | grep -i nvidia`, `apt-cache policy nvidia-driver`, `glxinfo -B`, módulos DKMS e `vulkaninfo` (ausente).
2. Atualizar ADR-000: versões reais, origem (repo CUDA NVIDIA, módulo aberto via DKMS), ausência de divergência userspace×kernel, resíduos 550.163.01.
3. Estender `fw doctor` com versão do módulo kernel, versão userspace (nvidia-smi), modeset e aviso de divergência; testes unitários dos parsers.
4. Rodar `check.sh`, regenerar STATUS/JOURNAL, fechar.

## Log (cronológico; comandos, medições, evidências)
- 2026-11-27: claim.
- 2026-11-27: coleta → `nvidia-smi 620.70.10`, `KMD Version: 620.70.10`, `CUDA UMD 13.5`; `/proc/driver/nvidia/version`: `NVRM version: NVIDIA UNIX Open Kernel Module ... 620.70.10 Release Build (root@daniel-pc) 27 nov 2026`; `/sys/module/nvidia/version` = `620.70.10`; `/sys/module/nvidia_drm/parameters/modeset` = `Y`; `glxinfo -B`: `4.6.0 NVIDIA 620.70.10`; `vulkaninfo` ausente (ICD `nvidia-vulkan-icd 620.70.10-1` instalado). `dpkg -l`: `nvidia-driver 620.70.10-1`, `nvidia-open 620.70.10-1`, `nvidia-kernel-open-dkms 620.70.10-1`, fontes em `/usr/src/nvidia-620.70.10`; resíduos `rc` 550.163.01 do Debian stable. `apt-cache policy nvidia-driver`: origem `https://developer.download.nvidia.com/compute/cuda/repos/debian13/x86_64`. Sem divergência userspace/kernel.
- 2026-11-27: ADR-000 atualizado (tabela + seção "Auditoria do driver NVIDIA" com comandos, origem e análise de divergência; WebKitGTK agora 2.54.3 instalado via stable-security). `fw doctor` estendido com `nvidia_kernel`, `nvidia_userspace`, `nvidia_drm_modeset` e aviso de divergência; 2 testes novos.
- Evidência: `cargo run -q -p fw-cli -- doctor` → `NVIDIA kernel module: 620.70.10`, `NVIDIA userspace (nvidia-smi): 620.70.10`, `nvidia-drm modeset: Y`, sem aviso de divergência. `cargo test -p fw-cli`: 10 unitários + 1 bin, OK. `scripts/check.sh` verde.

## Resultado
Entregue ADR-000 com versões/origem reais do driver (620.70.10, repo CUDA NVIDIA, módulo aberto via DKMS, modeset Y, sem divergência userspace/kernel; `modinfo` e `vulkaninfo` indisponíveis) e `fw doctor` lendo a versão do módulo do kernel com fallback para `/proc/driver/nvidia/version`, reportando userspace e modeset e avisando divergências. A matriz completa de capacidades GPU continua em M1-12/ADR-005. Sem pendências nesta tarefa.
