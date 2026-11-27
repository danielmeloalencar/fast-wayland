# STATUS (gerado por scripts/status.sh a partir de docs/ROADMAP.md — não editar à mão)

- **Fase atual:** M0 — Fundações e spikes
- **Gate atual:** G0 (arquitetura congelada) — não atingido
- **Próxima tarefa sugerida:** nenhuma na fase atual (fase bloqueada; ver ROADMAP)
- **Em andamento:** nada
- **Bloqueios:** M0-08 (@opencode 2026-11-26: sem TTY real, SSH de outra máquina ou watchdog ativo — DRM/KMS não pode ser testado com segurança neste ambiente)
- **Decisões abertas:** ADR-001 (modelo de processo do WebKit), ADR-003 (sincronização de geometria), ADR-004 (input/holes) — dependem dos spikes M0-04..M0-09; rascunhos em docs/adr/: ADR-003,ADR-004
- **Hardware de dev:** Debian GNU/Linux 13.8 (trixie), kernel 6.12.118+deb13-amd64; GPU: NVIDIA GeForce RTX 3060 Lite Hash Rate (`GA106`, PCIe); NVIDIA 550.163.01, OpenGL 4.6.0 (`glxinfo -B`) (ver docs/adr/ADR-000-ambiente.md)
