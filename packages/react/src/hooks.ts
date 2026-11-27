/** Hooks de estado do SDK React (north-star §§2-3, §7). */
import {
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import type { IpcClient } from "@fast-wayland/core";
import { WindowContext, useOutputId, useShellClient } from "./context.js";
import {
  activeWorkspace,
  adaptOutputs,
  adaptWindows,
  adaptWorkspaces,
  type FwOutput,
  type FwWindow,
  type FwWorkspace,
} from "./state.js";

/** Estado bruto do compositor (referência estável por mutação). */
export function useDesktopState() {
  const client = useShellClient();
  return useSyncExternalStore(
    client.store.subscribe,
    client.store.getSnapshot,
    client.store.getServerSnapshot,
  );
}

export function useWindows<S = FwWindow[]>(selector?: (windows: FwWindow[]) => S): S {
  const state = useDesktopState();
  const client = useShellClient();
  const windows = useMemo(() => adaptWindows(state, client), [state, client]);
  return selector ? selector(windows) : (windows as S);
}

/** Vem do `WindowContext` criado pelo `WindowLayer` (M4-04). */
export function useWindow(): FwWindow {
  const window = useContext(WindowContext);
  if (window) return window;
  const noop = () => {};
  return {
    id: "",
    appId: "",
    title: "",
    icon: "",
    pid: 0,
    workspaceId: "",
    outputId: "",
    geometry: { x: 0, y: 0, width: 0, height: 0 },
    focused: false,
    minimized: false,
    maximized: false,
    fullscreen: false,
    floating: false,
    urgent: false,
    decorations: "server",
    focus: noop,
    close: noop,
    minimize: noop,
    toggleMaximize: noop,
    toggleFullscreen: noop,
    moveToWorkspace: noop,
    setGeometry: noop,
    startMove: noop,
    startResize: noop,
  };
}

export function useWorkspaces(): FwWorkspace[] {
  const state = useDesktopState();
  const client = useShellClient();
  return useMemo(() => adaptWorkspaces(state, client), [state, client]);
}

export function useActiveWorkspace(): FwWorkspace {
  const state = useDesktopState();
  const client = useShellClient();
  return useMemo(() => activeWorkspace(state, client), [state, client]);
}

export function useOutputs(): FwOutput[] {
  const state = useDesktopState();
  const client = useShellClient();
  return useMemo(() => adaptOutputs(state, client), [state, client]);
}

export function useOutput(): FwOutput {
  const outputs = useOutputs();
  const id = useOutputId();
  return (
    outputs.find((output) => output.id === id) ??
    outputs[0] ?? {
      id: "",
      name: "",
      width: 0,
      height: 0,
      scale: 1,
      primary: true,
      workArea: { x: 0, y: 0, width: 0, height: 0 },
      setScale: () => {},
    }
  );
}

export interface ShellApi {
  client: IpcClient;
  activeWindow?: FwWindow;
  focusNext(): void;
  focusPrev(): void;
  launch(app: string, args?: Record<string, unknown>): void;
  captureKeyboard(): void;
  releaseKeyboard(): void;
  workspaces: {
    add(): void;
    remove(id: string): void;
    nth(n: number): FwWorkspace;
    prev(): FwWorkspace;
    next(): FwWorkspace;
  };
}

export function useShell(): ShellApi {
  const client = useShellClient();
  const windows = useWindows();
  const workspaces = useWorkspaces();
  return useMemo(
    () => ({
      client,
      activeWindow: windows.find((window) => window.focused),
      focusNext: () => {
        void client.command("cycle_focus", { direction: "next" }).catch(() => {});
      },
      focusPrev: () => {
        void client.command("cycle_focus", { direction: "prev" }).catch(() => {});
      },
      // Comandos de launch/captura entram em M4-05/M6; best-effort por ora.
      launch: (app: string, args: Record<string, unknown> = {}) => {
        void client.command("launch", { app, ...args }).catch(() => {});
      },
      captureKeyboard: () => {
        void client.command("capture_keyboard", { enabled: true }).catch(() => {});
      },
      releaseKeyboard: () => {
        void client.command("capture_keyboard", { enabled: false }).catch(() => {});
      },
      workspaces: {
        add: () => {},
        remove: (_id: string) => {},
        nth: (n: number) => workspaces[n - 1] ?? workspaces[0],
        prev: () => {
          const index = workspaces.findIndex((workspace) => workspace.active);
          return (index > 0 ? workspaces[index - 1] : workspaces[index]) ?? workspaces[0];
        },
        next: () => {
          const index = workspaces.findIndex((workspace) => workspace.active);
          return workspaces[index + 1] ?? workspaces[0];
        },
      },
    }),
    [client, windows, workspaces],
  );
}

interface ComboMatch {
  n?: number;
}

const KEY_ALIASES: Record<string, string[]> = {
  left: ["arrowleft", "left"],
  right: ["arrowright", "right"],
  up: ["arrowup", "up"],
  down: ["arrowdown", "down"],
  esc: ["escape", "esc"],
  return: ["enter", "return"],
};

/** Parseia `Super+Shift+Left`, `Ctrl+Alt+Q` e intervalos `Super+1..9`. */
export function matchesCombo(event: KeyboardEvent, combo: string): ComboMatch | null {
  const parts = combo.split("+").map((part) => part.trim().toLowerCase());
  if (parts.length === 0) return null;
  const superKey = parts.includes("super") || parts.includes("mod4");
  const ctrl = parts.includes("ctrl") || parts.includes("control");
  const alt = parts.includes("alt") || parts.includes("mod1");
  const shift = parts.includes("shift");
  if (
    event.metaKey !== superKey ||
    event.ctrlKey !== ctrl ||
    event.altKey !== alt ||
    event.shiftKey !== shift
  ) {
    return null;
  }
  const keyPart = parts.find((part) => !["super", "mod4", "ctrl", "control", "alt", "mod1", "shift"].includes(part));
  if (!keyPart) return null;
  const key = event.key.toLowerCase();
  const range = keyPart.match(/^(\d)\.\.(\d)$/);
  if (range) {
    const digit = Number(key);
    const from = Number(range[1]);
    const to = Number(range[2]);
    return Number.isInteger(digit) && digit >= from && digit <= to ? { n: digit } : null;
  }
  if (keyPart === "space") return key === " " ? {} : null;
  const aliases = KEY_ALIASES[keyPart] ?? [keyPart];
  return aliases.includes(key) ? {} : null;
}

/** Combinação do compositor (keybind) ou do teclado local quando o shell tem foco. */
export function useKeybind(combo: string, handler: (n: number) => void): void {
  const client = useShellClient();
  const latest = useRef(handler);
  useEffect(() => {
    latest.current = handler;
  }, [handler]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const match = matchesCombo(event, combo);
      if (match) latest.current(match.n ?? 0);
    };
    window.addEventListener("keydown", onKeyDown);
    const off = client.onEvent("keybind", (data: unknown) => {
      if (combo === "Super+1..9" && data && typeof data === "object" && "n" in data) {
        const value = (data as { n: unknown }).n;
        if (typeof value === "number") latest.current(value);
        else latest.current(0);
      }
    });
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      off();
    };
  }, [client, combo]);
}

