import { test } from "node:test";
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { isDeviceToken, seal, unseal } from "../lib/seal.js";

const key = randomBytes(32);
const device = { token: "ab".repeat(32), environment: "production" };

test("a sealed device token round-trips", () => {
  assert.deepEqual(unseal(key, seal(key, device)), device);
});

test("sealing is randomized so wake tokens do not link one phone", () => {
  assert.notEqual(seal(key, device), seal(key, device));
});

test("tokens sealed under another key, tampered or malformed are rejected", () => {
  const wakeToken = seal(key, device);
  assert.equal(unseal(randomBytes(32), wakeToken), null);
  const tampered = Buffer.from(wakeToken, "base64url");
  tampered[20] ^= 1;
  assert.equal(unseal(key, tampered.toString("base64url")), null);
  for (const bad of [undefined, 7, "", "short", "x".repeat(600)]) {
    assert.equal(unseal(key, bad), null);
  }
});

test("only hex APNs device tokens are accepted", () => {
  assert.ok(isDeviceToken("0f".repeat(32)));
  assert.ok(!isDeviceToken("0F".repeat(32)));
  assert.ok(!isDeviceToken("ab"));
  assert.ok(!isDeviceToken(42));
});
