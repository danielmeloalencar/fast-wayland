# ROADMAP — fonte única de verdade das tarefas

**Estados (únicos válidos; `scripts/roadmap-lint.sh` rejeita qualquer outro):**
`[ ]` pendente · `[~ @id AAAA-MM-DD]` em andamento · `[x]` feito (código pronto **e** critérios automatizados atendidos) · `[!]` bloqueado (motivo no fim da linha) · `[-]` cancelado/adiado (**obrigatório**: motivo + destino, ex.: "→ M9-08").
Formato: `ID · título · deps · aceite`. Ao fechar, **não reescreva o aceite**: acrescente ` · ✔ evidência: tasks/<ID>.md`. Critério verificável só em hardware real vira item `HW-xx` (seção abaixo) e a tarefa leva ` · HW: HW-xx`.
Dependência em `G0..G4` = gate. Adicionar tarefas novas aqui, sempre com aceite verificável.

## Gates
- **G0** arquitetura congelada ✅ (2026-11-27)
- **G1** compositor usável no dia a dia com shell placeholder: M1+M2+M3 **e HW-01..HW-08 concluídos**
- **G2** `examples/north-star-demo` = código de `docs/spec/north-star.md` rodando em hardware real: M4+M5 (inclui M4-10)
- **G3** `examples/win11` completo (M7) · **G4** v1.0 (M8+M9)

## Caminho crítico recomendado (de onde está agora)
1. INF-01/INF-02 (consertar ferramental do roadmap) → 2. M2-05 → 3. **M3-01 e M3-09 (fatia vertical: primeira janela real decorada por HTML via IPC)** → 4. em paralelo: M4-01, M4-02, M4-06 (não dependem do shell) → 5. M3-03/04 → M4-03/04 → M5-02/03 → 6. M2-06/M2-07 quando M4-05/M9-01 precisarem.
Racional: o diferencial do projeto é a ponte Rust↔WebKit↔JS; ela ainda não foi exercitada de ponta a ponta. Validar cedo evita construir muito Rust sobre premissas não provadas.

---
## INF — Infra do repositório (fazer antes de continuar)
- [x] INF-01 · Corrigir `scripts/status.sh`: tratar `[-]`/`[!]`, derivar "Decisões abertas" dos ADRs (campo `Status:` em `docs/adr/*.md`), listar HW pendentes, gate atual correto · — · STATUS não cita ADRs já finais; mostra contagem de HW pendentes · ✔ evidência: tasks/INF-01.md
- [x] INF-02 · `scripts/roadmap-lint.sh` (estados válidos, IDs únicos, deps existentes, `[-]` com motivo+destino, `[x]` sem aceite vazio) e chamar no `check.sh` · — · lint falha para estado inventado · ✔ evidência: tasks/INF-02.md
- [x] INF-04 · Corrigir `docs/adr/ADR-000-ambiente.md`: o driver NVIDIA registrado (550.163.01) diverge do real (620.70.10 em `nvidia-smi`). Coletar e registrar: `nvidia-smi`, `cat /proc/driver/nvidia/version`, `modinfo nvidia | grep ^version`, `dpkg -l | grep -i nvidia`, `cat /sys/module/nvidia_drm/parameters/modeset`, `glxinfo -B`, `vulkaninfo --summary`; detectar userspace×kernel divergentes e origem da instalação (pacote Debian × instalador NVIDIA) · M0-03 · ADR-000 com versões reais e origem do driver; `fw doctor` passa a ler a versão do módulo de kernel (não só do pacote) · ✔ evidência: tasks/INF-04.md
- [x] INF-03 · Copiar `docs/spec/north-star.md` (desktop-exemplo normativo) para o repositório e referenciar em `AGENTS.md` · — · arquivo presente; AGENTS manda ler a seção correspondente antes de implementar hook/componente · ✔ evidência: tasks/INF-03.md