/** Relógio reativo, usado por widgets/taskbar. */
export function useClock(intervalMs = 1000): Date {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const timer = setInterval(() => setNow(new Date()), intervalMs);
    return () => clearInterval(timer);
  }, [intervalMs]);
  return now;
}

function readCache<T>(key: string, initial: T): T {
  if (typeof window === "undefined") return initial;
  try {
    const raw = window.localStorage.getItem(`fw:${key}`);
    return raw === null ? initial : (JSON.parse(raw) as T);
  } catch {
    return initial;
  }
}

function writeCache(key: string, value: unknown): void {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(`fw:${key}`, JSON.stringify(value));
  } catch {
    // cache local é best-effort; a autoridade é o compositor
  }
}

/**
 * Hook base de estado confirmado pelo compositor (ADR-006): comando otimista +
 * assinatura do evento que carrega o valor confirmado.
 */
export function useRemoteState<T>(
  eventName: "persisted" | "shared",
  commandName: "set_persisted" | "set_shared",
  key: string,
  initial: T,
): [T, (value: T | ((old: T) => T)) => void] {
  const client = useShellClient();
  const [value, setValue] = useState<T>(() => readCache(key, initial));
  useEffect(() => {
    const off = client.onEvent(eventName, (data: unknown) => {
      if (!data || typeof data !== "object") return;
      const record = data as Record<string, unknown>;
      if (key in record) setValue(record[key] as T);
    });
    return off;
  }, [client, eventName, key]);
  const set = useCallback(
    (next: T | ((old: T) => T)) => {
      setValue((old) => {
        const resolved = typeof next === "function" ? (next as (value: T) => T)(old) : next;
        writeCache(key, resolved);
        void client.command(commandName, { key, value: resolved }).catch(() => {});
        return resolved;
      });
    },
    [client, commandName, key],
  );
  return [value, set];
}

/** `usePersistedState` da spec — sobrevive a reload/crash (M2-06). */
export function usePersistedState<T>(key: string, initial: T): [T, (value: T | ((old: T) => T)) => void] {
  return useRemoteState<T>("persisted", "set_persisted", key, initial);
}

/** `useSharedState` da spec — sincroniza entre outputs via broadcast do compositor. */
export function useSharedState<T>(key: string, initial: T): [T, (value: T | ((old: T) => T)) => void] {
  return useRemoteState<T>("shared", "set_shared", key, initial);
}
