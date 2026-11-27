---
id: INF-02
title: Validador do ROADMAP (roadmap-lint.sh) integrado ao check.sh
status: done
owner: "@opencode"
started: 2026-11-27
deps: []
---
## Contexto
O ROADMAP é a fonte única de verdade das tarefas e `scripts/status.sh` consome o formato das linhas `- [estado] ID · título · deps · aceite`. Um estado inventado, ID duplicado, dep inexistente ou `[x]` sem aceite corrompia silenciosamente STATUS, gates e o protocolo de claim do AGENTS.md. INF-01 corrigiu o gerador; falta validar a entrada.

Referências: `docs/ROADMAP.md` (formatos e estados), `AGENTS.md` (protocolo de claim), `scripts/status.sh` (consumidor), `scripts/check.sh` (gate de CI).

## Critérios de aceite (copiados do ROADMAP)
- [x] `scripts/roadmap-lint.sh` (estados válidos, IDs únicos, deps existentes, `[-]` com motivo+destino, `[x]` sem aceite vazio) e chamar no `check.sh`.
- [x] lint falha para estado inventado.

## Plano
1. Escrever `scripts/roadmap-lint.sh` com parser do formato do ROADMAP (aceita `FW_ROADMAP` para testes).
2. Validar estados (`[ ]`, `[x]`, `[~ @id AAAA-MM-DD]`, `[!] motivo`, `[-] motivo → destino`), IDs únicos, deps existentes e aceite de `[x]`.
3. Testar com fixtures sintéticos: ROADMAP real passa; estado inventado, ID duplicado, dep inexistente, cancelado sem destino, `[x]` sem aceite e claim malformado falham.
4. Integrar em `scripts/check.sh`, rodar check completo, atualizar STATUS/JOURNAL e fechar.

## Log (cronológico; comandos, medições, evidências)
- 2026-11-27: claim. Levantamento das deps reais mostrou tokens livres (`—`, `todos W11`, `todos os anteriores`) que o lint precisa aceitar.
- 2026-11-27: `scripts/roadmap-lint.sh` → `OK (109 tarefas)` no ROADMAP real. `scripts/test-roadmap-lint.sh` com fixture válido + 6 mutações inválidas → `OK`: `[?]` (estado inventado), claim sem `@id`/data, ID duplicado, dep inexistente, `[-]` sem destino, `[x]` sem aceite.
- Descoberto: o motivo de `[!]` e `[-]` no ROADMAP pode morar no campo aceite, não no marcador; o lint aceita as duas formas.
- 2026-11-27: `scripts/check.sh` verde (status/lint + fmt, clippy, testes Rust e JS).

## Resultado
Entregue `scripts/roadmap-lint.sh` (aceita `FW_ROADMAP` para testes), `scripts/test-roadmap-lint.sh` e integração de ambos em `scripts/check.sh`. `docs/STATUS.md` regenerado. INF-03 já está satisfeito no repositório; próximo marco de código é M2-05.
