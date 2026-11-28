# ADR-008 — Proxy de decoração no compositor durante `move` (aceita)

- **Status:** aceita
- **Data:** 2026-11-27
- **Contexto:** M5-07; arrasto real do `foot` com moldura WebKit ainda mostrava separação proporcional à velocidade do ponteiro.

## Contexto

ADR-003 sincroniza cliente e moldura com `ack` + `wl_surface.commit`. Essa barreira elimina o caso em que o conteúdo corre à frente da moldura, mas introduz uma latência de circuito fechado:

```text
ponteiro → IPC → rAF/WebKit → ack → commit do shell → compositor aplica → render
```

Em movimento constante, o desalinhamento visível é aproximadamente `velocidade × latência`. Aumentar a fila de transações ou remover um rAF reduziu o erro, mas não o eliminou. Além disso, `CompositorHandler::commit` tratava qualquer commit da raiz do shell como autorização de pintura, incluindo commits que apenas alteravam `set_input_region`.

## Decisões

1. **Gate de pintura real:** `CompositorHandler::commit` captura `BufferAssignment::NewBuffer` antes de `on_commit_buffer_handler` e só chama `note_shell_commit` quando há buffer novo. Commits de input region não liberam transações.
2. **Proxy pertencente ao compositor:** em `start_move` com retângulo opcional `frame`, o compositor renderiza uma vez a **árvore inteira de superfícies** do shell (incluindo subsurfaces) em uma textura offscreen recortada pela moldura. Capturar apenas a textura raiz deixava o proxy transparente quando o DOM era escondido. O JS esconde a moldura DOM e confirma com `ack(proxy_serial)` no mesmo rAF em que escreveu o DOM. O proxy só é armado após o próximo commit daquele shell com buffer novo, garantindo que a textura antiga não deixe uma cópia fantasma no lugar inicial.
3. **Caminho contínuo sem IPC:** depois de armado, cada evento de ponteiro atualiza diretamente a geometria do cliente e a posição do proxy. Ambos são renderizados no mesmo frame. Não há ack, patch ou rAF no caminho do movimento.
4. **Fim atômico:** `window:grab-end` publica a geometria final e um `proxy_finish_serial`. O JS restaura/posiciona a moldura e confirma; o proxy só é removido após esse ack **e** o commit que pinta a moldura restaurada, com timeout de segurança de 250 ms.
5. **Fallback:** se nenhum `frame` válido for informado (por exemplo `xdg_toplevel.move` de apps CSD), o arrasto continua no caminho transacional ADR-003. O proxy cobre apenas `move`; `resize` continua usando `configure` xdg porque o tamanho da textura muda.

## Consequências

- API pública: `startMove(frame?: Rect)`; o React `TitleBar` e o shell-host embutido passam o retângulo da decoração.
- Novos campos de evento: `proxy`, `proxy_serial` em `window:grab`; `proxy_finish_serial` em `window:grab-end`.
- Invariante: `posição do cliente == posição do proxy - frame_offset` em todo frame renderizado. Latência de input para photon pode existir, mas não cria deslocamento relativo.
- Resize não usa proxy; o gate de commit com buffer novo também o beneficia indiretamente ao não confundir commits de propriedades com pintura.
- Validação visual em hardware real continua necessária (M9-03/HW-10).
