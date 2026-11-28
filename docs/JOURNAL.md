# JOURNAL (append-only; mais recente no topo)

## Template
`### AAAA-MM-DD · @agente · <ID>` → o que foi feito · o que descobri · decisões · o que ficou pendente · comandos úteis.

### 2026-11-27 · @opencode · M5-07 · proxy de decoração no compositor
- Confirmado que o desalinhamento restante era estrutural: com `ack`, a diferença é `velocidade × latência` do circuito WebKit; fila maior e ack no mesmo rAF só reduziam o erro.
- `CompositorHandler::commit` agora só chama `note_shell_commit` quando `BufferAssignment::NewBuffer` está presente. Commits de `set_input_region` (inclusive os antigos `sendHoles()` por quadro) não liberam geometria.
- `start_move(frame?)` captura a moldura do plano do shell; o JS esconde o DOM e confirma com `proxy_serial`. O proxy só arma após o commit que pinta o hide (evita cópia fantasma) e passa a mover cliente e proxy na mesma chamada de ponteiro, sem IPC no caminho contínuo. `window:grab-end` restaura a moldura e usa `proxy_finish_serial` + o commit final para remover o proxy (timeout de 250 ms como fallback).
- ADR-008 escrita, ADR-003 revisada, ARCHITECTURE/spec/ROADMAP/task atualizados. `cargo check -p fw-compositor --all-targets` verde.
- Evidência sintética (`fw dev --grab-test foot` com WebKit): captura do proxy (serial 19), armado após ack+pintura do shell e remoção após pintura final. `scripts/check.sh` verde.
- Usuário confirmou fluidez, mas relatou fantasma da moldura na posição antiga. O log mostrou `frame.hidden=false` durante o arrasto: `renderFrame()` reexibia a moldura a cada `patch`. Corrigido com `proxyHiding`, que impede o unhide até o `window:grab-end`.
- Evidência da correção com `--grab-test`: `moldura durante grab sintético: hidden=true|left=200px` enquanto o proxy estava armado; `hidden` só volta a `false` no fim.
- Usuário relatou que, com o DOM escondido, a decoração ficou invisível durante o arrasto. A captura anterior usava apenas a textura da superfície raiz; agora o compositor renderiza a árvore de superfícies do shell em uma textura offscreen recortada pela moldura, cobrindo também possíveis subsurfaces do WebKitGTK.
- Evidência sintética após a mudança: `proxy de arrasto: 1 elemento(s) da árvore do shell, textura 696x528`, armado após ack+pintura e removido após a pintura final; `scripts/check.sh` verde.
- **Validação visual do usuário (2026-11-28):** "ficou perfeitamente fluido agora" — decoração visível e colada ao `foot` durante o arrasto, sem fantasma na posição antiga e sem salto ao soltar. M5-07 concluída.

### 2026-11-27 · @opencode · ack autoriza a pintura do mesmo quadro
- Feedback visual: restavam 10–20 px de separação em movimentos rápidos. O log mostrou 35–52 ms entre movimento e aplicação, mas apenas 2–5 ms entre ack e aplicação: o segundo rAF era o custo dominante.
- O shell agora posiciona a moldura e envia o ack no mesmo rAF. O Rust continua exigindo um `wl_surface.commit` posterior ao ack, portanto o conteúdo não é liberado antes do commit da pintura; somente a espera de um quadro extra foi removida.
- Evidência: 10 testes de `tx`, clippy e build do workspace verdes. **Validação visual pendente:** repetir o arrasto rápido do `foot` e medir a separação residual.

### 2026-11-27 · @opencode · acks sobrevivem a rajadas do ponteiro
- Feedback visual: a moldura se movia, mas o `foot` só saltava para a posição final. A fila de 6 posições descartava o serial pintado antes do ack de dois rAF + IPC chegar; `end_grab` então forçava somente a última posição. O teste sintético com 120 ms entre movimentos não exercitava esse caso.
- Capacidade ajustada para 128 posições (128 ms a 1000 eventos/s), mantendo o limite de memória e a política de posição mais nova confirmada. Nova regressão injeta 20 movimentos antes do ack da posição 12 e exige aplicação dela, preservando as 7 mais novas ainda não confirmadas.
- **Validação visual pendente:** repetir o arrasto real do `foot`; agora deve haver aplicações intermediárias, não somente o flush de `window:grab-end`.

### 2026-11-27 · @opencode · arrasto transacional após pintura
- Restaurado na working tree o fluxo de `5a940cc`, base correspondente à análise externa, substituindo o arrasto imediato inspirado no Domicile. O Chromium do Domicile compõe DOM e cliente no mesmo frame; no WebKit separado, aplicar o cliente imediatamente deixava a decoração para trás.
- Adicionada fila ADR-003 com até 6 transações, ack cumulativo e posição absoluta mais nova vencedora. O shell agrupa eventos por rAF, confirma no rAF seguinte e ignora patches de posição durante o grab; o Rust aplica somente após ack e um commit real da superfície raiz do shell (ou timeout), forçando a posição final ao soltar.
- `set_geometry` preserva o serial do protocolo JS. Também entraram as correções independentes: hit-test do React reage à geometria e inclui resize handles, apenas botão esquerdo inicia move e F2 de teste exige `FW_DEBUG_KEYS=1`.
- Evidência: 9 testes de `tx`, `scripts/check.sh` verde e `fw dev --grab-test foot gnome-calculator` com `ack IPC serial=2/3` → `geometria aplicada ... após ack+commit` (57,977/71,336 ms). Código 70 ao final é o watchdog esperado.
- **Validação visual pendente:** arrastar o `foot` e confirmar conteúdo+moldura alinhados; o rollback também retira os fallbacks CSD/IPC imediato posteriores à base, que não devem ser reintroduzidos sem preservar esta invariante.

### 2026-11-27 · @opencode · botões CSD e alinhamento da moldura
- O fallback de arrasto CSD interceptava toda a faixa superior, engolindo cliques em min/max/fechar/menu do GNOME Calculator. Agora só arma o drag na faixa **central** do headerbar (80 px descritos à esquerda e 140 px à direita ficam livres para os botões do cliente).
- A moldura passou a usar `transform: translate(...)` em vez de `left/top`, evitando reflow a cada `pointermove`; voltou também a correção autoritativa via evento `window:grab` (geometria real aplicada pelo compositor) para eliminar divergência acumulada.
- Evidência: `scripts/check.sh` verde; log da fatia vertical agora reporta o `transform` aplicado.
- **Validação visual pendente:** botões da Calculadora, e `foot`/moldura sem diferença de posição.

### 2026-11-27 · @opencode · padrão Domicile adaptado ao WebKit
- Analisado `domicile-engine` (`packages/manganese-window-management/src/floating/useFloatDrag.ts`): o Chromium é o compositor, a janela nativa é um elemento DOM, e o arrasto guarda `box` + `from` no `pointerdown`, aplica `box + delta` direto no DOM a cada `pointermove` ouvido no `window` (com `setPointerCapture`), sem roundtrip IPC.
- Adaptado ao nosso modelo sem trocar WebKit por Chrome: a página `fw://hello` agora faz exatamente isso (caixa/origem fixas, `pointermove` no `window`, `positionFrame` imediato) e envia `start_move` ao compositor, que aplica a mesma caixa direto (`ActiveGrab::immediate`). Grabs interativos não usam mais ack ADR-003; `setGeometry` discreto continua transacional.
- Corrigido o “quase não arrasta” da Calculadora: como não há moldura DOM para ack, o `pending_geometry` ficava preso após ~4 px. Grabs CSD (`move_request`, faixa do headerbar) agora aplicam direto.
- Evidência: `--csd-test` → `grab iniciado ... modo=move` e `grab encerrado` sem ack pendente; `scripts/check.sh` verde.
- **Validação visual pendente:** fluidez do `foot` e arrasto livre da Calculadora.

### 2026-11-27 · @opencode · fallback de arrasto CSD
- Confirmado com `RUST_LOG=fw_compositor::handlers::xdg_shell=debug`: o GNOME Calculator **não emite** `xdg_toplevel.move` ao arrastar o headerbar neste ambiente, então o handler do compositor nunca era chamado.
- Adicionado fallback: botão esquerdo pressionado nos primeiros 48 px de uma janela CSD arma um candidato; após 4 px de movimento vira `begin_grab(window, None, start)`. Botões/texto abaixo disso continuam normais. Flag `--csd-test` sintetiza o gesto.
- Evidência: `--csd-test foot gnome-calculator` → `csd-test: arrasto armado em (260,242)`, `grab iniciado` na superfície da Calculadora e `geometria aplicada serial=0 ... (após ack)`. `scripts/check.sh` verde.
- **Validação visual pendente:** arrastar o headerbar da Calculadora com o mouse.

