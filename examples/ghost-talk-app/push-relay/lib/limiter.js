// Per-wake-token rate limit for one relay instance. Serverless hosts run
// several short-lived instances, so this caps bursts rather than guaranteeing
// a global rate; Apple also throttles each device.

export function createLimiter({ limit = 20, windowMs = 60_000, now = Date.now } = {}) {
  const windows = new Map();
  return {
    allow(key) {
      const nowMs = now();
      const current = windows.get(key);
      if (!current || nowMs - current.startMs >= windowMs) {
        windows.set(key, { startMs: nowMs, count: 1 });
        prune(windows, nowMs, windowMs);
        return true;
      }
      current.count += 1;
      return current.count <= limit;
    },
  };
}

function prune(windows, nowMs, windowMs) {
  if (windows.size < 10_000) {
    return;
  }
  for (const [key, entry] of windows) {
    if (nowMs - entry.startMs >= windowMs) {
      windows.delete(key);
    }
  }
}
