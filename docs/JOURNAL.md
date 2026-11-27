# JOURNAL (append-only; mais recente no topo)

## Template
`### AAAA-MM-DD · @agente · <ID>` → o que foi feito · o que descobri · decisões · o que ficou pendente · comandos úteis.

### 2026-11-26 · @opencode · M0-02
- Entregue: `scripts/status.sh` (gera `docs/STATUS.md` a partir de `docs/ROADMAP.md`) e `scripts/hw-test.sh` (inventário de testes de hardware, sem execução automática).
- Decisão: STATUS só é gerado a partir do ROADMAP; a sugestão de próxima tarefa fica restrita à fase atual para não pular marcos quando a fase está bloqueada. `FW_ROADMAP`/`FW_STATUS` permitem testar a geração com cópias.
- Evidência: teste com ROADMAP modificado refletiu `[x]`, `[~ ...]` e `[! motivo]` corretamente; `bash -n` nos scripts e `bash scripts/check.sh` → `All checks passed ✓`; `bash scripts/hw-test.sh` listou 10 testes com pré-requisitos de segurança (SSH/atalho/watchdog para TTY).
- Pendente: M0-03 (bootstrap Debian trixie e registro de hardware/versões reais).

### 2026-11-26 · @antigravity · M0-01
- Entregue: workspace Cargo (`fw-compositor` com lib+bin e tracing), workspace pnpm (`@fast-wayland/core` com teste `node:test`), `scripts/check.sh`, `.editorconfig`, README, licença GPLv3 integral e docs movidas para `docs/` (`spec/north-star.md` preservado).
- Descoberto: `tsc --noEmit` falhava sem `@types/node` (TS2307 em `node:test`/`node:assert`); lockfile pnpm precisou ser atualizado. `tsconfig.tsbuildinfo` é artefato gerado e foi ignorado.
- Decisões: dependências com versão exata (`tracing =0.1.44`, `tracing-subscriber =0.3.23`, `typescript 5.7.3`, `@types/node 20.19.43`) + lockfiles versionados; toolchain 1.85.1 pinada em `rust-toolchain.toml`; `check.sh` exige `--frozen-lockfile` (sem fallback que esconda lockfile desatualizado); licença **GPL-3.0-or-later confirmada pelo humano**.
- Evidência: `bash scripts/check.sh` → `All checks passed ✓` (1 teste Rust + 1 doctest, 2 testes JS).
- Pendente: M0-02 (`status.sh` + `hw-test.sh`), depois spikes M0-03.. .

### Planejamento inicial · humano+IA
- Definidos visão, arquitetura candidata (ARCHITECTURE.md) e roadmap (ROADMAP.md).
- Hipótese central a validar em M0: shell em **processo separado** (WebKitGTK 6.0 como cliente Wayland privilegiado) + "buracos" (holes) para superfícies de clientes + recorte de oclusão gerado pelo SDK.
- Nomes de pacotes Debian trixie para WebKit/WPE **não foram verificados** — M0-03 deve confirmar com `apt-cache policy`.
