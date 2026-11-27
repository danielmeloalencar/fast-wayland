# AGENTS.md — leia isto primeiro (humanos e agentes de IA)
 
## O que é o projeto
**fast-wayland** é um **SDK para criar compositores Wayland e desktops completos usando JavaScript/HTML/CSS** (React, Vue, vanilla…).
A base é Rust + [Smithay](https://github.com/smithay/smithay). A interface (decoração de janelas, painéis, widgets, launcher, lock, overview) roda em **WebKit do sistema (Debian trixie)** — **sem Electron, sem Chromium, sem CEF**.
 
## O que o projeto NÃO é
- **Não é um compositor escrito em JavaScript.** O compositor é Rust. O JS descreve *política e aparência*; o Rust implementa *mecanismo*.
- Não é um "tema/skin" configurável. O foco é **poder de criação**: se existe em React, existe no seu desktop.
- Não é um navegador, nem um wrapper de apps web.
## Ordem de leitura (obrigatória, ~10 min)
1. `docs/STATUS.md` — onde estamos, o que está bloqueado, próxima tarefa sugerida.
2. `docs/JOURNAL.md` — últimas 5 entradas (decisões e descobertas recentes).
3. `docs/ARCHITECTURE.md` — arquitetura, ADRs, riscos.
4. `docs/ROADMAP.md` — marcos e tarefas (fonte única de verdade do trabalho).
5. `docs/spec/north-star.md` — **o desktop-exemplo completo e normativo** (Context API, decoração, taskbar, workspaces, tray, widgets, notificações, launcher, lock, overview, snap, layout customizado). É o contrato de DX: o SDK é julgado por quão perto fica desse código, e os blocos `@conformance` são compilados em CI (M4-10). **Ao implementar qualquer hook/componente, leia a seção correspondente aqui primeiro.**
## Protocolo de sessão
1. **Escolha** a primeira tarefa `[ ]` do ROADMAP cujas `deps` estejam todas `[x]` (prefira a indicada em STATUS.md).
2. **Claim:** troque `[ ]` por `[~ @seu-id AAAA-MM-DD]` na linha da tarefa e faça commit `claim: <ID>`. Claims com mais de 48h sem commit podem ser retomados por outro agente.
3. **Crie** `tasks/<ID>.md` a partir de `tasks/_TEMPLATE.md` (contexto, plano, critérios de aceite copiados do ROADMAP, log).
4. **Implemente** em branch `task/<ID>`. Commits pequenos, mensagem `<ID>: ...`.
5. **Verifique:** `scripts/check.sh` deve passar (fmt, clippy `-D warnings`, testes Rust, typecheck + testes JS). Testes que exigem GPU/TTY ficam atrás de `scripts/hw-test.sh` e entram no log da tarefa com evidência (saída/medição/foto).
6. **Feche:** marque `[x]`, rode `scripts/status.sh` (regenera `docs/STATUS.md`), acrescente entrada em `docs/JOURNAL.md`, commit `done: <ID>`.
7. **Se travar:** não deixe `[~]` mudo. Registre sintoma, hipóteses e o que tentou no JOURNAL, troque para `[!]` com motivo, crie tarefa filha se necessário.
Uma tarefa = uma entrega verificável. Se descobrir trabalho novo, **adicione ao ROADMAP** (não guarde na cabeça nem em TODOs soltos no código).
 
## Definition of Done (toda tarefa)
- Critérios de aceite do ROADMAP atendidos **e demonstrados** (teste automatizado ou evidência registrada).
- `scripts/check.sh` verde.
- Docs atualizadas (ARCHITECTURE/spec/ADR se algo mudou).
- STATUS e JOURNAL atualizados.
- Nenhum `todo!()`/`unimplemented!()`/`unwrap()` novo em caminho de runtime sem justificativa.
## Regras de engenharia
- **Mecanismo em Rust, política em JS.** O compositor é a autoridade do estado (janelas, foco, geometria efetiva). O JS pede mudanças via comandos; o Rust valida e aplica.
- **Nunca inventar API.** A superfície do SDK vive em `docs/spec/` e `packages/*/src`. Mudou API pública → ADR + atualizar `north-star.md`/spec no mesmo PR.
- **Estabilidade primeiro:** o compositor nunca pode cair por erro do JS ou do WebKit. Crash do shell-host ⇒ reinício automático, janelas dos clientes seguem vivas.
- `unsafe` apenas em crates `*-sys` e `fw-ipc`, com comentário `// SAFETY:`. Sem `unwrap/expect` em runtime (apenas testes/bootstrap).
- Toolchain Rust pinada em `rust-toolchain.toml` (preferir a versão do Debian trixie salvo ADR). Dependências com versão exata + `Cargo.lock` versionado. Smithay pinado por commit/versão e atualizado só por tarefa dedicada.
- Proibido adicionar: Electron, Chromium/CEF, Tauri/wry, Node em runtime da sessão (Node/pnpm só em build/dev).
- Logs com `tracing`; nada de `println!` em runtime.
- Tipos compartilhados Rust↔TS são **gerados** (ver M2); nunca editar `packages/core/src/generated/` à mão.
- Todo conteúdo carregado no WebKit vem de `fw://` (bundle local) com CSP restritiva; sem rede por padrão.
## Segurança do hardware real (desenvolvimento no Debian trixie)
- Antes de testar `fw run` em TTY: ter **SSH de outra máquina** ou garantir o atalho de emergência `Ctrl+Alt+Shift+Esc` (compositor encerra) e o **watchdog** (M1) ativos.
- Nunca testar código de DRM/KMS novo sem o fallback de sair para o TTY.
- Preferir `fw dev` (compositor aninhado via winit) para tudo que não seja backend DRM.
## Estrutura do repositório
```
crates/   fw-compositor  fw-ipc  fw-shell-host  fw-services  fw-cli  (+ *-sys)
packages/ core  react  vue  vanilla  create-fast-wayland  fw-mock
examples/ minimal-wm  north-star-demo  win11
docs/     STATUS  JOURNAL  ARCHITECTURE  ROADMAP  spec/  adr/
tasks/    _TEMPLATE.md  <ID>.md
scripts/  check.sh  status.sh  hw-test.sh  bootstrap-trixie.sh
```
 
