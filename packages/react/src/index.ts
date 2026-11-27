/**
 * `@fast-wayland/react` — hooks e componentes do desktop-exemplo.
 * A política vive aqui; o mecanismo (input, geometria, Wayland) permanece no Rust.
 */
export { Shell, ShellContext, OutputContext, WindowContext } from "./context.js";
export type { ShellProps } from "./context.js";
export { useShellClient, useOutputId } from "./context.js";

export {
  Outputs,
  Desktop,
  Layer,
  Overlay,
  Widget,
  Icon,
  cx,
  useClient,
} from "./components.js";
export type {
  DesktopProps,
  LayerPosition,
  LayerProps,
  OutputsProps,
  OverlayProps,
  WidgetProps,
} from "./components.js";

export {
  useDesktopState,
  useWindows,
  useWindow,
  useWorkspaces,
  useActiveWorkspace,
  useOutputs,
  useOutput,
  useShell,
  useKeybind,
  useClock,
  usePersistedState,
  useSharedState,
  matchesCombo,
} from "./hooks.js";
export type { ShellApi } from "./hooks.js";

export {
  Backdrop,
  ResizeHandles,
  TitleBar,
  Window,
  WindowButton,
  WindowIcon,
  WindowLayer,
  WindowTitle,
  useHoleReport,
} from "./window.js";
export type {
  BackdropProps,
  FrameProps,
  SurfaceProps,
  TitleBarProps,
  WindowAction,
  WindowLayerProps,
} from "./window.js";

export {
  useApps,
  useMedia,
  useNotifications,
  useService,
  useSession,
  useTray,
  useWindowGrab,
} from "./services.js";
export type {
  AppEntry,
  MediaState,
  Notification,
  NotificationAction,
  NotificationCenter,
  SessionState,
  TrayItem,
  WindowGrab,
} from "./services.js";
export { useRemoteState } from "./hooks.js";

export type {
  Edge,
  FwOutput,
  FwWindow,
  FwWorkspace,
  Rect,
} from "./state.js";
