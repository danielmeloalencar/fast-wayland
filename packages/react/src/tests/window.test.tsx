import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { IpcClient, tiling, type DesktopState } from "@fast-wayland/core";
import { MockCompositor } from "@fast-wayland/fw-mock";
import {
  Backdrop,
  ResizeHandles,
  Shell,
  TitleBar,
  Window,
  WindowButton,
  WindowIcon,
  WindowLayer,
  WindowTitle,
} from "../index.js";

const state: DesktopState = {
  windows: {
    w1: {
      id: "w1",
      app_id: "foot",
      title: "janela decorada",
      geometry: { x: 40, y: 40, width: 640, height: 480 },
      workspace_id: "1",
      focused: true,
      minimized: false,
      maximized: false,
      fullscreen: false,
    },
  },
  workspaces: { "1": { id: "1", name: "Desktop 1", output: "DP-1", active: true } },
  outputs: {
    "DP-1": {
      name: "DP-1",
      geometry: { x: 0, y: 0, width: 1280, height: 720 },
      scale_percent: 100,
    },
  },
  urgency: {},
};

function AppWindow() {
  return (
    <Window.Frame radius={8} shadow="lg">
      <Backdrop blur={24} tint="rgba(32,32,36,.7)" />
      <TitleBar>
        <WindowIcon size={16} />
        <WindowTitle className="title" />
        <WindowButton action="minimize" />
        <WindowButton action="maximize" />
        <WindowButton action="close" className="btn-close" />
      </TitleBar>
      <Window.Surface />
      <ResizeHandles thickness={6} />
    </Window.Frame>
  );
}

describe("decoração do north-star no mock", () => {
  it("WindowLayer + AppWindow geram moldura, hole, botões e alças", () => {
    const mock = new MockCompositor();
    const client = new IpcClient({ transport: mock.connect(), client: "react-window-test" });
    mock.snapshot(state);
    const html = renderToStaticMarkup(
      <Shell client={client}>
        <WindowLayer layout={tiling({ gaps: 8 })} decoration={AppWindow} />
      </Shell>,
    );
    expect(html).toContain("data-fw-window-layer");
    expect(html).toContain('data-fw-window="w1"');
    expect(html).toContain("data-fw-frame");
    expect(html).toContain('data-fw-hole="primary"');
    expect(html).toContain("data-fw-titlebar");
    expect(html).toContain("janela decorada");
    expect(html).toContain('data-fw-action="close"');
    expect(html).toContain('data-fw-resize="top-left"');
    expect(html).toContain("data-fw-backdrop");
  });
});
