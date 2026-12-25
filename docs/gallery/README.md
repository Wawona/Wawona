# Wawona gallery archive, checkpoint 001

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

## Secure live setup prerequisites (not enabled here)

Use a private Discord developer application with a **bot** token, not a
personal user token or browser session. The owner installs it only in Wawona
and configures permission overrides so only the intended gallery is
visible. Grant View Channel and Read Message History for that channel,
not Administrator, Send Messages or unrelated access. Obtain exact
guild/channel IDs from the owner's client and verify them via authenticated
channel lookup before fetching history. Discord may require Message Content
privileged intent to expose attachment metadata; enable it only if necessary
and permitted. Verify actual access before setting the fixture access flag;
do not assume empty attachment lists mean no attachments.

Read official documentation for the live adapter:

- [Bot overview](https://docs.discord.com/developers/bots/overview)
- [OAuth2 installation](https://docs.discord.com/developers/topics/oauth2)
- [Privileged intents](https://support-dev.discord.com/hc/en-us/articles/6207308062871-What-are-Privileged-Intents)
- [Rate limits](https://docs.discord.com/developers/topics/rate-limits)
- [Developer policy](https://support-dev.discord.com/hc/en-us/articles/8563934450327-Discord-Developer-Policy)

Keep bot token and generated salt in an approved private secret store.
Never include credentials in chat, command arguments, public workflow or
source. Use an owner-controlled private worker with secure persistent
staging. Bound network bytes, time and retries, respect actual Retry-After
and global/per-route rate limits, never retry permission refusals, validate
exact attachment CDN host/path and disable redirects. Never log signed
URLs. Maintain durable checkpoints, coverage and explicit incomplete
scans. Event notifications may accelerate sync, but scheduled full
reconciliation must catch edits, removals and missed events. Announce
publication purpose and consent process through an appropriate authorized
server mechanism.

## Remaining verification

This checkpoint proves local parsing, sanitization, review-gate structure,
synthetic reconciliation and deterministic archive validation, not actual
backfill, authenticated bot, contributor consent, private storage setup,
deletion monitoring, or production synchronization. Those require approved
access and a subsequent live adapter checkpoint. Site import must preserve
existing gallery entries, use the pinned manifest, verify hashes and
generate optimized static images without redundant requests. Add separate
site browser, accessibility and performance proof before deployment. No
new platform or protocol support asserted.