---
## M0 — Fundações e spikes (decidem os ADRs)
- [x] M0-01 · Workspace Cargo + pnpm, `rust-toolchain.toml`, `scripts/check.sh`, licenças, `.editorconfig` · — · `scripts/check.sh` roda verde em repo vazio com 1 crate e 1 pacote TS de exemplo
- [x] M0-02 · `scripts/status.sh` (gera STATUS.md a partir do ROADMAP) e `scripts/hw-test.sh` · M0-01 · STATUS reflete marcações; hw-test lista testes de hardware
- [x] M0-03 · `scripts/bootstrap-trixie.sh` + `fw doctor` inicial; registrar hardware e versões reais · M0-01 · script instala deps num trixie limpo; `docs/adr/ADR-000-ambiente.md` com `apt-cache policy` dos pacotes WebKit
- [x] M0-04 · Spike S1: compositor Smithay mínimo (winit) rodando clientes xdg · M0-03 · 2 clientes abertos, foco, mover via código; nota no JOURNAL
- [x] M0-05 · Spike S2: `fw-shell-host` WebKitGTK 6.0 transparente fullscreen como cliente privilegiado · M0-04 · alpha, `set_input_region`, FPS, RSS; ADR-001 (rascunho)
- [x] M0-06 · Spike S3: buracos + recorte de oclusão + hit-test, 3 janelas sobrepostas e overlay · M0-05 · ordem de desenho + hit-test verificados; ADR-004 · HW: HW-09 (captura de tela do z-order)
- [x] M0-07 · Spike S4: transação de geometria (ack) durante arrasto contínuo · M0-06 · latência 51,8 ms média / 53,0 ms máx e invariant apply-after-ack; ADR-003 · HW: HW-10 (câmera lenta/vídeo)
- [x] M0-08 · Spike S5: backend DRM/KMS+libseat+libinput no hardware real · M0-04 · TTY: tela azul, Ctrl+Alt+Shift+Esc → 0, watchdog → 70 · HW: HW-11 (saída por SSH)
- [x] M0-09 · Spike S6: B (host separado) × A (WPE embutido) · M0-07 · decisão: manter B (A não implementada; soak ~10 min por decisão humana) · HW: HW-12 (soak 30 min)
- [x] M0-10 · Congelar arquitetura: ADR-001..004 finais, ARCHITECTURE.md atualizado, riscos reavaliados · M0-09,M0-08 · **Gate G0 atingido em 2026-11-27**

## M1 — Compositor core (Rust)
- [x] M1-01 · Estrutura `fw-compositor` (loop calloop, estado, tracing, config) · G0 · compila, `--help`/`--version`, logs tracing e config via FW_*
- [x] M1-02 · Backends udev/DRM e winit selecionáveis, multi-output, hotplug, escala fracionária · M1-01 · simulação automatizada de hotplug · HW: HW-01
- [x] M1-03 · Seat: libinput, keymap, repeat, cursor temas, cursor-shape · M1-01 · digitar/mover em clientes · HW: HW-02 (ABNT2/US)
- [x] M1-04 · xdg-shell completo + xdg-decoration (SSD) · M1-01 · weston-terminal, foot, Firefox (perfil isolado), GTK4 · HW: HW-13 (app Qt)
- [x] M1-05 · Z-order, foco, xdg-activation, pointer-constraints, relative-pointer · M1-04 · protocolos validados sinteticamente · HW: HW-03
- [x] M1-06 · Clipboard, primary selection, drag-and-drop · M1-04 · handlers testados · HW: HW-04
- [x] M1-07 · dmabuf, viewporter, presentation-time, fractional-scale, single-pixel-buffer · M1-04 · globals e frame callbacks · HW: HW-05
- [x] M1-08 · layer-shell, foreign-toplevel, idle-notify, ext-session-lock · M1-04 · validado por cliente sintético · HW: HW-06
- [x] M1-09 · Watchdog, atalho de emergência, crash handler, sessão systemd --user, `.desktop` de sessão · M1-02 · exit codes 70/71/72/0 verificados · HW: HW-07
- [x] M1-10 · Scanout direto para fullscreen opaco + damage tracking · M1-07 · redraw sob demanda; candidato a scanout detectado · HW: HW-08
- [-] M1-11 · Soak: 8h com apps variados · M1-09 · cancelado pelo usuário em 2026-11-27 (priorizar M2/M3); **adiado → M9-08** (não remover: estabilidade é requisito de 1.0)
- [ ] M1-12 · Matriz de GPU/driver: validar compositor **e** WebKit em (a) NVIDIA 620.70.10 proprietário (verificar `nvidia-drm.modeset`, GBM, dmabuf, explicit sync; não presumir capacidades pela versão — testar), (b) segunda GPU Intel/AMD ou renderizador por software; documentar flags/fallbacks (ex.: renderer dmabuf do WebKit) · M0-05,M1-02 · `docs/adr/ADR-005-gpu.md` com tabela e problemas conhecidos; nenhuma tarefa futura depende de comportamento exclusivo da NVIDIA

