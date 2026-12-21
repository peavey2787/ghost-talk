import { test } from "node:test";
import assert from "node:assert/strict";
import { createLimiter } from "../lib/limiter.js";

test("each wake token gets its own window", () => {
  let nowMs = 0;
  const limiter = createLimiter({ limit: 2, windowMs: 1_000, now: () => nowMs });
  assert.ok(limiter.allow("a"));
  assert.ok(limiter.allow("a"));
  assert.ok(!limiter.allow("a"));
  assert.ok(limiter.allow("b"));
  nowMs = 1_000;
  assert.ok(limiter.allow("a"));
});
