import { test } from "node:test";
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { loadConfig } from "../lib/config.js";

const env = {
  APNS_KEY_ID: "K",
  APNS_TEAM_ID: "T",
  APNS_PRIVATE_KEY: "-----BEGIN PRIVATE KEY-----\\nabc\\n-----END PRIVATE KEY-----",
  APNS_BUNDLE_ID: "org.ghosttalk.app",
  RELAY_SEAL_KEY: randomBytes(32).toString("base64"),
};

test("a complete environment loads, unescaping the key's line breaks", () => {
  const config = loadConfig(env);
  assert.equal(config.sealKey.length, 32);
  assert.ok(config.privateKey.includes("\nabc\n"));
});

test("missing settings and short seal keys are refused", () => {
  assert.throws(() => loadConfig({ ...env, APNS_TEAM_ID: "" }), /APNS_TEAM_ID/);
  assert.throws(() => loadConfig({ ...env, RELAY_SEAL_KEY: "c2hvcnQ=" }), /32 random bytes/);
});
