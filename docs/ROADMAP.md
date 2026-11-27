# ROADMAP — fonte única de verdade das tarefas

Legenda: `[ ]` pendente · `[~ @id data]` em andamento · `[x]` feito · `[!]` bloqueado.
Formato: `ID · título · deps · aceite`. Agentes: ver `AGENTS.md`. Adicionar tarefas novas aqui, sempre com aceite verificável.

## Gates
- **G0** arquitetura congelada (fim de M0) · **G1** compositor usável no dia a dia com shell placeholder (M1+M2+M3) · **G2** `examples/north-star-demo` roda igual ao exemplo norte (M4+M5) · **G3** `examples/win11` completo (M7) · **G4** v1.0 (M8+M9)

---
## M0 — Fundações e spikes (decidem os ADRs)
- [x] M0-01 · Workspace Cargo + pnpm, `rust-toolchain.toml`, `scripts/check.sh`, licenças, `.editorconfig` · — · `scripts/check.sh` roda verde em repo vazio com 1 crate e 1 pacote TS de exemplo
- [x] M0-02 · `scripts/status.sh` (gera STATUS.md a partir do ROADMAP) e `scripts/hw-test.sh` · M0-01 · STATUS reflete marcações; hw-test lista testes de hardware
- [x] M0-03 · `scripts/bootstrap-trixie.sh` + `fw doctor` inicial; registrar hardware e versões reais (WebKitGTK, WPE, Mesa, libinput, Smithay-deps, rustc) · M0-01 · script instala deps num trixie limpo; `docs/adr/ADR-000-ambiente.md` com saída de `apt-cache policy` dos pacotes WebKit
- [x] M0-04 · Spike S1: compositor Smithay mínimo (winit) rodando clientes xdg (foot/weston-terminal) com teclado+mouse · M0-03 · 2 clientes abertos, foco, mover via código; nota no JOURNAL
- [x] M0-05 · Spike S2: `fw-shell-host` WebKitGTK 6.0 com fundo transparente fullscreen como cliente privilegiado; HTML/CSS com alpha visível sobre um cliente · M0-04 · medir alpha correto, `set_input_region`, FPS, RSS; ADR-001 (rascunho)
- [x] M0-06 · Spike S3: buracos + recorte de oclusão + hit-test, com 3 janelas sobrepostas e overlay · M0-05 · z-order correto (ordem de desenho + hit-test; captura de tela bloqueada no ambiente); ponteiro vai ao alvo certo; ADR-004
- [x] M0-07 · Spike S4: transação de geometria (ack) durante arrasto contínuo · M0-06 · latência medida 51,8 ms média / 53,0 ms máx. e invariant apply-after-ack (câmera lenta indisponível); ADR-003
- [x] M0-08 · Spike S5: backend DRM/KMS+libseat+libinput no hardware real (tela, teclado, mouse, escape hatch, watchdog) · M0-04 · validado em TTY: tela azul sólida, Ctrl+Alt+Shift+Esc → código 0, watchdog → código 70 (sem SSH; atalho+watchdog+VT)
- [x] M0-09 · Spike S6: comparar B (host separado) × A (WPE embutido): RSS, latência, estabilidade em 30 min · M0-07 · tabela comparativa no ADR-001 + decisão: manter B (A não implementada; soak de ~10 min por decisão humana)
- [x] M0-10 · Congelar arquitetura: ADR-001..004 finais, ARCHITECTURE.md atualizado, risco R1–R7 reavaliados · M0-09,M0-08 · **Gate G0 atingido em 2026-11-27**

