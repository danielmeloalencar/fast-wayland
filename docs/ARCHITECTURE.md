# ARCHITECTURE — fast-wayland

> Status: **congelada (G0, 2026-11-27)**. As hipóteses 🔬 dos spikes M0 foram validadas e viraram ADRs em `docs/adr/`. Mudanças de arquitetura a partir de agora exigem nova ADR e reabertura de G0.

## 1. Princípios
1. **SDK, não compositor em JS.** Rust implementa Wayland, input, DRM/KMS, renderização de superfícies, efeitos. JS/HTML/CSS descreve decoração, painéis, widgets, atalhos e *política* (layout, snap, foco).
2. **Mecanismo no Rust, política no JS.** Ex.: Rust sabe mover/redimensionar e fornece eventos de arrasto; o JS decide que arrastar até a borda mostra "snap assist" e qual geometria aplicar.
3. **Criar > customizar.** Nada de "chaves de tema". Tudo é componente. Layouts são funções puras que o dev pode escrever.
4. **Estabilidade:** falha do JS/WebKit nunca derruba a sessão.
5. **DX de junior:** o código do `north-star.md` tem que funcionar com mudanças mínimas.
6. **WebKit do Debian trixie**, nada embutido/vendorizado.

## 2. Modelo de processos (ADR-001 — aceita)
```
 fw-compositor (Rust, Smithay)  ← autoridade do estado, único dono de DRM/libinput
   │  Wayland (socket privado, cliente "privilegiado")      │ socket Unix privado (fw-ipc)
   ▼                                                        ▼
 fw-shell-host ×N (1 por output) ── WebKitGTK 6.0 (WebKitWebView transparente, fullscreen)
   └─ WebProcess: página do usuário (React/Vue/vanilla) + SDK JS
 clientes Wayland normais (foot, firefox, …) → xdg-shell no compositor
```
- **Hipótese padrão (B):** `fw-shell-host` é um processo separado que o compositor inicia, passando um fd de socket Wayland marcado como *privilegiado*. Ele cria um `xdg_toplevel` fullscreen sem decoração por output; o compositor reconhece o cliente privilegiado e o trata como **plano do shell** (não aparece na lista de janelas). Vantagens: isolamento de crash, compositor não linka WebKit, usa pilha madura (WebKitGTK 6.0/GTK4).
- **Alternativa (A):** WPE WebKit embutido no processo do compositor exportando dmabuf direto. Menos hops, mas acopla estabilidade ao WebKit. Só se B falhar em latência/sincronia.
- Spike S2 (M0-05): B validada com alpha preservado, `set_input_region` ativa e ~60 fps; RSS mediana 240 MB, pico 293 MB/output (teto ~250 MB — ver R5). Decisão final: ADR-001 aceita (B — host separado; A/WPE não implementada).
- Pacotes Debian trixie confirmados em M0-03 (ADR-000): WebKitGTK 6.0 `libwebkitgtk-6.0-4`/`-dev` (2.52.6 instalado, 2.54.3 candidato), WPE `libwpewebkit-2.0-1`/`-dev` (2.48.3), `libwpe-1.0-1`, `libwpebackend-fdo-1.0-1`. pnpm não existe nos repos trixie (instalar via npm).
- 1 página por output: `<Outputs>` do SDK vira contexto do output atual; estado `useState` é **por output**; estado compartilhado usa `useSharedState`/`usePersistedState` (sincronizado via compositor).

## 3. Composição: "buracos" (holes) + recorte de oclusão (ADR-004 — aceita)
Ordem de renderização por output (de baixo para cima):
1. Fundo (cor/clear) e *backdrop effects* (blur) pedidos pelo shell.
2. **Superfícies de clientes** (em ordem de z do compositor).
3. **Plano do shell** (textura do WebKit, com alpha). Onde há `<Window.Surface/>` o DOM é transparente.
4. Popups xdg (menus de clientes) e DnD icons — acima do shell, abaixo de lock.
5. Lock screen (ext-session-lock, plano dedicado) e cursor.