## M2 — IPC, estado e geração de tipos
- [x] M2-01 · `fw-ipc`: protocolo v1 · G0 · 8 testes + roundtrip em socket Unix; versão/campos desconhecidos/limite de frame
- [x] M2-02 · Geração de tipos TS (ts-rs) integrada ao `check.sh` · M2-01 · 4 arquivos em `packages/core/src/generated`; check falha se desatualizado
- [x] M2-03 · Modelo de estado no compositor + patches por slice · M2-01,M1-04 · 5 testes de diff + roundtrip; sincronizado com Space/outputs
- [x] M2-04 · Comandos focus/close/minimize/maximize/fullscreen/move/resize/moveToWorkspace/setGeometry · M2-03 · 8 testes de parser/validação + command-test real (11 aceitos, 2 recusados)
- [x] M2-05 · Registro de keybinds no compositor (`Super+1..9` com parâmetro) e eventos · M2-03 · atalho funciona com app focado e com shell travado · ✔ evidência: tasks/M2-05.md
- [x] M2-06 · Persistência (`persisted`/`shared` state), broadcast multi-output · M2-01 · sobrevive a reload e a crash · ✔ evidência: tasks/M2-06.md
- [x] M2-07 · Allowlist de permissões e manifesto `fw.config.ts` · M2-04 · comando negado retorna erro tipado · ✔ evidência: tasks/M2-07.md

## M3 — Shell host e runtime
- [x] M3-01 · `fw-shell-host` produtivo: 1 por output, cliente privilegiado, `fw://` + CSP, bridge JS · G0,M2-01 · página "hello" por monitor; **renderização acelerada do WebKit funcionando na NVIDIA ou fallback documentado** · ✔ evidência: tasks/M3-01.md
- [x] M3-02 · Reinício automático do host em crash/hang; recarga sem perder janelas · M3-01 · matar o processo: UI volta < 2 s · ✔ evidência: tasks/M3-02.md
- [x] M3-03 · Holes: relatório de regiões, recorte de oclusão, hit-test e input-region (ADR-004) · M3-01,M2-03 · critérios de M0-06 em produção · ✔ evidência: tasks/M3-03.md
- [x] M3-04 · Transação de geometria (ADR-003) integrada a `setGeometry` e arrasto · M3-03 · sem desalinhamento · ✔ evidência: tasks/M3-04.md
- [ ] M3-05 · Holes `mirror` (miniaturas/overview) · M3-03 · janela espelhada ao vivo em escala
- [ ] M3-06 · Efeito `Backdrop` (blur dual-Kawase, raio, tint) no compositor · M3-03 · blur sob painel translúcido a 60 fps
- [x] M3-07 · Captura de teclado/foco do shell (overlay, lock, launcher) · M3-01 · digitar no launcher com app focado antes · ✔ evidência: tasks/M3-07.md
- [x] M3-08 · Modo dev: `fw dev` (winit + Vite HMR) e `fw run` · M3-01 · editar TSX reflete sem reiniciar sessão · ✔ evidência: tasks/M3-08.md
- [x] M3-09 · **Fatia vertical (prova da ponte):** página HTML/JS pura, sem SDK, recebe `snapshot/patch` real e decora 1 janela de `foot` (moldura com `<hole>`, botões fechar/minimizar/maximizar via `command`, mover pela barra) · M3-03,M2-04 · demonstração em hardware; riscos R1/R2 reavaliados no JOURNAL · ✔ evidência: tasks/M3-09.md