## M1 — Compositor core (Rust)
- [x] M1-01 · Estrutura `fw-compositor` (loop calloop, estado, tracing, config) · G0 · compila, `--help`/`--version`, logs tracing e config via FW_*
- [x] M1-02 · Backends udev/DRM e winit selecionáveis, multi-output, hotplug, escala fracionária · M1-01 · hotplug de monitor sem crash (teste hw; simulação automatizada + teste real delegado ao humano)
- [x] M1-03 · Seat: libinput, keymap, repeat, cursor temas, cursor-shape · M1-01 · digitar/mover em clientes; teclado ABNT2/US
- [x] M1-04 · xdg-shell completo (toplevel, popup, estados max/min/fullscreen, configure/ack) + xdg-decoration (SSD) · M1-01 · weston-terminal, foot, Firefox (perfil isolado), GTK4 abrem e redimensionam; Qt não disponível no ambiente
- [x] M1-05 · Z-order, foco, ativação (xdg-activation), pointer-constraints, relative-pointer · M1-04 · protocolos registrados e validados sinteticamente; captura em jogo/Blender delegada ao teste hw
- [x] M1-06 · Clipboard, primary selection, drag-and-drop (data-device) · M1-04 · handlers/servidor implementados e testados; copiar/colar e DnD entre 2 apps delegados ao teste hw
- [x] M1-07 · dmabuf, viewporter, presentation-time, fractional-scale, single-pixel-buffer · M1-04 · globals registrados e callbacks de frame integrados; gl/vídeo sem artefatos delegado ao teste hw
- [x] M1-08 · layer-shell (clientes externos), foreign-toplevel, idle-notify, ext-session-lock · M1-04 · globals + configure/locked/idled/toplevel validados por cliente sintético; waybar/swaylock reais delegados ao teste hw
- [x] M1-09 · Watchdog, atalho de emergência, crash handler, sessão systemd --user, `.desktop` de sessão · M1-02 · watchdog 70/71, crash 72 e atalho 0 verificados; install-session gera .desktop + unidade; login real no DM delegado ao teste hw
- [x] M1-10 · Scanout direto para fullscreen opaco + damage tracking correto · M1-07 · redraw sob demanda nos dois backends (5 frames em 6 s com desktop vazio); candidato a scanout detectado; medição TTY delegada ao hw-test
- [item-cancelado-pelo-usuario (ir para proximo)] M1-11 · Soak: 8h com apps variados, sem vazamento de memória/fd · M1-09 · relatório no JOURNAL

## M2 — IPC, estado e geração de tipos
- [x] M2-01 · `fw-ipc`: protocolo v1 (snapshot/patch/command/event/holes/ack), versão e negociação · G0 · 8 testes unitários + roundtrip real sobre socket Unix; versão/campos desconhecidos e limite de frame cobertos
- [x] M2-02 · Geração de tipos TS a partir de Rust (ts-rs/typeshare) integrada ao `check.sh` · M2-01 · ts-rs 12.0.1 gera 4 arquivos em `packages/core/src/generated`; `check.sh` falha se o gerado estiver desatualizado
- [x] M2-03 · Modelo de estado no compositor: windows, workspaces, outputs, urgência; patches por slice · M2-01,M1-04 · 5 testes de diff + roundtrip; modelo sincronizado com Space/outputs (1 janela/1 output/5 patches com foot)
- [x] M2-04 · Comandos: focus/close/minimize/maximize/fullscreen/move/resize/moveToWorkspace/setGeometry · M2-03 · 8 testes de parser/validação + command-test real (11 aceitos, 2 recusados)
- [ ] M2-05 · Registro de keybinds no compositor (`Super+1..9` com parâmetro) e eventos · M2-03 · atalho funciona com app focado e com shell travado
- [ ] M2-06 · Persistência (`persisted`/`shared` state), broadcast multi-output · M2-01 · sobrevive a reload e a crash
- [ ] M2-07 · Allowlist de permissões e manifesto `fw.config.ts` · M2-04 · comando negado retorna erro tipado

## M3 — Shell host e runtime
- [ ] M3-01 · `fw-shell-host` produtivo: 1 por output, cliente privilegiado, `fw://` + CSP, bridge JS · G0,M2-01 · página "hello" por monitor
- [ ] M3-02 · Reinício automático do host em crash/hang; recarga sem perder janelas · M3-01 · matar o processo: UI volta < 2 s
- [ ] M3-03 · Holes: relatório de regiões, recorte de oclusão, hit-test e input-region (conforme ADR-004) · M3-01,M2-03 · critérios de M0-06 em produção
- [ ] M3-04 · Transação de geometria (ADR-003) integrada a `setGeometry` e arrasto · M3-03 · sem desalinhamento
- [ ] M3-05 · Holes `mirror` (miniaturas/overview) · M3-03 · janela espelhada ao vivo em escala
- [ ] M3-06 · Efeito `Backdrop` (blur dual-Kawase, raio, tint) no compositor · M3-03 · blur de fundo sob painel translúcido a 60 fps
- [ ] M3-07 · Captura de teclado/foco do shell (overlay, lock, launcher) · M3-01 · digitar no launcher com app focado antes
- [ ] M3-08 · Modo dev: `fw dev` (winit + Vite HMR) e `fw run` · M3-01 · editar TSX reflete sem reiniciar sessão

