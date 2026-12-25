# Wawona Discord `#wawona-gallery` status reactions

Each screenshot-containing message in `#wawona-gallery` gets exactly one bot-owned status reaction managed over Discord REST v10 (no Gateway daemon, no VPS, no extra bot):

| Reaction | State | Meaning |
|---|---|---|
| 👀 | `seen` | Discovered in the private intake inventory; awaiting processing, review, or stalled/quarantined. |
| ⏳ | `uploading` | Actively being sanitized, transferred, or published (within 2h timeout). |
| ✅ | `live` | Every eligible image in the message is verified live on `https://wawona.io/gallery/` against the deployed manifest and asset. |

## Permissions (least privilege)

In `#wawona-gallery` only, the existing bot (`Wawona#4226`) allows:
- `View Channel`
- `Read Message History`
- `Add Reactions`

All 23 other channel permissions (including `Manage Messages`, `Send Messages`, `Administrator`) remain denied. All unrelated channels and categories remain denied. `@everyone` and existing member roles are unchanged.

## State machine rules

1. **Own reactions only**: transitions always call `DELETE .../reactions/{old}/@me` before `PUT .../reactions/{new}/@me`. Human reactions are never touched.
2. **Aggregate per message**: a multi-image message shows `✅` only if every eligible image is verified live. Any quarantined, failed, or awaiting-review item holds the message at `👀`.
3. **Stall protection**: uploads older than 2 hours revert to `👀` with private reason `upload-stalled`.
4. **Live verification**: `sync-reactions` probes `https://wawona.io/gallery/index.json` and `HEAD`s referenced assets. Network errors or 404/503 fail closed (never show `✅`).
5. **Rate limits & idempotency**: already-correct messages issue 0 write requests. `x-ratelimit-remaining: 0`, `x-ratelimit-reset-after`, HTTP 429 `retry_after`, and `5xx` backoff are honored with bounded batches (`GALLERY_REACTION_BATCH`, default 40, max 100).

## Private worker usage

Runs in `aspauldingcode/wawona-gallery-control` via `workflow_dispatch` mode `sync-reactions` (and stays inside free GitHub Actions quota; no real-time updates between scheduled runs):

```
GALLERY_REACTIONS_ENABLED=YES_ADD_OWN_REACTIONS
GALLERY_REACTION_BATCH=40
```

Outputs `reaction-state.json` (private durable state) and `reaction-summary.json` (aggregate counts only; no message IDs, user IDs, captions, URLs, or tokens).
