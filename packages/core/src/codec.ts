/**
 * Codec do protocolo IPC v1 — espelha `crates/fw-ipc/src/codec.rs`.
 * Framing: u32 big-endian com o comprimento + JSON UTF-8, máximo 1 MiB.
 * Este módulo não depende de Node ou do navegador (typed arrays only).
 */
import type { Message, PatchOp, Region, SlicePatch } from "./ipc-types.js";

/** Limite de um frame, igual ao do compositor. */
export const MAX_FRAME_BYTES = 1 << 20;

const textEncoder = new TextEncoder();
const textDecoder = new TextDecoder("utf-8", { fatal: true });

/** Erro de framing/validação do protocolo. */
export class IpcError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "IpcError";
  }
}

function asObject(value: unknown, label: string): Record<string, unknown> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new IpcError(`${label} não é um objeto`);
  }
  return value as Record<string, unknown>;
}

function asString(value: unknown, field: string): string {
  if (typeof value !== "string") throw new IpcError(`campo ${field} não é string`);
  return value;
}

function asNumber(value: unknown, field: string): number {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    throw new IpcError(`campo ${field} não é número`);
  }
  return value;
}

function asBoolean(value: unknown, field: string): boolean {
  if (typeof value !== "boolean") throw new IpcError(`campo ${field} não é booleano`);
  return value;
}

function asArray(value: unknown, field: string): unknown[] {
  if (!Array.isArray(value)) throw new IpcError(`campo ${field} não é array`);
  return value;
}

function parseOp(value: unknown): PatchOp {
  if (value !== "set" && value !== "remove") {
    throw new IpcError(`operação de patch inválida: ${String(value)}`);
  }
  return value;
}

/** Valida a estrutura de um `SlicePatch` vindo do compositor. */
export function parseSlicePatch(value: unknown): SlicePatch {
  const obj = asObject(value, "patch");
  const slice = asString(obj.slice, "slice");
  const key = asString(obj.key, "key");
  if (slice.length === 0 || key.length === 0) {
    throw new IpcError("slice/key do patch não podem ser vazios");
  }
  return { slice, op: parseOp(obj.op), key, value: obj.value };
}

/** Valida uma região de input/opacidade (`ADR-004`). */
export function parseRegion(value: unknown): Region {
  const obj = asObject(value, "region");
  return {
    x: asNumber(obj.x, "x"),
    y: asNumber(obj.y, "y"),
    width: asNumber(obj.width, "width"),
    height: asNumber(obj.height, "height"),
  };
}

/** Valida uma mensagem já decodificada de JSON. */
export function parseMessage(value: unknown): Message {
  const obj = asObject(value, "mensagem");
  switch (obj.type) {
    case "hello":
      return {
        type: "hello",
        version: asNumber(obj.version, "version"),
        client: asString(obj.client, "client"),
      };
    case "hello_ok":
      return { type: "hello_ok", version: asNumber(obj.version, "version") };
    case "snapshot":
      if (obj.state === undefined) throw new IpcError("campo state ausente");
      return { type: "snapshot", state: obj.state };
    case "patch":
      return {
        type: "patch",
        patches: asArray(obj.patches, "patches").map(parseSlicePatch),
      };
    case "command":
      return {
        type: "command",
        id: asNumber(obj.id, "id"),
        name: asString(obj.name, "name"),
        args: obj.args,
      };
    case "command_result":
      if (obj.result === undefined) throw new IpcError("campo result ausente");
      return {
        type: "command_result",
        id: asNumber(obj.id, "id"),
        ok: asBoolean(obj.ok, "ok"),
        result: obj.result,
      };
    case "event":
      if (obj.data === undefined) throw new IpcError("campo data ausente");
      return {
        type: "event",
        name: asString(obj.name, "name"),
        data: obj.data,
      };
    case "holes":
      return {
        type: "holes",
        output: asString(obj.output, "output"),
        regions: asArray(obj.regions, "regions").map(parseRegion),
      };
    case "ack":
      return { type: "ack", serial: asNumber(obj.serial, "serial") };
    default:
      // Tipos futuros são ignorados pelo compositor; aqui recusamos para
      // não entregar uma mensagem malformada ao store.
      throw new IpcError(`tipo de mensagem desconhecido: ${String(obj.type)}`);
  }
}

/** Codifica uma mensagem com o framing do compositor. */
export function encodeFrame(message: Message): Uint8Array {
  let payload: Uint8Array;
  try {
    payload = textEncoder.encode(JSON.stringify(message));
  } catch (error) {
    throw new IpcError(`falha ao serializar mensagem: ${String(error)}`);
  }
  if (payload.byteLength > MAX_FRAME_BYTES) {
    throw new IpcError(`frame muito grande: ${payload.byteLength} bytes`);
  }
  const frame = new Uint8Array(4 + payload.byteLength);
  new DataView(frame.buffer).setUint32(0, payload.byteLength, false);
  frame.set(payload, 4);
  return frame;
}

/** Decodifica um frame completo (útil em testes e transportes datagrama). */
export function decodeFrame(frame: Uint8Array): Message {
  const decoder = new FrameDecoder();
  decoder.push(frame);
  const message = decoder.next();
  if (!message) throw new IpcError("frame incompleto");
  return message;
}

/** Decodificador incremental para streams (chunks parciais/vários frames). */
export class FrameDecoder {
  private buffer = new Uint8Array(0);

  /** Bytes ainda não entregues ao chamador. */
  get pendingBytes(): number {
    return this.buffer.length;
  }

  /** Acumula bytes recebidos, validando o tamanho anunciado. */
  push(chunk: Uint8Array): void {
    if (chunk.byteLength === 0) return;
    const merged = new Uint8Array(this.buffer.byteLength + chunk.byteLength);
    merged.set(this.buffer, 0);
    merged.set(chunk, this.buffer.byteLength);
    this.buffer = merged;
    if (this.buffer.byteLength >= 4) {
      const length = this.announcedLength();
      if (length > MAX_FRAME_BYTES) {
        throw new IpcError(`frame muito grande: ${length} bytes`);
      }
    }
  }

  /** Próxima mensagem completa, ou `undefined` se o frame está incompleto. */
  next(): Message | undefined {
    if (this.buffer.byteLength < 4) return undefined;
    const length = this.announcedLength();
    if (length > MAX_FRAME_BYTES) throw new IpcError(`frame muito grande: ${length} bytes`);
    if (this.buffer.byteLength < 4 + length) return undefined;
    const payload = this.buffer.slice(4, 4 + length);
    this.buffer = this.buffer.slice(4 + length);
    let json: unknown;
    try {
      json = JSON.parse(textDecoder.decode(payload));
    } catch (error) {
      throw new IpcError(`JSON inválido: ${String(error)}`);
    }
    return parseMessage(json);
  }

  private announcedLength(): number {
    return new DataView(
      this.buffer.buffer,
      this.buffer.byteOffset,
      this.buffer.byteLength,
    ).getUint32(0, false);
  }
}
