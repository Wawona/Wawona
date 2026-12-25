# Wawona gallery archive, checkpoints 001–003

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
ICC RGB matrix/tone reproduction curve profiles (version 2 or 4) are
converted to sRGB using the already-transitive pinned moxcms 0.8.2,
then removed. The decoder checks explicit ICC chunk/segment presence,
profile length, tag bounds/alignment/nonoverlap, required matrix and
curve tags and valid transfer values, with a 1 MiB/128-tag/16,384-curve-sample
profile cap and row-sized conversion scratch space. Relative colorimetric
conversion preserves in-gamut colors and alpha; unsupported HDR, LUT,
grayscale/CMYK ICC or malformed profiles and high bit depths still refuse.
Synthetic encoded sRGB/Display P3 PNG and JPEG fixtures compare against
independent [CSS Color 4 conversion reference](https://www.w3.org/TR/css-color-4/#color-conversion-code).
The [ICC specification](https://www.color.org/icc_specs2/) governs the
accepted profile structures. No profile metadata is carried to the archive. Permission, visual privacy and factual captions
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
| `GALLERY_DIAGNOSE_QUARANTINE` | Exact opt-in `MATCH_EXISTING_PRIVATE_RECEIPTS`, only one or two legacy unclassified quarantines, matching complete private checkpoint and inventory; no staging |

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
A successful CDN response that exceeds the refreshed attachment's declared
byte size is an attachment-only quarantine, recorded as
`download-exceeds-declared-size`. The response is discarded without
decoding and the remaining bounded candidates can proceed. The reader
checks a declared Content-Length before reading, or reads at most one
extra probe byte for a lengthless response. Each candidate reserves
that probe byte within the unchanged 64 MiB aggregate input budget.
API metadata/page overflow, rate-limit response overflow, malformed
length, compressed response, transport/permission failures and other
unproven conditions still abort the full run; they are not mislabeled as
attachment failures. CDN rejection still respects server bucket pacing.
Previously sanitized unchanged fingerprints are not downloaded again, and
invalid decoded images have distinct quarantine receipts with closed, typed
rejection classes. Legacy receipts without a reason remain readable. An
allowlisted count per reason is logged and written to `rejection-summary.json`;
no source keys, URLs, captions, fingerprints or raw decoder errors appear
in that summary. Header/decoder-limit failures remain a combined class
when the decoder cannot distinguish a malformed header from its limits.

The explicit `diagnose` mode retries only one or two unclassified quarantine
receipts whose exact opaque key and metadata fingerprint still match the
retained complete, witness-verified private inventory/checkpoint. It never
reads new/changed candidates, never discards the checkpoint or replaces
inventory, preserves each quarantine state and adds a reason only to those
legacy receipts. Existing sanitizer admission, byte, pixel, animation, color
profile and depth gates are unchanged. Even if a retry now sanitizes, its
bytes remain in memory and its receipt stays quarantined with a distinct
`retry-sanitized-still-quarantined` classification. The diagnostic run has
no private image or caption output. A source edit, unsafe refreshed metadata
or missing attachment is reported as a separate category; no unverified
content proceeds to decode. An already classified receipt is not retried
by diagnostic mode. A separate explicit `retry-profile` mode may stage
only one or two existing receipts classified `embedded-color-profile`,
after the same exact scope, complete inventory/checkpoint, witness and
fingerprint checks and only when the refreshed image has an actual ICC
profile successfully converted to sRGB. An absent profile is separately
quarantined, not treated as a successful retry. No new/changed/unrelated
sources are downloaded and successful stage still requires private review.
Raw captions are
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
changed candidates by default. A manual 8/12/16 cap is permitted only after
private review storage and included-run budget are verified; the reader
retains a 64 MiB input and 64 MiB output cap, 240-second global HTTP
deadline and 10-minute worker cap independent of count. Scheduled runs use a recent window daily, full
reconciliation weekly or while a checkpoint is pending. Manual `diagnose`
uses the bounded legacy quarantine mode above; `retry-profile` uses
only matching existing profile classifications. Broad `restage` is deliberately
not offered by this template: disregarding receipts can re-download unrelated
images and lose the previous receipt index. A future targeted recovery must
first prove which specific private receipt needs recovery.
The worker restores only the latest successful private state artifact from
its default branch, and stops if state is unavailable; manual bootstrap is
then required. It writes no Git commits. Private state artifacts expire in
three days; review bundles expire in two days. Only sanitized candidates and
metadata appear in review bundles, no private captions, raw attachments or
signed URLs. A small separate diagnostic artifact contains aggregate rejection classes only. Artifacts are private but accessible to that repository's
authorized readers: verify that scope before enabling. Export candidate
bundles that need longer review into an owner-controlled private storage
location before expiry; do not mistake receipts for preserved bytes.
Do not dispatch repeated image-staging jobs until each nonempty review bundle
has been exported or durably reviewed in approved private storage. Keep
scheduled candidate staging off until that handoff is verified. A successful
metadata receipt alone cannot prove that an expired artifact still exists.
The daily poll keeps its latest successful state moving within the stated
retention window; if it lapses, restore a verified private state rather than
silently bootstrapping over established review receipts.

Use standard Linux-hosted runner only, cap jobs at ten minutes and do not
purchase runner capacity. Each manual backfill stages no more than sixteen
candidates (two by default); one full diagnostic attempts at most two legacy quarantines and
stages none. A daily ten-minute upper bound is at most 310 runner minutes
in a 31-day month, plus explicitly dispatched jobs. Actual included minutes
and storage depend on the owner's account; do not infer an allowance from
these bounds. Keep image-review batch storage bounded and export before expiry. Check the private account's existing included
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
