/**
 * Transporte IPC em memória usado nos testes do core (semente do `fw-mock`,
 * que se torna pacote reutilizável em M4-02). Não abre sockets.
 */
import type { Message } from "../ipc-types.js";
import { decodeFrame, encodeFrame } from "../codec.js";
import type { IpcTransport } from "../transport.js";

export class MockTransport implements IpcTransport {
  private readonly sentFrames: Uint8Array[] = [];
  private readonly handlers = new Set<(frame: Uint8Array) => void>();
  private closed = false;

  send(frame: Uint8Array): void {
    if (this.closed) throw new Error("transporte fechado");
    this.sentFrames.push(frame.slice());
  }

  onFrame(handler: (frame: Uint8Array) => void): () => void {
    this.handlers.add(handler);
    return () => {
      this.handlers.delete(handler);
    };
  }

  /** Entrega uma mensagem como se viesse do compositor. */
  deliver(message: Message): void {
    this.emit(encodeFrame(message));
  }

  /** Entrega bytes crus (permitindo frames parciais/múltiplos). */
  emit(frame: Uint8Array): void {
    for (const handler of this.handlers) handler(frame);
  }

  /** Mensagens enviadas pelo cliente, decodificadas. */
  messages(): Message[] {
    return this.sentFrames.map(decodeFrame);
  }

  close(): void {
    this.closed = true;
    this.handlers.clear();
  }
}