### 2026-11-27 · @opencode · latência do arrasto reduzida
- Eventos de input (`window:grab`, captura, etc.) agora são enviados direto para a thread IPC via `FwState::ipc_out`, sem esperar o timer de 16 ms.
- `ack_pending_serial` aplica a geometria pendente no mesmo instante em que o DOM confirma, em vez de deixar para o próximo tick. Latência medida caiu de ~240 ms (sintético) para **6–17 ms** com WebKit real.
- `move_request` (CSD) agora loga o `app_id` e avisa quando a janela não está no Space; `set_focus` foi removido do caminho para não perturbar o foco do shell.
- Evidência: `geometria aplicada serial=1 em 16728µs (após ack)`, `serial=2 em 10031µs`, `serial=3 em 6252µs`. `scripts/check.sh` verde.
- **Validação visual pendente:** confirmar arrasto sem atraso perceptível e se a Calculadora emite `xdg move_request` (verificar com `RUST_LOG=fw_compositor::handlers::xdg_shell=debug`).

### 2026-11-27 · @opencode · move CSD, ack no arrasto e maximized (feedback visual)
- `xdg_toplevel.move` (usado por apps CSD como GNOME Calculator ao arrastar o headerbar) agora inicia o mesmo grab do `start_move`; antes era ignorado.
- O arrasto do shell passou a usar ADR-003: `window:grab` carrega `serial`, o DOM move primeiro e envia `ack(serial)`; o compositor aplica a geometria do cliente no próximo commit. Fim do "conteúdo vai primeiro, moldura acompanha atrasada"; um grab por vez.
- Maximizado mantém a moldura: a barra passa a ficar dentro do topo (`top=y`, `height=h`) em vez de empurrar o frame para fora do output.
- Evidência: `--grab-test` → `ack IPC serial=0 autorizado` e `geometria aplicada serial=0 ... (após ack)`; `scripts/check.sh` verde.
- **Validação visual pendente:** mover a Calculadora pelo headerbar, arrasto sem atraso e moldura presente após maximizar.

### 2026-11-27 · @opencode · CSD/SSD e alinhamento da moldura (feedback visual)
- O modelo passou a publicar `decorations` por janela: `server` só quando o cliente negocia `zxdg_toplevel_decoration_v1` e pede `ServerSide` (foot); `client` quando nunca negocia (GNOME Calculator, CSD) ou pede `ClientSide`. A página local agora decora apenas janelas `server`, então o foot recebe a moldura e a Calculadora mantém a própria barra.
- A barra da moldura foi deslocada para **acima** da geometria do cliente (`top = y - 34`, `height = h + 34`), deixando de cobrir o conteúdo.
- Durante o grab, a página acompanha os eventos `window:grab` e reposiciona a moldura no mesmo frame, eliminando o atraso do patch 16 ms depois.
- Evidência: `fatia vertical ... false|foot|dom=200px|geo=200` com `foot` e Calculator abertos; `scripts/check.sh` verde.
- **Validação visual pendente:** conferir moldura acima do foot, Calculadora sem moldura dupla e arrasto sem atraso.

### 2026-11-27 · @opencode · correção de flicker/z-order (feedback visual)
- O `fw-shell-host` mantinha o redraw forçado do spike (`queue_draw()` a cada 16 ms), o que causava redesenho contínuo do compositor e oscilação da z-order. Removido: o FPS agora é passivo (0 quando o desktop está parado).
- `focus_window` agora reergue o `shell_window` ao final, garantindo ADR-001 (shell sempre acima dos clientes) mesmo depois de focar `foot`/Calculator — antes a decoração DOM ficava atrás do cliente.
- O arrasto da página local passou a usar `start_move` (grab no compositor) em vez de `set_geometry` a cada `pointermove`; `sendHoles` só publica quando os retângulos realmente mudam. Isso reduz o tráfego IPC e elimina o ciclo ack→patch→redraw durante o arrasto.
- `scripts/check.sh` verde. **Validação visual pendente:** conferir se o programa aparece dentro do buraco e se o arrasto ficou fluido.

### 2026-11-27 · @opencode · correção visual (feedback do usuário)
- `fw dev` definia `FW_DEV_URL=http://localhost:5173` mesmo sem Vite, o WebKit caía em `about:blank` e o DOM da página ficava vazio. Agora a CLI só propaga a URL se `FW_DEV_URL` estiver explícito ou se `:5173` estiver realmente aberto; caso contrário usa `fw://hello`.
- O `WebView` pintava branco por padrão e escondia `foot`/Calculator atrás da área de conteúdo. Aplicado `set_background_color(RGBA(0,0,0,0))` + CSS `window, webview { background: transparent; }` (ADR-004). `set_geometry` agora arredonda coordenadas para inteiros (o parser Rust recusava floats vindos do arrasto do DOM).
- Evidência: `RUST_LOG=info ./target/debug/fw dev ...` sem Vite → `Vite não detectado em :5173; usando página local fw://hello`, `bridge JS → IPC: ok ...`, `fatia vertical ... dom=200px|geo=200`, sem erros de DOM/geo. `scripts/check.sh` verde.
- **Validação visual pendente:** confirmar na tela que `foot`/Calculator aparecem dentro do buraco e que a área de conteúdo não está mais branca.

### 2026-11-27 · @opencode · M9-01
- Entregue: fuzz determinístico do codec IPC (40k iterações: bytes aleatórios, comprimentos gigantes, JSON com framing) e do parser de comandos (20k nomes/campos aleatórios). Nenhum panic; apenas erros tipados.
- Evidência: `scripts/check.sh` verde com os novos testes.

### 2026-11-27 · @opencode · M6-01
- Entregue: índice `.desktop` no compositor (`apps.rs`) com parser puro, descoberta em XDG e busca fuzzy; evento `apps` no connect e comando `search_apps`.
- Evidência: sonda IPC → 45 apps indexados, busca por `calc` em **5,7 ms** com 8 resultados máximos. `scripts/check.sh` verde.
- Limitação: launch via systemd scope e resolução de tema de ícones em M6-04; permissão de launch continua fechada por padrão (ADR-007).

### 2026-11-27 · @opencode · M3-08
- Entregue: `fw dev`/`fw run` injetam `--shell-host=<bin>` e propagam `FW_DEV_URL` (padrão `:5173`) em dev; o shell host carrega a URL do Vite via `load_uri` quando definida, mantendo o bridge IPC injetado. Sem dev URL, permanece o bundle local `fw://`.
- Evidência: fake compositor confirmou `--winit --shell-host=... --watchdog-seconds=5` e env `FW_DEV_URL`/`FW_BACKEND`; `scripts/check.sh` verde.
- Limitação: Vite roda externamente (`pnpm dev`); a página do usuário não deve bloquear `ws://localhost` na CSP.

### 2026-11-27 · @opencode · M3-07
- Entregue: captura de teclado pelo shell (`set_keyboard_capture`), com foco movido para o `shell_window` e restauração da janela cliente ao liberar. Evento `shell:keyboard-capture`; `Overlay captureKeyboard` do React integrado.
- Evidência: sonda IPC com `foot` + shell host → comandos aceitos e logs de foco indo para a superfície do shell e depois voltando ao `foot`. `scripts/check.sh` verde.
- Limitação: lock real com PAM é M6-04; aqui é apenas o mecanismo de foco.

### 2026-11-27 · @opencode · M2-07
- Entregue: allowlist do `fw.config.ts`. `PermissionSet` default-restritivo no compositor, comando `set_permissions` enviado por `Shell.mount` e `CommandError::PermissionDenied`. Checagem no nome bruto do comando, antes do parser, para cobrir também comandos ainda não implementados. ADR-007 registrada.
- Evidência: sonda IPC → `launch firefox` e `lock` recusados com `permissão negada`; 55 testes no bin; `scripts/check.sh` verde.
- Próximo: M3-05/06/07/08 (mirror, blur, captura de teclado, modo dev) e M5-05/06; M5-06 exige demonstração visual humana final.

### 2026-11-27 · @opencode · M5-04
- Entregue: políticas de foco — `set_urgent` (slice `urgency` + evento `window:urgent`), `set_always_on_top` (z-order + evento) e `cycle_focus`/`alt_tab` com direção `next`/`prev`. `useShell().focusNext/focusPrev` expõem a API no React; eventos documentados no ARCHITECTURE §4.
- Evidência: `--command-test` com `foot` + `gnome-calculator` aceitou 17 comandos (incluindo os novos) e broadcastou os eventos; `scripts/check.sh` verde.
- Limitação: always-on-top não persiste após reconexão do cliente.

### 2026-11-27 · @opencode · M5-03
- Entregue: restauração de geometria ao sair de maximize/fullscreen (`saved_geometry` por superfície), aplicada tanto a comandos do compositor quanto a requests xdg do cliente.
- Evidência: `--command-test` com `foot` restaurou `696x494` em `(200,200)`; sonda IPC com `org.gnome.Calculator` (GTK4) restaurou `360x616` em `(240,230)` após maximize/fullscreen, com `restaurado=true` nos logs. `scripts/check.sh` verde.
- Limitação: Qt não está instalado; verificação visual em HW-13.

