/** Decoração de janelas em React puro (north-star §4). */
import {
  useEffect,
  useMemo,
  useRef,
  type ComponentType,
  type CSSProperties,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import type { Layout, Region } from "@fast-wayland/core";
import { WindowContext, useOutputId, useShellClient } from "./context.js";
import { useActiveWorkspace, useOutput, useWindow, useWindows } from "./hooks.js";
import type { Edge, FwWindow, Rect } from "./state.js";

export interface WindowLayerProps {
  layout?: Layout;
  decoration?: ComponentType;
  className?: string;
  workspace?: string;
  scale?: number;
  interactive?: boolean;
}

/** Reporta ao compositor as regiões visíveis do shell; o resto são buracos. */
export function useHoleReport(outputId: string, revision: unknown): void {
  const client = useShellClient();
  useEffect(() => {
    if (typeof document === "undefined") return;
    let frame = 0;
    const report = () => {
      const regions: Region[] = [];
      for (const element of Array.from(
        document.querySelectorAll<HTMLElement>("[data-fw-visible], [data-fw-titlebar]"),
      )) {
        const rect = element.getBoundingClientRect();
        if (rect.width <= 0 || rect.height <= 0) continue;
        regions.push({
          x: Math.round(rect.left),
          y: Math.round(rect.top),
          width: Math.round(rect.width),
          height: Math.round(rect.height),
        });
      }
      client.holes(outputId || "main", regions);
    };
    frame = requestAnimationFrame(report);
    return () => cancelAnimationFrame(frame);
  }, [client, outputId, revision]);
}

/** Aplica um layout puro e fornece `useWindow()` para cada decoração. */
function DefaultDecoration() {
  return <Surface />;
}

export function WindowLayer({ layout, decoration, className }: WindowLayerProps) {
  const Decoration = decoration ?? DefaultDecoration;
  const layoutFn = layout ?? ((windows) =>
    windows.map((window) => ({
      id: window.id,
      x: window.geometry?.x ?? 0,
      y: window.geometry?.y ?? 0,
      width: window.geometry?.width ?? 0,
      height: window.geometry?.height ?? 0,
    })));
  const windows = useWindows();
  const workspace = useActiveWorkspace();
  const output = useOutput();
  const outputId = useOutputId();
  const here = useMemo(
    () => windows.filter((window) => !workspace.id || window.workspaceId === workspace.id),
    [windows, workspace.id],
  );
  const area: Rect = output
    ? { x: 0, y: 0, width: output.width, height: output.height }
    : { x: 0, y: 0, width: 1920, height: 1080 };
  const placements = useMemo(
    () =>
      layoutFn(
        here.map((window) => ({
          id: window.id,
          geometry: window.geometry,
          minimized: window.minimized,
          floating: window.floating,
          fullscreen: window.fullscreen,
        })),
        area,
      ),
    [here, layout, area.width, area.height],
  );
  useHoleReport(outputId, placements.length);
  return (
    <div className={className} data-fw-window-layer="">
      {placements.map((placement) => {
        const window = here.find((candidate) => candidate.id === placement.id);
        if (!window || window.minimized) return null;
        return (
          <WindowContext.Provider key={window.id} value={window}>
            <div
              data-fw-window={window.id}
              style={{
                position: "absolute",
                left: placement.x,
                top: placement.y,
                width: placement.width,
                height: placement.height,
              }}
            >
              <Decoration />
            </div>
          </WindowContext.Provider>
        );
      })}
    </div>
  );
}

export interface FrameProps {
  radius?: number;
  shadow?: "sm" | "lg" | "none";
  className?: string;
  style?: CSSProperties;
  enter?: { scale?: number; opacity?: number; duration?: number };
  exit?: { scale?: number; opacity?: number; duration?: number };
  children?: ReactNode;
}

export interface SurfaceProps {
  className?: string;
  style?: CSSProperties;
  children?: ReactNode;
}

function Frame({ className, style, radius = 8, shadow = "sm", children }: FrameProps) {
  const shadowCss =
    shadow === "lg"
      ? "0 12px 32px rgba(0,0,0,0.38)"
      : shadow === "sm"
        ? "0 4px 12px rgba(0,0,0,0.28)"
        : "none";
  return (
    <div
      data-fw-frame=""
      className={className}
      style={{
        position: "relative",
        width: "100%",
        height: "100%",
        borderRadius: radius,
        boxShadow: shadowCss,
        overflow: "hidden",
        ...style,
      }}
    >
      {children}
    </div>
  );
}

function Surface({ className, style, children }: SurfaceProps) {
  return (
    <div
      data-fw-hole="primary"
      className={className}
      style={{ position: "absolute", inset: 0, ...style }}
    >
      {children}
    </div>
  );
}

/** Namespace usado como `<Window.Frame>` / `<Window.Surface>` na spec. */
export const Window = { Frame, Surface };

export interface BackdropProps {
  blur?: number;
  tint?: string;
  radius?: number;
}

/** Blur de fallback em CSS até o efeito do compositor (M3-06). */
export function Backdrop({ blur = 24, tint = "rgba(32,32,36,.7)", radius = 8 }: BackdropProps) {
  return (
    <div
      data-fw-backdrop=""
      aria-hidden="true"
      style={{
        position: "absolute",
        inset: 0,
        borderRadius: radius,
        background: tint,
        backdropFilter: `blur(${blur}px)`,
        pointerEvents: "none",
      }}
    />
  );
}

export interface TitleBarProps {
  className?: string;
  onDoubleClick?: (event: ReactPointerEvent<HTMLDivElement>) => void;
  children?: ReactNode;
}

/** Arrasta a janela com `setGeometry` e repassa o duplo clique. */
export function TitleBar({ className, onDoubleClick, children }: TitleBarProps) {
  const win = useWindow();
  const drag = useRef<{ x: number; y: number; geometry: Rect } | null>(null);
  return (
    <div
      data-fw-titlebar=""
      className={className}
      onDoubleClick={onDoubleClick}
      onPointerDown={(event) => {
        if (!win || (event.target as HTMLElement).closest("button")) return;
        drag.current = { x: event.clientX, y: event.clientY, geometry: win.geometry };
        event.currentTarget.setPointerCapture?.(event.pointerId);
      }}
      onPointerMove={(event) => {
        if (!drag.current || !win) return;
        const dx = event.clientX - drag.current.x;
        const dy = event.clientY - drag.current.y;
        if (!dx && !dy) return;
        win.setGeometry({ ...drag.current.geometry, x: drag.current.geometry.x + dx, y: drag.current.geometry.y + dy });
      }}
      onPointerUp={() => {
        drag.current = null;
      }}
      onPointerCancel={() => {
        drag.current = null;
      }}
    >
      {children}
    </div>
  );
}

export interface WindowIconProps {
  size?: number;
  name?: string;
  className?: string;
}

export function WindowIcon({ size = 16, name, className }: WindowIconProps) {
  const win = useWindow();
  return (
    <span data-fw-icon={name ?? "app"} className={className} style={{ fontSize: size }}>
      {(name ?? win?.appId ?? "app").slice(0, 1).toUpperCase()}
    </span>
  );
}

export function WindowTitle({ className }: { className?: string }) {
  const win = useWindow();
  return (
    <span data-fw-title="" className={className}>
      {win?.title ?? ""}
    </span>
  );
}

export type WindowAction = "minimize" | "maximize" | "restore" | "close";

const ACTION_LABEL: Record<WindowAction, string> = {
  minimize: "−",
  maximize: "□",
  restore: "❐",
  close: "×",
};

export function WindowButton({ action, className }: { action: WindowAction; className?: string }) {
  const win: FwWindow | undefined = useWindow();
  return (
    <button
      type="button"
      data-fw-action={action}
      className={className}
      onClick={() => {
        if (!win) return;
        if (action === "minimize") win.minimize();
        else if (action === "close") win.close();
        else win.toggleMaximize();
      }}
    >
      {ACTION_LABEL[action]}
    </button>
  );
}

export function ResizeHandles({ thickness = 6 }: { thickness?: number }) {
  const win = useWindow();
  const edges: Edge[] = [
    "top",
    "bottom",
    "left",
    "right",
    "top-left",
    "top-right",
    "bottom-left",
    "bottom-right",
  ];
  const styleFor = (edge: Edge): CSSProperties => ({
    position: "absolute",
    top: edge.includes("top") ? 0 : edge.includes("bottom") ? undefined : thickness,
    bottom: edge.includes("bottom") ? 0 : undefined,
    left: edge.includes("left") ? 0 : edge.includes("right") ? undefined : thickness,
    right: edge.includes("right") ? 0 : undefined,
    width: edge === "left" || edge === "right" ? thickness : undefined,
    height: edge === "top" || edge === "bottom" ? thickness : undefined,
  });
  return (
    <>
      {edges.map((edge) => (
        <div
          key={edge}
          data-fw-resize={edge}
          style={styleFor(edge)}
          onPointerDown={() => win?.startResize(edge)}
        />
      ))}
    </>
  );
}
