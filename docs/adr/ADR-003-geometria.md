# ADR-003 — Transação de geometria com ack (aceita)

- **Status:** aceita (revisão em M0-10; integração real em M3-04/M5-02)
- **Data:** 2026-11-26
- **Contexto:** Spike S4 (M0-07), arrasto contínuo simulado por 10 ciclos `setGeometry`/`ack`.

## Contexto

A moldura da janela é DOM no WebKit (1–2 frames de atraso) e a superfície é desenhada pelo compositor. Aplicar a geometria no Rust no instante do pedido faz a superfície "correr à frente" da moldura. A hipótese é uma transação: o JS pede `setGeometry(id, rect, serial)`, atualiza o DOM, envia `ack(serial)` no `requestAnimationFrame`, e o compositor aplica a geometria pendente no **próximo commit do plano do shell**.

## Decisões do spike

1. **Autoridade:** o compositor guarda `pending_geometry` com serial; `ack` apenas autoriza. A aplicação acontece no redraw (commit do shell), nunca no request nem no ack.
2. **Serial monotonamente crescente** por transação; um novo `setGeometry` antes do ack é recusado (evita sobreposição de transações).
3. **Latência medida** do instante do `setGeometry` até a aplicação (µs). O custo observado foi ~3 frames a 60 Hz, constante — sem desalinhamento porque os dois lados só mudam no mesmo commit.
4. Em produção, o ack virá do `requestAnimationFrame` do SDK JS via `fw-ipc` (M2-01/M3-04); o `mirror`/sprite proxy de otimização fica para depois.

## Evidência (M0-07)

Comando: `cargo run -p fw-compositor -- --geometry-test ./target/debug/fw-shell-host gnome-calculator`

- Ciclos: `set_geometry serial=0 ... pendente` → `ack serial=0` → `geometria aplicada serial=0 em 52964µs (após ack)`; repetido para seriais 1..5.
- Resumo: `6 aplicações, média=51838µs, máxima=52964µs, sem desalinhamento (apply após ack)`.
- Cada aplicação usou o mesmo delta `(8,4)`, mantendo a cascata de janelas consistente durante o "arrasto".

Limitação: não foi possível gravar em câmera lenta (sem ferramenta de captura no ambiente — ver ADR-004); a ausência de desalinhamento foi demonstrada pela invariante `apply-after-ack` e pelos logs de serial, não por pixels. O teste visual entra em M3-04/M9-03.

## Consequências

- `fw-ipc` deve carregar `serial` nas mensagens `command`/`ack` (M2-01).
- `FwState` já expõe `request_geometry`, `ack_pending` e `apply_pending_geometry`; M3-04 substitui o timer por eventos reais do JS.
- Orçamento: latência alvo ≤ 3 frames (~50 ms a 60 Hz); medir novamente com WebKit real em M9-03.

## Integração real (M3-04, 2026-11-27)

- A página `fw://hello` envia `set_geometry` com `serial` monotonicamente crescente, move a moldura DOM imediatamente e envia `ack(serial)` no `requestAnimationFrame` (com fallback de 16 ms quando o WebKit throttleia rAF em janela oculta). O compositor correlaciona o serial com a transação pendente e só aplica no próximo tick de commit (`apply_pending_geometry`), publicando depois a geometria efetiva via patch do modelo.
- Backends winit e DRM chamam `apply_pending_geometry()` no commit; o timer de flush IPC também oferece uma oportunidade de aplicação para sessões em que o winit não entrega `Redraw` (evidência observada na sessão aninhada).
- Evidência: `IPC: comando set_geometry aceito` → `ack IPC serial=1 autorizado` → `geometria aplicada serial=1 em 37959µs (após ack)` → `fatia vertical ... dom=212px|geo=212|tx=1`. Latência ~38 ms, dentro do orçamento de 3 frames; invariante `apply-after-ack` preservado e DOM/modelo alinhados.
- Limitação: mais de uma transação pendente ainda é recusada (decisão 2 do spike). No arrasto interativo de M5-02 o compositor move/mapeado diretamente a cada evento de ponteiro (e envia configure xdg para resize) para manter fluidez, emitindo `window:grab`/`window:grab-end` com a geometria final; a moldura DOM acompanha via patches. A transação `setGeometry`+ack continua sendo o caminho para mudanças discretas (snap/layout). Validação visual/câmera lenta do arrasto em M9-03/HW-10.

## Revisão do arrasto contínuo (2026-11-27)

- O caminho imediato foi retirado do arrasto: ele reduzia a latência do cliente, mas o WebKit pintava a moldura alguns quadros depois, tornando visível a separação entre conteúdo e decoração. A decisão 2 do spike fica substituída para o arrasto por uma fila limitada a 128 posições absolutas, ack cumulativo e coalescing da posição mais nova; `setGeometry` discreto continua recusando sobreposição.
- O WebKit escreve o DOM e envia o ack no mesmo `requestAnimationFrame`. Esperar um segundo rAF adicionava um quadro inteiro de atraso ao conteúdo. O compositor não aplica nem no request nem no ack: `CompositorHandler::commit` reconhece a raiz do shell e só então torna a posição elegível, garantindo que o ack autorize o commit da pintura recém-agendada, com timeout de 24 ms para shell ocioso e aplicação forçada da posição final em `window:grab-end`.
- Patches do modelo não reposicionam a moldura durante o grab; ela segue somente os eventos `window:grab`, evitando que uma confirmação antiga desfaça uma posição mais recente.
- Evidência automatizada: 9 testes da fila e `scripts/check.sh` verdes. Com `fw dev --grab-test foot gnome-calculator`, os seriais 2 e 3 foram aplicados após ack+commit em 57,977 ms e 71,336 ms. A ausência de separação visual ainda requer o aceite humano em M9-03/HW-10.

## Proxy de arrasto (2026-11-27, M5-07)

- O circuito ack+commit continua sendo a base para `setGeometry` discreto e para o fallback de `move` sem retângulo de moldura. Para `move` com decoração desenhada pelo shell, porém, ele foi substituído pelo proxy descrito em ADR-008: cliente e moldura passam a ser movidos pelo compositor no mesmo frame.
- O gate de commit foi corrigido: apenas commits com `BufferAssignment::NewBuffer` contam como autorização de pintura. Um `set_input_region` executado a cada quadro de grab não pode mais liberar a geometria pending antes da nova pintura do DOM.
- O ack do proxy usa a mesma ponte `Message::Ack`, mas com serial dedicado; por isso não é confundido com os seriais da fila transacional. Tanto o armado quanto a remoção do proxy esperam um commit com buffer novo posterior ao ack, evitando cópia fantasma no início e buraco no fim do arrasto.
