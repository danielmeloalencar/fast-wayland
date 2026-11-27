/**
 * Layouts puros (M4-06) — contrato de `docs/spec/north-star.md` §6.
 *
 * O JS calcula a política (onde cada janela deve ficar); o compositor Rust
 * continua sendo a autoridade da geometria efetiva. Nenhuma função aqui toca
 * no DOM, no IPC ou no estado global.
 */

/** Retângulo lógico em coordenadas do output. */
export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** janela elegível para layout. `geometry` é a posição atual (floating). */
export interface LayoutWindow {
  id: string;
  geometry?: Rect;
  minimized?: boolean;
  floating?: boolean;
  fullscreen?: boolean;
}

/** Destino final de uma janela. */
export interface Placement extends Rect {
  id: string;
}

/**
 * Função de layout: `(windows, area) => placements`.
 * É o tipo usado por `WindowLayer layout={...}` e por layouts customizados.
 */
export type Layout = (windows: readonly LayoutWindow[], area: Rect) => Placement[];

export interface TilingOptions {
  /** Espaço entre janelas (padrão: 0). */
  gaps?: number;
  /** Fração da largura para a janela master (padrão: 0.5, limitada a 0.1..0.9). */
  masterWidth?: number;
}

export interface BspOptions {
  gaps?: number;
  /** Fração do primeiro filho em cada divisão (padrão: 0.5). */
  ratio?: number;
}