### 2026-11-27 · @opencode · M5-02
- Entregue: grabs interativos no compositor. `start_move`/`start_resize` validados, `grab.rs` puro com 4 bordas + 4 cantos e tamanho mínimo, eventos `window:grab`/`window:grab-end` com posição/geometria. React `TitleBar` e `ResizeHandles` passaram a chamar `startMove()`/`startResize(edge)`.
- Limitação (ADR-003): arrasto move direto por fluidez; `setGeometry`+ack segue para mudanças discretas. Validação visual em HW-10/M9-03.
- Evidência: `--grab-test foot` → `start_move aceito`, eventos `window:grab` intermediários, `window:grab-end` final e `resize` aceito para as 8 alças; 51 testes no bin; `scripts/check.sh` verde com conformance.

### 2026-11-27 · @opencode · M4-10 — gate de conformance
- Entregue: pacote `fast-wayland` (re-export do React + `/layouts` + `/config`) e `scripts/conformance.sh` integrado ao `check.sh`: extrai 11 blocos `@conformance`, gera stubs para imports relativos não definidos, typecheck com `Bundler` e executa o desktop no `fw-mock`.
- APIs da spec completadas no React: `Icon`, `cx`, `useMedia`, `useWindowGrab`, `Shell.mount(element)` (cliente em `window.__fwClient`), `Overlay.onDismiss/captureKeyboard`, `Widget.position/onMove`, `NotificationCenter` (toasts/history/dismiss/clearAll), `unlock(pw)` e `WorkspaceBar` (`nth`/`prev`/`next`).
- Descoberto: `declare module "react"` sem `import "react"` sobrescrevia os tipos reais; `WindowState` faltava import em Taskbar (o script injeta).
- Evidência: `conformance: 11 blocos extraídos`, typecheck OK, teste vitest no mock OK, `scripts/check.sh` verde.

### 2026-11-27 · @opencode · M4-05
- Entregue: hooks de serviços tipados e documentados. `usePersistedState`/`useSharedState` agora usam comandos do compositor e confirmam por eventos (ADR-006); `useService`, `useApps`, `useTray`, `useNotifications` e `useSession` consomem eventos de serviço com helpers de comando. README do pacote documenta a API; `fw-mock` broadcasta os eventos de persistência.
- Evidência: 8 testes vitest (3 novos com jsdom) cobrindo confirmação otimista, broadcast entre outputs e tipagem de apps/tray/sessão. `scripts/check.sh` verde.
- Próximo: M4-06 layouts (já feito), M4-10 conformance e M5-02/03 (interações de janela).

### 2026-11-27 · @opencode · M2-06
- Entregue: estado `persisted`/`shared` autoritativo no compositor (`persist.rs`), gravado atomicamente em `$XDG_STATE_HOME/fast-wayland/state.json`. Comandos `set_persisted`/`set_shared` validados geram eventos broadcast; cada shell recebe os mapas completos ao conectar. ADR-006 e spec §3 atualizadas.
- Evidência: sonda IPC Python sobre `--protocol-test`: `set_persisted {theme:dark}` aceito, arquivo gravado; após watchdog (crash simulado) e reinício, evento `persisted {"theme":"dark"}` foi entregue. 47 testes no bin; `scripts/check.sh` verde.
- Próximo: M4-05 substitui o `localStorage` provisório dos hooks pelos eventos confirmados.

### 2026-11-27 · @opencode · M3-02
- Entregue: supervisor do shell host (`--shell-host=PATH`/`FW_SHELL_HOST`). Timer calloop de 200 ms com `try_wait`, backoff 200/400/800/1000 ms e detecção de hang por 10 s sem heartbeat IPC. Somente o host é relançado; clientes seguem vivos.
- Descoberto: `pkill -f` com o caminho do binário também casava com o próprio comando shell — usar o PID exato do log.
- Evidência: `kill -9` no pid 206902 → `shell host encerrou (signal: 9 (SIGKILL)); reiniciando em 400ms` → novo host conectado e pronto em **0,6 s**; modelo final com 2 janelas (`foot` preservado). `scripts/check.sh` verde; ADR-001 atualizada.
- Limitação: hang real (processo vivo sem IPC) não foi provado em execução, mas usa o mesmo timer/backoff.

### 2026-11-27 · @opencode · M4-04
- Entregue: decoração React da spec — `WindowLayer` (layout puro + contexto por janela), `Window.Frame/Surface`, `TitleBar` com arrasto via `setGeometry`, `WindowIcon/Title/Button`, `ResizeHandles`, `Backdrop` e `useHoleReport` (mede o DOM e publica as regiões visíveis ao compositor).
- Evidência: 5 testes vitest no `@fast-wayland/react` com `fw-mock`, incluindo a decoração completa do north-star renderizada (`data-fw-frame`, `data-fw-hole="primary"`, `data-fw-titlebar`, `data-fw-action="close"`, `data-fw-resize="top-left"`). `scripts/check.sh` verde.
- Limitação: blur ainda é CSS (M3-06); arrasto de bordas será refinado em M5-02.

### 2026-11-27 · @opencode · M4-03
- Entregue: pacote `@fast-wayland/react` com `Shell`/`Shell.mount`, `Outputs`, `Desktop`, `Layer`, `Overlay`, `Widget` e hooks de estado (`useWindows`, `useWorkspaces`, `useActiveWorkspace`, `useOutputs`, `useShell`, `useKeybind`, `useClock`, `usePersistedState`, `useSharedState`). O estado wire do core é adaptado para a API camelCase com métodos de comando da spec.
- Descoberto: `KeyboardEvent.key` usa `ArrowLeft` enquanto a spec escreve `Left` — aliases no parser. Persistência ainda é `localStorage` provisório (M2-06/M4-05 trocam pelo compositor).
- Evidência: 4 testes vitest com `fw-mock` (SSR do trecho do north-star, hooks, comandos e parser), typecheck/build OK, `scripts/check.sh` verde.
- Próximo: M4-04 (`WindowLayer`, `Window.Frame/Surface`, `TitleBar`, `useWindow`) e, em paralelo, M3-02/M2-06.

### 2026-11-27 · @opencode · M3-04 — R1 fechado
- Entregue: transação ADR-003 integrada ao IPC. `Ack` agora casa o serial com a transação pendente (`ack_pending_serial`), invalida a cena e só então `apply_pending_geometry()` move a janela no próximo commit (winit, DRM e tick de flush IPC). Após aplicar, `sync_model()` publica a geometria efetiva por patch.
- Descoberto: WebKit throttleia `requestAnimationFrame` com a janela oculta; fallback de 16 ms garante o ack dentro do orçamento. Sem `sync_model()` pós-apply, o modelo ficava em 200 enquanto o DOM ia a 212 (desalinhamento).
- Evidência: `IPC: comando set_geometry aceito` → `ack IPC serial=1 autorizado` → `geometria aplicada serial=1 em 37959µs (após ack)` → `fatia vertical ... dom=212px|geo=212|tx=1` (~38 ms, ≤ 3 frames). `scripts/check.sh` verde; ADR-003 atualizada.
- Limitação: uma transação por vez (decisão 2 do spike); arrasto contínuo/bordas em M5-02 e captura visual em M9-03.

### 2026-11-27 · @opencode · M3-09 — fatia vertical (ponte provada)
- Entregue: página HTML/JS pura (sem SDK) decorando a janela `foot` sobre a ponte IPC real: moldura com `<div data-fw-hole>`, barra com botões `close`/`minimize`/`maximize` e arrasto que envia `move` por deltas. A página recebe `snapshot`/`patch` reais e recalcula os buracos a cada geometria.
- Descoberto: (1) mensagens que chegam antes do registro do listener no JS eram perdidas — o bridge agora bufferiza no Rust e a página sinaliza `ready`; (2) `const window = clientWindow()` sombreava o global `window` e impedia `window.fw.command` — renomeado para `client`; (3) o snapshot precisa ser re-sincronizado ao conectar (`sync_model()`) para incluir janelas mapeadas antes do shell.
- Evidência: `RUST_LOG=info timeout 14s ./target/debug/fw-compositor --watchdog-seconds=9 foot ./target/debug/fw-shell-host` → `IPC: comando focus/maximize/move/maximize aceito`, `bridge JS pronto: 3 mensagem(ns) repassada(s)`, `bridge JS → IPC: ok {focused} | demo: max/move/restore ok`, `fatia vertical (moldura DOM): false|foot|696px`, `holes: 2 região(ões)`, sem crash. `scripts/check.sh` verde.
- **R1 (geometria):** mitigado nesta fatia porque a moldura segue as geometrias do modelo e o `move` é autoridade do Rust (sem carreira DOM↔janela); a transação ADR-003 (`setGeometry`+ack) ainda precisa ser integrada em M3-04 antes de arrasto de bordas/M5-02. **R2 (alpha/input):** validado — alpha do WebKit preservado, `holes` gera input region e o hit-test no compositor entrega o buraco ao cliente (M3-03); o shell não travou nem derrubou o compositor.
- Limitação: captura de tela em TTY para provar visualmente a oclusão continua em HW-09; a demonstração foi aninhada (winit) na máquina NVIDIA real.