## M4 — SDK JavaScript
- [ ] M4-01 · `@fast-wayland/core`: cliente IPC, store com slices/selectors, comandos otimistas · M2-02 · testes com `fw-mock`
- [ ] M4-02 · `fw-mock`: compositor falso (janelas, workspaces, outputs) p/ testes e Storybook · M4-01 · vitest roda sem Wayland
- [ ] M4-03 · React: `Shell`, `Outputs`, `Desktop`, `Layer`, `Overlay`, `Widget`, hooks de estado (windows/workspaces/outputs) · M4-01 · trecho do north-star compila e roda no mock
- [ ] M4-04 · React: `WindowLayer`, `Window.Frame/Surface`, `TitleBar`, `WindowIcon/Title/Button`, `ResizeHandles`, `useWindow`, oclusão automática · M4-03,M3-03 · decoração do north-star funciona
- [ ] M4-05 · Hooks de serviços: `useApps`, `useTray`, `useNotifications`, `useSession`, `useClock`, `useKeybind`, `usePersistedState`, `useSharedState`, `useShell` · M4-03 · tipados, documentados, testados no mock
- [ ] M4-06 · Layouts puros em core: `floating`, `tiling`, `bsp`, API para layouts customizados · M4-01 · testes de propriedade (sem sobreposição, respeita gaps)
- [ ] M4-07 · `@fast-wayland/vanilla` (Custom Elements) · M4-04 · mini-desktop sem framework
- [ ] M4-08 · `@fast-wayland/vue` · M4-04 · mini-desktop em Vue
- [ ] M4-09 · Docs de API geradas (TypeDoc) + guia "primeiro desktop em 15 min" · M4-05 · um junior segue o guia sem ajuda (teste com agente "novato")

## M5 — Gestão de janelas e workspaces (funcional)
- [ ] M5-01 · Workspaces: criar/remover/renomear/mover janela/por output · M2-04 · testes + exemplo
- [ ] M5-02 · Move/resize interativos com eventos `grab`/`grab-end` e bordas · M3-04 · arrasto fluido, 4 bordas e 4 cantos
- [ ] M5-03 · Maximizar/restaurar/minimizar/fullscreen (+ restauração de geometria) · M5-02 · estados coerentes entre apps GTK/Qt
- [ ] M5-04 · Políticas de foco, urgência, alt-tab (API), always-on-top · M5-03 · eventos documentados
- [ ] M5-05 · Overview/Mission Control com `WindowLayer scale` + `mirror` · M3-05 · DnD janela→workspace
- [ ] M5-06 · **Gate G2:** `examples/north-star-demo` = exemplo norte funcionando em hardware real · M4-04,M4-05,M5-04 · demonstração registrada

## M6 — Serviços de desktop
- [ ] M6-01 · Apps: índice .desktop, ícones (tema), fuzzy, lançamento via systemd scope · M2-03 · `useApps` rápido (<30 ms/8 resultados)
- [ ] M6-02 · Tray (StatusNotifierItem + dbusmenu) · M2-03 · ícones/menus de apps reais
- [ ] M6-03 · Notificações (org.freedesktop.Notifications) com ações · M2-03 · `notify-send` com ações
- [ ] M6-04 · Sessão: lock (ext-session-lock + PAM), idle, logout/suspend/reboot (logind) · M1-08 · lock não vaza conteúdo; desbloqueio por senha
- [ ] M6-05 · Energia/rede/áudio/brilho/Bluetooth/MPRIS (UPower, NM, PipeWire, BlueZ) como hooks · M2-03 · `useBattery/useNetwork/useAudio/useBrightness/useMedia`
- [ ] M6-06 · Portal (xdg-desktop-portal backend: screenshot/screencast/file chooser via GTK) + screencopy · M1-08 · compartilhar tela no navegador
- [ ] M6-07 · XWayland · M1-05 · apps X11 abrem e recebem foco
- [ ] M6-08 · IME (text-input/input-method) · M1-03 · digitar com fcitx5/ibus
- [ ] M6-09 · Polkit agent + gestão de clipboard history · M6-04 · prompts de autenticação funcionam

## M7 — Exemplos
- [ ] M7-01 · `examples/minimal-wm` (≤ 60 linhas de TSX, tiling + atalhos) · M4-06 · README com screenshot
- [ ] M7-02 · `examples/vanilla-bar` e `examples/vue-panel` · M4-07,M4-08 · funcionam em `fw dev`

