/**
 * Formato de estado observável vindo do compositor (`crates/fw-compositor/src/model.rs`).
 * Os nomes dos campos seguem o protocolo (`snake_case`); os adaptadores React
 * (M4-03) expõem a API camelCase do `north-star.md`.
 */
export interface Geometry {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface WindowState {
  id: string;
  app_id: string;
  title: string;
  geometry: Geometry;
  workspace_id: string;
  focused: boolean;
  minimized: boolean;
  maximized: boolean;
  fullscreen: boolean;
  /** `server` = o shell desenha a moldura; `client` = app com CSD. */
  decorations?: string;
}

export interface WorkspaceState {
  id: string;
  name: string;
  output: string;
  active: boolean;
}

export interface OutputState {
  name: string;
  geometry: Geometry;
  scale_percent: number;
}

/** Estado completo; slices extras (services em M6) são aceitos sem quebrar o store. */
export interface DesktopState {
  windows: Record<string, WindowState>;
  workspaces: Record<string, WorkspaceState>;
  outputs: Record<string, OutputState>;
  urgency: Record<string, boolean>;
  [slice: string]: unknown;
}

/** Cria um estado vazio com os quatro slices do protocolo v1. */
export function emptyDesktopState(): DesktopState {
  return { windows: {}, workspaces: {}, outputs: {}, urgency: {} };
}