Problema: com o shell acima de todas as superfícies, a moldura da janela B (abaixo) cobriria a superfície da janela A (acima) onde se sobrepõem.
**Solução padrão:** o SDK (não o dev) calcula, para cada `Window.Frame`, um `clip-path` que subtrai o retângulo *opaco* (moldura+buraco, sem sombra) das janelas acima dela. Sombras ficam intactas, então o empilhamento natural do DOM faz sombra de A sobre B correta. Overlays do shell (taskbar, launcher) ficam acima por natureza.
Tipos de buraco: `primary` (superfície real) e `mirror` (cópia escalada da janela para Overview/miniaturas; compositor desenha a textura da janela).
Fullscreen opaco: shell do output é ocultado ⇒ possibilita scanout direto.
Spike S3 (M0-06): shell desenhado por último sobre 3 clientes em cascata; hit-test programático confirmou `buraco → cliente` e `painel → shell`. Contrato temporário `--regions` (ADR-004 aceita); validação visual por captura fica pendente para M3-03.

## 4. Input (ADR-004 — aceita)
- Teclado: atalhos globais (`useKeybind`) são **registrados no compositor** e interceptados antes de qualquer cliente (funcionam com app focado e com o shell travado). Foco de teclado: cliente da janela focada, ou shell-host quando um overlay pede captura (`shell.captureKeyboard`).
- Eventos do compositor para o JS (M5-02/M5-04): `keybind` (`combo`, `key`, `n`), `window:grab`/`window:grab-end` (posição/geometria), `window:urgent` (`id`, `urgent`), `window:always-on-top` (`id`, `enabled`), `persisted`/`shared` (ADR-006). Comandos correspondentes: `start_move`, `start_resize`, `set_urgent`, `set_always_on_top`, `cycle_focus` (alt-tab).
- Evento `keybind` (M2-05): `{ "combo": "Super+1..9", "key": "3", "n": 3 }`; `n` existe só para intervalos `1..9`. `Super+n` também troca o workspace ativo no Rust; a ponte IPC envia o evento ao shell em M3-01.
- Ponteiro: o SDK reporta ao compositor a lista **ordenada** de regiões de buraco *visíveis* (já descontadas oclusões por elementos marcados `data-fw-capture`: Layer/Overlay/Widget/Taskbar). Ponteiro dentro de buraco ⇒ cliente; fora ⇒ shell-host. Região de input do plano do shell é atualizada via `wl_surface.set_input_region` (atômica com o commit) quando possível.
- Move/resize interativo (M5-02/M5-07): iniciados por `win.startMove(frame?)/startResize(edge)`; o compositor gera eventos `window:grab` (posição/geometria) para o JS decidir snap; ao soltar emite `window:grab-end` com a geometria final. Quatro bordas e quatro cantos são validados por funções puras em `grab.rs`. Quando `frame` é informado, `move` usa o proxy de decoração (ADR-008): o compositor renderiza a árvore de superfícies do shell em uma textura offscreen recortada pela moldura, o DOM é escondido e, depois do commit que pinta o hide, compositor move cliente+proxy sem roundtrip.
- M0-06 confirmou o roteamento com `gdk_surface_set_input_region`/`wl_surface.set_input_region`; decisões em `docs/adr/ADR-004-input-holes.md` (aceita).

## 5. Sincronia de geometria (ADR-003 — aceita)
Problema: moldura (DOM, 1–2 frames de latência) e superfície (compositor) precisam mover juntas.
**Transação de geometria:** JS envia `setGeometry(id, rect, serial)`; compositor guarda como *pendente*; JS aplica no DOM e envia `ack(serial)` no mesmo `requestAnimationFrame`; o compositor aplica a geometria pendente no **próximo `wl_surface.commit` com buffer novo do plano do shell** após o ack. Commits que apenas mudam input region não autorizam pintura. Para arrastos contínuos, eventos são coalescidos uma vez por quadro e até 128 posições absolutas ficam em voo, com ack cumulativo e a mais nova confirmada vencendo — esse é o fallback quando não há proxy. No `move` com decoração DOM, o compositor captura a moldura uma vez e a desenha como proxy junto com o cliente, eliminando a dependência da velocidade do ponteiro (ADR-008). Spike S4 (M0-07): 6 transações aplicadas, média 51,8 ms / máxima 53,0 ms, sempre após ack — ADR-003 aceita. Aceite visual em M3-04/M9-03.

