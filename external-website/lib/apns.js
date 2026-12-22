// Apple Push Notification service client: token-based (JWT/ES256) auth over
// HTTP/2. The notification never carries message content, only a generic
// "new message" alert that brings the app up to fetch its own mail.

import { connect } from "node:http2";
import { createSign } from "node:crypto";

const HOSTS = {
  production: "https://api.push.apple.com",
  sandbox: "https://api.sandbox.push.apple.com",
};
// Apple accepts a provider token for up to an hour; refresh well before.
const TOKEN_LIFETIME_MS = 50 * 60 * 1000;

export const WAKE_PAYLOAD = JSON.stringify({
  aps: {
    alert: { title: "Ghost Talk", body: "You have a new message" },
    sound: "default",
    "mutable-content": 1,
    "content-available": 1,
  },
});

export function providerToken(config, nowMs) {
  const header = base64url({ alg: "ES256", kid: config.keyId });
  const claims = base64url({ iss: config.teamId, iat: Math.floor(nowMs / 1000) });
  const signer = createSign("SHA256");
  signer.update(`${header}.${claims}`);
  const signature = signer
    .sign({ key: config.privateKey, dsaEncoding: "ieee-p1363" })
    .toString("base64url");
  return `${header}.${claims}.${signature}`;
}

function base64url(value) {
  return Buffer.from(JSON.stringify(value)).toString("base64url");
}

export function createApnsClient(config, { now = Date.now, send = sendHttp2 } = {}) {
  let cached = null;
  const bearer = () => {
    const nowMs = now();
    if (!cached || nowMs - cached.issuedMs > TOKEN_LIFETIME_MS) {
      cached = { token: providerToken(config, nowMs), issuedMs: nowMs };
    }
    return cached.token;
  };
  return {
    wake(device) {
      return send(HOSTS[device.environment], {
        ":method": "POST",
        ":path": `/3/device/${device.token}`,
        authorization: `bearer ${bearer()}`,
        "apns-topic": config.bundleId,
        "apns-push-type": "alert",
        "apns-priority": "10",
        "content-type": "application/json",
      }, WAKE_PAYLOAD);
    },
  };
}

/** Resolves to the APNs HTTP status (200 delivered, 410 token retired). */
function sendHttp2(host, headers, body) {
  return new Promise((resolve, reject) => {
    const session = connect(host);
    session.on("error", reject);
    const request = session.request(headers);
    request.setEncoding("utf8");
    request.on("response", (response) => {
      request.on("end", () => {
        session.close();
        resolve(response[":status"]);
      });
      request.resume();
    });
    request.on("error", (error) => {
      session.close();
      reject(error);
    });
    request.end(body);
  });
}
