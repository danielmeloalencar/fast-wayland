import { describe, it } from "node:test";
import assert from "node:assert/strict";
import { hello, VERSION } from "../index.js";

describe("@fast-wayland/core", () => {
  it("exports VERSION", () => {
    assert.equal(VERSION, "0.1.0");
  });

  it("hello returns version string", () => {
    assert.equal(hello(), "fast-wayland core v0.1.0");
  });
});
