import { test } from "node:test";
import assert from "node:assert/strict";
import { createVerify, generateKeyPairSync } from "node:crypto";
import { WAKE_PAYLOAD, createApnsClient, providerToken } from "../lib/apns.js";

const { privateKey, publicKey } = generateKeyPairSync("ec", { namedCurve: "P-256" });
const config = {
  keyId: "KEY123",
  teamId: "TEAM456",
  privateKey: privateKey.export({ type: "pkcs8", format: "pem" }),
  bundleId: "org.ghosttalk.app",
};

test("the provider token is an ES256 JWT Apple can verify", () => {
  const [header, claims, signature] = providerToken(config, 1_700_000_000_000).split(".");
  const decode = (part) => JSON.parse(Buffer.from(part, "base64url"));
  assert.deepEqual(decode(header), { alg: "ES256", kid: "KEY123" });
  assert.deepEqual(decode(claims), { iss: "TEAM456", iat: 1_700_000_000 });
  const verifier = createVerify("SHA256");
  verifier.update(`${header}.${claims}`);
  const valid = verifier.verify(
    { key: publicKey, dsaEncoding: "ieee-p1363" },
    Buffer.from(signature, "base64url"),
  );
  assert.ok(valid);
});

test("a wake carries no message content", () => {
  const payload = JSON.parse(WAKE_PAYLOAD);
  assert.deepEqual(Object.keys(payload), ["aps"]);
  assert.equal(payload.aps.alert.body, "You have a new message");
});

test("wakes go to the device's environment with the app's topic", async () => {
  const sent = [];
  const send = async (host, headers, body) => {
    sent.push({ host, headers, body });
    return 200;
  };
  const client = createApnsClient(config, { now: () => 1_000, send });
  const status = await client.wake({ token: "ab".repeat(32), environment: "sandbox" });
  assert.equal(status, 200);
  assert.equal(sent[0].host, "https://api.sandbox.push.apple.com");
  assert.equal(sent[0].headers[":path"], `/3/device/${"ab".repeat(32)}`);
  assert.equal(sent[0].headers["apns-topic"], "org.ghosttalk.app");
  assert.match(sent[0].headers.authorization, /^bearer [\w-]+\.[\w-]+\.[\w-]+$/);
});

test("the provider token is reused within its lifetime and refreshed after", async () => {
  let nowMs = 1_000;
  const tokens = [];
  const send = async (_host, headers) => {
    tokens.push(headers.authorization);
    return 200;
  };
  const client = createApnsClient(config, { now: () => nowMs, send });
  const device = { token: "ab".repeat(32), environment: "production" };
  await client.wake(device);
  nowMs += 10 * 60 * 1000;
  await client.wake(device);
  nowMs += 60 * 60 * 1000;
  await client.wake(device);
  assert.equal(tokens[0], tokens[1]);
  assert.notEqual(tokens[1], tokens[2]);
});