## M4 — SDK JavaScript
- [x] M4-01 · `@fast-wayland/core`: cliente IPC, store com slices/selectors, comandos otimistas · M2-02 · testes com `fw-mock` · ✔ evidência: tasks/M4-01.md
- [x] M4-02 · `fw-mock`: compositor falso p/ testes e Storybook · M4-01 · vitest roda sem Wayland · ✔ evidência: tasks/M4-02.md
- [x] M4-03 · React: `Shell`, `Outputs`, `Desktop`, `Layer`, `Overlay`, `Widget`, hooks de estado · M4-01 · trecho do north-star compila e roda no mock · ✔ evidência: tasks/M4-03.md
- [x] M4-04 · React: `WindowLayer`, `Window.Frame/Surface`, `TitleBar`, `WindowIcon/Title/Button`, `ResizeHandles`, `useWindow`, oclusão automática · M4-03,M3-03 · decoração do north-star funciona · ✔ evidência: tasks/M4-04.md
- [x] M4-05 · Hooks de serviços: `useApps`, `useTray`, `useNotifications`, `useSession`, `useClock`, `useKeybind`, `usePersistedState`, `useSharedState`, `useShell` · M4-03,M2-06 · tipados, documentados, testados no mock · ✔ evidência: tasks/M4-05.md
- [x] M4-06 · Layouts puros em core: `floating`, `tiling`, `bsp`, API para customizados · M4-01 · testes de propriedade · ✔ evidência: tasks/M4-06.md
- [ ] M4-07 · `@fast-wayland/vanilla` (Custom Elements) · M4-04 · mini-desktop sem framework
- [ ] M4-08 · `@fast-wayland/vue` · M4-04 · mini-desktop em Vue
- [ ] M4-09 · Docs de API (TypeDoc) + guia "primeiro desktop em 15 min" · M4-05 · um junior/agente novato segue sem ajuda
- [x] M4-10 · `scripts/conformance.sh`: extrai blocos `@conformance` de `docs/spec/north-star.md`, typecheck contra `packages/react` e execução no `fw-mock` · M4-05,INF-03 · CI falha se o exemplo norte deixar de compilar/rodar · ✔ evidência: tasks/M4-10.md

## M5 — Gestão de janelas e workspaces
- [ ] M5-01 · Workspaces: criar/remover/renomear/mover janela/por output · M2-04 · testes + exemplo
- [x] M5-02 · Move/resize interativos com eventos `grab`/`grab-end` e bordas · M3-04 · arrasto fluido, 4 bordas e 4 cantos · ✔ evidência: tasks/M5-02.md
- [x] M5-03 · Maximizar/restaurar/minimizar/fullscreen (+ restauração de geometria) · M5-02 · estados coerentes entre apps GTK/Qt · ✔ evidência: tasks/M5-03.md
- [x] M5-04 · Políticas de foco, urgência, alt-tab (API), always-on-top · M5-03 · eventos documentados · ✔ evidência: tasks/M5-04.md
- [ ] M5-05 · Overview/Mission Control com `WindowLayer scale` + `mirror` · M3-05 · DnD janela→workspace
- [ ] M5-06 · **Gate G2:** `examples/north-star-demo` = código de `north-star.md` (sem mudar API) em hardware real · M4-04,M4-05,M4-10,M5-04 · demonstração registrada
- [x] M5-07 · Proxy de decoração no compositor para `move` sem desalinhamento por velocidade · M5-02 · cliente e moldura no mesmo frame em arrasto rápido; gate de commit exige buffer novo; ADR-008 · ✔ evidência: tasks/M5-07.md

