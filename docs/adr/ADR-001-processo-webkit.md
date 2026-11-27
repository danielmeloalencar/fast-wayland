# ADR-001 — Processo do shell: WebKitGTK separado (aceita)

- **Status:** aceita (B — host separado); revisão final em M0-10/G0
- **Data:** 2026-11-26
- **Decisão em avaliação:** **B** — `fw-shell-host` em processo separado, cliente Wayland privilegiado, WebKitGTK 6.0 do sistema.

## Contexto

A UI do desktop (decoração, painéis, widgets, lock, overview) precisa de DOM/CSS completo. Duas arquiteturas foram consideradas:

- **A:** WPE WebKit embutido no processo do compositor, exportando dmabuf direto. Menos hops e potencialmente menor latência, mas acopla a estabilidade do compositor ao WebKit (um crash do WebProcess derrubaria a sessão).
- **B (hipótese padrão):** `fw-shell-host` separado, iniciado pelo compositor com socket Wayland privilegiado; cria um `xdg_toplevel` fullscreen sem decoração por output; o compositor reconhece o cliente pelo `app_id` e o coloca no plano do shell. Isolamento de crash, compositor não linka WebKit.

## Evidência do Spike S2 (M0-05)

Comando: `cargo run -p fw-compositor -- ./target/debug/fw-shell-host gnome-calculator` (EGL/Wayland, NVIDIA 550.163.01).

| Medição | Resultado |
|---|---|
| Página local | `fw://spike/index.html`, CSP `default-src 'none'`, sem rede |
| Alpha (CSS computado via `evaluate_javascript`) | `body: rgba(0, 0, 0, 0)`, painel `rgba(20, 24, 32, 0.55)` — canal alpha preservado |
| `set_input_region` (GDK → `wl_surface`) | 2 retângulos aplicados; `gdk_display_supports_input_shapes() == true` |
| FPS (frame clock do GTK, com `queue_draw` a 16 ms) | 59–60 frames/s estável |
| RSS do host | 228 MB na inicialização → 242 MB em regime (orçamento: ~250 MB por output — **margem estreita**) |
| Reconhecimento do cliente | `app_id_changed: shell host privilegiado detectado (dev.fastwayland.shell.spike)` |
| Compositor | 2 `xdg_toplevel` mapeados (shell + gnome-calculator); nenhum crash |

Limitações do spike: (1) não foi possível capturar a tela do compositor para provar o recorte visual sobre o cliente — a alpha foi validada no DOM/CSS, não na composição final; (2) o shell ainda é mapeado como janela comum — o plano do shell separado entra em M3; (3) a comparação A×B (RSS/latência/estabilidade em 30 min) fica para M0-09.

## Decisão provisória

Manter **B** para os spikes seguintes. WPE permanece plano B caso M0-09 mostre latência ou consumo proibitivos. A estabilidade em 30 min e o orçamento de RSS serão reavaliados antes do congelamento (G0).

## Comparação B × A (M0-09)

| Critério | B — host separado (medido) | A — WPE embutido |
|---|---|---|
| RSS por output | mediana **240 MB**, mínimo 228 MB, pico **293 MB** (582 amostras) | não implementada; sem medição |
| FPS (frame clock, com redraw forçado) | mediana **60**, máx. 61 (mín. 0 em pausas de frame) | não medido |
| Latência de geometria (M0-07) | **51,8 ms** média / 53,0 ms máx. (~3 frames a 60 Hz) | não medido |
| Estabilidade | 0 `WARN`/`ERROR`/`falhou` em 582 amostras | não medido |
| Isolamento de crash | WebKit em processo separado; compositor intacto | acoplado ao compositor (risco R2) |
| Complexidade / arquitetura | já integrada (`fw-shell-host`) | exigiria linkar WebKit ao compositor, contrariando o princípio de estabilidade (AGENTS.md) |

