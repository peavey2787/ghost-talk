// The relay's two operations, independent of any host's request objects.
//   register: an iPhone seals its own APNs device token into a wake token.
//   wake:     a contact (or the owner's push host) wakes the phone behind a
//             wake token. Nothing is stored and no message content passes.

import { isDeviceToken, isEnvironment, seal, unseal } from "./seal.js";

export function createRoutes({ sealKey, apns, limiter }) {
  return {
    register(body) {
      if (!isDeviceToken(body?.deviceToken) || !isEnvironment(body?.environment)) {
        return reply(400, { error: "deviceToken (hex) and environment are required" });
      }
      const device = { token: body.deviceToken, environment: body.environment };
      return reply(200, { wakeToken: seal(sealKey, device) });
    },

    async wake(body) {
      const device = unseal(sealKey, body?.wakeToken);
      if (!device) {
        return reply(400, { error: "unknown wake token" });
      }
      if (!limiter.allow(body.wakeToken)) {
        return reply(429, { error: "too many wakes; try again shortly" });
      }
      return wakeResult(await apns.wake(device));
    },
  };
}

function wakeResult(status) {
  if (status === 200) {
    return reply(200, { delivered: true });
  }
  // 410: the phone uninstalled the app or rotated its token.
  if (status === 410) {
    return reply(410, { error: "wake token retired" });
  }
  return reply(502, { error: `Apple push service returned ${status}` });
}

function reply(status, body) {
  return { status, body };
}