## 6. IPC e estado (`fw-ipc`)
- Canal: socket Unix privado compositor↔shell-host (`FW_IPC_SOCKET`, padrão `$XDG_RUNTIME_DIR/fast-wayland-ipc.sock`); o servidor roda em thread própria (M3-01), envia `snapshot` ao conectar e faz broadcast de `patch`/`event` num timer de 16 ms. Comandos do shell passam por `dispatch_command` (validação Rust e allowlist ADR-007).
- Bridge do shell (M3-01): `UserContentManager` injeta `window.fw` (postMessage) e `window.__fwReceive` (via `evaluate_javascript`); páginas vêm de `fw://` com CSP `default-src 'none'`.
- Protocolo versionado, mensagens: `snapshot`, `patch` (diffs por slice: windows, workspaces, outputs, tray, notifications, apps, session…), `command` (JS→Rust, com id/resultado), `event` (grab, keybind, hotplug…), `holes` (regiões), `ack`.
- Formato inicial: JSON; tipos definidos em Rust (`serde`) e **gerados para TS** (ts-rs/typeshare). Binário (MessagePack) só se medições pedirem.
- Store JS (`core`): imutável, assinatura por **slice/selector** (`useWindows(selector)`), compatível com `useSyncExternalStore`. Comandos são otimistas (rollback se o compositor recusar).
- Camada React (`@fast-wayland/react`, M4-03/M4-04): `Shell`/`Shell.mount`, `Outputs`, `Desktop`, `Layer`, `Overlay`, `Widget`, `WindowLayer` com layouts puros e decoração (`Window.Frame/Surface`, `TitleBar`, `WindowIcon/Title/Button`, `ResizeHandles`, `Backdrop`), além de hooks (`useWindows`, `useWindow`, `useWorkspaces`, `useShell`, `useKeybind`, `useClock`…). O estado wire (`snake_case`) é adaptado para a API camelCase com métodos de comando do `north-star.md`; `useHoleReport` mede o DOM e publica as regiões visíveis ao compositor (ADR-004).
- Hooks de serviços (M4-05): `usePersistedState`/`useSharedState` enviam comandos e confirmam por eventos do compositor (ADR-006); `useApps`/`useTray`/`useNotifications`/`useSession` assinam eventos de serviço tipados, com os backends reais em M6.
- Gate de conformance (M4-10): `scripts/conformance.sh` extrai os 11 blocos `@conformance` do `north-star.md`, gera stubs para módulos não definidos, roda `tsc` e executa o desktop no `fw-mock`; falha no `check.sh` se o contrato DX quebrar.
- Persistência (`usePersistedState`): gravada pelo compositor em `$XDG_STATE_HOME/fast-wayland/<app>/state.json`, atômica, broadcast a todas as páginas.
- Permissões: comandos sensíveis (`launch`, `power`, `lock`) passam por allowlist configurável no manifesto do desktop (`fw.config.ts`).

## 7. Pacotes do SDK
| Pacote | Conteúdo |
|---|---|
| `fast-wayland` (re-export) | atalho: `core`+`react` |
| `@fast-wayland/core` | store, cliente IPC, layouts puros (`floating`, `tiling`, `bsp`), geometria/oclusão, tipos gerados — **sem framework** |
| `@fast-wayland/react` | hooks + componentes: `Shell`, `Outputs`, `Desktop`, `WindowLayer`, `Window.Frame/Surface`, `TitleBar`, `WindowIcon/Title/Button`, `ResizeHandles`, `Layer`, `Overlay`, `Widget`, `Backdrop`, `Window.Preview`, `useWindow(s)`, `useWorkspaces`, `useActiveWorkspace`, `useOutput`, `useApps`, `useTray`, `useNotifications`, `useSession`, `useKeybind`, `usePersistedState`, `useSharedState`, `useClock`, `useShell` … |
| `@fast-wayland/vue` | mesma superfície |
| `@fast-wayland/vanilla` | Custom Elements (`<fw-window-surface>`, …) + API imperativa |
| `fw-mock` | compositor falso em JS para testes/Storybook sem Wayland |
| `create-fast-wayland` / CLI `fw` | `fw new`, `fw dev` (compositor aninhado + HMR via dev server), `fw run`, `fw build`, `fw doctor`, `fw install-session` |

