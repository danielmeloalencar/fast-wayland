/** Hooks de serviços de desktop (north-star §1/§7), alimentados por eventos IPC. */
import { useCallback, useEffect, useMemo, useState } from "react";
import { useShellClient } from "./context.js";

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

/** Notificações (org.freedesktop.Notifications em M6-03). */
export function useNotifications(): Notification[] {
  const client = useShellClient();
  const items = useService<WireItem[]>("notifications", []);
  return useMemo(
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
        urgency: item.urgency === "low" || item.urgency === "critical" ? item.urgency : "normal",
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
}

/** Sessão: lock/idle/logout/suspend/reboot (serviços M6-04). */
export function useSession(): SessionState & {
  lock(): void;
  logout(): void;
  suspend(): void;
  reboot(): void;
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
      logout: () => send("logout"),
      suspend: () => send("suspend"),
      reboot: () => send("reboot"),
    }),
    [state, send],
  );
}
