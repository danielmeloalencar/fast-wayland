import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { DesktopStore, normalizeState } from "../store.js";
import type { SlicePatch } from "../ipc-types.js";
import type { DesktopState } from "../state.js";

const snapshot: DesktopState = {
  windows: {
    w1: {
      id: "w1",
      app_id: "foot",
      title: "foot",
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
  urgency: { w1: false },
};

describe("DesktopStore", () => {
  it("normalizes snapshots and preserves unknown service slices", () => {
    const store = new DesktopStore({ ...snapshot, tray: { t1: { title: "Tray" } } } as DesktopState);
    assert.deepEqual(store.getSnapshot().tray, { t1: { title: "Tray" } });
    assert.deepEqual(Object.keys(store.getSnapshot().windows), ["w1"]);
    assert.throws(() => normalizeState({ windows: [] }), /slice windows/);
  });

  it("applies set/remove patches and notifies subscribers", () => {
    const store = new DesktopStore(snapshot);
    let notifications = 0;
    const unsubscribe = store.subscribe(() => {
      notifications += 1;
    });
    const patches: SlicePatch[] = [
      { slice: "urgency", op: "set", key: "w1", value: true },
      { slice: "windows", op: "remove", key: "w1", value: null },
    ];
    store.applyPatches(patches);
    assert.equal(store.getSnapshot().urgency.w1, true);
    assert.equal(store.getSnapshot().windows.w1, undefined);
    assert.equal(notifications, 1);
    unsubscribe();
    store.applyPatches([]);
    assert.equal(notifications, 1);
  });

  it("caches selectors while the state reference is unchanged", () => {
    const store = new DesktopStore(snapshot);
    const selectTitles = (state: DesktopState) => Object.values(state.windows).map((w) => w.title);
    const first = store.select(selectTitles);
    assert.strictEqual(store.select(selectTitles), first);
    store.applyPatches([{ slice: "urgency", op: "set", key: "w1", value: true }]);
    // A seleção muda de estado, mas o valor (array novo) é comparado por isEqual.
    const stable = store.select(selectTitles, (a, b) => a.join() === b.join());
    assert.deepEqual(stable, ["foot"]);
    store.applyPatches([
      {
        slice: "windows",
        op: "set",
        key: "w2",
        value: { ...snapshot.windows.w1!, id: "w2", title: "outro" },
      },
    ]);
    assert.deepEqual(store.select(selectTitles, (a, b) => a.join() === b.join()), [
      "foot",
      "outro",
    ]);
  });

  it("returns inverse patches for optimistic rollback", () => {
    const store = new DesktopStore(snapshot);
    const optimistic: SlicePatch[] = [
      { slice: "windows", op: "set", key: "w2", value: { ...snapshot.windows.w1!, id: "w2" } },
      { slice: "urgency", op: "remove", key: "w1", value: null },
    ];
    const inverse = store.applyPatchesWithInverse(optimistic);
    assert.deepEqual(inverse, [
      { slice: "windows", op: "remove", key: "w2", value: null },
      { slice: "urgency", op: "set", key: "w1", value: false },
    ]);
    assert.ok(store.getSnapshot().windows.w2);
    assert.equal(store.getSnapshot().urgency.w1, undefined);
    store.applyPatches(inverse);
    assert.equal(store.getSnapshot().windows.w2, undefined);
    assert.equal(store.getSnapshot().urgency.w1, false);
  });
});