## 8. Crates Rust
- `fw-compositor`: Smithay **pinado em `=0.7.0`** (ADR-000; `master` exige Rust 1.88); backends **udev/DRM** e **winit** (dev); xdg-shell, xdg-decoration (server-side), layer-shell, fractional-scale, viewporter, data-device/primary-selection, pointer-constraints, relative-pointer, idle-notify, ext-session-lock, foreign-toplevel, xdg-activation, cursor-shape, presentation-time, dmabuf, screencopy; XWayland (M6); efeitos (blur dual-Kawase).
- `fw-ipc`: protocolo, (de)serialização, geração de tipos.
- `fw-shell-host`: GTK4 + WebKitGTK 6.0, esquema `fw://`, CSP, ponte, reinício automático.
- `fw-services`: apps (.desktop + ícones + fuzzy), tray (SNI via zbus), notificações (org.freedesktop.Notifications), UPower, NetworkManager, PipeWire/Pulse, brilho, MPRIS, PAM, polkit agent.
- `fw-cli`: binário `fw`.

## 9. Dev loop
`fw dev`: compositor via winit numa janela, shell-host carregando `http://localhost:<vite>` (HMR) em vez de `fw://` (somente em dev). `fw run`: sessão real, bundle `fw://`. Sessão registrada em `/usr/share/wayland-sessions/fast-wayland.desktop`; unidade systemd --user. `fw install-session` grava `.desktop` e a unidade (com `ExecStart=<fw> run`) nos diretórios XDG por usuário, ou em um prefixo com `--system`/`--prefix`. Códigos de saída do compositor: 0 encerramento normal/atalho de emergência, 70 watchdog (limite absoluto), 71 watchdog (sem heartbeat), 72 panic (crash handler).

## 10. Orçamentos (verificados em M9)
Ocioso: compositor ~0% CPU, sem repaint sem dano — implementado em M1-10 com despacho Wayland via fd (`wayland_source.rs`) e redraw sob demanda; `--damage-test` expõe contadores. Latência entrada→tela em arrasto ≤ 3 frames. Shell-host ≤ ~250 MB RSS por output — M0-05 mediu 228→242 MB com WebKitGTK 6.0 (margem estreita; revalidar com 2 outputs). Crash do shell-host: recuperação < 2 s.

## 11. Riscos principais
| ID | Risco | Status após M0 | Mitigação / próximo passo |
|---|---|---|---|
| R1 | Dessincronia moldura×superfície | **Validado** (M0-07): 51,8 ms médios, apply após ack | ADR-003 aceita; integrar ao JS/IPC em M3-04 |
| R2 | Alpha/transparência e input-region no WebKitGTK/GTK4 | **Validado** (M0-05/06): alpha preservado, 60 fps, hit-test correto | ADR-001/004 aceitas; WPE segue como plano B |
| R3 | Blur de fundo (acrylic/mica) precisa ser do compositor | **Em aberto** (endereçar em M3-06) | componente `Backdrop` + efeito no Rust |
| R4 | Popups/menus de clientes sobre o shell | **Em aberto** | plano de popups acima do shell (§3); M1-04/M3 |
| R5 | Consumo de memória do WebKit por output | **Atenção**: mediana 240 MB, pico 293 MB (teto ~250 MB) | investigar em M3/M9-03; página única/OffscreenCanvas |
| R6 | Drivers/KMS no hardware real | **Mitigado** (M0-08 em TTY real) | watchdog + `Ctrl+Alt+Shift+Esc` + VT (sem SSH); backends completos em M1-02 |
| R7 | API do Smithay muda | **Mitigado** | pin `=0.7.0` + `resolver fallback`; upgrade em tarefa dedicada |

## 12. Diferenças em relação ao exemplo norte (`north-star.md`)
O exemplo anexo assumia renderer próprio ("sem DOM, CSS subset, Yoga"). **Aqui há DOM e CSS completos do WebKit.** Ajustes ao salvar o exemplo como `north-star.md`:
- Pacote: `fastshell` → `fast-wayland`.
- Remover "sem DOM/CSS subset"; CSS é completo (exceto `backdrop-filter` sobre janelas de clientes — usar `<Backdrop>`).
- `useState` é por output; compartilhado = `useSharedState`.
- Geometria em arrasto passa pelo JS (com atraso compensado pela transação §5), não é interpolada só no Rust.
- Todo o resto (hooks, `<Window.Surface/>`, `WindowLayer`, `Layer`, `Overlay`, `useKeybind`, etc.) **permanece como especificado**.