## M6 — Serviços de desktop
- [x] M6-01 · Apps: índice .desktop, ícones (tema), fuzzy, lançamento via systemd scope · M2-03 · `useApps` <30 ms/8 resultados · ✔ evidência: tasks/M6-01.md
- [ ] M6-02 · Tray (StatusNotifierItem + dbusmenu) · M2-03 · ícones/menus de apps reais
- [ ] M6-03 · Notificações (org.freedesktop.Notifications) com ações · M2-03 · `notify-send` com ações
- [ ] M6-04 · Sessão: lock (ext-session-lock + PAM), idle, logout/suspend/reboot (logind) · M1-08 · lock não vaza conteúdo; desbloqueio por senha
- [ ] M6-05 · Energia/rede/áudio/brilho/Bluetooth/MPRIS como hooks · M2-03 · `useBattery/useNetwork/useAudio/useBrightness/useMedia`
- [ ] M6-06 · Portal (screenshot/screencast/file chooser) + screencopy · M1-08 · compartilhar tela no navegador
- [ ] M6-07 · XWayland · M1-05 · apps X11 abrem e recebem foco
- [ ] M6-08 · IME (text-input/input-method) · M1-03 · digitar com fcitx5/ibus
- [ ] M6-09 · Polkit agent + histórico de clipboard · M6-04 · prompts de autenticação funcionam

## M7 — Exemplos
- [ ] M7-01 · `examples/minimal-wm` (≤ 60 linhas de TSX, tiling + atalhos) · M4-06 · README com screenshot
- [ ] M7-02 · `examples/vanilla-bar` e `examples/vue-panel` · M4-07,M4-08 · funcionam em `fw dev`

### M7-W — `examples/win11` (inspirado no Windows 11)
Regras: **não usar marcas, logos nem assets da Microsoft.** Fonte: Selawik (OFL) ou Inter; ícones: Fluent UI System Icons (MIT) — confirmar licenças em `docs/adr/ADR-LICENÇAS.md`.
- [ ] W11-01 · Design tokens (claro/escuro, destaque), tipografia, raios, elevação · M4-04 · página de showcase
- [ ] W11-02 · Decoração: barra com `Backdrop`, cantos 8px, botões 46×32 (hover vermelho no fechar), sombra, animações · M3-06,M5-03 · comparável ao Win11 lado a lado
- [ ] W11-03 · **Snap Layouts**: flyout no botão maximizar (6 layouts) · M5-02,W11-02 · todos funcionam por mouse
- [ ] W11-04 · **Snap Assist por arrasto**: zonas de borda/cantos/topo, preview, escolha de janelas restantes · M5-02 · multi-monitor
- [ ] W11-05 · Atalhos: `Super+←/→/↑/↓`, `Super+Z`, `Alt+Tab`, `Super+D`, `Super+Tab` · M2-05 · tabela testada
- [ ] W11-06 · **Snap Groups** na taskbar · W11-04 · agrupamento persiste
- [ ] W11-07 · Taskbar centralizada completa com prévias (`Window.Preview`) · M3-05,M6-02 · paridade funcional
- [ ] W11-08 · Menu Iniciar · M6-01,M6-04 · navegável por teclado
- [ ] W11-09 · Configurações rápidas + central de notificações + calendário · M6-03,M6-05 · controles reais
- [ ] W11-10 · Painel de widgets · M4-05 · arrastáveis/persistentes
- [ ] W11-11 · Visão de tarefas + áreas de trabalho virtuais · M5-05 · mover janelas entre desktops
- [ ] W11-12 · Área de trabalho: ícones, menu de contexto, papel de parede por monitor · M4-05 · persistência
- [ ] W11-13 · Tela de bloqueio/login visual · M6-04 · desbloqueio PAM
- [ ] W11-14 · Alt-tab com miniaturas · M3-05 · fluido
- [ ] W11-15 · **Aceite final:** uso diário por 1 semana, bugs zerados ou registrados · todos W11 · relatório no JOURNAL — **Gate G3**

