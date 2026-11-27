import { describe, it } from "node:test";
import assert from "node:assert/strict";
import {
  FrameDecoder,
  IpcError,
  MAX_FRAME_BYTES,
  decodeFrame,
  encodeFrame,
  parseMessage,
} from "../codec.js";
import type { Message } from "../ipc-types.js";

describe("IPC codec", () => {
  it("roundtrips every message type with the Rust framing", () => {
    const messages: Message[] = [
      { type: "hello", version: 1, client: "fw-mock" },
      { type: "hello_ok", version: 1 },
      { type: "snapshot", state: { windows: {}, workspaces: {} } },
      {
        type: "patch",
        patches: [{ slice: "windows", op: "set", key: "w1", value: { id: "w1" } }],
      },
      { type: "command", id: 7, name: "focus", args: { id: "w1" } },
      { type: "command_result", id: 7, ok: true, result: { focused: "w1" } },
      { type: "event", name: "keybind", data: { combo: "Super+1..9", n: 3 } },
      {
        type: "holes",
        output: "DP-1",
        regions: [{ x: 0, y: 0, width: 100, height: 20 }],
      },
      { type: "ack", serial: 42 },
    ];
    for (const message of messages) {
      assert.deepEqual(decodeFrame(encodeFrame(message)), message);
    }
    const frame = encodeFrame(messages[0]!);
    assert.equal(new DataView(frame.buffer).getUint32(0, false), frame.byteLength - 4);
  });

  it("decodes partial chunks and multiple frames in one chunk", () => {
    const a = encodeFrame({ type: "ack", serial: 1 });
    const b = encodeFrame({ type: "event", name: "keybind", data: { n: 2 } });
    const decoder = new FrameDecoder();
    decoder.push(a.slice(0, 2));
    assert.equal(decoder.next(), undefined);
    decoder.push(a.slice(2));
    decoder.push(b);
    assert.deepEqual(decoder.next(), { type: "ack", serial: 1 });
    assert.deepEqual(decoder.next(), {
      type: "event",
      name: "keybind",
      data: { n: 2 },
    });
    assert.equal(decoder.next(), undefined);
    assert.equal(decoder.pendingBytes, 0);
  });

  it("rejects oversized frames, bad JSON and unknown types", () => {
    const huge = new Uint8Array(4);
    new DataView(huge.buffer).setUint32(0, MAX_FRAME_BYTES + 1, false);
    assert.throws(() => new FrameDecoder().push(huge), IpcError);
    assert.throws(() => parseMessage({ type: "explode" }), IpcError);
    assert.throws(
      () => parseMessage({ type: "patch", patches: [{ slice: "windows", op: "x", key: "w" }] }),
      IpcError,
    );
    const invalidJson = new TextEncoder().encode("{");
    const frame = new Uint8Array(4 + invalidJson.byteLength);
    new DataView(frame.buffer).setUint32(0, invalidJson.byteLength, false);
    frame.set(invalidJson, 4);
    assert.throws(() => decodeFrame(frame), IpcError);
  });
});
