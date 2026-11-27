/**
 * `@fast-wayland/fw-mock` — compositor falso do protocolo IPC v1.
 *
 * Roda em qualquer ambiente JS (Node/vitest, browser/Storybook): não abre
 * sockets, não fala Wayland e não depende de GPU. O cliente usa o mesmo
 * `IpcClient` do core, então os testes exercitam o codec real.
 */
import {
  PROTOCOL_VERSION,
  decodeFrame,
  encodeFrame,
  emptyDesktopState,
  type DesktopState,
  type IpcTransport,
  type Message,
  type SlicePatch,
} from "@fast-wayland/core";

/** Resultado configurado para um comando. */
export interface MockCommandResult {
  ok: boolean;
  result: unknown;
}

/** Conexão em memória entre o `IpcClient` e o compositor falso. */
class MockLink implements IpcTransport {
  private clientHandler: ((frame: Uint8Array) => void) | undefined;
  private readonly queued: Message[] = [];

  constructor(private readonly onMessage: (message: Message, link: MockLink) => void) {}

  send(frame: Uint8Array): void {
    this.onMessage(decodeFrame(frame), this);
  }

  onFrame(handler: (frame: Uint8Array) => void): () => void {
    this.clientHandler = handler;
    // Mensagens publicadas antes do cliente registrar o handler não se perdem.
    const pending = this.queued.splice(0);
    for (const message of pending) handler(encodeFrame(message));
    return () => {
      if (this.clientHandler === handler) this.clientHandler = undefined;
    };
  }

  close(): void {
    this.clientHandler = undefined;
    this.queued.length = 0;
  }

  deliver(message: Message): void {
    if (this.clientHandler) this.clientHandler(encodeFrame(message));
    else this.queued.push(message);
  }
}

/** Compositor falso determinístico (um por teste/história do Storybook). */
export class MockCompositor {
  private readonly links: MockLink[] = [];
  private readonly scripted = new Map<string, MockCommandResult>();
  private readonly receivedMessages: Message[] = [];
  private state: DesktopState = emptyDesktopState();
  private snapshotPublished = false;
  private fallback: MockCommandResult = { ok: true, result: {} };

  /** Cria uma conexão para passar a `new IpcClient({ transport })`. */
  connect(): IpcTransport {
    const link = new MockLink((message, origin) => this.receive(message, origin));
    this.links.push(link);
    // Clientes que chegam depois do estado inicial recebem o snapshot atual.
    if (this.snapshotPublished) link.deliver({ type: "snapshot", state: this.state });
    return link;
  }

  /** Publica um snapshot conectado (ou o estado atual). */
  snapshot(state: DesktopState = this.state): void {
    this.state = state;
    this.snapshotPublished = true;
    this.broadcast({ type: "snapshot", state });
  }

  /** Publica patches por slice. */
  patch(patches: SlicePatch[]): void {
    this.broadcast({ type: "patch", patches });
  }

  /** Publica um evento do compositor (ex.: `keybind`). */
  event(name: string, data: unknown): void {
    this.broadcast({ type: "event", name, data });
  }

  /** Define o resultado de um comando específico (recusa otimista, etc.). */
  setCommandResult(name: string, result: MockCommandResult): void {
    this.scripted.set(name, result);
  }

  /** Resultado padrão para comandos sem script. */
  setDefaultResult(result: MockCommandResult): void {
    this.fallback = result;
  }

  /** Todas as mensagens enviadas pelo(s) cliente(s), em ordem. */
  get received(): readonly Message[] {
    return this.receivedMessages;
  }

  /** Apenas comandos recebidos (atalhos para asserções). */
  get commands(): readonly Extract<Message, { type: "command" }>[] {
    return this.receivedMessages.filter(
      (message): message is Extract<Message, { type: "command" }> =>
        message.type === "command",
    );
  }

  /** Estado atual mantido pelo mock (atualizado por `snapshot`). */
  get currentState(): DesktopState {
    return this.state;
  }

  close(): void {
    for (const link of this.links) link.close();
    this.links.length = 0;
  }

  private receive(message: Message, link: MockLink): void {
    this.receivedMessages.push(message);
    switch (message.type) {
      case "hello":
        link.deliver({
          type: "hello_ok",
          version: Math.min(message.version, PROTOCOL_VERSION),
        });
        break;
      case "command": {
        // M2-06: o compositor falso também broadcasta mudanças persistidas.
        if (message.name === "set_persisted" || message.name === "set_shared") {
          const args = message.args as { key?: unknown; value?: unknown } | null;
          if (args && typeof args.key === "string") {
            this.broadcast({
              type: "event",
              name: message.name === "set_persisted" ? "persisted" : "shared",
              data: { [args.key]: args.value },
            });
          }
        }
        const outcome = this.scripted.get(message.name) ?? this.fallback;
        link.deliver({
          type: "command_result",
          id: message.id,
          ok: outcome.ok,
          result: outcome.result,
        });
        break;
      }
      default:
        // holes/ack são aceitos e registrados, sem efeito visível no mock.
        break;
    }
  }

  private broadcast(message: Message): void {
    for (const link of this.links) link.deliver(message);
  }
}

/** Atalho para criar um mock com um estado inicial opcional. */
export function createMockCompositor(initial?: DesktopState): MockCompositor {
  const mock = new MockCompositor();
  if (initial) mock.snapshot(initial);
  return mock;
}
