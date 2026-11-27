---
id: INF-01
title: Corrigir scripts/status.sh (estados, ADRs, HW pendente e gate)
status: done
owner: "@opencode"
started: 2026-11-27
deps: []
---
## Contexto
`docs/STATUS.md` é gerado por `scripts/status.sh` a partir de `docs/ROADMAP.md`, mas o gerador estava desatualizado em relação ao formato atual do ROADMAP:
- `[ ]` era tratado como pendente, mas `[-]` (cancelado/adiado, ex. M1-11) e `[!]` não tinham tratamento correto (o hack `state ~ /^item-cancelado/` não corresponde mais a nada); isso impedia `phase_done()`/`gate_done()` de verem fases concluídas e poluía a lista de tarefas elegíveis.
- "Decisões abertas" era texto fixo que citava ADR-001/003/004 como pendentes, embora todos estejam `aceita` no campo `Status:`.
- Não havia linha com a contagem de verificações HW pendentes, embora G1 exija HW-01..HW-08.
- "Próxima tarefa sugerida" preferia a fase atual (M1) em vez da primeira tarefa elegível do ROADMAP (INF-01), contrariando o protocolo do AGENTS.md.

Referências: `docs/ROADMAP.md` (estados e gates), `docs/adr/ADR-*.md` (campo `Status:`), `AGENTS.md` (protocolo de sessão), `docs/STATUS.md` (saída gerada).

## Critérios de aceite (copiados do ROADMAP)
- [x] `scripts/status.sh`: tratar `[-]`/`[!]`, derivar "Decisões abertas" dos ADRs (campo `Status:` em `docs/adr/*.md`), listar HW pendentes, gate atual correto.
- [x] STATUS não cita ADRs já finais; mostra contagem de HW pendentes.
- [x] `scripts/check.sh` continua verde.

## Plano
1. Normalizar os marcadores no parser: `[-]` conta como resolvido (não pendente, não bloqueio), `[!]` aparece em "Bloqueios" e não é elegível.
2. Escolher a próxima tarefa como a primeira elegível em ordem do ROADMAP.
3. Derivar "Decisões abertas" do campo `Status:` dos ADRs (aceita/aceito = final; rascunho/proposta/em discussão = aberta).
4. Incluir itens HW-01..HW-08 no cálculo do gate G1 e emitir linha com contagem/lista de HW pendentes.
5. Adicionar teste de regressão com fixture (ROADMAP + ADRs sintéticos) e ligá-lo ao `check.sh`.
6. Regenerar `docs/STATUS.md`, rodar `scripts/check.sh`, atualizar JOURNAL e fechar a tarefa.

## Log (cronológico; comandos, medições, evidências)
- 2026-11-27: claim; `FW_STATUS=/tmp/opencode/status-before.md scripts/status.sh` reproduziu os bugs (próxima = M1-12; ADRs finais citadas como abertas; sem linha de HW pendente).
- 2026-11-27: `scripts/test-status.sh` com fixtures sintéticos (ROADMAP + ADRs): `[-]` não bloqueia fase/gate e não é sugerido; `[!]` aparece em Bloqueios; `[~]` em Em andamento; próxima tarefa = INF-01 (ordem do ROADMAP); G1 exige HW-01..HW-08; só ADR com `Status: rascunho` aparece como decisão aberta. Saída: `test-status.sh: OK`.
- 2026-11-27: STATUS gerado → `Decisões abertas: nenhuma ADR em aberto (finais: ADR-000, ADR-001, ADR-003, ADR-004)`; `Verificação em hardware pendente: 13 item(ns) — HW-01, ..., HW-13`; gate G1 não atingido (faltam M2/M3 e HW-01..08).
- 2026-11-27: `scripts/check.sh` verde (status regressão, fmt, clippy, 56 testes Rust + doc-test, generated types, pnpm typecheck/build/test).

## Resultado
Entregue `scripts/status.sh` corrigido (normalização de marcadores, próxima tarefa por ordem do ROADMAP, decisões derivadas do campo `Status:` dos ADRs com `FW_ADR_DIR` para testes, contagem de HW pendente e G1 condicionado a HW-01..HW-08), `scripts/test-status.sh` com fixtures e integração da regressão em `scripts/check.sh`. `docs/STATUS.md` regenerado. Sem pendências; INF-04 (versão real do driver NVIDIA) continua tarefa separada no ROADMAP.
