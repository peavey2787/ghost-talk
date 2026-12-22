import { test } from "node:test";
import assert from "node:assert/strict";
import { Readable } from "node:stream";
import { serve } from "../lib/http.js";

function request(method, body) {
  const req = Readable.from(body === undefined ? [] : [body]);
  req.method = method;
  return req;
}

function response() {
  return {
    headers: {},
    setHeader(name, value) {
      this.headers[name] = value;
    },
    end(body) {
      this.body = body === undefined ? undefined : JSON.parse(body);
    },
  };
}

const routes = { wake: async (body) => ({ status: 200, body: { echo: body.wakeToken } }) };

test("JSON posts reach the route with open CORS", async () => {
  const res = response();
  await serve(request("POST", '{"wakeToken":"t"}'), res, "wake", routes);
  assert.equal(res.statusCode, 200);
  assert.deepEqual(res.body, { echo: "t" });
  assert.equal(res.headers["Access-Control-Allow-Origin"], "*");
});

test("preflight, wrong methods and bad bodies are answered without the route", async () => {
  const cases = [
    [request("OPTIONS"), 204],
    [request("GET"), 405],
    [request("POST", "not json"), 400],
    [request("POST", "x".repeat(3000)), 400],
  ];
  for (const [req, status] of cases) {
    const res = response();
    await serve(req, res, "wake", routes);
    assert.equal(res.statusCode, status);
  }
});

test("bodies a host already parsed are used as-is", async () => {
  const req = request("POST");
  req.body = { wakeToken: "pre" };
  const res = response();
  await serve(req, res, "wake", routes);
  assert.deepEqual(res.body, { echo: "pre" });
});

test("an unreachable Apple push service is a 502, not a crash", async () => {
  const failing = { wake: async () => { throw new Error("offline"); } };
  const res = response();
  await serve(request("POST", '{"wakeToken":"t"}'), res, "wake", failing);
  assert.equal(res.statusCode, 502);
});