## M8 — Empacotamento e DX
- [ ] M8-01 · `create-fast-wayland` (templates react/vue/vanilla/ts) · M4-09 · `npm create fast-wayland` roda `fw dev`
- [ ] M8-02 · Pacotes `.deb` + sessão em `/usr/share/wayland-sessions` · M1-09 · aparece no GDM/SDDM/greetd em trixie limpo
- [ ] M8-03 · Site/docs (guia, referência, cookbook de layouts, FAQ "não é compositor em JS") · M4-09 · publicado localmente
- [ ] M8-04 · CI: build, testes, lint, tipos gerados, conformance, empacotamento · M0-01 · pipeline verde

## M9 — Endurecimento
- [x] M9-01 · Fuzzing do IPC e dos comandos · M2-07 · sem panics em 1h · ✔ evidência: tasks/M9-01.md
- [ ] M9-02 · Resiliência: matar host, loop infinito no JS, OOM do WebProcess · M3-02 · compositor intacto
- [ ] M9-03 · Orçamentos de performance (ARCHITECTURE §10) com regressão automatizada · M5-06 · relatório
- [ ] M9-04 · Auditoria de segurança (clientes privilegiados, CSP, permissões, lock) · M6-04 · achados corrigidos
- [ ] M9-05 · HiDPI misto, multi-GPU, VRR, tearing-control · M1-12 · matriz de hardware ampliada
- [ ] M9-06 · Acessibilidade (AT-SPI no host; teclado) · W11-15 · checklist
- [ ] M9-07 · **Gate G4:** release 1.0 · todos os anteriores
- [ ] M9-08 · Soak de 8 h com apps variados, sem vazamento de memória/fd (adiado de M1-11) · M5-06 · relatório no JOURNAL

---
## HW — Dívida de verificação em hardware (executada por humano com `scripts/hw-test.sh`)
Regra: agente **não** marca `[x]` aqui sem confirmação humana; evidência (log/foto/vídeo) em `docs/hw/HW-xx.md`. G1 exige HW-01..HW-08.
- [ ] HW-01 · Hotplug de monitor real sem crash (M1-02)
- [ ] HW-02 · Digitar com layouts ABNT2 e US, repeat e cursor (M1-03)
- [ ] HW-03 · Captura de mouse em jogo/Blender (pointer-constraints, relative-pointer) (M1-05)
- [ ] HW-04 · Copiar/colar e DnD entre 2 apps (M1-06)
- [ ] HW-05 · GL e vídeo sem artefatos; dmabuf funcionando (M1-07)
- [ ] HW-06 · `waybar` e `swaylock` reais funcionando (M1-08)
- [ ] HW-07 · Login pelo display manager e encerramento limpo (M1-09)
- [ ] HW-08 · Scanout direto de fullscreen medido no TTY; CPU/GPU ociosos ~0 (M1-10)
- [ ] HW-09 · Captura de tela provando z-order com 3 janelas sobrepostas (M0-06)
- [ ] HW-10 · Vídeo/câmera lenta do arrasto sem desalinhamento moldura×janela (M0-07)
- [ ] HW-11 · Encerrar sessão TTY por SSH (M0-08)
- [ ] HW-12 · Soak de 30 min do spike B vs A (M0-09; hoje só ~10 min)
- [ ] HW-13 · App Qt abre, redimensiona e recebe foco (M1-04)

<!-- Correção 2026-11-27: driver NVIDIA real é 620.70.10 (nvidia-smi), não 550.163.01. Ver INF-04. -->