# ADR-006 — Estado persistido e compartilhado (aceita)

- **Status:** aceita
- **Data:** 2026-11-27
- **Contexto:** M2-06 / `north-star.md` §3 (`usePersistedState` e `useSharedState`)

## Contexto
Os hooks `usePersistedState` e `useSharedState` precisam sobreviver a reload do shell, a crash do compositor e sincronizar valores entre outputs. `localStorage` do WebKit é isolado por origem e não é autoritativo; o compositor já é a autoridade do estado (AGENTS.md).

## Decisão
1. O compositor grava `$XDG_STATE_HOME/fast-wayland/state.json` com dois mapas: `persisted` (por app) e `shared` (entre monitores). Escrita é atômica: arquivo temporário + `rename`.
2. Comandos do protocolo v1 (sem nova mensagem): `set_persisted { key, value }` e `set_shared { key, value }`, com chaves de até 128 caracteres e valores JSON de até 64 KiB. Os nomes em `camelCase` (`setPersisted`/`setShared`) são aliases aceitos pelo parser.
3. Mudanças são broadcasts por `Message::Event` com `name: "persisted" | "shared"` e `data: { key, value }`. Ao conectar, cada shell recebe eventos com os mapas completos antes de qualquer patch.
4. A fila de eventos é limitada a 64 mensagens para que um shell travado não faça o compositor crescer sem limite.
5. O hook React mantém `localStorage` apenas como cache otimista; a confirmação vem do evento do compositor.

## Consequências
- `packages/core` não precisa de novos tipos de mensagem — `event` já carrega `name`/`data`.
- M4-05 implementa os hooks sobre estes comandos/eventos; a implementação provisória em `localStorage` é substituída.
- Corrompimento do arquivo de estado não derruba o compositor: ele vira estado vazio com aviso em `tracing`.