### 2026-11-27 · @opencode · M3-03
- Entregue: buracos em produção (ADR-004). A página `fw://hello` mede os retângulos visíveis com `getBoundingClientRect()` e envia `holes` por IPC; o compositor guarda as regiões, ecoa para o shell aplicar `set_input_region` no GDK e usa hit-test com buracos (`surface_under_with_holes`/`window_under_with_holes`) para ponteiro e foco. Módulo puro `holes.rs` com testes de fronteira.
- Descoberto: `"#close"` dentro da string bruta `r#"..."#` do HTML encerrava a string Rust precocemente — trocado por aspas simples no JS.
- Evidência: `RUST_LOG=info timeout 15s ./target/debug/fw-compositor --watchdog-seconds=9 --holes-test foot ./target/debug/fw-shell-host` → `holes: 2 região(ões) visível(is) recebida(s)`, `set_input_region: 2 retângulo(s)`, `hit-test buraco (250,240): cliente`, `hit-test painel (126,110): shell`; 43 testes no bin; `scripts/check.sh` verde.
- Próximo: M3-09 (fatia vertical: moldura HTML decorando `foot` com botões via comandos) e M4-03/M4-04.

### 2026-11-27 · @opencode · M3-01
- Entregue: ponte IPC real (`crates/fw-compositor/src/ipc.rs` + `crates/fw-shell-host/src/ipc.rs`). O compositor publica `FW_IPC_SOCKET`, envia snapshot ao conectar, faz broadcast de patches/eventos a cada 16 ms e valida comandos no estado; um timer separado não bloqueia o shell. O shell host cria uma janela por monitor GDK com `fw://hello/index.html`, CSP `default-src 'none'`, bridge `window.fw`/`__fwReceive` e app_id privilegiado `dev.fastwayland.shell`.
- Descoberto: uma única leitura do socket pode trazer vários frames; o consumer precisa drenar o codec antes de ler de novo. `connect_script_message_received` do webkit6 0.5 exige `world_name` como primeiro argumento.
- Evidência: `RUST_LOG=info timeout 15s ./target/debug/fw-compositor --watchdog-seconds=10 --keybind-test foot ./target/debug/fw-shell-host` → shell conectado, snapshot enviado, `app_id_changed: shell host privilegiado`, `bridge JS → IPC: ok {"focused":...}`, `bridge IPC → JS: atalho: n=9`, 60 FPS no frame clock, sem crash; teste sintético de IPC no bin (41 testes). `scripts/check.sh` verde.
- Decisão: aceleração NVIDIA documentada em ADR-001 (EGL externo GBM/Wayland instalado), fallback `WEBKIT_DISABLE_COMPOSITING_MODE=1`. RSS ~294 MB acima do orçamento permanece com M9-03; oclusão visual fica em M3-03/HW-09.
- Próximo: M3-03 (holes em produção) e M3-09 (fatia vertical decorando `foot`), depois M4-03/M4-04.

### 2026-11-27 · @opencode · M4-06
- Entregue: `packages/core/src/layouts.ts` com o contrato `Layout = (windows, area) => Placement[]` do north-star §6 e as funções puras `floating()`, `tiling({gaps, masterWidth})` e `bsp({gaps, ratio})`. Minimized não ocupa espaço; floating preserva a geometria dentro do output; fullscreen cobre a área; gaps são limitados para não produzir dimensões negativas.
- Evidência: 4 testes de propriedade com gerador LCG determinístico (200 casos por configuração) verificando ids únicos, contagem, limites, não sobreposição de tiled, cobertura fullscreen e determinismo. `pnpm --filter @fast-wayland/core run test` → 19 testes OK; `scripts/check.sh` verde.
- Próximo: M4-03/M4-04 (hooks/componentes React) ou a fatia M3-01/M3-09, que agora tem core+mock prontos para consumir.

### 2026-11-27 · @opencode · M4-02
- Entregue: pacote `@fast-wayland/fw-mock` com `MockCompositor` determinístico (snapshot/patch/evento, resultados de comando scriptáveis, captura de comandos recebidos) e transporte loopback que usa o codec real do core — sem sockets, Wayland ou GPU. Clientes que conectam depois do estado inicial recebem o snapshot enfileirado.
- Descoberto: vitest 5.1.2 exige Node 22+, incompatível com o Node 20.19.2 da ADR-000; pinado vitest 3.2.4. O postinstall do `esbuild` precisou de aprovação explícita (`allowBuilds: esbuild: true` no workspace) por causa da política de supply-chain do pnpm 12.
- Evidência: `pnpm --filter @fast-wayland/fw-mock run test` → vitest 3.2.4, 4 testes OK (handshake/snapshot, patches/eventos, comandos sucesso/recusa, rollback otimista); `scripts/check.sh` verde com lockfile congelado.
- Próximo: M4-06 (layouts puros) e a fatia M3-01/M3-09 (shell host + ponte IPC).

### 2026-11-27 · @opencode · M4-01
- Entregue: `@fast-wayland/core` deixa de ser skeleton: `codec.ts` (framing idêntico ao Rust, u32 big-endian + JSON, limite 1 MiB, decoder incremental e validação de mensagens), `state.ts`/`store.ts` (snapshots e patches por slice, `getSnapshot`/`subscribe` para `useSyncExternalStore`, `select` com cache e patches inversos), `client.ts` (`hello`/`hello_ok`, comandos correlacionados com timeout, eventos, `holes`/`ack` e `commandOptimistic` com rollback). `MockTransport` em memória nos testes.
- Descoberto: rollback otimista precisa restaurar o valor anterior de um `set` (não apenas remover a chave), senão `false` vira `undefined`. Corrigido e coberto por teste.
- Evidência: `pnpm --filter @fast-wayland/core run typecheck/build/test` → 15 testes OK (codec 3, client 6, store 4, skeleton 2); `scripts/check.sh` verde.
- Próximo: M4-02 (`fw-mock` como pacote reutilizável) e M4-06 (layouts puros), em paralelo à fatia M3-01/M3-09.

### 2026-11-27 · @opencode · M2-05
- Entregue: `keybinds.rs` com parser/validação de combinações (`Super+1..9`, `Super+Shift+Left`), registry no `FwState` e matching exato de modificadores por keycode. `process_input_event` intercepta o atalho **antes** do seat (não vaza para o cliente focado), preservando `Ctrl+Alt+Shift+Esc`. `Super+n` troca o workspace ativo no modelo (1..9 placeholders até M5-01) e enfileira `fw_ipc::Message::Event { name: "keybind", data: { combo, key, n } }` — fila limitada a 64 eventos para não crescer com shell travado. Flag `--keybind-test` com `foot`.
- Descoberto: o compositor ainda não tem socket IPC (M3-01); a ponte vai drenar `drain_events()`. Clippy exigiu `allow(clippy::struct_excessive_bools)` documentado em `Modifiers` (quatro bits independentes) e braços explícitos em vez de `_`.
- Evidência: `RUST_LOG=info timeout 12s ./target/debug/fw-compositor --watchdog-seconds=6 --keybind-test foot` → app `foot` focado, `Super+3/7/9 interceptado com app focado e sem shell`, workspace ativo 3→7→9, eventos com `n=3/7/9`; 4 testes novos + 39 no bin; `scripts/check.sh` verde.
- Próximo: fatia vertical M3-01/M3-09 (shell host + ponte IPC + decoração HTML de 1 janela) e, em paralelo, M4-01/M4-02/M4-06.

### 2026-11-27 · @opencode · INF-04
- Entregue: ADR-000 corrigido (driver real 620.70.10, não 550.163.01) com seção de auditoria: `nvidia-smi` (KMD 620.70.10, UMD CUDA 13.5), `/sys/module/nvidia/version`, `/proc/driver/nvidia/version`, `dpkg -l`/`apt-cache policy` (origem: repo CUDA da NVIDIA para Debian 13, módulo aberto via DKMS, resíduos `rc` 550.163.01), `nvidia-drm.modeset=Y`, `glxinfo -B` 4.6.0. `modinfo` e `vulkaninfo` ausentes — registrado. WebKitGTK agora 2.54.3 (upgrade via stable-security).
- Descoberto: não há divergência userspace/kernel; a versão antiga do ADR vinha de pacotes Debian stable apenas com resíduos de configuração. `fw doctor` agora lê `/sys/module/nvidia/version` (fallback `/proc/driver/nvidia/version`), reporta userspace via `nvidia-smi`/modeset e avisa se divergirem — 2 testes novos em `crates/fw-cli/src/lib.rs`.
- Evidência: `cargo run -q -p fw-cli -- doctor` → `kernel 620.70.10`, `userspace 620.70.10`, `modeset Y`, sem aviso; `cargo test -p fw-cli` OK; `scripts/check.sh` verde.
- Próximo: M2-05 (keybinds `Super+1..9` no compositor, inclusive com shell travado). M1-12/ADR-005 continua medindo capacidades reais (GBM/dmabuf/explicit sync) — a versão não presume suporte.