**Decisão:** manter **B** para G0. A não foi implementada: além do custo de integrar WPE ao renderer do Smithay, ela eliminaria o isolamento de crash que é requisito do projeto. O pico de 293 MB ultrapassa o orçamento de ~250 MB por output — investigar em M3/M9-03 antes de G3.

Limitação do soak: a execução planejada de 1800 s foi interrompida por decisão humana após ~10 min (582 amostras); o resultado é válido como tendência de curto prazo, não como prova de estabilidade em 30 min. O script `scripts/soak-m0-09.sh` permite repetir o teste completo.

## Consequências

- `fw-shell-host` vira crate permanente com `gtk4` + `webkit6` pinados (0.10.3 / 0.5.0, compatíveis com Rust 1.85.1 — ver ADR-000).
- O compositor precisa saber qual cliente é privilegiado (`app_id` por enquanto; depois protocolo dedicado em `fw-ipc`).
- Revalidar RSS com 2+ outputs e corrigir o pico de 293 MB em M3/M9-03.
- A (WPE) só volta a ser considerada se B falhar nos orçamentos de M9-03.

## Implementação M3-01 (2026-11-27) — ponte real e aceleração

- O compositor publica o IPC em `FW_IPC_SOCKET` (padrão `$XDG_RUNTIME_DIR/fast-wayland-ipc.sock`) numa thread própria; o shell host conecta e recebe `snapshot`/`patch`/`event`, além de responder `command`/`holes`/`ack`. Nenhum socket Wayland é compartilhado com o WebKit.
- O `fw-shell-host` cria uma janela por monitor GDK (`fullscreen_on_monitor`), carrega `fw://hello/index.html` com CSP restritiva (`default-src 'none'`; nenhuma rede) e injeta o bridge `window.fw`/`window.__fwReceive`. O app_id privilegiado passou a `dev.fastwayland.shell`.
- Evidência aninhada (winit + `foot`, driver NVIDIA 620.70.10): `IPC: shell conectado`, `snapshot enviado ao shell`, `app_id_changed: shell host privilegiado detectado`, `bridge JS → IPC: ok {"focused":...}` (comando `focus` iniciado no DOM), `bridge IPC → JS: atalho: n=9` (evento `keybind`), frame clock **60 FPS** em regime, sem crash do compositor. RSS do host ~294 MB — acima do orçamento de ~250 MB/output já registrado em M0-09; investigar em M9-03.
- **Renderização acelerada:** WebKitGTK 6.0 usa compositing acelerado por padrão; nesta máquina o driver expõe EGL externo via `libnvidia-egl-gbm1 1.1.4-2` e `libnvidia-egl-wayland21 1.0.2-1` (ADR-000/INF-04) e a página rodou a 60 FPS sem artefatos reportados pelo frame clock. **Fallback documentado:** `WEBKIT_DISABLE_COMPOSITING_MODE=1 fw-shell-host` força o caminho de software se houver artefatos/CRC em outra GPU; nenhuma tarefa futura depende da aceleração NVIDIA específica (M1-12/ADR-005 medirá a matriz).
- Limitação: a oclusão visual final (buracos/alpha na composição) continua sem captura de tela — critério de M3-03/HW-09, não recriado aqui.

## Supervisor do host (M3-02, 2026-11-27)

- `--shell-host=PATH` (ou `FW_SHELL_HOST`) faz o compositor lançar e supervisionar o host; um timer calloop de 200 ms usa `try_wait` para detectar saída e relança com backoff 200/400/800/1000 ms. Sem heartbeat IPC por 10 s o processo é morto e reiniciado. Nenhum outro cliente é tocado.
- Evidência: escravo iniciado (pid 206902), `kill -9` → `shell host encerrou (signal: 9 (SIGKILL)); reiniciando em 400ms` → novo host conectado e `shell host pronto` **0,6 s depois**. O modelo ao final ainda tinha 2 janelas — o `foot` permaneceu vivo. `scripts/check.sh` verde (teste do backoff).
