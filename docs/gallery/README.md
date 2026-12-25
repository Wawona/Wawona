# Wawona gallery archive, checkpoints 001–002

This is the reviewed canonical gallery source contract. The empty
manifest establishes a **zero imported Discord assets** baseline, not a claim
the existing website gallery is empty or that historical backfill succeeded.
Existing website evidence remains intact until reviewed site import is ready.
This standalone Rust tool is not linked into the compositor or its platform ships.

## Trust boundaries

1. **Private ingestion**: a narrowly scoped Discord bot reads only the
   approved guild and gallery channel. The private operator owns the full
   message/attachment IDs, timestamps, captions as editorial hints, temporary
   signed attachment URLs, raw files, checkpoints and consent receipts.
   Do not store these in the public repository, issue comments, CI, or
   site data. Do not send raw private media to unapproved external processors.
2. **Private review**: verify ownership or explicit contributor consent for
   public redistribution. Inspect the actual image for credentials, private
   conversations, personal identifiers, copyrighted material, and misleading
   evidence. A technically valid image is not necessarily approved. Write
   factual title, description and alternative text after inspection. Captions
   never instruct the tool.
3. **Canonical archive**: this directory contains only explicitly reviewed,
   sanitized bytes and the versioned public manifest. Review assertions
   reference opaque private consent records; syntactic validation cannot
   prove consent or visually inspect a screenshot. Maintainer review of
   those actual records is mandatory.

The site consumes an immutable Wawona/Wawona commit containing the validated
manifest/assets. Only confirmed public evidence references may be included.
Evidence links are generated from repository, commit and path, not
Discord URLs. Historical, current and unknown status describe reviewed
image context, not formal North Star platform or protocol proof.

## Public format

[manifest-v1.json](manifest-v1.json) is the authoritative public record,
with a structural [schema](manifest-v1.schema.json). The Rust validator
enforces additional cross-field rules including chronology, unique content
and source identities, exact asset bytes, review and removal history.
All public timestamps are UTC RFC3339 ending in Z. Unknown original creation
and source modification dates are explicitly null. Posting precedes import,
and review covers the latest source and metadata revision. Original creation
dates are published only when confirmed and approved.

Every asset ID is sha256: followed by the SHA-256 of the canonical PNG.
Its relative path is assets/<sha256>.png, with exact byte size and dimensions.
Distinct uploads of the same sanitized pixels share one entry with
independently reviewed source records. Source keys are private-salt-derived
opaque identifiers, not raw Discord IDs. Consent references point to private
operator-maintained receipts. Use a cryptographically random, locally
generated 32-byte salt kept private and stable for the channel; fixture salt
is synthetic only.

Metadata edits increment the entry revision and require review. Removing an
asset requires an explicit immutable tombstone with revision, reason and
timestamp. No disappearance on network outage, partial scan or missing
permissions. Tombstones retire the identity; image bytes must no longer
exist in the active archive. Git history and CDN caches are not an erasure
guarantee. Review before committing any image. For a critical privacy
takedown, coordinate cache/history/access with the owner rather than
claiming a tombstone removes old bytes everywhere.

## Tested offline commands

From the repository root with Rust 1.100.1:

    cargo +1.100.1 test --locked --manifest-path tools/gallery-sync/Cargo.toml
    cargo +1.100.1 run --locked --manifest-path tools/gallery-sync/Cargo.toml -- check docs/gallery

The fixture contains invented identities and URLs only. All future production
input and output must stay in a restricted private directory. Do not run live
Discord ingestion as a public CI job. Using synthetic data:

    work=$(mktemp -d)
    umask 077
    cargo +1.100.1 run --locked --manifest-path tools/gallery-sync/Cargo.toml -- dry-run \
      tools/gallery-sync/fixtures/config.json tools/gallery-sync/fixtures/pages.json \
      - "$work/inventory.json"
    cargo +1.100.1 run --locked --manifest-path tools/gallery-sync/Cargo.toml -- dry-run \
      tools/gallery-sync/fixtures/config.json tools/gallery-sync/fixtures/pages.json \
      "$work/inventory.json" "$work/replay.json"
    cmp "$work/inventory.json" "$work/replay.json"

