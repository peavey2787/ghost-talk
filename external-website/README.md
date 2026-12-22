# Ghost Talk external website: push relay (iOS)

Apple only delivers notifications to an App Store app when they are signed with
the publisher's APNs key. Only the publisher can run that, so this folder is
the one small, optional service in Ghost Talk. Everything else still needs no
servers. Android (UnifiedPush), desktop and web never use this relay.

It is self-contained: plain Node 20+, no dependencies, and no database.

## What it does and does not see

- `POST /api/register {deviceToken, environment}` → `{wakeToken}`.
  The iPhone seals its own APNs device token with AES-256-GCM under
  `RELAY_SEAL_KEY`. Nothing is stored. The wake token is opaque, randomised
  each time, and only this relay can open it.
- `POST /api/wake {wakeToken}` → `{delivered: true}`.
  The relay sends the phone a generic "You have a new message" alert. The app
  then fetches and decrypts its own mail from Kaspa and peers.
- The relay never receives message content, sender identity, or Kaspa
  addresses. It does see the caller's IP and when wakes happen.
- Wakes are rate-limited per wake token. A `410` reply means the phone retired
  that token, and the sender should drop it.

## Settings

All five settings are required. Store them only in the host's environment
settings, never in this folder.

| Setting | Value |
| --- | --- |
| `APNS_KEY_ID` | Key ID of the APNs auth key (.p8) from the Apple Developer account |
| `APNS_TEAM_ID` | Apple Developer Team ID |
| `APNS_PRIVATE_KEY` | Contents of the .p8 file. Literal `\n` line breaks are accepted. |
| `APNS_BUNDLE_ID` | `org.ghosttalk.app` |
| `RELAY_SEAL_KEY` | 32 random bytes, base64. Generate with `node -e "console.log(require('crypto').randomBytes(32).toString('base64'))"`. Changing it invalidates every wake token. |

## Deploy

**Vercel**

```
cd external-website
npx vercel deploy --prod
```

Then add the settings under Project → Settings → Environment Variables. The
endpoints are `https://<project>.vercel.app/api/register` and `/api/wake`.

Vercel's free Hobby plan is for non-commercial use only. A commercial Ghost
Talk release needs a paid plan, or another host.

**Any Node host** (a VPS, Render, Fly.io, a home PC behind HTTPS):

```
PORT=8080 node server.js
```

Put it behind TLS. The Ghost Talk app only calls HTTPS relays.

## Test

```
node --test
```

The tests run offline. The root `run-all` validation scripts run them too.
