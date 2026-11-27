---
id: INF-03
title: north-star.md normativo no repositório e referenciado no AGENTS.md
status: doing
owner: "@opencode"
started: 2026-11-27
deps: []
---
## Contexto
O desktop-exemplo `docs/spec/north-star.md` é o contrato de DX do SDK: M4-10 compila seus blocos `@conformance` em CI. A tarefa pedia copiá-lo para o repositório e fazer o AGENTS.md mandar ler a seção correspondente antes de implementar hooks/componentes.

## Critérios de aceite (copiados do ROADMAP)
- [x] arquivo presente.
- [x] AGENTS manda ler a seção correspondente antes de implementar hook/componente.

## Plano
1. Verificar presença e integridade do spec no HEAD.
2. Verificar a instrução no AGENTS.md.
3. Registrar evidência e fechar (trabalho já entregue no commit `de88525`).

## Log (cronológico; comandos, medições, evidências)
- 2026-11-27: claim. `wc -l docs/spec/north-star.md` → 531 linhas; `grep -c '@conformance'` → 12 blocos; índice cobre Context API, decoração, snap, layout, taskbar, widgets, overlays, atalhos, permissões e CSS. `grep -n north-star AGENTS.md` → item 5 da ordem de leitura obrigatória e regra "Ao implementar qualquer hook/componente, leia a seção correspondente aqui primeiro" (linha 16).
- 2026-11-27: `git show --stat de88525` confirma que spec e AGENTS.md foram atualizados juntos.

## Resultado
Já entregue antes deste claim (commit `de88525`); nada a implementar. Tarefa marcada como concluída apenas para manter ROADMAP/STATUS fiéis ao estado do repositório. M4-10 continuará consumindo os blocos `@conformance` do spec.
