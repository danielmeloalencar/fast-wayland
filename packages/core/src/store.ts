/**
 * Store imutável por slice (ARCHITECTURE §6).
 *
 * `getSnapshot`/`subscribe` têm a assinatura usada por `useSyncExternalStore`.
 * `select(cacheia por identidade do estado)` evita reassinaturas infinitas no React.
 */
import type { SlicePatch } from "./ipc-types.js";
import { emptyDesktopState, type DesktopState } from "./state.js";

/** Erro de snapshot/patch inválido vindo do compositor. */
export class StoreError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "StoreError";
  }
}

export type Selector<T> = (state: DesktopState) => T;

interface CacheEntry {
  state: DesktopState;
  value: unknown;
}

function asPlainObject(value: unknown, label: string): Record<string, unknown> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new StoreError(`${label} não é um objeto`);
  }
  return value as Record<string, unknown>;
}

const CORE_SLICES = ["windows", "workspaces", "outputs", "urgency"] as const;

/** Normaliza um snapshot, preservando slices de serviço ainda desconhecidos. */
export function normalizeState(value: unknown): DesktopState {
  const source = asPlainObject(value, "snapshot");
  const next: Record<string, unknown> = { ...emptyDesktopState() };
  for (const slice of CORE_SLICES) {
    const raw = source[slice];
    if (raw === undefined) continue;
    next[slice] = { ...asPlainObject(raw, `slice ${slice}`) };
  }
  for (const [slice, raw] of Object.entries(source)) {
    if (!(slice in next)) next[slice] = raw;
  }
  return next as unknown as DesktopState;
}

export class DesktopStore {
  private state: DesktopState;
  private readonly listeners = new Set<() => void>();
  private readonly selectorCache = new WeakMap<Selector<unknown>, CacheEntry>();

  constructor(initial: DesktopState = emptyDesktopState()) {
    this.state = normalizeState(initial);
  }

  /** Referência estável até a próxima mutação (`useSyncExternalStore`). */
  getSnapshot = (): DesktopState => this.state;

  /** SSR: o estado inicial é o mesmo do cliente antes do primeiro snapshot. */
  getServerSnapshot = (): DesktopState => this.state;

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  };

  /** Seleciona um valor derivado, mantendo a referência quando não muda. */
  select<T>(selector: Selector<T>, isEqual: (a: T, b: T) => boolean = Object.is): T {
    const key = selector as Selector<unknown>;
    const cached = this.selectorCache.get(key);
    if (cached?.state === this.state) return cached.value as T;
    const value = selector(this.state);
    if (cached && isEqual(cached.value as T, value)) {
      this.selectorCache.set(key, { state: this.state, value: cached.value });
      return cached.value as T;
    }
    this.selectorCache.set(key, { state: this.state, value });
    return value;
  }

  /** Substitui o estado inteiro por um `snapshot` do compositor. */
  applySnapshot(snapshot: unknown): void {
    this.state = normalizeState(snapshot);
    this.notify();
  }

  /** Aplica patches por slice e não notifica se nada mudou de fato. */
  applyPatches(patches: readonly SlicePatch[]): void {
    this.applyPatchesWithInverse(patches);
  }

  /** Valor atual de uma chave em um slice (usado para calcular rollback). */
  getSliceValue(slice: string, key: string): unknown {
    const raw = this.state[slice];
    if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return undefined;
    return (raw as Record<string, unknown>)[key];
  }

  /**
   * Aplica patches e devolve os patches inversos (para rollback otimista).
   * Um `set` é desfeito com `remove`; um `remove` restaura o valor anterior.
   */
  applyPatchesWithInverse(patches: readonly SlicePatch[]): SlicePatch[] {
    const inverse: SlicePatch[] = [];
    let next: DesktopState = this.state;
    for (const patch of patches) {
      if (!patch.slice || !patch.key) {
        throw new StoreError("slice/key do patch não podem ser vazios");
      }
      const raw = next[patch.slice];
      if (typeof raw !== "object" || raw === null || Array.isArray(raw)) {
        throw new StoreError(`slice desconhecido: ${patch.slice}`);
      }
      const slice = raw as Record<string, unknown>;
      const previous = slice[patch.key];
      if (patch.op === "set") {
        // Restaura o valor anterior quando ele existia; caso contrário remove.
        inverse.push(
          previous === undefined
            ? { slice: patch.slice, op: "remove", key: patch.key, value: null }
            : { slice: patch.slice, op: "set", key: patch.key, value: previous },
        );
      } else if (patch.op === "remove") {
        inverse.push({
          slice: patch.slice,
          op: "set",
          key: patch.key,
          value: previous ?? null,
        });
      } else {
        throw new StoreError(`operação de patch inválida: ${String(patch.op)}`);
      }
      const updated = { ...slice };
      if (patch.op === "remove") delete updated[patch.key];
      else updated[patch.key] = patch.value;
      next = { ...next, [patch.slice]: updated };
    }
    if (next === this.state) return inverse;
    this.state = next;
    this.notify();
    return inverse;
  }

  private notify(): void {
    for (const listener of this.listeners) listener();
  }
}
