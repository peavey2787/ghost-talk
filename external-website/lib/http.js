// Adapts the relay routes to Node's (req, res), which both Vercel functions
// and the standalone server use. Wake and register calls come from the Ghost
// Talk app's webview on any origin, so CORS is open; nothing here is secret.

import { loadConfig } from "./config.js";
import { createApnsClient } from "./apns.js";
import { createLimiter } from "./limiter.js";
import { createRoutes } from "./routes.js";

const MAX_BODY_BYTES = 2048;
let shared;

/** Routes built once per instance from the environment. */
export function defaultRoutes() {
  if (!shared) {
    const config = loadConfig();
    shared = createRoutes({
      sealKey: config.sealKey,
      apns: createApnsClient(config),
      limiter: createLimiter(),
    });
  }
  return shared;
}

export async function serve(req, res, operation, routes = defaultRoutes()) {
  setCors(res);
  if (req.method === "OPTIONS") {
    return send(res, 204);
  }
  if (req.method !== "POST") {
    return send(res, 405, { error: "POST only" });
  }
  const body = await readJson(req);
  if (body === undefined) {
    return send(res, 400, { error: "body must be JSON under 2 KB" });
  }
  try {
    const result = await routes[operation](body);
    return send(res, result.status, result.body);
  } catch {
    return send(res, 502, { error: "Apple push service unreachable" });
  }
}

function setCors(res) {
  res.setHeader("Access-Control-Allow-Origin", "*");
  res.setHeader("Access-Control-Allow-Methods", "POST, OPTIONS");
  res.setHeader("Access-Control-Allow-Headers", "Content-Type");
}

/** The parsed body, or undefined when it is missing, too large or not JSON. */
async function readJson(req) {
  // Vercel pre-parses JSON bodies; the standalone server does not.
  if (req.body !== undefined) {
    return typeof req.body === "object" && req.body !== null ? req.body : undefined;
  }
  let raw = "";
  for await (const chunk of req) {
    raw += chunk;
    if (raw.length > MAX_BODY_BYTES) {
      return undefined;
    }
  }
  try {
    return JSON.parse(raw);
  } catch {
    return undefined;
  }
}

function send(res, status, body) {
  res.statusCode = status;
  if (body === undefined) {
    res.end();
    return;
  }
  res.setHeader("Content-Type", "application/json");
  res.end(JSON.stringify(body));
}
