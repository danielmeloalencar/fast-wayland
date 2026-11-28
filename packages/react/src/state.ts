/**
 * Adapta o estado do protocolo (snake_case, sem métodos) para a API do
 * `north-star.md` (camelCase, com comandos). Nada aqui guarda estado: os
 * objetos são derivados do `DesktopStore` do core.
 */
import type {
  DesktopState,
  Geometry,
  IpcClient,
  OutputState,
  SlicePatch,
  WindowState as WireWindow,
  WorkspaceState as WireWorkspace,
} from "@fast-wayland/core";

export type Rect = Geometry;
export type Edge =
  | "top"
  | "bottom"
  | "left"
  | "right"
  | "top-left"
  | "top-right"
  | "bottom-left"
  | "bottom-right";

export interface FwWindow {
  id: string;
  appId: string;
  title: string;
  icon: string;
  pid: number;
  workspaceId: string;
  outputId: string;
  geometry: Rect;
  focused: boolean;
  minimized: boolean;
  maximized: boolean;
  fullscreen: boolean;
  floating: boolean;
  urgent: boolean;
  decorations: "server" | "client";
  focus(): void;
  close(): void;
  minimize(): void;
  toggleMaximize(): void;
  toggleFullscreen(): void;
  moveToWorkspace(id: string): void;
  setGeometry(rect: Rect): void;
  startMove(frame?: Rect): void;
  startResize(edge: Edge): void;
}

export interface FwWorkspace {
  id: string;
  index: number;
  name: string;
  outputId: string;
  active: boolean;
  focus(): void;
  rename(name: string): void;
  remove(): void;
}

export interface FwOutput {
  id: string;
  name: string;
  width: number;
  height: number;
  scale: number;
  primary: boolean;
  workArea: Rect;
  setScale(scale: number): void;
}

let geometrySerial = 0;

function command(client: IpcClient, name: string, args: Record<string, unknown>): void {
  // Comandos são fire-and-forget na UI; rollback/erro é tratado pelo store.
  void client.command(name, args).catch(() => {});
}

export function adaptWindows(state: DesktopState, client: IpcClient): FwWindow[] {
  return Object.values(state.windows).map((wire: WireWindow) => ({
    id: wire.id,
    appId: wire.app_id,
    title: wire.title,
    icon: "",
    pid: 0,
    workspaceId: wire.workspace_id,
    outputId: "",
    geometry: wire.geometry,
    focused: wire.focused,
    minimized: wire.minimized,
    maximized: wire.maximized,
    fullscreen: wire.fullscreen,
    floating: false,
    urgent: Boolean(state.urgency?.[wire.id]),
    decorations: wire.decorations === "client" ? "client" : "server",
    focus: () => command(client, "focus", { id: wire.id }),
    close: () => command(client, "close", { id: wire.id }),
    minimize: () => command(client, "minimize", { id: wire.id, enabled: true }),
    toggleMaximize: () =>
      command(client, "maximize", { id: wire.id, enabled: !wire.maximized }),
    toggleFullscreen: () =>
      command(client, "fullscreen", { id: wire.id, enabled: !wire.fullscreen }),
    moveToWorkspace: (id: string) =>
      command(client, "move_to_workspace", { id: wire.id, workspace: id }),
    setGeometry: (rect: Rect) => {
      const serial = ++geometrySerial;
      command(client, "set_geometry", {
        id: wire.id,
        x: Math.round(rect.x),
        y: Math.round(rect.y),
        width: Math.round(rect.width),
        height: Math.round(rect.height),
        serial,
      });
      if (typeof requestAnimationFrame === "function") {
        requestAnimationFrame(() => client.ack(serial));
      }
    },
    startMove: (frame?: Rect) =>
      command(client, "start_move", {
        id: wire.id,
        ...(frame
          ? {
              frame: {
                x: Math.round(frame.x),
                y: Math.round(frame.y),
                width: Math.round(frame.width),
                height: Math.round(frame.height),
              },
            }
          : {}),
      }),
    startResize: (edge: Edge) => command(client, "start_resize", { id: wire.id, edge }),
  }));
}

export function adaptWorkspaces(state: DesktopState, _client: IpcClient): FwWorkspace[] {
  return Object.values(state.workspaces)
    .map((wire: WireWorkspace, index: number) => ({
      id: wire.id,
      index,
      name: wire.name,
      outputId: wire.output,
      active: wire.active,
      focus: () => {
        // Workspaces reais (criar/remover/mover) entram em M5-01; por ora a
        // política é local e otimista, sem inventar comando no compositor.
        const patches: SlicePatch[] = Object.values(state.workspaces).map((candidate) => ({
          slice: "workspaces",
          op: "set",
          key: candidate.id,
          value: { ...candidate, active: candidate.id === wire.id },
        }));
        _client.store.applyPatches(patches);
      },
      rename: (name: string) => {
        _client.store.applyPatches([
          {
            slice: "workspaces",
            op: "set",
            key: wire.id,
            value: { ...wire, name },
          },
        ]);
      },
      remove: () => {
        _client.store.applyPatches([
          { slice: "workspaces", op: "remove", key: wire.id, value: null },
        ]);
      },
    }))
    .sort((a, b) => a.index - b.index);
}

export function adaptOutputs(state: DesktopState, _client: IpcClient): FwOutput[] {
  return Object.values(state.outputs).map((wire: OutputState, index: number) => ({
    id: wire.name,
    name: wire.name,
    width: wire.geometry.width,
    height: wire.geometry.height,
    scale: wire.scale_percent / 100,
    primary: index === 0,
    workArea: wire.geometry,
    setScale: () => {}, // M1-02/M2-06: escala é comando do compositor
  }));
}

export function activeWorkspace(state: DesktopState, client: IpcClient): FwWorkspace {
  const workspaces = adaptWorkspaces(state, client);
  return workspaces.find((workspace) => workspace.active) ?? workspaces[0] ?? {
    id: "",
    index: 0,
    name: "",
    outputId: "",
    active: false,
    focus: () => {},
    rename: () => {},
    remove: () => {},
  };
}
