/** Hooks de serviços de desktop (north-star §1/§7), alimentados por eventos IPC. */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useShellClient } from "./context.js";
import { useWindows } from "./hooks.js";
import type { FwWindow } from "./state.js";

export interface AppEntry {
  id: string;
  name: string;
  icon: string;
  categories: string[];
  launch(): void;
}

export interface TrayItem {
  id: string;
  title: string;
  icon: string;
  activate(): void;
  secondary(): void;
  openMenu(): void;
}

export interface NotificationAction {
  id: string;
  label: string;
}

export interface Notification {
  id: string;
  appName: string;
  summary: string;
  body: string;
  icon: string;
  actions: NotificationAction[];
  urgency: "low" | "normal" | "critical";
  timeout: number;
  invoke(actionId: string): void;
  invokeDefault(): void;
  dismiss(): void;
}

export interface SessionState {
  locked: boolean;
  idle: boolean;
  canSuspend: boolean;
  canReboot: boolean;
  error?: string;
}

const DEFAULT_SESSION: SessionState = {
  locked: false,
  idle: false,
  canSuspend: true,
  canReboot: true,
};

/** Assina um evento de serviço do compositor com valor inicial tipado. */
export function useService<T>(name: string, initial: T): T {
  const client = useShellClient();
  const [value, setValue] = useState<T>(initial);
  useEffect(() => client.onEvent(name, (data: unknown) => setValue(data as T)), [client, name]);
  return value;
}

interface WireItem {
  id?: unknown;
  name?: unknown;
  title?: unknown;
  icon?: unknown;
  categories?: unknown;
  appName?: unknown;
  summary?: unknown;
  body?: unknown;
  actions?: unknown;
  label?: unknown;
  urgency?: unknown;
  timeout?: unknown;
}

function idOf(item: WireItem): string {
  return typeof item.id === "string" ? item.id : "";
}

/** Índice de apps (.desktop em M6-01); filtro fuzzy simples e `launch()`. */
export function useApps(options: { query?: string; limit?: number } = {}): AppEntry[] {
  const client = useShellClient();
  const items = useService<WireItem[]>("apps", []);
  return useMemo(() => {
    const query = (options.query ?? "").toLowerCase();
    const filtered = items.filter((item) => {
      const name = String(item.name ?? idOf(item)).toLowerCase();
      return !query || name.includes(query);
    });
    const limited = options.limit ? filtered.slice(0, options.limit) : filtered;
    return limited.map((item) => ({
      id: idOf(item),
      name: String(item.name ?? idOf(item)),
      icon: String(item.icon ?? ""),
      categories: Array.isArray(item.categories) ? item.categories.map(String) : [],
      launch: () => {
        void client.command("launch", { app: idOf(item) }).catch(() => {});
      },
    }));
  }, [items, client, options.query, options.limit]);
}

/** StatusNotifierItem via Rust (M6-02). */
export function useTray(): TrayItem[] {
  const client = useShellClient();
  const items = useService<WireItem[]>("tray", []);
  return useMemo(
    () =>
      items.map((item) => ({
        id: idOf(item),
        title: String(item.title ?? ""),
        icon: String(item.icon ?? ""),
        activate: () => {
          void client.command("tray_activate", { id: idOf(item) }).catch(() => {});
        },
        secondary: () => {
          void client.command("tray_secondary", { id: idOf(item) }).catch(() => {});
        },
        openMenu: () => {
          void client.command("tray_menu", { id: idOf(item) }).catch(() => {});
        },
      })),
    [items, client],
  );
}

export interface NotificationCenter extends Array<Notification> {
  toasts: Notification[];
  history: Notification[];
  dismiss(id: string): void;
  clearAll(): void;
}

/** Notificações (org.freedesktop.Notifications em M6-03). */
export function useNotifications(): NotificationCenter {
  const client = useShellClient();
  const items = useService<WireItem[]>("notifications", []);
  const list = useMemo(
    () =>
      items.map((item) => ({
        id: idOf(item),
        appName: String(item.appName ?? ""),
        summary: String(item.summary ?? ""),
        body: String(item.body ?? ""),
        icon: String(item.icon ?? ""),
        actions: Array.isArray(item.actions)
          ? (item.actions as WireItem[]).map((action) => ({
              id: idOf(action),
              label: String(action.label ?? ""),
            }))
          : [],
        urgency: (
          item.urgency === "low" || item.urgency === "critical" ? item.urgency : "normal"
        ) as Notification["urgency"],
        timeout: typeof item.timeout === "number" ? item.timeout : 5000,
        invoke: (actionId: string) => {
          void client.command("notification_action", { id: idOf(item), action: actionId }).catch(() => {});
        },
        invokeDefault: () => {
          void client.command("notification_default", { id: idOf(item) }).catch(() => {});
        },
        dismiss: () => {
          void client.command("notification_dismiss", { id: idOf(item) }).catch(() => {});
        },
      })),
    [items, client],
  );
  return useMemo(() => {
    const center = list as NotificationCenter;
    center.toasts = list.filter((notification) => notification.timeout > 0);
    center.history = list.filter((notification) => notification.timeout === 0);
    center.dismiss = (id: string) => {
      void client.command("notification_dismiss", { id }).catch(() => {});
    };
    center.clearAll = () => {
      void client.command("notification_clear_all", {}).catch(() => {});
    };
    return center;
  }, [list, client]);
}

