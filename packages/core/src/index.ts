/**
 * @fast-wayland/core — Core SDK for fast-wayland.
 *
 * Cliente IPC, store imutável por slice/selector, comandos otimistas e
 * tipos gerados a partir do Rust (`fw-ipc`). Os layouts puros e utilitários
 * de geometria/oclusão chegam em M4-06/M3-03.
 *
 * @module
 */

/** SDK version. */
export const VERSION = "0.1.0" as const;

export type {
  Message,
  PatchOp,
  Region,
  SlicePatch,
} from "./ipc-types.js";

export type {
  DesktopState,
  Geometry,
  OutputState,
  WindowState,
  WorkspaceState,
} from "./state.js";
export { emptyDesktopState } from "./state.js";

export {
  FrameDecoder,
  IpcError,
  MAX_FRAME_BYTES,
  decodeFrame,
  encodeFrame,
  parseMessage,
  parseRegion,
  parseSlicePatch,
} from "./codec.js";

export { DesktopStore, StoreError, normalizeState } from "./store.js";
export type { Selector } from "./store.js";

export { IpcClient, PROTOCOL_VERSION } from "./client.js";
export type { IpcClientOptions } from "./client.js";

export type { IpcTransport } from "./transport.js";

export { floating, tiling, bsp } from "./layouts.js";
export type {
  BspOptions,
  Layout,
  LayoutWindow,
  Placement,
  Rect,
  TilingOptions,
} from "./layouts.js";

/** Placeholder: returns a greeting string. */
export function hello(): string {
  return `fast-wayland core v${VERSION}`;
}
