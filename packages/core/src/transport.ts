/**
 * Transporte de frames IPC — implementado pelo shell host (M3-01), pelo
 * `fw-mock` (M4-02) ou por um socket Node em ferramentas de dev.
 * O core não conhece sockets: apenas bytes com framing.
 */
export interface IpcTransport {
  /** Envia um frame completo (já com o prefixo de 4 bytes). */
  send(frame: Uint8Array): void;
  /** Registra um handler de bytes recebidos; devolve a função de cancelamento. */
  onFrame(handler: (frame: Uint8Array) => void): () => void;
  /** Encerra a conexão (sem panic se já estiver fechada). */
  close(): void;
}
