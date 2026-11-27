import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { IpcClient, type DesktopState } from "@fast-wayland/core";
import { MockCompositor } from "@fast-wayland/fw-mock";
import {
  Desktop,
  Layer,
  Outputs,
  Overlay,
  Shell,
  Widget,
  matchesCombo,
  useActiveWorkspace,
  usePersistedState,
  useShell,
  useWindows,
} from "../index.js";
import { adaptWindows } from "../state.js";

const state: DesktopState = {
  windows: {
    w1: {
      id: "w1",
      app_id: "foot",
      title: "foot",
      geometry: { x: 10, y: 20, width: 800, height: 600 },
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
      geometry: { x: 0, y: 0, width: 1920, height: 1080 },
      scale_percent: 100,
    },
  },
  urgency: { w1: false },
};

function mockClient(): { client: IpcClient; mock: MockCompositor } {
  const mock = new MockCompositor();
  const client = new IpcClient({ transport: mock.connect(), client: "react-test" });
  mock.snapshot(state);
  return { client, mock };
}

describe("@fast-wayland/react", () => {
  it("renderiza o trecho do north-star no mock (SSR)", () => {
    const { client } = mockClient();
    const html = renderToStaticMarkup(
      <Shell client={client}>
        <Outputs>
          <Desktop>
            <Layer position="bottom" exclusiveZone={48}>
              taskbar
            </Layer>
            <Widget id="clock">12:34</Widget>
          </Desktop>
        </Outputs>
        <Overlay>launcher</Overlay>
      </Shell>,
    );
    expect(html).toContain("data-fw-desktop");
    expect(html).toContain('data-fw-layer="bottom"');
    expect(html).toContain('data-fw-exclusive-zone="48"');
    expect(html).toContain('data-fw-widget="clock"');
    expect(html).toContain('data-fw-layer="overlay"');
  });

  it("hooks devolvem a API camelCase da spec", () => {
    const { client } = mockClient();
    function Probe() {
      const windows = useWindows();
      const workspace = useActiveWorkspace();
      const shell = useShell();
      const [theme] = usePersistedState("theme", "dark");
      return (
        <div>
          {JSON.stringify({
            id: windows[0]?.id,
            appId: windows[0]?.appId,
            hasClose: typeof windows[0]?.close === "function",
            workspace: workspace.name,
            active: shell.activeWindow?.id,
            theme,
          })}
        </div>
      );
    }
    const html = renderToStaticMarkup(
      <Shell client={client}>
        <Probe />
      </Shell>,
    );
    expect(html).toContain("&quot;appId&quot;:&quot;foot&quot;");
    expect(html).toContain("&quot;hasClose&quot;:true");
    expect(html).toContain("&quot;workspace&quot;:&quot;Desktop 1&quot;");
    expect(html).toContain("&quot;theme&quot;:&quot;dark&quot;");
  });

  it("métodos da janela enviam comandos ao compositor falso", () => {
    const { client, mock } = mockClient();
    const windows = adaptWindows(state, client);
    windows[0]!.focus();
    windows[0]!.minimize();
    windows[0]!.toggleMaximize();
    expect(mock.commands.map((command) => command.name)).toEqual([
      "focus",
      "minimize",
      "maximize",
    ]);
  });

  it("parser de combinações cobre range e modificadores", () => {
    const event = (overrides: Record<string, boolean | string>) =>
      ({
        metaKey: false,
        ctrlKey: false,
        altKey: false,
        shiftKey: false,
        key: "a",
        ...overrides,
      }) as unknown as KeyboardEvent;
    expect(matchesCombo(event({ metaKey: true, key: "3" }), "Super+1..9")).toEqual({ n: 3 });
    expect(matchesCombo(event({ key: "3" }), "Super+1..9")).toBeNull();
    expect(
      matchesCombo(event({ metaKey: true, shiftKey: true, key: "ArrowLeft" }), "Super+Shift+Left"),
    ).toEqual({});
    expect(matchesCombo(event({ metaKey: true, key: "j" }), "Super+1..9")).toBeNull();
  });
});