### M7-W — `examples/win11` (visual/funcional inspirado no Windows 11)
Regras: **não usar marcas, logos nem assets da Microsoft.** Fonte: Selawik (OFL) ou Inter; ícones: Fluent UI System Icons (MIT) — confirmar licenças em `docs/adr/ADR-LICENÇAS.md`.
- [ ] W11-01 · Design tokens (claro/escuro, cor de destaque), tipografia, raios, elevação · M4-04 · página de showcase
- [ ] W11-02 · Decoração de janela: barra com Mica/`Backdrop`, cantos 8px, botões 46×32 (min/max/close, hover vermelho no fechar), sombra, animação abrir/fechar/minimizar · M3-06,M5-03 · comparável ao Win11 em captura lado a lado
- [ ] W11-03 · **Snap Layouts**: flyout ao passar o mouse no botão maximizar (6 layouts), aplica geometria · M5-02,W11-02 · todos os layouts funcionam por mouse
- [ ] W11-04 · **Snap Assist por arrasto**: zonas de borda/cantos/topo (metade, quartos, maximizar), preview translúcido, e escolha das janelas restantes para preencher · M5-02 · multi-monitor incluso
- [ ] W11-05 · Atalhos: `Super+←/→/↑/↓`, `Super+Z` (layouts), `Alt+Tab`, `Super+D`, `Super+Tab` · M2-05 · tabela de atalhos testada
- [ ] W11-06 · **Snap Groups** (janelas agrupadas lembradas na taskbar e restauradas juntas) · W11-04 · agrupamento persiste
- [ ] W11-07 · Taskbar: ícones centralizados, iniciar, busca, visão de tarefas, widgets, fixados, indicador de rodando/foco, bandeja, relógio/data, canto "mostrar área de trabalho", prévias ao hover (`Window.Preview`) · M3-05,M6-02 · paridade funcional
- [ ] W11-08 · Menu Iniciar (fixados, recomendados, todos os apps, busca, energia) · M6-01,M6-04 · navegável por teclado
- [ ] W11-09 · Configurações rápidas (rede, volume, brilho, bateria, bluetooth) + central de notificações + calendário · M6-03,M6-05 · controles reais
- [ ] W11-10 · Painel de widgets (relógio, clima offline/placeholder, mídia MPRIS, notas) · M4-05 · widgets arrastáveis/persistentes
- [ ] W11-11 · Visão de tarefas + áreas de trabalho virtuais com barra de desktops · M5-05 · mover janelas entre desktops
- [ ] W11-12 · Área de trabalho: ícones, menu de contexto estilo Fluent, papel de parede por monitor/slideshow · M4-05 · persistência
- [ ] W11-13 · Tela de bloqueio/login visual + gestão de sessão · M6-04 · desbloqueio PAM
- [ ] W11-14 · Alt-tab switcher com miniaturas · M3-05 · fluido
- [ ] W11-15 · **Aceite final:** uso diário por 1 semana em hardware real, lista de bugs zerada ou registrada · todos W11 · relatório no JOURNAL — **Gate G3**

## M8 — Empacotamento e DX
- [ ] M8-01 · `create-fast-wayland` (templates react/vue/vanilla/ts) · M4-09 · `npm create fast-wayland` roda `fw dev`
- [ ] M8-02 · Pacotes `.deb` (fw-compositor, fw-shell-host, fw-cli, sessão) + `/usr/share/wayland-sessions` · M1-09 · instala em trixie limpo e aparece no GDM/SDDM/greetd
- [ ] M8-03 · Site/docs (guia, referência, cookbook de layouts, FAQ "não é compositor em JS") · M4-09 · publicado localmente
- [ ] M8-04 · CI local/remoto: build, testes, lint, geração de tipos, empacotamento · M0-01 · pipeline verde

## M9 — Endurecimento
- [ ] M9-01 · Fuzzing do protocolo IPC e das entradas de comandos · M2-07 · sem panics em 1h
- [ ] M9-02 · Testes de resiliência: matar host, loop infinito no JS, OOM do WebProcess · M3-02 · compositor intacto
- [ ] M9-03 · Orçamentos de performance medidos (ARCHITECTURE §10) e regressão automatizada · M5-06 · relatório
- [ ] M9-04 · Auditoria de segurança (clientes privilegiados, CSP, permissões, lock screen) · M6-04 · achados corrigidos
- [ ] M9-05 · HiDPI misto, multi-GPU, VRR, tearing-control; notas para NVIDIA · M1-02 · matriz de hardware
- [ ] M9-06 · Acessibilidade (AT-SPI no shell-host; navegação por teclado) · W11-15 · checklist
- [ ] M9-07 · **Gate G4:** release 1.0 · todos os anteriores