### 2026-11-27 · @opencode · INF-03
- Verificado (sem código novo): `docs/spec/north-star.md` está no repositório (531 linhas, 12 blocos `@conformance`, cobrindo Context API, decoração, snap, layouts, taskbar, widgets, overlays, atalhos, permissões e CSS) e `AGENTS.md` manda ler a seção correspondente antes de implementar hook/componente (linha 16). Entrega original no commit `de88525`.
- Evidência: `wc -l`, `grep -c '@conformance'`, `grep -n north-star AGENTS.md`, `git show --stat de88525`. `scripts/check.sh` segue verde.
- Próximo: INF-04 (versões reais do driver NVIDIA + `fw doctor` ler o módulo do kernel) e M2-05.

### 2026-11-27 · @opencode · INF-02
- Entregue: `scripts/roadmap-lint.sh` valida estados (`[ ]`, `[x]`, `[~ @id AAAA-MM-DD]`, `[!]`, `[-]`), IDs únicos, deps existentes (incluindo fases/gates e expressões `todos ...`), cancelado com motivo+destino e `[x]` com aceite não vazio. Novo `scripts/test-roadmap-lint.sh` (6 mutações inválidas) e ambos integrados no `check.sh`.
- Descoberto: o motivo de `[!]`/`[-]` pode estar no campo aceite em vez do marcador; o validador aceita as duas formas. O ROADMAP tem 109 tarefas e deps livres (`todos W11`, `todos os anteriores`) que precisaram de exceção explícita.
- Evidência: `scripts/roadmap-lint.sh` → `OK (109 tarefas)`; `scripts/test-roadmap-lint.sh` → `OK` (estado inventado `[?]`, claim malformado, ID duplicado, dep `M9-99`, cancelado sem destino, `[x]` sem aceite falharam conforme esperado); `scripts/check.sh` verde.
- Próximo: INF-03 (já presente: `docs/spec/north-star.md` e AGENTS.md referenciando) e M2-05 (keybinds `Super+1..9` no compositor).

### 2026-11-27 · @opencode · INF-01
- Entregue: `scripts/status.sh` normaliza os marcadores do ROADMAP (`[-]` conta como resolvido e não bloqueia fase/gate; `[!]` vira Bloqueio; `[~]` vira Em andamento), escolhe a próxima tarefa pela ordem do ROADMAP, deriva "Decisões abertas" do campo `Status:` dos ADRs (`FW_ADR_DIR` permite fixtures), lista HW pendentes e condiciona G1 a HW-01..HW-08. Novo `scripts/test-status.sh` roda dentro do `check.sh`.
- Descoberto: o parser antigo dependia de um estado `item-cancelado` que não existe mais no formato atual; por isso `[-]` (M1-11) era contado como pendente. O campo `Status:` dos ADRs usa `**Status:**`, com os asterisks depois do dois-pontos — o regex precisou aceitar `Status[\*:]*`.
- Evidência: `scripts/test-status.sh` → `OK` (fixtures com ADR final/rascunho, `[ ]`/`[~]`/`[!]`/`[-]`/HW pendente e G1 fechando após HW-01..08); STATUS gerado com `nenhuma ADR em aberto (finais: ADR-000, ADR-001, ADR-003, ADR-004)` e `13 item(ns)` de HW pendente; `scripts/check.sh` verde.
- Próximo: INF-02 (`roadmap-lint.sh` + `check.sh`). INF-03 (north-star) já está presente em `docs/spec/north-star.md` e referenciado no AGENTS.md; INF-04 (driver NVIDIA real) segue separado.

### 2026-11-27 · @opencode · M2-04
- Entregue: `commands.rs` com os nove comandos tipados e `parse_command()` validando campos, tipos e intervalos; `FwState::dispatch_command()` aplica cada comando ao Space/toplevel (incluindo `setGeometry` com serial da transação ADR-003). Aliases `moveToWorkspace`/`setGeometry` aceitos. Flag `--command-test` para validação com cliente real.
- Evidência: 8 testes unitários (um por comando/grupo, com recusas) e `RUST_LOG=info ./fw-compositor --watchdog-seconds=7 --command-test foot` → `command-test: 11 aceito(s), 2 recusado(s)` (`explode` e `resize` com width 0). `scripts/check.sh` verde.
- Próximo: M2-05 (registro de keybinds no compositor `Super+1..9` com parâmetro e eventos).

### 2026-11-27 · @opencode · M2-03
- Entregue: `model.rs` no compositor com `DesktopState` (windows, workspaces, outputs, urgência), `WindowState`/`WorkspaceState`/`OutputState`/`Geometry`, `diff()` por slice usando `fw_ipc::SlicePatch`, `apply_patch()` simétrico e `snapshot()`. `FwState` passa a manter `model` e `pending_patches`, com `sync_model()` alimentado pelo Space/outputs (foco, minimização, max/fullscreen, escala percentual) e `log_model_summary()` para diagnóstico.
- Descoberto: `ToplevelStateSet` não é `Copy` dentro do `MutexGuard`, então os flags são clonados antes de consultar; `Window` tem interior mutability e não serve como chave de `HashSet`, trocado por `Vec`.
- Evidência: 5 testes unitários de diff (incluindo roundtrip diff→apply) e `cargo test --workspace` OK; `RUST_LOG=info ./fw-compositor --watchdog-seconds=7 --damage-test foot` → `modelo: 1 janela(s), 1 workspace(s), 1 output(s), 5 patch(es) pendente(s)`. `scripts/check.sh` verde.
- Próximo: M2-04 (comandos focus/close/minimize/maximize/fullscreen/move/resize/moveToWorkspace/setGeometry com validação de entrada).

### 2026-11-27 · @opencode · M2-02
- Entregue: geração dos tipos do protocolo IPC para TypeScript com `ts-rs 12.0.1` (versão exata, rust-version 1.78). `Message`, `SlicePatch`, `PatchOp` e `Region` derivam `TS` e são exportados por um teste para `packages/core/src/generated/*.ts`; `ipc-types.ts` reexporta e `index.ts` expõe publicamente.
- Descoberto: `serde-json-impl` do ts-rs gera imports de `JsonValue` fora do pacote; resolver com `#[ts(type = "unknown")]` nos campos JSON. No modo Node16 do TypeScript os imports relativos precisam de extensão: `with_import_extension("js")`. `u64` vira `number` via `with_large_int("number")`.
- Evidência: `check.sh` agora roda `git diff --quiet HEAD -- packages/core/src/generated` após `cargo test`; alterar o `export_to` de `Region` e rodar o check resultou em exit 1 com `✗ generated TS types are stale`; revertido/regenerado, check verde. `cargo test -p fw-ipc`: 9 unitários + 1 integração. `scripts/check.sh` verde.
- Próximo: M2-03 (modelo de estado no compositor: windows, workspaces, outputs, urgência; patches por slice).

### 2026-11-27 · @opencode · M2-01
- Entregue: crate `fw-ipc` com protocolo v1 — mensagens `hello`/`hello_ok`, `snapshot`, `patch` (por slice), `command`/`command_result`, `event`, `holes`, `ack`; negociação `min(cliente, 1)`, codec incremental com framing de 4 bytes + JSON e limite de 1 MiB, helpers `write_frame`/`read_frame` para streams síncronos.
- Evidência: `cargo test -p fw-ipc` → 8 testes unitários + 1 teste de integração sobre `UnixStream::pair` (handshake, snapshot, patch, comando/resultado, evento, holes e ack). Campos futuros ignorados, tipo desconhecido e frame gigante recusados; stream truncado → `UnexpectedEof`. `scripts/check.sh` verde.
- Descoberto: `scripts/status.sh` tratava `M1-11` (cancelado pelo usuário) como pendente e só procurava a próxima tarefa dentro da fase atual; corrigido para marcar cancelados como concluídos e procurar em todas as fases. STATUS agora mostra fase M2 e próxima M2-02.
- Próximo: M2-02 (geração de tipos TS a partir de Rust integrada ao `check.sh`).

