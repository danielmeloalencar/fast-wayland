/**
 * @fast-wayland/core — Core SDK for fast-wayland.
 *
 * Provides IPC client, state store with slices/selectors,
 * optimistic commands, pure layouts, geometry/occlusion utilities,
 * and generated types from the Rust compositor.
 *
 * Currently a skeleton; real implementation begins at M4.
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

/** Placeholder: returns a greeting string. */
export function hello(): string {
  return `fast-wayland core v${VERSION}`;
}
