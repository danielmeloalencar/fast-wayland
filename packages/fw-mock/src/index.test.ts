import { describe, expect, it, vi } from "vitest";
import { IpcClient, type DesktopState } from "@fast-wayland/core";
import { MockCompositor, createMockCompositor } from "./index.js";

function state(title = "foot"): DesktopState {
  return {
    windows: {
      w1: {
        id: "w1",
        app_id: "org.example.Foot",
        title,
        geometry: { x: 0, y: 0, width: 800, height: 600 },
        workspace_id: "1",
        focused: true,
        minimized: false,
        maximized: false,
        fullscreen: false,
      },
    },
    workspaces: { "1": { id: "1", name: "Desktop 1", output: "DP-1", active: true } },
    outputs: {},
    urgency: {},
  };
}

describe("fw-mock (sem Wayland)", () => {
  it("negocia versão e entrega snapshot", () => {
    const mock = createMockCompositor(state());
    const client = new IpcClient({ transport: mock.connect(), client: "vitest" });
    expect(client.negotiated).toBe(1);
    expect(client.state.windows.w1?.title).toBe("foot");
    mock.snapshot(state("novo título"));
    expect(client.state.windows.w1?.title).toBe("novo título");
    client.close();
    mock.close();
  });

  it("aplica patches e publica eventos", () => {
    const mock = new MockCompositor();
    const client = new IpcClient({ transport: mock.connect() });
    const handler = vi.fn();
    const unsubscribe = client.onEvent("keybind", handler);
    mock.patch([{ slice: "urgency", op: "set", key: "w1", value: true }]);
    mock.event("keybind", { combo: "Super+1..9", n: 3 });
    expect(client.state.urgency.w1).toBe(true);
    expect(handler).toHaveBeenCalledWith({ combo: "Super+1..9", n: 3 });
    unsubscribe();
    mock.event("keybind", { n: 4 });
    expect(handler).toHaveBeenCalledTimes(1);
    client.close();
    mock.close();
  });

  it("responde comandos com sucesso ou recusa scriptada", async () => {
    const mock = new MockCompositor();
    const client = new IpcClient({ transport: mock.connect() });
    expect(await client.command("focus", { id: "w1" })).toEqual({});
    mock.setCommandResult("close", { ok: false, result: { error: "negado" } });
    await expect(client.command("close", { id: "w1" })).rejects.toThrow(/negado/);
    expect(mock.commands.map((command) => command.name)).toEqual(["focus", "close"]);
    client.close();
    mock.close();
  });

  it("reverte comando otimista recusado", async () => {
    const mock = new MockCompositor();
    const client = new IpcClient({ transport: mock.connect() });
    client.store.applySnapshot({ windows: {}, workspaces: {}, outputs: {}, urgency: { w1: false } });
    mock.setCommandResult("focus", { ok: false, result: { error: "janela não encontrada" } });
    const promise = client.commandOptimistic(
      "focus",
      { id: "w1" },
      [{ slice: "urgency", op: "set", key: "w1", value: true }],
    );
    expect(client.state.urgency.w1).toBe(true);
    await expect(promise).rejects.toThrow(/janela não encontrada/);
    expect(client.state.urgency.w1).toBe(false);
    client.close();
    mock.close();
  });
});
