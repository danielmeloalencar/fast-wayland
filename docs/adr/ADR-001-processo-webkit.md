# ADR-001 — Processo do shell: WebKitGTK separado (rascunho)

- **Status:** rascunho (a fechar em M0-10, após M0-09)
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

## Consequências

- `fw-shell-host` vira crate permanente com `gtk4` + `webkit6` pinados (0.10.3 / 0.5.0, compatíveis com Rust 1.85.1 — ver ADR-000).
- O compositor precisa saber qual cliente é privilegiado (`app_id` por enquanto; depois protocolo dedicado em `fw-ipc`).
- Medir novamente RSS com 2+ outputs em M3/M9 para confirmar o orçamento.
