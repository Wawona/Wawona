# Shared product structural admission

Run from the lab checkout:

```sh
cargo test --locked --offline --manifest-path verification/lab/Cargo.toml
cargo run --locked --offline --manifest-path verification/lab/Cargo.toml -- gate-shared-product . PRODUCT_CHECKOUT EXACT_CHECKOUT
```

The second command requires tracked, unchanged product and framework checkouts. It emits a JSON receipt and exits nonzero on refusal. It checks the full framework pin against the actual Exact HEAD, the reviewed product and wire blob identities, a single Rust SeatRequest owner in protocol.rs, and the known two compositor-surface mounts of the shared Contract. It does not accept obsolete UI presenter mounts, unknown or ambiguous identifiers, or binding drift. The scanner understands quoted strings and comments in the reviewed Contract subset; it is not an Exact compiler or general parser. An intentional structural or canonical-source change needs a reviewed gate update and new proof. Tracked checkout identity and file hashes bind evidence to source, not branch names.

## Actual local structural evidence

The 14 lab unit tests passed in a Linux Rust 1.100.1 offline run. The receipts in [lab-010](../../docs/evidence/lab-010/) were produced by the actual CLI against immutable source inputs, with Exact HEAD `26bc873f4128e42d4b4ea964e809fdea25fac940`:

| Input | Product HEAD | Presenters (total / allowed) | Exit |
| --- | --- | --- | --- |
| Apple PR #257 | `323e19d1ba4ff41b5faf3241a78ca85f199f0e7d` | 2 / 2 | 1 |
| Linux PR #258 | `1aa088c38da339c516b1a283ccd7cd41966e5a28` | 11 / 2 | 1 |
| v54 | `1d60412135635341837a82720fd02f6baad29656` | 2 / 2 | 1 |
| Web wire | `e072ab792cf7d7268edb5c84d7c90dd02ec29c30` | 2 / 2 | 1 |
| Local composed test fixture | `d564e6115c8b8e5543bf405604144faf17ec7517` | 2 / 2 | 0 |
| Local duplicate schema test fixture | `71a86a00be1b3f6af513abf84de4af8d8be0b9b0` | 2 / 2 | 1 |

The Apple input has a stale framework pin and lacks the reviewed shared wire closure. Linux has nine obsolete UI presenter sites and divergent app.ts. Web retains the older schema owner in ws_bridge_impl.rs. The local composed fixture uses copies of the reviewed Apple Contract/app.ts/module and Linux centralized wire files with the tested full framework pin. The duplicate fixture adds a second schema declaration. These two local Git fixture identities are not published product commits and do not demonstrate integration. No generated product source is included in this evidence directory.

This is source-structural admission only, not compiler, packaging, live client, physical device or release proof. A true integration candidate still needs the shared Exact pin settled, one authoritative product Contract and durable profile-store transaction, the shared authenticated wire plus native platform hosts, and the existing independent device/interaction gates. Do not cherry-pick obsolete platform-specific Contracts or promote these receipts to the support ledger.