### 2026-11-27 · @opencode · M1-10
- Entregue: redraw sob demanda nos backends winit e DRM. `wayland_source.rs` despacha clientes pelo fd do `Display` (via `Generic<OwnedFd>` + `dup`), substituindo o dispatch que acontecia a cada redraw/VBlank; `needs_redraw` é invalidado por input, commits, foco, resize, layer-shell e lock. Idle callbacks recorrentes pedem frame ao winit / desenham outputs DRM somente quando sujos. `--damage-test` expõe contadores e detecção de candidato fullscreen opaco; `damage.rs` contém a lógica pura testada.
- Descoberto: `insert_idle` do calloop é `FnOnce`, então o callback precisa se reagendar via `WeakLoopHandle`. `Window` do winit não é `Clone`, por isso o backend é compartilhado como `Rc<RefCell<_>>`. O `OutputDamageTracker` do Smithay já recorta regiões opacas/ocultas, então o caminho fullscreen opaco evita compositions desnecessárias; o page-flip bruto do dmabuf do cliente depende da integração multi-GPU (M9-05).
- Evidência: `RUST_LOG=info ./fw-compositor --watchdog-seconds=6 --damage-test /bin/true` → `damage tracking: 5 frame(s) desenhado(s), 1 ignorado(s) sem dano` em 6 s (antes: redraw contínuo); com `foot` → 19 frames em 3 s e `app_id_changed: "foot"`, sem crash. `cargo test --workspace` e `scripts/check.sh` verdes.
- Limitação: medição de CPU/GPU em TTY e page-flip direto de dmabuf ficam em `hw-test.sh` / M9-05.
- Estado: fase M1 concluída; G1 ainda depende de M2+M3.

### 2026-11-27 · @opencode · M1-09
- Entregue: watchdog gracioso via `LoopSignal` (códigos 70 limite absoluto / 71 sem heartbeat, lidos pelo `main` após o loop, sem `process::exit` na thread), panic hook + `catch_unwind` com código 72 (`--crash-test`), atalho de emergência preservado com código 0, `.desktop` de sessão e unidade systemd --user com `ExecStart=<fw> run`, e comandos `fw run`, `fw dev` e `fw install-session [--system] [--prefix=PATH] [--uninstall]`.
- Descoberto: o template da unidade apontava inicialmente para `fw-compositor run` — errado, quem escolhe o backend é `fw run`. Corrigido e coberto por teste (`service_content`).
- Evidência: `--watchdog-seconds=1 --protocol-test` → exit 70 com `fw-watchdog: limite de 1s atingido`; `--crash-test` → exit 72 com `panic no compositor em ...`; `fw install-session --prefix=/tmp/...` gravou `.desktop` válido e a unidade com `ExecStart=<...>/fw run`, `--uninstall` removeu ambos; `cargo test --workspace` e `scripts/check.sh` verdes.
- Limitação: login real no GDM/SDDM/greetd e restauração de VT em TTY dependem de hardware — procedimento em `scripts/hw-test.sh`.
- Próximo: M1-10 (scanout direto para fullscreen opaco + damage tracking correto).

### 2026-11-27 · @opencode · M1-08
- Entregue: quatro protocolos de desktop — `zwlr_layer_shell_v1` (mapeado no `LayerMap` do output, configure com o tamanho do output, frames/presentation-time integrados), `ext_foreign_toplevel_list_v1` (handle publicado/atualizado/fechado junto ao xdg toplevel), `ext_idle_notifier_v1` + `zwp_idle_inhibit_manager_v1` (timers calloop, `idled`/`resumed` e inibição; atividade notificada no input) e `ext_session_lock_v1` (`locked` confirmado, lock surfaces dimensionadas, foco limpo e janelas de clientes suprimidas no render).
- Descoberto: todos os protocolos existem no Smithay 0.7, mas `IdleNotifierState<D>` exige `LoopHandle<'static, FwState>` enquanto o loop usa `CalloopData`; por isso o idle-notify foi implementado diretamente. `WlRegistry::bind` recebe `(name, version, qh, udata)` — a ordem trocada gerava "Invalid binding ... version 9". O evento `toplevel` cria um handle filho e exige `event_created_child!`, senão o wayland-client aborta.
- Evidência: novo `--protocol-test` headless (output sintético 1280x720, dispatch por timer, sem GPU/display) e `tests/desktop_protocols.rs` com cliente sintático; `cargo test -p fw-compositor --test desktop_protocols` → 1 passed, sem erros de protocolo; `scripts/check.sh` verde. Os três `lock().unwrap()` dos timers foram substituídos por helpers tolerantes a mutex envenenado.
- Limitação: `waybar`/`swaylock` não estão instalados neste ambiente; procedimento manual registrado em `scripts/hw-test.sh` (painel ancorado, lock sem vazamento, idle em cliente real).
- Próximo: M1-09 (watchdog/atalho/crash handler + sessão systemd --user e `.desktop`).

### 2026-11-27 · @opencode · M1-07
- Entregue: globals `zwp_linux_dmabuf_v1` (ARGB8888/XRGB8888 lineares), `wp_viewporter`, `wp_presentation` (clk monotonic), `wp_fractional_scale_manager_v1` (escala do output aplicada a cada toplevel/popup) e `wp_single_pixel_buffer_manager_v1`; `DmabufHandler` aceita buffers e notifica o cliente (textura importada lazy pelo renderer); callbacks de presentation-time são drenados e respondidos nos loops winit e DRM.
- Descoberto: todos os cinco protocolos já existem no Smithay 0.7 (contrariando suspeita inicial). Não existem `DmabufState::new_with_formats`, `PresentationHandler::frame` nem `import_dmabuf_buffer` — o caminho real é `create_global`, `PresentationFeedbackCachedState::callbacks` + `presented(...)` e `ImportAll` na hora do desenho.
- Evidência: `--output-scale=1.5 --watchdog-seconds=5 foot weston-terminal gnome-calculator` → `protocolos dmabuf/viewporter/presentation/fractional-scale/single-pixel registrados`, sem panic; Firefox ESR isolado abriu com `app_id_changed: "firefox-esr"`, sem panic. `check.sh` verde.
- Limitação: nenhum cliente acionou dmabuf ou presentation-time na sessão aninhada (Firefox usou SHM); ausência de artefatos depende de validação visual em hardware (M1-07 em `hw-test.sh`, captura em M3-03).
- Próximo: M1-08 (layer-shell, foreign-toplevel, idle-notify, ext-session-lock).

### 2026-11-27 · @opencode · M1-06
- Entregue: `handlers/selection.rs` com clipboard/primary (`SelectionHandler::SelectionUserData = String`, `new_selection`/`send_selection`, `PrimarySelectionHandler`), DnD de cliente e servidor (`ClientDndGrabHandler`/`ServerDndGrabHandler`), `focus_changed` ligado a `set_data_device_focus` + `set_primary_focus` e flag `--selection-test` que publica seleções do compositor.
- Descoberto: Smithay 0.7 não tem `SelectionSource::new/send`, `SelectionRequest` nem `DataDeviceHandler::drop_handler` — os equivalentes são funções livres (`set_data_device_selection`, `set_primary_selection`, `request_*_client_selection`, `start_dnd`) e callbacks `dropped`. `SelectionSource` só expõe `mime_types()`; o dado vem do `SelectionUserData` do compositor. O serial de `set_selection` de cliente é ignorado pelo servidor 0.7 (valida só o foco do data device).
- Evidência: teste unitário `payload_is_written_to_the_offer_fd` (UnixStream::pair) → payload escrito integralmente; `--selection-test --watchdog-seconds=4 foot` → `clipboard e primary publicados pelo compositor`, sem panic; `scripts/check.sh` verde (16 testes Rust no bin).
- Limitação: `wl-copy`/`wl-paste` ausentes e nenhum cliente DnD no ambiente aninhado; copiar/colar entre 2 apps e DnD reais registrados em `scripts/hw-test.sh` (M1-06).
- Próximo: M1-07 (dmabuf, viewporter, presentation-time, fractional-scale, single-pixel-buffer).

### 2026-11-27 · @opencode · M1-05
- Entregue: política de foco/z-order centralizada (`FwState::focus_window`/`clear_focus`; nova janela sobe e ganha foco), `XdgActivationState` com validação de token (<10 s) e serial de input, `PointerConstraintsState` (ativa constraint só na superfície focada), `RelativePointerManagerState` e o braço `InputEvent::PointerMotion` em `process_input_event`; flags `--relative-test` e token externo sintético no `--selftest`.
- Descoberto: Smithay 0.7 não tem `RelativePointerState` nem `send_relative_motion` públicos — o envio é automático por `PointerHandle::relative_motion`. Só libinput/DRM produz `PointerMotion`; winit emite apenas `PointerMotionAbsolute`, então `fw dev` não exercita o caminho relativo sem teste sintético. `xdg-activation` em 0.7 usa `create_external_token(XdgActivationTokenData)` (não `create_token`) e tokens não são removidos automaticamente — o compositor deve chamar `remove_token`.
- Evidência: `--selftest --relative-test --watchdog-seconds=6 foot` → protocolos registrados, `foco aplicado` na abertura e no selftest, `xdg-activation: ativando ... (token ...)`, 3× `relative motion sintético: (12,-4)`, sem panic. Pedido real do `gnome-calculator` recusado por serial inválido (sem input na sessão aninhada) — validação funcionando. `check.sh` verde.
- Decisão: nenhuma ADR nova. `hw-test.sh` ganhou M1-05 (jogo/Blender em TTY) e M1-05b (validação sintética).
- Limitação: nenhum cliente com pointer-lock no ambiente; captura real de mouse e constraints precisam de TTY/jogo (M1-05 em `hw-test.sh`).
- Próximo: M1-06 (clipboard, primary selection e drag-and-drop).

