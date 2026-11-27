# JOURNAL (append-only; mais recente no topo)

## Template
`### AAAA-MM-DD · @agente · <ID>` → o que foi feito · o que descobri · decisões · o que ficou pendente · comandos úteis.

### Planejamento inicial · humano+IA
- Definidos visão, arquitetura candidata (ARCHITECTURE.md) e roadmap (ROADMAP.md).
- Hipótese central a validar em M0: shell em **processo separado** (WebKitGTK 6.0 como cliente Wayland privilegiado) + "buracos" (holes) para superfícies de clientes + recorte de oclusão gerado pelo SDK.
- Nomes de pacotes Debian trixie para WebKit/WPE **não foram verificados** — M0-03 deve confirmar com `apt-cache policy`.
