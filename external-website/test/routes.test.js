import { test } from "node:test";
import assert from "node:assert/strict";
import { randomBytes } from "node:crypto";
import { createRoutes } from "../lib/routes.js";

const deviceToken = "cd".repeat(32);

function routesWith(status, { allow = true } = {}) {
  const woken = [];
  const routes = createRoutes({
    sealKey: randomBytes(32),
    apns: { wake: async (device) => (woken.push(device), status) },
    limiter: { allow: () => allow },
  });
  return { routes, woken };
}

test("register seals the device and wake reaches it", async () => {
  const { routes, woken } = routesWith(200);
  const registered = routes.register({ deviceToken, environment: "production" });
  assert.equal(registered.status, 200);
  const woke = await routes.wake({ wakeToken: registered.body.wakeToken });
  assert.deepEqual(woke, { status: 200, body: { delivered: true } });
  assert.deepEqual(woken, [{ token: deviceToken, environment: "production" }]);
});

test("register rejects anything but a hex device token and a known environment", () => {
  const { routes } = routesWith(200);
  assert.equal(routes.register({ deviceToken: "nope", environment: "production" }).status, 400);
  assert.equal(routes.register({ deviceToken, environment: "staging" }).status, 400);
  assert.equal(routes.register(null).status, 400);
});

test("wake refuses unknown tokens and rate-limited bursts without calling Apple", async () => {
  const { routes, woken } = routesWith(200);
  assert.equal((await routes.wake({ wakeToken: "forged" })).status, 400);
  const limited = routesWith(200, { allow: false });
  const { wakeToken } = limited.routes.register({ deviceToken, environment: "production" }).body;
  assert.equal((await limited.routes.wake({ wakeToken })).status, 429);
  assert.equal(woken.length + limited.woken.length, 0);
});

test("Apple's answers map to retired tokens and upstream failures", async () => {
  for (const [apple, expected] of [[410, 410], [400, 502], [500, 502]]) {
    const { routes } = routesWith(apple);
    const { wakeToken } = routes.register({ deviceToken, environment: "sandbox" }).body;
    assert.equal((await routes.wake({ wakeToken })).status, expected);
  }
});
