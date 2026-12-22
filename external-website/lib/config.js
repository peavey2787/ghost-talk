// Relay configuration, read from the environment. Every secret lives only in
// the host's environment settings, never in this folder.

const REQUIRED = [
  "APNS_KEY_ID",
  "APNS_TEAM_ID",
  "APNS_PRIVATE_KEY",
  "APNS_BUNDLE_ID",
  "RELAY_SEAL_KEY",
];

export function loadConfig(env = process.env) {
  const missing = REQUIRED.filter((name) => !env[name]);
  if (missing.length > 0) {
    throw new Error(`push relay is missing settings: ${missing.join(", ")}`);
  }
  const sealKey = Buffer.from(env.RELAY_SEAL_KEY, "base64");
  if (sealKey.length !== 32) {
    throw new Error("RELAY_SEAL_KEY must be 32 random bytes, base64-encoded");
  }
  return {
    keyId: env.APNS_KEY_ID,
    teamId: env.APNS_TEAM_ID,
    // Hosts often store multi-line values with literal "\n".
    privateKey: env.APNS_PRIVATE_KEY.replace(/\\n/g, "\n"),
    bundleId: env.APNS_BUNDLE_ID,
    sealKey,
  };
}
