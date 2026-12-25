# Gallery push adapter proposal (synthetic only, not deployed)

The existing private archive and review mechanisms remain authoritative. This optional adapter identifies image messages in a single explicitly configured Discord guild/channel and emits a private locator, not a publication. It is purposely a pure transition function, not a live bot. No secrets, live identifiers, attachment URLs, captions, images, deployment config, or network calls are included.

## Capability and budget

Discord delivers arbitrary message-create events over the Gateway WebSocket; incoming webhooks and interaction endpoints cannot subscribe to those messages. GUILD_MESSAGES and privileged MESSAGE_CONTENT are needed for ordinary attachment metadata. Existing bot permissions must be independently checked; never expand them automatically. Discord specifies heartbeat and ACK, identify, resume and invalid-session lifecycle.

Cloudflare Workers Free SQLite Durable Objects are a plausible single continuously active gateway host as of 2026-12-25. Outbound WebSockets prevent eviction for at most 15 minutes per connection. Hibernation works only when acting as WebSocket server, so this is almost continuously metered. The documented allocation of 128 MB means approximately 11,059.2 GB-s/day for one singleton, versus 13,000 GB-s/day provided, using decimal units; shared account quota, retries/requests/storage and policy limits also apply. On Free, operations fail if an allocation is exceeded, so there is no availability guarantee. The adapter proposes a 13-minute session rotation with resume; a hosted probe must validate actual behavior, wall-clock usage and gap recovery before deployment. Never enable paid plan or upgrade for this prototype.

* [Discord Gateway](https://docs.discord.com/developers/events/gateway)
* [Discord rate limits](https://docs.discord.com/developers/topics/rate-limits)
* [Cloudflare outbound connection limit](https://developers.cloudflare.com/changelog/post/2026-06-19-outbound-connections-keep-dos-alive/)
* [Cloudflare Durable Objects pricing](https://developers.cloudflare.com/durable-objects/platform/pricing/)
* [Cloudflare WebSocket hibernation limitation](https://developers.cloudflare.com/durable-objects/best-practices/websockets/)
* Compare: [Vercel Daemons limits](https://changelog.vercel.com/kb/guide/vercel-daemons). A continuously allocated 1 GiB daemon would require 720 GB-hours/30 days; Hobby's 420 GB-hours cannot cover that.

## Required host implementation, not yet proven

1. One named SQLite Durable Object, one active socket, one authoritative writer lease. Disable competing Seen-only mutations before activating push; no new permission or token copy until separately authorized. Secret binding only; no public endpoint, no raw event logging, no telemetry carrying IDs/content. Private environment configuration and explicit bot identity witness.
2. Schedule an alarm before opening a socket so host eviction/redeploy/close can recover. Rotate after 13 minutes; random initial heartbeat delay per Discord, ACK deadline, reconnect when missing ACK, server opcode 7 or close; obey close codes (terminal auth/intent errors disable and alert privately; do not loop). Identify budget from Get Gateway Bot; invalid session delay/jitter and bounded exponential reconnect. Resume only a syntactically validated Discord URL; attach version/encoding parameters. Never expose token or session ID in logs or URLs. Keep one instance; no simultaneous reconnect overlap.
3. Use a single serialized durable transition transaction: persist minimal private session/sequence and a deduplicated outbox locator together **before** advancing durable checkpoint. Existing archive uses namespace + message + attachment digest as opaque source key. No raw captions, remote URLs, content, user identities or bytes retained here. Do not put private source identifiers in a public repo/issue. Outbox acknowledgement is distinct from archival/consent/promotion. Delete expired consumed locators according to approved retention policy.
4. When a gap or new/invalid session happens, reconcile exact channel via bounded paginated REST catch-up after the last durable reconciliation high-watermark. Validate bot identity and exact channel object belongs to configured guild; normalize only a verified REST message fetched through the exact channel to reconcile gateway-only guild_id if absent. Normalize documented absent reactions to an explicit empty list only on verified response. No cursor advancement before atomic source receipt; watermark independent of Gateway sequence. Queue duplicate receipts safely; replay/unknown outcome is idempotent.
5. For an ordinary image attachment, refresh exact authorized message before own status mutation; verify same message and at least one matching eligible attachment. Only PUT own 👀 if neither own 👀/✅/⏳ present. Never DELETE or alter human reactions. Fail closed if response shape/identity/permission not verified. Single writer prevents racing with archive/promotion statuses; existing archive/promotion continues its state machine and ownership/consent gates. HTTP 429 respect Retry-After, 401/403 stop and alert, 404 stale item stop. No retries of permanent errors. A successful reaction means received, not archived or published.
6. Preserve existing archive/promotion, private ingestion and review. Push adapter is merely latency improvement. Measure post→ack wall clock P50/P95, reconnect gap, duplicates/replay, cold recovery, actual compute and request use across at least one full day on separately authorized Free account with synthetic messages. No cost or latency guarantee.

## Reproduce local synthetic proof

```sh
node --test gateway.test.mjs
```

Seven local tests check exact scope, image metadata filtering, data minimization, sequence/outbox/resume, invalid session/gaps, malformed resume endpoints, fresh witness and idempotent own status semantics. Not a hosted free-account test or Discord mutation.