### 2026-11-27 · @opencode · M1-04
- Entregue: `xdg-decoration` SSD (`XdgDecorationState`/`XdgDecorationHandler`), configure inicial antes do primeiro commit, estados maximize/unmaximize/fullscreen/unfullscreen/minimize com `ToplevelState`+bounds, popup `unconstrain` com `send_pending_configure` e `reposition_request` com `send_repositioned`, popup grabs com `PopupKeyboardGrab`/`PopupPointerGrab`, e `--xdg-test` (sequência de estados + resize 640×480 com ack medido no commit).
- Descoberto: no Smithay 0.7 os métodos são `maximize_request`/`fullscreen_request` (não `request_*`) e os defaults só reenviam configure — sem `with_pending_state` o cliente nunca fica sabendo que foi maximizado. `minimize` não é um `xdg_toplevel::State`: é política do compositor (aqui: unmap do `Space`). O ack do resize xdg (`ack_configure` + commit) é distinto do ack do ADR-003 (IPC JS). Firefox só entrou no compositor com `-no-remote --profile` isolado e `WAYLAND_DISPLAY` explícito (havia instância na GNOME).
- Evidência: `--xdg-test` com foot/gnome-calculator → `app_id` `"foot"`/`"org.gnome.Calculator"`, SSD oferecido e aceito, estados aplicados, resize `640x480` acked e `aplicado no commit: 640x480`; weston-terminal → `643x475` (quantização do terminal); Firefox ESR → `app_id "firefox-esr"`, resize `640x480` acked e aplicado. `check.sh` verde.
- Decisão: nenhuma ADR nova; ADR-003 segue separada do configure/ack xdg. Arrasto interativo fica em M5-02; restauração avançada de minimize em M5-03.
- Limitação: Qt não estava instalado neste ambiente; os testes cobriram GTK4 (`gnome-calculator`), foot, weston-terminal e Firefox ESR. Validação visual/pixels segue pendente (M3-03).
- Próximo: M1-05 (z-order, foco, ativação, pointer-constraints, relative-pointer).

### 2026-11-27 · @opencode · M1-03
- Entregue: seat configurável (`FW_XKB_LAYOUT=br(abnt2)`, `FW_XKB_OPTIONS`, `FW_KEYBOARD_REPEAT_DELAY/RATE`) e `FW_CURSOR_THEME/SIZE`; novo `cursor.rs` com loader Xcursor + cache + elementos de render (surface/nomeado) e hotspot; protocolo `wp_cursor_shape_v1` (`CursorShapeManagerState` + `delegate_cursor_shape!` + `TabletSeatHandler`) ligado ao `SeatHandler::cursor_image`; cursor desenhado acima das janelas nos backends winit e DRM.
- Descoberto: Smithay 0.7 **não** tem loader de tema e não expõe `CursorShapeSurfaceData`/`WaylandCursorSurface` — `CursorImageStatus::Named` só carrega o nome Xcursor; `wayland-cursor` exige conexão client-side. Solução: dependência exata `xcursor =0.3.11` (já resolvida no lockfile) lendo arquivos do tema + `MemoryRenderBuffer`/`ImportMem`; `Fourcc::Abgr8888` com `pixels_rgba` casa com GL_RGBA no GLES do Smithay. O hook de forma é `SeatHandler::cursor_image`, disparado pelo `set_shape` com validação de serial.
- Evidência: `FW_XKB_LAYOUT='br(abnt2)' FW_CURSOR_THEME=Adwaita ...` → `XkbConfig { layout: "br", variant: "abnt2" }`, `Loaded Keymap name="Portuguese (Brazil)"`, `wp_cursor_shape_v1 registrado`, `cursor Default carregado do tema (24px)`; `--selftest` com 2 clientes → foco + `move_first_window: delta=(40,30)`; `scripts/check.sh` verde (15 testes Rust no bin).
- Decisão: nenhuma ADR nova (cursor-shape/tema já previstos em ARCHITECTURE §4/§8). Trocar repeat em runtime exigiria recriar o teclado (Smithay 0.7 não tem setter público).
- Limitação: digitação/movimento com periféricos físicos fica para validação de sessão em TTY (M1-09/G1); aqui o caminho de input é o do spike (winit/libinput) e foco/movimento foram exercitados programaticamente. Logs EGL `BAD_DISPLAY` no teardown do watchdog continuam conhecidos.
- Próximo: M1-04 (xdg-shell completo + xdg-decoration).

### 2026-11-27 · @opencode · M1-02
- Entregue: `outputs.rs` (escala fracionária por conector, layout lado a lado, reconciliação pura de hotplug Added/Removed/Moved/Resized/Rescaled + 7 testes), `--output-scale`/`--output-test`/`FW_OUTPUT_SCALE`, escala aplicada no output winit e backend DRM reescrito com um `Output` global + surface + damage tracker por conector, VBlank por CRTC, re-scan via `UdevBackend` e frame callbacks filtrados pelo output.
- Descoberto: Smithay 0.7 expõe `Scale::{Integer,Fractional,Custom}` em `Output::change_current_state`, mas `DrmEvent` só tem VBlank/Error — hotplug precisa vir do `UdevBackend` (`Added/Changed/Removed`) com re-sondagem dos conectores (`get_connector(handle, true)`). CRTCs são escolhidos em ordem (atual → encoders → livres) sem reutilização; GPU adicional é ignorada com aviso (multi-GPU → M9-05). `Output::create_global` devolve `GlobalId` (em `wayland_server::backend`) que precisa ser removido no unplug.
- Evidência: `target/debug/fw-compositor --output-test` → `output-test: OK`, 2 outputs ao ligar, +DP-2/-DP-2 com 1 mudança cada, rescala sem sobreposição, exit 0; runtime aninhado com `--output-scale=1.5` → `output winit winit-0: 1.5×, 1280x800`, sem panic; `scripts/check.sh` verde.
- Decisão: nenhuma ADR nova (implementação do que ARCHITECTURE §8 já previa). Backend DRM agora atende clientes Wayland no VBlank (antes desenhava só cor sólida) e remove globals no unplug; falha ao criar um output só loga e é tentada de novo no próximo evento.
- Limitação: hotplug em monitor físico não executado aqui (ambiente aninhado, sem TTY/SSH seguro); procedimento e pré-requisitos em `scripts/hw-test.sh` (M1-02b) para execução humana. Mensagens EGL `BAD_DISPLAY` no teardown do watchdog são herdadas do spike, não do hotplug.
- Próximo: M1-03 (seat/libinput/keymap/repeat/cursor temas/cursor-shape).

### 2026-11-27 · @opencode · M1-01
- Entregue: `config.rs` (FW_BACKEND, FW_WATCHDOG_SECONDS, FW_XKB_LAYOUT + defaults/testes), `--help`/`--version` e integração da config nos flags do compositor.
- Descoberto: ajuda/versão precisam ser processadas **antes** de `Display::new`/backend/watchdog — na primeira versão `--help` virava cliente e o processo só saía pelo watchdog (300 s). Corrigido; gambiaras de teste com timeout não são mais necessárias.
- Evidência: `fw-compositor --help` lista opções e sai 0; `--version` → 0.1.0; `check.sh` verde.
- Próximo: M1-02 (hotplug/multi-output).

### 2026-11-27 · @opencode · M0-10 — Gate G0
- Congelada a arquitetura: `ARCHITECTURE.md` de candidata para **congelada**, ADR-001/003/004 passaram de rascunho a aceita (ADR-000 já aceita).
- Riscos reavaliados: R1 (geometria), R2 (alpha/input), R6 (DRM em TTY) e R7 (pin Smithay) mitigados; R3 (blur) e R4 (popups) em aberto para M3; R5 em atenção — pico de RSS 293 MB > teto 250 MB/output.
- Decisão: qualquer mudança de arquitetura a partir de agora exige nova ADR e reabertura de G0. `scripts/status.sh` passa a mostrar G0 atingido.
- Limitações herdadas dos spikes: captura visual de oclusão (M3-03), aceite visual da transação (M3-04/M9-03), A/WPE não implementada (só revisitada se M9-03 falhar).