function finite(value: number | undefined, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function normalizeArea(area: Rect): Rect {
  return {
    x: finite(area?.x, 0),
    y: finite(area?.y, 0),
    width: Math.max(0, finite(area?.width, 0)),
    height: Math.max(0, finite(area?.height, 0)),
  };
}

function safeGaps(gaps: number | undefined, area: Rect): number {
  const limit = Math.floor(Math.min(area.width, area.height) / 4);
  return Math.max(0, Math.min(Math.floor(finite(gaps, 0)), Math.max(0, limit)));
}

function fit(rect: Rect, area: Rect): Rect {
  const width = Math.max(0, Math.min(finite(rect.width, 0), area.width));
  const height = Math.max(0, Math.min(finite(rect.height, 0), area.height));
  return {
    x: Math.max(area.x, Math.min(finite(rect.x, area.x), area.x + area.width - width)),
    y: Math.max(area.y, Math.min(finite(rect.y, area.y), area.y + area.height - height)),
    width,
    height,
  };
}

/** Aplica o gap como borda interna; nunca produz dimensões negativas. */
function inset(rect: Rect, gaps: number): Rect {
  const g = Math.min(gaps, Math.floor(rect.width / 2), Math.floor(rect.height / 2));
  return {
    x: rect.x + g,
    y: rect.y + g,
    width: rect.width - 2 * g,
    height: rect.height - 2 * g,
  };
}

function specials(
  windows: readonly LayoutWindow[],
  area: Rect,
): { fullscreen: Placement[]; floating: Placement[]; rest: LayoutWindow[] } {
  const visible = windows.filter((window) => !window.minimized);
  let cascade = 0;
  return {
    fullscreen: visible
      .filter((window) => window.fullscreen)
      .map((window) => ({ id: window.id, ...area })),
    floating: visible
      .filter((window) => !window.fullscreen && window.floating)
      .map((window) => {
        const offset = (cascade++ % 8) * 24;
        const fallback: Rect = {
          x: area.x + offset,
          y: area.y + offset,
          width: Math.max(0, Math.floor(area.width * 0.6)),
          height: Math.max(0, Math.floor(area.height * 0.6)),
        };
        return { id: window.id, ...fit(window.geometry ?? fallback, area) };
      }),
    rest: visible.filter((window) => !window.fullscreen && !window.floating),
  };
}

function stack(windows: readonly LayoutWindow[], area: Rect, gaps: number): Placement[] {
  if (windows.length === 0) return [];
  const each = Math.floor(area.height / windows.length);
  return windows.map((window, index) => ({
    id: window.id,
    ...inset(
      {
        x: area.x,
        y: area.y + index * each + (index === windows.length - 1 ? area.height - each * windows.length : 0),
        width: area.width,
        height: each,
      },
      gaps,
    ),
  }));
}

/** Preserva a geometria atual, limitando-a ao output (cascata quando ausente). */
export function floating(): Layout {
  return (windows, area) => {
    const normalized = normalizeArea(area);
    const { fullscreen, floating: free, rest } = specials(windows, normalized);
    let cascade = 0;
    const preserved = rest.map((window) => {
      const offset = (cascade++ % 8) * 24;
      const fallback: Rect = {
        x: normalized.x + offset,
        y: normalized.y + offset,
        width: Math.max(0, Math.floor(normalized.width * 0.6)),
        height: Math.max(0, Math.floor(normalized.height * 0.6)),
      };
      return { id: window.id, ...fit(window.geometry ?? fallback, normalized) };
    });
    return [...fullscreen, ...free, ...preserved];
  };
}

/** Master à esquerda, demais janelas empilhadas à direita. */
export function tiling(options: TilingOptions = {}): Layout {
  const masterWidth = Math.max(0.1, Math.min(0.9, finite(options.masterWidth, 0.5)));
  return (windows, area) => {
    const normalized = normalizeArea(area);
    const gaps = safeGaps(options.gaps, normalized);
    const { fullscreen, floating: free, rest } = specials(windows, normalized);
    if (rest.length === 0) return [...fullscreen, ...free];
    const [master, ...others] = rest;
    if (!master) return [...fullscreen, ...free];
    if (others.length === 0) {
      return [...fullscreen, ...free, { id: master.id, ...inset(normalized, gaps) }];
    }
    const split = Math.max(1, Math.floor(normalized.width * masterWidth));
    const masterRect = inset(
      { x: normalized.x, y: normalized.y, width: split, height: normalized.height },
      gaps,
    );
    const slaves = stack(
      others,
      {
        x: normalized.x + split,
        y: normalized.y,
        width: normalized.width - split,
        height: normalized.height,
      },
      gaps,
    );
    return [...fullscreen, ...free, { id: master.id, ...masterRect }, ...slaves];
  };
}

function bspSplit(
  windows: readonly LayoutWindow[],
  area: Rect,
  gaps: number,
  ratio: number,
): Placement[] {
  if (windows.length === 0) return [];
  if (windows.length === 1) return [{ id: windows[0]!.id, ...inset(area, gaps) }];
  const vertical = area.width >= area.height;
  const total = vertical ? area.width : area.height;
  const first = Math.max(1, Math.floor(total * ratio));
  const firstArea: Rect = vertical
    ? { x: area.x, y: area.y, width: first, height: area.height }
    : { x: area.x, y: area.y, width: area.width, height: first };
  const secondArea: Rect = vertical
    ? { x: area.x + first, y: area.y, width: area.width - first, height: area.height }
    : { x: area.x, y: area.y + first, width: area.width, height: area.height - first };
  const middle = Math.ceil(windows.length / 2);
  return [
    ...bspSplit(windows.slice(0, middle), firstArea, gaps, ratio),
    ...bspSplit(windows.slice(middle), secondArea, gaps, ratio),
  ];
}

/** Divisão binária recursiva do espaço (BSP). */
export function bsp(options: BspOptions = {}): Layout {
  const ratio = Math.max(0.1, Math.min(0.9, finite(options.ratio, 0.5)));
  return (windows, area) => {
    const normalized = normalizeArea(area);
    const gaps = safeGaps(options.gaps, normalized);
    const { fullscreen, floating: free, rest } = specials(windows, normalized);
    return [...fullscreen, ...free, ...bspSplit(rest, normalized, gaps, ratio)];
  };
}
