# Sync integration contract

This is a proposal for the next implementation, not a platform support claim.
The existing Wawona profile catalog transaction remains the authority. The
shared native app contract presents the supported sync options and state.

| Target | Initial transport and lifecycle |
|---|---|
| macOS, Windows, Linux | HTTPS conditional storage writes; launch, resume and manual sync; bounded background work only when available. |
| iOS, iPadOS, iPhone Duo | Same encrypted HTTPS path; foreground and permitted background refresh, adaptive setup. |
| watchOS | Pair with owning iPhone using WatchConnectivity; replace latest snapshot with application context, queue changes, transfer files when appropriate. An independent HTTPS path needs separate proof. |
| Android, Android foldables, Android XR | HTTPS and bounded WorkManager retry with native secure key storage. |
| Wear OS | Android companion Data Layer only on a supported pairing with Google Play services; standalone HTTPS when actually available. |
| AsteroidOS | Foreground Qt/Linux transport on a reachable network when supported; otherwise encrypted companion/file transfer, explicitly unavailable until verified. |
| visionOS, tvOS | HTTPS, native lifecycle restrictions and platform-appropriate setup controls; no assumption of unrestricted background work. |
| Web | HTTPS Fetch with conditional-request CORS headers; IndexedDB for permitted local state; no promise of background sync or raw SSH. |
| CarPlay, Android Auto, external display | Inherit owning phone/host catalog. No independent keys, account or second authority. |

## Setup and convergence

Offer local-only mode, encrypted export/import, native companion pairing,
and optional user-authorized storage. A reachable peer or storage account is
required for devices to sync asynchronously. Use conditional writes and revision
tokens to detect concurrent backend updates, not as causal clocks. No Wawona-run
SaaS is required. Consider a user-chosen WebDAV/HTTPS store first. Never silently
enable a provider, collect its credentials, or trust a synced SSH host key.

Apply allowlisted profile and desired setting changes through the existing
expected-revision catalog transaction. Device-local capabilities, credentials,
SSH trust, access tokens, keys, sessions, logs and filesystem paths stay local.
Endpoint metadata requires explicit sharing consent. Concurrent security-relevant
changes require review tied to observed operation IDs before applying them;
never auto-connect or silently enable sensitive functionality.

Before exposing setup in a release, verify enrollment and device identity,
authenticated key exchange/recovery/revocation, rollback detection, durable
acknowledgements and safe history compaction, disconnect and offline replay,
race-safe storage, conflicts, rejection of malformed input, and real companion
and cross-device behavior. A simulator or standalone engine test is not physical
device support. The current prototype does not implement these gates.