/** Arrasto interativo do compositor (M5-02); o JS decide a zona de snap. */
export interface WindowGrab {
  active: boolean;
  pointer: { x: number; y: number };
  outputId: string;
  window?: FwWindow;
  onEnd(callback: () => void): void;
}

export function useWindowGrab(): WindowGrab {
  const client = useShellClient();
  const windows = useWindows();
  const [grab, setGrab] = useState<{
    active: boolean;
    pointer: { x: number; y: number };
    outputId: string;
    id?: string;
  }>({ active: false, pointer: { x: 0, y: 0 }, outputId: "" });
  const callbacks = useRef<Array<() => void>>([]);
  const proxyId = useRef<string | null>(null);

  useEffect(() => {
    const setHidden = (id: string | null, hidden: boolean) => {
      if (!id || typeof document === "undefined") return;
      const element = Array.from(
        document.querySelectorAll<HTMLElement>("[data-fw-window]"),
      ).find((candidate) => candidate.dataset.fwWindow === id);
      if (element) element.hidden = hidden;
    };
    const offStart = client.onEvent("window:grab", (data: unknown) => {
      const value = data as {
        id?: unknown;
        pointer?: { x: number; y: number };
        outputId?: unknown;
        proxy?: unknown;
        proxy_serial?: unknown;
      };
      const id = typeof value?.id === "string" ? value.id : undefined;
      if (value?.proxy === true) {
        // A moldura foi capturada pelo compositor; escondê-la antes do ack
        // evita desenhar duas cópias durante o arrasto (M5-07).
        proxyId.current = id ?? null;
        setHidden(id ?? null, true);
        const serial = value.proxy_serial;
        if (typeof serial === "number" && typeof requestAnimationFrame === "function") {
          requestAnimationFrame(() => client.ack(serial));
        }
      }
      setGrab({
        active: true,
        id,
        pointer: value?.pointer ?? { x: 0, y: 0 },
        outputId: typeof value?.outputId === "string" ? value.outputId : "",
      });
    });
    const offEnd = client.onEvent("window:grab-end", (data: unknown) => {
      const value = data as { proxy_finish_serial?: unknown };
      setHidden(proxyId.current, false);
      proxyId.current = null;
      const serial = value?.proxy_finish_serial;
      if (typeof serial === "number" && typeof requestAnimationFrame === "function") {
        requestAnimationFrame(() => client.ack(serial));
      }
      const pending = callbacks.current.splice(0);
      for (const callback of pending) callback();
      setGrab({ active: false, pointer: { x: 0, y: 0 }, outputId: "" });
    });
    return () => {
      offStart();
      offEnd();
    };
  }, [client]);

  return useMemo(
    () => ({
      ...grab,
      window: grab.id ? windows.find((window) => window.id === grab.id) : undefined,
      onEnd: (callback: () => void) => {
        callbacks.current.push(callback);
      },
    }),
    [grab, windows],
  );
}

export interface MediaState {
  player?: string;
  title: string;
  artist: string;
  playing: boolean;
  playPause(): void;
  next(): void;
  previous(): void;
}

/** MPRIS via Rust (M6-05); por ora consome o evento `media`. */
export function useMedia(): MediaState {
  const client = useShellClient();
  const state = useService<Partial<MediaState>>("media", {});
  const send = useCallback(
    (name: string) => {
      void client.command(name, {}).catch(() => {});
    },
    [client],
  );
  return useMemo(
    () => ({
      player: state.player ?? undefined,
      title: state.title ?? "",
      artist: state.artist ?? "",
      playing: state.playing ?? false,
      playPause: () => send("media_play_pause"),
      next: () => send("media_next"),
      previous: () => send("media_previous"),
    }),
    [state, send],
  );
}

/** Sessão: lock/idle/logout/suspend/reboot (serviços M6-04). */
export function useSession(): SessionState & {
  lock(): void;
  unlock(password?: string): void;
  logout(): void;
  suspend(): void;
  reboot(): void;
  error?: string;
} {
  const client = useShellClient();
  const state = useService<Partial<SessionState>>("session", {});
  const send = useCallback(
    (name: string) => {
      void client.command(name, {}).catch(() => {});
    },
    [client],
  );
  return useMemo(
    () => ({
      locked: state.locked ?? DEFAULT_SESSION.locked,
      idle: state.idle ?? DEFAULT_SESSION.idle,
      canSuspend: state.canSuspend ?? DEFAULT_SESSION.canSuspend,
      canReboot: state.canReboot ?? DEFAULT_SESSION.canReboot,
      lock: () => send("lock"),
      unlock: (password?: string) => {
        void client.command("unlock", { password: password ?? "" }).catch(() => {});
      },
      logout: () => send("logout"),
      suspend: () => send("suspend"),
      reboot: () => send("reboot"),
      error: state.error,
    }),
    [state, send],
  );
}