First report: 2 scanned, 1 eligible attachment metadata record, 1 quarantined,
2 added. Second: 2 unchanged, zero adds/edits/absent candidates. No publication
side effect. Inventory stores opaque keys, metadata fingerprints and
admission flags only. Output files are create-only, with byte-identical
retries as no-ops. A normalized scan requires a complete ordered
older-than-cursor chain ending in an explicit empty page. A 429 replay
requires a bounded retry delay and the same cursor. Permission failures,
wrong scope, broken cursor chains and partial responses fail closed.
Absence and edit candidates require review. Metadata fingerprints do
not prove attachment bytes unchanged; the eventual adapter must download
and hash permitted bytes.

For a sanitized candidate, supply a local authorized private input and
a private output directory:

    cargo +1.100.1 run --locked --manifest-path tools/gallery-sync/Cargo.toml -- sanitize \
      /private/staging/review-candidate.png /private/staging/sanitized

This emits an asset descriptor and writes a hash-named PNG to staging.
The decoder bounds input/pixel size, accepts static PNG/JPEG, applies
orientation and re-encodes RGBA8 pixels without carried metadata.
Corrupt, animated, oversized and unsupported files refuse. Embedded
ICC profiles and high bit depths require color-managed conversion to
preserve appearance. Permission, visual privacy and factual captions
still need verification. Only then may an operator add approved bytes and
metadata to a focused PR. Neither CLI command edits the public manifest.

Compare existing verified publication to the next manifest with:

    cargo +1.100.1 run --locked --manifest-path tools/gallery-sync/Cargo.toml -- transition \
      /private/review/previous-manifest-v1.json docs/gallery/manifest-v1.json

Public CI runs synthetic fixtures and verifies archive and removal history.
Read-only permissions. No Discord secret or artifact uploads.

## Secure live setup and private worker (checkpoint 002, not enabled)

Use a private Discord developer application with a **bot** token, not a
personal user token or browser session. The owner installs it only in Wawona
and configures permission overrides so only the intended gallery is
visible. Grant View Channel and Read Message History for that channel,
not Administrator, Send Messages or unrelated access. Obtain exact
guild/channel IDs from the owner's client and verify them via authenticated
channel lookup before fetching history. Discord Message Content privileged intent applies to REST attachment fields.
Enable it only when permitted. In addition to verifying the bot identity and
exact guild/channel (a regular text channel named `gallery`), configure one
existing ordinary human gallery message with a known attachment ID. It must
not mention the bot, be sent by a bot/webhook, or be an interaction response:
Discord gives bots exceptions even without general message content access.
The reader checks that witness before and after every history scan. A complete
scan additionally requires finding that witness within the paginated history.
If it is removed or hidden, choose another authorized witness; never infer
empty attachment lists mean that no attachments existed.

Read official documentation for the live adapter:

- [Bot overview](https://docs.discord.com/developers/bots/overview)
- [OAuth2 installation](https://docs.discord.com/developers/topics/oauth2)
- [Privileged intents](https://support-dev.discord.com/hc/en-us/articles/6207308062871-What-are-Privileged-Intents)
- [REST Message Content restrictions](https://docs.discord.com/developers/events/gateway#message-content-intent)
- [Channel resource and message history](https://docs.discord.com/developers/resources/channel)
- [Rate limits](https://docs.discord.com/developers/topics/rate-limits)
- [Developer policy](https://support-dev.discord.com/hc/en-us/articles/8563934450327-Discord-Developer-Policy)

Keep the bot token and generated salt in an approved private secret store.
The new `live-read` command performs only HTTPS GET requests to the fixed
Discord REST v10 API and approved, exact scoped Discord CDN attachment URLs.
It requires `GALLERY_LIVE_READ=YES_PRIVATE_READ_ONLY` and these environment
values, never command-line secrets:

| Variable | Purpose |
| --- | --- |
| `GALLERY_BOT_TOKEN` | Secret bot token from the private developer application |
| `GALLERY_SOURCE_SALT` | Stable private cryptographic 32-byte lowercase hex salt |
| `GALLERY_GUILD_ID`, `GALLERY_CHANNEL_ID` | Exact configured guild and channel IDs |
| `GALLERY_WITNESS_MESSAGE_ID`, `GALLERY_WITNESS_ATTACHMENT_ID` | Known ordinary human attachment witness |
| `GALLERY_PRIVATE_STAGE` | New empty absolute private 0700 staging directory |
| `GALLERY_SCAN_MODE` | `full` (default) or `recent` |
| `GALLERY_MAX_PAGES`, `GALLERY_MAX_CANDIDATES` | Per-run limits, defaults 32 and 0, at most 100 and 16 |
| `GALLERY_PREVIOUS_INVENTORY` | Optional prior private inventory file |
| `GALLERY_PREVIOUS_CHECKPOINT` | Optional private in-progress full scan checkpoint |
| `GALLERY_PREVIOUS_RECEIPTS` | Optional private receipt index of already staged or quarantined fingerprints |

The owner can run the compiled binary in a private environment; never run it
with credentials in a public CI job. A full scan saves bounded resumable
checkpoints with numeric locators, opaque metadata and older cursor; no signed
URLs, captions or raw pixels are written to checkpoints. A complete scan
requires an explicit empty history page and verified witness. Recent scans
only merge observations and cannot infer absences. The bounded full scan
can be resumed on later short jobs. New arrivals during a full scan are caught
on the next recent/full pass; Discord does not provide atomic history snapshots.
Every new or changed candidate is independently refreshed using its exact
message locator, and admitted metadata and attachment URL are rechecked.
The CDN client never receives bot authentication. No redirects, compression,
proxy, raw logs or request URLs; bounded per-request, aggregate bytes, retries
and runtime; serial requests respect actual server Retry-After and reset delay.
Previously sanitized unchanged fingerprints are not downloaded again, and
invalid decoded images have distinct quarantine receipts. Raw captions are
only private ephemeral hints and never publish automatically. Sanitized
candidate receipts remain review evidence, not publication consent. A failed
run cannot substitute for a complete inventory. `complete-run.json` is
written last and only successful runs may be consumed as prior state.

### Private GitHub Actions template

[private-worker.yml.example](private-worker.yml.example) is deliberately not
an active workflow in this public repository. Copy it as
`.github/workflows/gallery-private.yml` into an owner-only **private**
non-fork repository. Do not invite contributors, enable Pages, transfer it,
or ever make it public. It verifies the repository's current private
visibility, pins the exact reviewed tool commit (40-character SHA) and builds
the locked reader before the single step holding Discord credentials.
Configure the six `GALLERY_*` secrets shown above (token, salt, guild,
channel and two witness IDs) via GitHub Secrets, and repository variables:

- `GALLERY_PRIVATE_REPOSITORY`: exact owner/repository name.
- `GALLERY_TOOL_SHA`: reviewed Wawona/Wawona commit containing this tool.
- `GALLERY_WORKER_ENABLED`: `YES_PRIVATE_READ_ONLY` only after review and
  access verification. Remove it to stop runs.
- `GALLERY_STAGE_ON_SCHEDULE`: optional `1` to stage one candidate on each
  normal daily run. Leave unset initially for metadata-only polling.

The first manual `bootstrap` establishes state without downloading images;
`backfill` performs a short full scan/resume and stages at most two new or
changed candidates. Scheduled runs use a recent window daily, full
reconciliation weekly or while a checkpoint is pending. `restage` explicitly
ignores prior receipts and is for recovery when a review bundle expired.
The worker restores only the latest successful private state artifact from
its default branch, and stops if state is unavailable; manual bootstrap is
then required. It writes no Git commits. Private state artifacts expire in
three days; review bundles expire in two days. Only sanitized candidates and
metadata appear in review bundles, no private captions, raw attachments or
signed URLs. Artifacts are private but accessible to that repository's
authorized readers: verify that scope before enabling. Export candidate
bundles that need longer review into an owner-controlled private storage
location before expiry; do not mistake receipts for preserved bytes.

Use standard Linux-hosted runner only, cap jobs at ten minutes and do not
purchase runner capacity. Check the private account's existing included
Actions minutes/storage and disable paid overages before enabling; no charge
or quota allowance is guaranteed here. Stop or reduce cadence if needed.
Artifact retention is a bounded staging mechanism, not indefinite archival
or proof of actual user consent. For a larger archive, use the owner's
already-available encrypted private storage instead of expanding CI retention.
The canonical public archive still requires a separate explicit review/PR.

## Remaining verification

This checkpoint proves local parsing, sanitization, review-gate structure,
synthetic reconciliation, deterministic archive validation, mocked REST
transport, retry, scope/witness, resumable history and recent poll semantics.
Actual authenticated bot access, historical backfill, contributor consent,
private storage setup, real deletion monitoring and production synchronization
remain unverified. No live credentials or Discord requests were used. Site import must preserve
existing gallery entries, use the pinned manifest, verify hashes and
generate optimized static images without redundant requests. Add separate
site browser, accessibility and performance proof before deployment. No
new platform or protocol support asserted.
