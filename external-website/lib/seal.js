// Wake tokens: an iPhone's APNs device token sealed with AES-256-GCM under a
// key only the relay holds. A recipient shares its wake token with contacts;
// they can ask the relay to wake that phone but never learn its device token.

import { createCipheriv, createDecipheriv, randomBytes } from "node:crypto";

const NONCE_BYTES = 12;
const TAG_BYTES = 16;
const ENVIRONMENTS = new Set(["production", "sandbox"]);
const DEVICE_TOKEN = /^[0-9a-f]{64,200}$/;

export function isDeviceToken(value) {
  return typeof value === "string" && DEVICE_TOKEN.test(value);
}

export function isEnvironment(value) {
  return ENVIRONMENTS.has(value);
}

export function seal(key, device) {
  const nonce = randomBytes(NONCE_BYTES);
  const cipher = createCipheriv("aes-256-gcm", key, nonce);
  const plaintext = Buffer.from(JSON.stringify({ t: device.token, e: device.environment }));
  const body = Buffer.concat([cipher.update(plaintext), cipher.final()]);
  return Buffer.concat([nonce, body, cipher.getAuthTag()]).toString("base64url");
}

/** The sealed device, or null for anything this relay did not seal. */
export function unseal(key, wakeToken) {
  if (typeof wakeToken !== "string" || wakeToken.length > 512) {
    return null;
  }
  const raw = Buffer.from(wakeToken, "base64url");
  if (raw.length <= NONCE_BYTES + TAG_BYTES) {
    return null;
  }
  try {
    const decipher = createDecipheriv("aes-256-gcm", key, raw.subarray(0, NONCE_BYTES));
    decipher.setAuthTag(raw.subarray(raw.length - TAG_BYTES));
    const body = raw.subarray(NONCE_BYTES, raw.length - TAG_BYTES);
    const plain = Buffer.concat([decipher.update(body), decipher.final()]).toString("utf8");
    return toDevice(JSON.parse(plain));
  } catch {
    return null;
  }
}

function toDevice(value) {
  if (!isDeviceToken(value?.t) || !isEnvironment(value?.e)) {
    return null;
  }
  return { token: value.t, environment: value.e };
}