### 2026-11-26 · humano+@opencode · M0-08
- Entregue: watchdog (heartbeat + limite absoluto), atalho `Ctrl+Alt+Shift+Esc`, backend DRM/KMS mínimo via libseat/GBM/EGL/GLES e libinput reaproveitando os handlers do spike; `fw-drm-sys` isola o único `unsafe` com comentário `SAFETY`.
- Correção de trixie: não existe grupo `seat`; `seatd` roda como root/logind e o acesso a `/dev/input` é pelo grupo `input`. Documentado em `docs/tty-test.md`.
- Evidência real (humano, TTY): tela azul sólida desenhada, atalho encerrou com código 0 e voltou ao prompt, `--watchdog-seconds=10` encerrou sozinho com código 70.
- Decisão: sem SSH, o par atalho+watchdog (mais troca de VT pelo kernel) satisfaz a regra de segurança do AGENTS.md.
- Limitação: o spike DRM desenha apenas cor sólida — clientes xdg no TTY ficam para M1/M2.

### 2026-11-26 · @opencode · M0-09
- Entregue: `scripts/soak-m0-09.sh` (build + 1800 s de compositor/shell + relatório RSS/FPS/problemas) e ADR-001 com tabela comparativa B×A e decisão de manter B.
- Evidência: soak iniciado mas interrompido por decisão humana após ~10 min (582 amostras): RSS mediana 240 MB, pico 293 MB; FPS mediana 60; zero WARN/ERROR. Latência de 51,8 ms vem da M0-07.
- Decisão: A (WPE embutido) não implementada — linkar WebKit ao compositor eliminaria o isolamento de crash. B aceita com ressalva: pico de RSS acima do orçamento de 250 MB/output a investigar em M3/M9-03. Soak de 30 min completo pode ser repetido com o script.
- Limitação: período medido não prova estabilidade em 30 min; registrado no ADR e na tarefa.
- Próximo: M0-10 (congelar arquitetura) depende de M0-08, que está bloqueada por segurança de TTY.

### 2026-11-26 · @opencode · M0-08 (bloqueio de ambiente)
- Sintoma: este agente roda dentro de uma sessão Wayland/GNOME (`WAYLAND_DISPLAY=wayland-0`, `DISPLAY=:0`), sem acesso a TTY real, sem SSH de outra máquina confirmado e sem watchdog/atalho de emergência ativos.
- Hipótese: o backend DRM/KMS exigiria trocar de VT e assumir o controle do console; uma falha poderia deixar a máquina sem saída gráfica.
- Decisão: **não** testar DRM/KMS aqui. M0-08 marcada `[!]` no ROADMAP com o motivo. Pré-requisito para retomar: rodar num TTY com `Ctrl+Alt+Shift+Esc` + watchdog (M1-09) e SSH de outra máquina, conforme AGENTS.md.
- Não afeta M0-09 (depende de M0-07, já feita); mas M0-10/G0 dependem de M0-08.

### 2026-11-26 · @opencode · M0-07
- Entregue: transação de geometria em `FwState` (`pending_geometry` + serial + `tx_acked`), aplicação no redraw (commit do shell) e teste contínuo `--geometry-test` com 10 ciclos request/ack. ADR-003 em rascunho.
- Evidência: `set_geometry serial=N ... pendente` → `ack serial=N` → `geometria aplicada ... após ack`; resumo `6 aplicações, média=51838µs, máxima=52964µs, sem desalinhamento (apply após ack)` — ~3 frames a 60 Hz, constante.
- Decisão: novo `setGeometry` durante transação pendente é recusado; `fw-ipc` deve carregar `serial` em `command`/`ack` (M2-01).
- Limitação: gravação em câmera lenta indisponível; ausência de desalinhamento demonstrada pela invariante e pelos logs, não por pixels (reavaliar em M3-04/M9-03).
- Próximo: M0-08 — somente com SSH/atalho de emergência/watchdog ativos; este ambiente é uma sessão Wayland aninhada, sem TTY seguro.

### 2026-11-26 · @opencode · M0-06
- Entregue: plano do shell no compositor (shell elevado no redraw, `shell_window`), contrato `--regions` entre compositor e `fw-shell-host`, 3 clientes em cascata e hit-test programático (`--holes-test`). ADR-004 em rascunho.
- Descoberto: GTK rejeita argumentos desconhecidos em `app.run()` — foi preciso filtrar `--regions` e chamar `run_with_args`. `app_id` chega vazio no `new_toplevel`; o reconhecimento do shell acontece em `app_id_changed`.
- Evidência: `hit-test buraco (250,240): cliente`, `hit-test painel (30,30): shell`, 4 toplevels (shell + 3 clientes), `set_input_region: 2 retângulos`; z-order correto por ordem de desenho.
- Limitação: GNOME Shell `Screenshot` negou acesso e `xwd -root` falhou (`BadMatch`), então não há captura de tela; aceite de z-order ficou demonstrado por ordem de desenho + hit-test. Captura visual fica para M3-03.
- Decisão: `--regions` é temporário; vira mensagem `holes` no `fw-ipc` (M2/M3). `clip-path` do SDK entra em M4.
- Pendente: M0-07 (transação de geometria).

### 2026-11-26 · @opencode · M0-05
- Entregue: crate `fw-shell-host` (GTK4 0.10.3 + webkit6 0.5.0) com página local `fw://spike/index.html` e CSP restritiva, fundo transparente e `set_input_region`; compositor reconhece o host pelo `app_id`. ADR-001 em rascunho compara B (host separado) × A (WPE embutido).
- Descoberto: GTK4 removeu `set_app_paintable`/`set_visual` — transparência vem de superfície ARGB + CSS `window { background: transparent; }`. `gdk_display_supports_input_shapes() == true`. `gtk4 0.11.x` exige Rust 1.92, por isso 0.10.3.
- Evidência: `alpha: body rgba(0,0,0,0), painel rgba(20,24,32,0.55)`; `set_input_region: 2 retângulos`; `FPS: 59–60` (frame clock com `queue_draw`); `RSS: 228→242 MB` (orçamento ~250 MB/output — margem estreita); `app_id_changed: shell host privilegiado detectado`.
- Limitação: sem ferramenta de captura no compositor, a alpha foi validada no DOM/CSS, não visualmente sobre o cliente; o plano do shell separado e o teste A×B de 30 min ficam para M3/M0-09.
- Decisão provisória: manter B (isolamento de crash) até M0-09.
- Pendente: M0-06 (buracos/oclusão/hit-test).

### 2026-11-26 · @opencode · M0-04
- Entregue: Spike S1 em `fw-compositor` — Smithay 0.7.0 pinado + backend winit, xdg-shell, seat com teclado/ponteiro, render GLES, foco e movimento programáticos (`--selftest`, tecla F2). Código adaptado de `smallvil` v0.7.0 (MIT; `THIRD_PARTY_NOTICES.md`).
- Descoberto: Smithay `master` exige Rust 1.88/edition 2024; com `resolver.incompatible-rust-versions = "fallback"` o Cargo rebaixou `calloop` 0.14.5→0.14.4 e `wayland-protocols` 0.32.13→0.32.12 para o rustc 1.85.1. O linker do compositor precisa de `libxkbcommon-dev` (já no bootstrap); nesta máquina foi usado symlink temporário em `/tmp`.
- Evidência: `RUST_LOG=info ... fw-compositor --selftest gnome-calculator gnome-calculator` → 2 clientes xdg mapeados, `foco programático aplicado (serial Serial(3))`, `move_first_window: delta=(40,30)`, EGL/OpenGL ES 3.2 via NVIDIA 550.163.01; `check.sh` verde (com RUSTFLAGS do workaround).
- Decisão: movimento por arrasto do cliente fica para M5-02; neste spike a autoridade de geometria é o Rust (`FwState::move_first_window`), antecipando ADR-003.
- Pendente: M0-05 (alpha do WebKitGTK 6.0 sobre cliente).

### 2026-11-26 · @opencode · M0-03
- Entregue: `scripts/bootstrap-trixie.sh`, crate `fw-cli` com `fw doctor` (std puro, 3 testes) e `docs/adr/ADR-000-ambiente.md` com `apt-cache policy` real e hardware medido; `ARCHITECTURE.md` §2 e `status.sh` atualizados.
- Descoberto: WebKitGTK 6.0 é `libwebkitgtk-6.0-4/-dev` (2.52.6 instalado, 2.54.3 em `stable-security`); WPE 2.0 é `libwpewebkit-2.0-1/-dev` 2.48.3; `clippy` no apt chama-se `rust-clippy`; **pnpm não tem pacote Debian** (usar npm).
- Decisão: WebKitGTK 6.0 permanece o padrão (hipótese B); WPE fica como plano B para M0-09; diferença 2.52.6→2.54.3 a observar nas medições de alpha.
- Evidência: `apt-get -s` simulou 150 pacotes sem erros; `cargo run -p fw-cli -- doctor` imprimiu diagnóstico completo (RTX 3060 / NVIDIA 550.163.01); `bash scripts/check.sh` → `All checks passed ✓`.
- Limitação: instalação real em trixie limpa não executada nesta máquina (sudo exige senha e a sessão usa WebKitGTK); validar em VM no decorrer dos spikes.
- Pendente: M0-04 (Spike S1).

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
