/**
 * Cliente IPC do compositor (ARCHITECTURE §6).
 *
 * - handshake `hello`/`hello_ok` com negociação `min(cliente, servidor)`;
 * - `snapshot`/`patch` atualizam o store por slice;
 * - `command` tem id de correlação e timeout;
 * - `commandOptimistic` aplica patches locais e reverte em caso de recusa;
 * - `event` despacha handlers registrados pelo SDK.
 */
import { encodeFrame, FrameDecoder, IpcError } from "./codec.js";
import { DesktopStore, normalizeState } from "./store.js";
import type { Message, Region, SlicePatch } from "./ipc-types.js";
import type { DesktopState } from "./state.js";
import type { IpcTransport } from "./transport.js";

/** Versão atual do protocolo (mantida em sincronia com `fw-ipc`). */
export const PROTOCOL_VERSION = 1;

export interface IpcClientOptions {
  transport: IpcTransport;
  store?: DesktopStore;
  client?: string;
  version?: number;
  /** Timeout de um comando sem resposta (padrão: 5000 ms). */
  commandTimeoutMs?: number;
  /** Callback opcional para mensagens/frames inválidos (não lança no transporte). */
  onError?: (error: Error) => void;
}

interface PendingCommand {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
  timer: ReturnType<typeof setTimeout>;
}

/** Cliente IPC. Uma instância por conexão com o compositor. */
export class IpcClient {
  readonly store: DesktopStore;
  private readonly transport: IpcTransport;
  private readonly decoder = new FrameDecoder();
  private readonly pending = new Map<number, PendingCommand>();
  private readonly eventHandlers = new Map<string, Set<(data: unknown) => void>>();
  private readonly unsubscribe: () => void;
  private readonly version: number;
  private readonly timeoutMs: number;
  private readonly onError?: (error: Error) => void;
  private nextId = 1;
  private negotiatedVersion: number | undefined;

  constructor(options: IpcClientOptions) {
    this.transport = options.transport;
    this.store = options.store ?? new DesktopStore();
    this.version = options.version ?? PROTOCOL_VERSION;
    this.timeoutMs = options.commandTimeoutMs ?? 5_000;
    this.onError = options.onError;
    this.unsubscribe = this.transport.onFrame((frame) => {
      try {
        this.receive(frame);
      } catch (error) {
        this.reportError(error);
      }
    });
    this.send({ type: "hello", version: this.version, client: options.client ?? "fw-core" });
  }

  get state(): DesktopState {
    return this.store.getSnapshot();
  }

  /** Versão negociada após `hello_ok`. */
  get negotiated(): number | undefined {
    return this.negotiatedVersion;
  }

  subscribe = (listener: () => void): (() => void) => this.store.subscribe(listener);

  select<T>(
    selector: (state: DesktopState) => T,
    isEqual?: (a: T, b: T) => boolean,
  ): T {
    return this.store.select(selector, isEqual);
  }

  /** Envia um comando e espera o `command_result` correlacionado. */
  command<T = unknown>(name: string, args: Record<string, unknown> = {}): Promise<T> {
    if (!name) return Promise.reject(new IpcError("nome de comando vazio"));
    const id = this.nextId++;
    return new Promise<T>((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new IpcError(`timeout no comando ${name} (id ${id})`));
      }, this.timeoutMs);
      this.pending.set(id, {
        resolve: resolve as (value: unknown) => void,
        reject,
        timer,
      });
      this.send({ type: "command", id, name, args });
    });
  }

  /**
   * Comando otimista: aplica `optimistic` agora e desfaz se o compositor
   * recusar ou não responder (ARCHITECTURE §6).
   */
  async commandOptimistic<T = unknown>(
    name: string,
    args: Record<string, unknown>,
    optimistic: readonly SlicePatch[],
  ): Promise<T> {
    const inverse = this.store.applyPatchesWithInverse(optimistic);
    try {
      return await this.command<T>(name, args);
    } catch (error) {
      this.store.applyPatches(inverse);
      throw error;
    }
  }

  /** Registra um handler de evento do compositor; devolve o unsubscribe. */
  onEvent(name: string, handler: (data: unknown) => void): () => void {
    let set = this.eventHandlers.get(name);
    if (!set) {
      set = new Set();
      this.eventHandlers.set(name, set);
    }
    set.add(handler);
    return () => {
      set?.delete(handler);
    };
  }

  /** Regiões de input/opacidade do shell (ADR-004). */
  holes(output: string, regions: Region[]): void {
    this.send({ type: "holes", output, regions });
  }

  /** Confirmação de transação de geometria (ADR-003). */
  ack(serial: number): void {
    this.send({ type: "ack", serial });
  }

  close(): void {
    this.unsubscribe();
    for (const pending of this.pending.values()) {
      clearTimeout(pending.timer);
      pending.reject(new IpcError("conexão IPC encerrada"));
    }
    this.pending.clear();
    this.eventHandlers.clear();
    this.transport.close();
  }

  private send(message: Message): void {
    this.transport.send(encodeFrame(message));
  }

  private receive(frame: Uint8Array): void {
    this.decoder.push(frame);
    for (;;) {
      const message = this.decoder.next();
      if (!message) break;
      this.handle(message);
    }
  }

  private handle(message: Message): void {
    switch (message.type) {
      case "hello_ok":
        this.negotiatedVersion = Math.min(this.version, message.version);
        break;
      case "snapshot":
        // Revalidação defensiva antes de substituir o estado observável.
        this.store.applySnapshot(normalizeState(message.state));
        break;
      case "patch":
        this.store.applyPatches(message.patches);
        break;
      case "command_result": {
        const pending = this.pending.get(message.id);
        if (!pending) break;
        clearTimeout(pending.timer);
        this.pending.delete(message.id);
        if (message.ok) pending.resolve(message.result);
        else pending.reject(new IpcError(`comando recusado: ${JSON.stringify(message.result)}`));
        break;
      }
      case "event": {
        const handlers = this.eventHandlers.get(message.name);
        if (handlers) for (const handler of handlers) handler(message.data);
        break;
      }
      default:
        // Mensagens futuras/inesperadas são ignoradas (forward compatibility).
        break;
    }
  }

  private reportError(error: unknown): void {
    const normalized = error instanceof Error ? error : new Error(String(error));
    if (this.onError) this.onError(normalized);
  }
}
