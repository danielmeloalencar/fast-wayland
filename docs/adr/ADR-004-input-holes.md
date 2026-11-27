# ADR-004 — Buracos, recorte de oclusão e hit-test (rascunho)

- **Status:** rascunho (a fechar em M0-10; implementação de produção em M3-03)
- **Data:** 2026-11-26
- **Contexto:** Spike S3 (M0-06), com shell WebKitGTK acima de 3 clientes xdg sobrepostos.

## Contexto

O shell é uma superfície fullscreen acima de todos os clientes (ADR-001). Para que o cliente apareça e receba eventos onde o DOM é transparente, o compositor precisa saber quais regiões são **buracos** (`primary`/`mirror`) e rotear o ponteiro conforme a pilha real de janelas.

## Decisões do spike

1. **Contrato de regiões:** o compositor informa ao shell os retângulos **visíveis/opacos** com `--regions=x,y,w,h;...` (spike). Os buracos são o complemento. Em produção, isso vira mensagem `holes` do `fw-ipc` (M2-01/M3-03), calculada pelo SDK a partir do DOM (`<Window.Surface/>`, `data-fw-capture`), não por HTML escrito à mão.
2. **Input:** o shell aplica os retângulos recebidos em `gdk_surface_set_input_region` (GTK4/GDK → `wl_surface.set_input_region`). Fora deles, o compositor entrega o ponteiro ao cliente sob o cursor.
3. **Oclusão:** o compositor mantém a z-order dos clientes e desenha o shell por último, no plano do shell. Não há "moldura do cliente" desenhada duas vezes; o recorte `clip-path` do DOM entra na M4/M3 e não é necessário neste spike.
4. **Identidade do shell:** `app_id = dev.fastwayland.shell.spike` (temporário; substituir por fd/socket privilegiado em M2/M3).

## Evidência (M0-06)

Comando: `cargo run -p fw-compositor -- --holes-test ./target/debug/fw-shell-host gnome-calculator gnome-calculator gnome-calculator`

- 4 `xdg_toplevel` mapeados: shell em `(0,0)` (reposicionado ao detectar o `app_id`) e 3 clientes em cascata `(200,200)`, `(240,230)`, `(280,260)`.
- `app_id_changed: shell host privilegiado detectado (...)`; shell elevado no início de cada redraw.
- `set_input_region: 2 retângulos; backend suporta input shapes: true`.
- Hit-test programático: `buraco (250,240): cliente` e `painel (30,30): shell`.
- Shell host: alpha `rgba(0,0,0,0)`/`rgba(20,24,32,0.55)`, 58–61 fps, RSS ~228→241 MB.

Limitação: não há ferramenta de captura de tela neste ambiente; o z-order foi verificado pela ordem de desenho e pelo hit-test, não por imagem. A captura visual entra em M0-07/M3-03 com evidência registrada.

## Consequências

- `fw-shell-host` aceita `--regions` e o compositor conhece os mesmos retângulos (SPK-01).
- M3-03 deve substituir o argumento por mensagem `holes` no IPC e implementar `mirror`.
- M4-03/M4-04 devem gerar o `clip-path` no SDK para o caso de molduras DOM sobrepostas.
