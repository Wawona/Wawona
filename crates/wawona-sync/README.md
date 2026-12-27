# Wawona sync core experiment

Standalone test crate for an isolated development checkpoint, not a product
feature or transport. The Wawona catalog transaction remains authoritative.
No Apple/Android/Web/watch/runtime UI has been modified.

- An operation carries a random stable ID, owning target, typed portable field,
  and explicit causal predecessors. Operations are immutable. Automerge merges
  the local operation maps; an encrypted wire snapshot is a bounded JSON list
  of typed operations, NOT the Automerge sync protocol. An imported operation
  set is recreated in an Automerge document. Only validated union is applied.
- Concurrent field changes produce an explicit conflict; resolution requires
  the observed competing values. Independent field changes converge. A profile
  tombstone wins permanently; creating another profile requires a new ID.
- XChaCha20-Poly1305 from RustCrypto uses random 192-bit nonces, a caller-supplied
  random 256-bit key, and a distinct account ID and schema context as AAD.
  Encryption protects confidentiality and authenticity in transit or storage
  only when keys are securely established and retained.
- Typed fields do not include passwords, host trust, private keys, credentials,
  filesystem paths, active sessions, device capabilities or device-local
  preferences. This is structural allowlisting, not content-based DLP; a
  caller must never put sensitive material in display names or permitted
  endpoint metadata. Endpoint metadata requires a user's explicit choice to
  share; receipt of metadata must never cause automatic connection or trust.
- Bound: 1 MiB serialized snapshot, 4,096 operations, 64 parents of a field
  resolution, and bounded field sizes. No compressed untrusted wire data.
  A production history-compaction and peer acknowledgement protocol is needed
  before operation limits are reached. Tombstones may not be silently pruned.
- No server, discovery, pairing, transport, replay rollback defense, member
  signatures, key recovery, key rotation/revocation, secure storage, or
  platform adapters. All participants sharing a key have equal authority;
  this is not a defense against a malicious authorized participant. No
  implementation claim of live end-to-end sync.
- The production adapter should pass validated portable changes through the
  catalog's expected-revision atomic transaction; local revisions are not
  sync causal clocks. Keep device defaults, actual host trust, access
  credentials and platform capabilities in their device-local stores.
- Tags are stable ID sets in this pass; tag metadata records and individual
  tag element merge are future scope. No full schema or catalog migration.

Run with the repository's pinned Rust toolchain: cargo test --locked.
Fixtures use only synthetic IDs, labels, accounts and keys.
