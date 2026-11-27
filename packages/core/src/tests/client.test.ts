import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { IpcClient } from "../client.js";
import { IpcError } from "../codec.js";
import type { SlicePatch } from "../ipc-types.js";
import { MockTransport } from "./mock-transport.js";

describe("IpcClient", () => {
  it("starts with hello and negotiates the lower version", () => {
    const transport = new MockTransport();
    const client = new IpcClient({ transport, client: "test-host" });
    assert.deepEqual(transport.messages()[0], {
      type: "hello",
      version: 1,
      client: "test-host",
    });
    transport.deliver({ type: "hello_ok", version: 2 });
    assert.equal(client.negotiated, 1);
    client.close();
  });

  it("applies snapshot/patch and notifies subscribers", () => {
    const transport = new MockTransport();
    const client = new IpcClient({ transport });
    let notifications = 0;
    const unsubscribe = client.subscribe(() => {
      notifications += 1;
    });
    transport.deliver({
      type: "snapshot",
      state: {
        windows: {
          w1: {
            id: "w1",
            app_id: "foot",
            title: "foot",
            geometry: { x: 0, y: 0, width: 1, height: 1 },
            workspace_id: "1",
            focused: false,
            minimized: false,
            maximized: false,
            fullscreen: false,
          },
        },
        workspaces: {},
        outputs: {},
        urgency: {},
      },
    });
    assert.equal(client.state.windows.w1?.title, "foot");
    transport.deliver({
      type: "patch",
      patches: [{ slice: "windows", op: "remove", key: "w1", value: null }],
    });
    assert.equal(client.state.windows.w1, undefined);
    assert.equal(notifications, 2);
    unsubscribe();
    client.close();
  });

  it("correlates command results by id", async () => {
    const transport = new MockTransport();
    const client = new IpcClient({ transport });
    const promise = client.command<{ focused: string }>("focus", { id: "w1" });
    const sent = transport.messages().find((message) => message.type === "command");
    assert.ok(sent?.type === "command");
    transport.deliver({
      type: "command_result",
      id: sent.id,
      ok: true,
      result: { focused: "w1" },
    });
    assert.deepEqual(await promise, { focused: "w1" });
    client.close();
  });

  it("rejects refused commands and timeouts", async () => {
    const transport = new MockTransport();
    const client = new IpcClient({ transport, commandTimeoutMs: 20 });
    const refused = client.command("explode", {});
    const sent = transport.messages().find((message) => message.type === "command");
    assert.ok(sent?.type === "command");
    transport.deliver({
      type: "command_result",
      id: sent.id,
      ok: false,
      result: { error: "comando desconhecido" },
    });
    await assert.rejects(refused, /comando recusado/);
    await assert.rejects(client.command("slow"), /timeout/);
    await new Promise((resolve) => setTimeout(resolve, 30));
    client.close();
  });

  it("rolls back optimistic patches when the compositor refuses", async () => {
    const transport = new MockTransport();
    const client = new IpcClient({ transport });
    client.store.applySnapshot({
      windows: {},
      workspaces: {},
      outputs: {},
      urgency: { w1: false },
    });
    const optimistic: SlicePatch[] = [
      { slice: "urgency", op: "set", key: "w1", value: true },
    ];
    const promise = client.commandOptimistic("focus", { id: "w1" }, optimistic);
    assert.equal(client.state.urgency.w1, true);
    const sent = transport.messages().find((message) => message.type === "command");
    assert.ok(sent?.type === "command");
    transport.deliver({
      type: "command_result",
      id: sent.id,
      ok: false,
      result: { error: "janela não encontrada" },
    });
    await assert.rejects(promise, IpcError);
    assert.equal(client.state.urgency.w1, false);
    client.close();
  });

  it("dispatches compositor events to registered handlers", () => {
    const transport = new MockTransport();
    const client = new IpcClient({ transport });
    const received: unknown[] = [];
    const unsubscribe = client.onEvent("keybind", (data) => received.push(data));
    transport.deliver({
      type: "event",
      name: "keybind",
      data: { combo: "Super+1..9", n: 3 },
    });
    assert.deepEqual(received, [{ combo: "Super+1..9", n: 3 }]);
    unsubscribe();
    transport.deliver({ type: "event", name: "keybind", data: { n: 4 } });
    assert.equal(received.length, 1);
    client.close();
  });
});
