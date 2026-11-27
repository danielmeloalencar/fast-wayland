# Teste em TTY sem SSH — procedimento seguro (M0-08)

**Situação:** existe apenas esta máquina. O AGENTS.md exige, antes de DRM/KMS, ou SSH de outra máquina **ou** `Ctrl+Alt+Shift+Esc` + watchdog ativos. Segue o segundo caminho, com troca de VT como saída extra do kernel.

> **Status (2026-11-26):** watchdog e atalho já implementados e validados na sessão aninhada. O backend DRM/KMS ainda está em implementação — **não** execute o compositor em TTY até a tarefa M0-08 ser concluída.

## Pré-requisitos já atendidos

- [x] Watchdog: `RUST_LOG=info ./target/debug/fw-compositor --watchdog-seconds=120` encerra com código **70** após 120 s ou se o heartbeat parar por 15 s (código 71).
- [x] Atalho `Ctrl+Alt+Shift+Esc`: para o event loop e faz o drop limpo do backend.
- [x] Terminal de reserva: `Ctrl+Alt+F3` (ou F4) sempre troca de VT no nível do kernel, mesmo se o compositor travar. O GNOME normalmente fica em `Ctrl+Alt+F2`.

## Como testar (quando o backend DRM estiver pronto)

1. Abra um TTY: `Ctrl+Alt+F3`, faça login.
2. Entre no projeto:
   ```bash
   cd /home/daniel/projetos/fast-wayland
   cargo build --workspace
   ```
3. Inicie com watchdog curto na primeira vez (120 s é suficiente para um smoke test):
   ```bash
   RUST_LOG=info ./target/debug/fw-compositor --watchdog-seconds=120
   ```
   Use `--watchdog-seconds=600` para um teste mais longo. Nunca omita o watchdog em TTY.
4. Verifique na tela: cor de fundo desenhada, cliente xdg aberto, mouse e teclado respondendo.
5. Saia pelo atalho: `Ctrl+Alt+Shift+Esc`. Você deve voltar ao prompt do TTY e o comando deve terminar com código 0 (`echo $?`).
6. Teste o watchdog: repita com `--watchdog-seconds=10` e não toque em nada — deve encerrar sozinho com código 70.

## Se travar (sem SSH)

1. `Ctrl+Alt+F4` — o kernel troca de VT; isso não depende do compositor.
2. Faça login e mate o processo:
   ```bash
   pkill -f 'fw-compositor'
   ```
3. `Ctrl+Alt+F2` volta ao GNOME. Se o console ficar com modo de vídeo estranho, `sudo systemctl restart gdm` (ou reinicie a máquina).

## Evidência a registrar na M0-08

- saída do comando com `RUST_LOG=info` (incluindo `watchdog ativo` e a linha de saída);
- código de saída do atalho (`0`) e do watchdog (`70`);
- confirmação de que o TTY voltou ao prompt após a saída limpa;
- se possível, foto da tela com o cliente xdg desenhado.
