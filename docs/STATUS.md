# STATUS (gerado por scripts/status.sh a partir de docs/ROADMAP.md e docs/adr/ — não editar à mão)

- **Fase atual:** M1 — Compositor core
- **Gate atual:** G1 (compositor usável no dia a dia com shell placeholder: M1+M2+M3 e HW-01..HW-08 concluídos) — não atingido
- **Próxima tarefa sugerida:** M1-12
- **Em andamento:** nada
- **Bloqueios:** nenhum
- **Decisões abertas:** nenhuma ADR em aberto (finais: ADR-000, ADR-001, ADR-003, ADR-004, ADR-006, ADR-007, ADR-008)
- **Verificação em hardware pendente:** 13 item(ns) — HW-01, HW-02, HW-03, HW-04, HW-05, HW-06, HW-07, HW-08, HW-09, HW-10, HW-11, HW-12, HW-13
- **Hardware de dev:** Debian GNU/Linux 13.8 (trixie), kernel 6.12.118+deb13-amd64; GPU: NVIDIA GeForce RTX 3060 Lite Hash Rate (`GA106`, PCIe); NVIDIA 620.70.10 (módulo kernel aberto via DKMS + userspace;  origem: repositório CUDA da NVIDIA para Debian 13), OpenGL 4.6.0, `nvidia-drm.modeset=Y`;  ICD Vulkan instalado (`vulkaninfo` ausente) (ver docs/adr/ADR-000-ambiente.md)
