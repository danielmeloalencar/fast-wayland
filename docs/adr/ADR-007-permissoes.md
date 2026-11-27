# ADR-007 — Allowlist de comandos privilegiados (aceita)

- **Status:** aceita
- **Data:** 2026-11-27
- **Contexto:** M2-07 / `north-star.md` §11 (`fw.config.ts`)

## Contexto
O shell roda JS arbitrário dentro do WebKit. Sem allowlist, qualquer script poderia pedir `launch`, `lock` ou `power` ao compositor. A autoridade pela política permanece no compositor (AGENTS.md).

## Decisão
1. O manifesto `fw.config.ts` exporta `defineConfig({ permissions: { launch, power, lock } })`; `Shell.mount` envia `set_permissions` ao compositor usando `__fwConfig` quando presente.
2. O compositor mantém `PermissionSet` (default: nada permitido). `launch` aceita nomes exatos ou padrões `*.desktop`/`prefix*`; `lock` e `power` são booleanos.
3. A checagem acontece no **nome bruto** do comando, antes do parser, para que comandos ainda não implementados também sejam recusados por permissão (e não como "comando desconhecido"). A recusa é `CommandError::PermissionDenied` → `command_result { ok: false, result: { error: "permissão negada: ..." } }`.
4. Comandos de janela/geometria/keybind não dependem de permissão do manifesto.

## Consequência
M9-04 (auditoria de segurança) revisará esta allowlist junto com CSP e clientes privilegiados.
