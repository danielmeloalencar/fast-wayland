import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { bsp, floating, tiling, type Layout, type LayoutWindow, type Rect } from "../layouts.js";

/** Gerador determinístico (LCG) — testes de propriedade sem dependências. */
function rng(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (Math.imul(1664525, state) + 1013904223) >>> 0;
    return state / 2 ** 32;
  };
}

function randomCase(next: () => number): { windows: LayoutWindow[]; area: Rect } {
  const area: Rect = {
    x: Math.floor(next() * 100) - 50,
    y: Math.floor(next() * 100) - 50,
    width: 320 + Math.floor(next() * 1600),
    height: 240 + Math.floor(next() * 1000),
  };
  const count = Math.floor(next() * 13);
  const windows: LayoutWindow[] = Array.from({ length: count }, (_, index) => ({
    id: `w${index}`,
    geometry: {
      x: area.x + Math.floor(next() * area.width * 1.2) - 50,
      y: area.y + Math.floor(next() * area.height * 1.2) - 50,
      width: 40 + Math.floor(next() * 900),
      height: 30 + Math.floor(next() * 700),
    },
    minimized: next() < 0.15,
    floating: next() < 0.2,
    fullscreen: next() < 0.1,
  }));
  return { windows, area };
}

function overlaps(a: Rect, b: Rect): boolean {
  return (
    a.x < b.x + b.width && b.x < a.x + a.width && a.y < b.y + b.height && b.y < a.y + a.height
  );
}

function checkProperties(
  layout: Layout,
  windows: LayoutWindow[],
  area: Rect,
  checkNoOverlap: boolean,
): void {
  const placements = layout(windows, area);
  const visible = windows.filter((window) => !window.minimized);
  assert.equal(placements.length, visible.length, "uma posição por janela visível");
  assert.equal(new Set(placements.map((placement) => placement.id)).size, visible.length, "ids únicos");
  for (const placement of placements) {
    for (const value of [placement.x, placement.y, placement.width, placement.height]) {
      assert.ok(Number.isFinite(value), "coordenadas finitas");
    }
    assert.ok(placement.width >= 0 && placement.height >= 0, "dimensões não negativas");
    assert.ok(placement.x >= area.x - 1e-6, "dentro do output (x)");
    assert.ok(placement.y >= area.y - 1e-6, "dentro do output (y)");
    assert.ok(placement.x + placement.width <= area.x + area.width + 1e-6, "dentro do output (largura)");
    assert.ok(placement.y + placement.height <= area.y + area.height + 1e-6, "dentro do output (altura)");
  }
  for (const window of visible.filter((candidate) => candidate.fullscreen)) {
    const placement = placements.find((candidate) => candidate.id === window.id)!;
    assert.deepEqual(placement, { id: window.id, ...area }, "fullscreen cobre o output");
  }
  if (checkNoOverlap) {
    const tiledIds = new Set(
      visible.filter((window) => !window.fullscreen && !window.floating).map((window) => window.id),
    );
    const tiled = placements.filter((placement) => tiledIds.has(placement.id));
    for (let i = 0; i < tiled.length; i++) {
      for (let j = i + 1; j < tiled.length; j++) {
        assert.ok(!overlaps(tiled[i]!, tiled[j]!), "janelas tiled não se sobrepõem");
      }
    }
  }
  assert.deepEqual(layout(windows, area), placements, "layout é puro/determinístico");
}

describe("layouts puros", () => {
  it("floating mantém a geometria dentro do output", () => {
    const next = rng(1);
    const layout = floating();
    for (let i = 0; i < 200; i++) {
      const { windows, area } = randomCase(next);
      checkProperties(layout, windows, area, false);
    }
  });

  it("tiling não sobrepõe janelas tiled", () => {
    const next = rng(2);
    for (const gaps of [0, 4, 12]) {
      const layout = tiling({ gaps });
      for (let i = 0; i < 200; i++) {
        const { windows, area } = randomCase(next);
        checkProperties(layout, windows, area, true);
      }
    }
  });

  it("bsp não sobrepõe janelas tiled", () => {
    const next = rng(3);
    for (const ratio of [0.25, 0.5, 0.75]) {
      const layout = bsp({ gaps: 6, ratio });
      for (let i = 0; i < 200; i++) {
        const { windows, area } = randomCase(next);
        checkProperties(layout, windows, area, true);
      }
    }
  });

  it("layouts customizados seguem o contrato do north-star", () => {
    const myGrid = ({ cols }: { cols: number }): Layout => (windows, area) => {
      const rows = Math.ceil(windows.length / cols);
      return windows.map((window, index) => ({
        id: window.id,
        x: area.x + (index % cols) * (area.width / cols),
        y: area.y + Math.floor(index / cols) * (area.height / rows),
        width: area.width / cols,
        height: area.height / rows,
      }));
    };
    const area = { x: 0, y: 0, width: 1920, height: 1080 };
    const windows: LayoutWindow[] = [
      { id: "a" },
      { id: "b" },
      { id: "c" },
      { id: "d" },
      { id: "e" },
    ];
    const placements = myGrid({ cols: 3 })(windows, area);
    assert.equal(placements.length, 5);
    assert.equal(placements[0]?.width, 640);
    assert.equal(placements[4]?.y, area.height / 2);
  });
});
