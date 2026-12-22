# ghost-push-host

`ghost-push-host` is a small push service you run yourself, on your own PC or
on any cloud machine. It watches your Kaspa addresses through the archival REST
API. When new Ghost Talk mail lands, it sends your phones a push that carries
no message content. The phone then wakes, fetches its mail and decrypts it
itself. The host never holds keys and cannot read messages.

```
cargo run --release -p ghost-push-host -- push-host.json
```

```json
{
  "rest": "https://api.kaspa.org",
  "interval_secs": 30,
  "addresses": ["kaspa:q..."],
  "targets": [
    { "kind": "unified_push", "endpoint": "https://ntfy.sh/up..." },
    { "kind": "apns_relay", "relay": "https://<relay>/api/wake", "wake_token": "..." }
  ]
}
```

- **`unified_push`**: the endpoint your Android UnifiedPush distributor (for
  example ntfy) gave Ghost Talk. The host sends it a constant
  `ghost-talk:wake` body.
- **`apns_relay`**: an iPhone registered with the push relay
  (`external-website/` at the repository root).
- Targets must use HTTPS, and polls run at least 10 seconds apart.
- Your own profile backups (`GTBK`) never cause a wake.
- Privacy: the archive operator sees which addresses the host queries, and
  the push services see that a wake happened, but never who sent it or what
  it says.
