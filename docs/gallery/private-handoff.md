# Private gallery review handoff (proposed integration)

The source reader stages at most sixteen sanitized candidates in an explicit
job. A staged receipt is not durable archive proof or publication consent.
These helpers verify a private storage handoff before another staging job.
They do not write Discord, GitHub, the website, or Library.

## Operational sequence

- Keep all private source state in the owner-only, private non-fork worker.
  Do not add permissions: existing `contents: read` and `actions: read` suffice.
- Pin the reviewed immutable tool commit; verify the checkout before the
  credential-bearing step. Use a single concurrency group, without cancel
  in progress. The worker must not silently bootstrap over established state.
- Restore the latest actual state-bearing successful run with
  `restore-private-state.sh OWNER/REPO BRANCH PRIVATE_PRIOR_DIRECTORY`.
  The prior directory must be empty. Older successes without artifacts are
  not mistaken for state. An orphaned artifact on a newer failed run, an
  expired state or duplicate artifact names blocks all modes until reconciled.
- In the private worker only, initialize a legacy marker for an already
  independently archived initial state if one is needed. It must include
  the exact current receipt-index SHA-256, the reviewed ZIP artifact digest,
  candidate count, source commit, run ID and artifact ID. Do not use a generic
  bootstrap bypass; the established private workflow uses that marker only
  when a carried marker is missing.
- Before any staging mode, validate the carried `pending-review.json` and
  exact prior `receipts.json` with
  `bash private-handoff.sh check-marker MARKER RECEIPTS`. Fetch the matching
  owner-private `review-handoffs/<run_id>.json` using the existing read-only
  token at the workflow event commit, not mutable or external data. Verify:
  `bash private-handoff.sh verify MARKER HANDOFF RECEIPTS RUN_ATTEMPT`.
  Only first run attempts may stage. Queued jobs restore state after the
  preceding job completes and must pass this gate themselves.
- A metadata-only or reaction job carries the marker and preserves private
  receipt/state files. It does not stage images. Keep scheduled image staging
  disabled while private storage is verified separately.
- Upload only sanitized candidate metadata and content-addressed PNGs.
  After a nonempty review ZIP upload succeeds, construct a new marker:
  `bash private-handoff.sh make RUN_ID ARTIFACT_ID ZIP_SHA256 CANDIDATES SOURCE_SHA RECEIPTS OUTPUT`.
  The ZIP digest is the pinned upload-artifact action's SHA-256 output.
  Write this marker into the next state artifact before uploading that state.
  If a review uploaded but the state failed, restoration stops rather than
  retrying from stale state. Zero-candidate jobs with an unchanged receipt
  index carry the prior marker. If an explicit bounded staging job returned zero images but
  recorded only new candidate-local quarantines, independently verify the
  previous handoff again and construct a state-only marker for the actual
  empty review artifact:

      bash private-handoff.sh make-empty RUN_ID ARTIFACT_ID ZIP_SHA256 SOURCE_SHA \
        PRIOR_MARKER PRIOR_HANDOFF PRIOR_RECEIPTS NEXT_RECEIPTS RUN_ATTEMPT OUTPUT

  This is not a general zero-count bypass. It requires a different run and
  artifact, unchanged sanitized receipt count and every existing receipt
  exactly unchanged. Only up to sixteen new opaque, typed quarantine
  receipts may appear. A regular marker cannot be constructed with zero
  candidates. The new empty ZIP and receipt index must independently pass
  the same canonical/durable readback handoff before more staging. The
  private workflow's zero-image branch should first check the old marker
  against the new receipt index: carry it only on exact equality; otherwise
  permit the explicit `make-empty` branch after successful prior handoff
  verification and only in a staging mode. Metadata and reaction modes
  never take that branch. Upload the new state marker only after the empty
  review artifact upload succeeds, so no orphaned state can be advanced.
- Independently download the exact review artifact, verify the ZIP digest,
  regular-file allowlist, candidate schema/opaque metadata/time ordering,
  bounds, content digest and canonical PNG re-encoding. Store the safe ZIP
  in the owner's existing private archive and retrieve/read back the
  identical SHA-256. Store the private handoff as exactly the marker plus
  `canonical_verified: true` and `library_readback_identical: true`; include
  no Library IDs, raw Discord identities, raw captions or signed URLs.
  A human/authorized controller with an existing private write capability
  records that receipt; the runner itself remains read-only.
- Only after that exact handoff succeeds may a subsequent stage be requested.
  A previous run's receipt, a changed index, missing marker or handoff,
  unverified assertions, extra private fields, links, or rerun attempt
  cannot authorize the new stage.

A handoff is proof of durable *private* bytes, not consent or privacy review.
Public acceptance still requires separate verified rights, privacy screening,
factual metadata, archive validation and publication review.

## Tests (no network or credentials)

```sh
bash docs/gallery/test-private-handoff.sh
bash docs/gallery/test-restore-private-state.sh
```

The first covers exact handoff selection, replay/retry refusal, stale receipts,
changed index, schema, limits and carried metadata state. The second uses a
mock GitHub CLI to cover latest-state selection, successful/skipped runs
without artifacts, orphaned artifacts, expiration and duplicate artifacts.
The workflow must also verify the repository remains private/non-fork,
the exact source pin, and the credential-bearing step is after the gate.

