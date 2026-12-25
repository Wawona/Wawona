# Web checkpoint 001: authenticated, read-only presentation

Scope: Wawona product branch based on `b62f385be385f9d72a99cf50bbeb3f2d21e26611`. Exact framework pin: `0be9b7aa70e4313a5b7e77402a4897b6b3cb431f`. [North Star](https://github.com/Wawona/Wawona/blob/2e624ed50819f959ce5890cb47c84105f776b25e/NORTH_STAR.md) and [Web platform atlas](https://wawona.io/compatibility/#target-web).

The previous web module sent no credential, guessed the SSH port as the WebSocket port, ignored the server's read-only capability and sent unsinkable pointer/keyboard events. Asynchronous frame decoding could also paint after a machine changed.

The module now validates the exact selected session URL, uses a native password control and explicit WebSocket authorization subprotocol, blocks remote plaintext and URL credentials, checks the welcome session and capability, never sends application input, limits PNG geometry and decode backlog, and clears pixels and credentials when switching or closing. The Rust bridge initializes welcome and cached frame before publishing the subscriber, preserving order if a newer live frame arrives. Protocol-level pings preserve an idle read-only browser connection, without application input traffic.

## Measured result

| Gate | Result |
|---|---|
| Rust bridge host unit tests | 5 passed, 0 failed, including new deterministic welcome-before-frame regression |
| Browser module, Chromium 151.0.7922.34 | Passed 1100×760 desktop, 390×844 touch. Actual production Rust WsHub listener and PNG encoder. |
| Scope/credential rejection | Passed wrong-token rejection, remote ws/query/other-session refusal, token field cleared, no token in URL |
| Frame transport | Passed known red and blue synthetic marker pixels, resize preservation, session-switch clear and no stale display |
| Input | Zero application sends, read-only label, 35-second idle connection survives, no seat attached |
| Firefox and WebKit | Hosted CI configured; not yet observed |
| Actual Wawona Exact Contract product | Prior v43 HTTP build receipt only. Local pinned CLI compile interrupted before completion to preserve shared workspace disk; hosted product smoke configured, not yet observed. |
| Unix producer socket | Blocked by executor AF_UNIX connect EPERM; direct test-only WsHub producer used instead. |
| Actual Wayland client and seat | Not implemented or verified. Existing guest agent supports Hello/Ping and synthetic SHM freshness markers only. |

The four PNGs here are actual browser captures of the production presentation module in a test-only host, with synthetic solid red transport markers. They are not screenshots of the complete Wawona product, compositor sessions, or a Wayland client. No UI grade or platform-complete claim.

## Reproduce the transport checkpoint

From the Wawona repository root, with Rust 1.100.1 and a separately installed Playwright:

```sh
cargo +1.100.1 test --locked --manifest-path apps/wawona-exact3/tests/bridge-fixture/Cargo.toml --bin wawona-bridge-host
cargo +1.100.1 build --locked --manifest-path apps/wawona-exact3/tests/bridge-fixture/Cargo.toml --example browser_fixture
WWN_TEST_KEEPALIVE=1 node apps/wawona-exact3/tests/browser-present.mjs \
  apps/wawona-exact3/tests/bridge-fixture/target/debug/examples/browser_fixture \
  /tmp/wwn-web-proof chromium
```

The isolated test manifest links the actual bridge source, not a copied implementation. It avoids unrelated workspace dependencies that block whole-product builds on this executor. The example binds only loopback, uses random per-test credentials and accepts synthetic pixels from stdin. It is not a shipped Wawona command. `CHROMIUM_PATH` can point to a verified headless Chrome executable.

For product admission, the separate CI job checks the pinned Exact 3 Contract, publishes a static build, serves it with Exact's publication server and exercises actual Machines search/selection, desktop split, compact routes, session mounting and Settings controls on all three engines. Passing the test-only transport fixture is not a substitute for this job.

Next: demonstrate interactive actual static product launch, replace synthetic guest source with a real Wayland client's committed buffer through the shared Rust core, attach a real capability-scoped seat explicitly authorized for that producer/session, and verify pointer, key, touch, focus, cancel/release and IME where browsers permit them. Keep input disabled until that entire boundary is proved.

## First hosted run: 51809933161

Chromium, Firefox and WebKit transport jobs all passed. The pinned Exact 3
product check and static build passed; the first Chromium product test
stopped on an incorrect assumption about fuzzy search. The product
implements multi-term subsequence matching across names, tags, connection,
type, scope and notes, not exact-name substring matching. Running the actual
app.ts export against the seed catalog gives the following results:

| Query | Expected ordered hits |
|---|---|
| Lab box | lab (98), desk (36), apple-container (31) |
| advanced | lab (119) |
| QZXVQZXV | none |

Reproduce with Node 24:
`node --experimental-strip-types --input-type=module`, import
`machineSearchHits` from `./apps/wawona-exact3/app.ts`, and call it with empty
catalog state and each query. The shared fuzzy algorithm intentionally ranks
the exact name highest and permits weaker matches across other profile fields.

The browser regression now requires this ranking, a uniquely matching query,
a real empty state, and restoration of all four seeds on clear. It types
through the actual searchbox, records its accepted value, and retains
screenshots and DOM diagnostics on failures. Each desktop/phone profile and
each requested browser runs even if another fails. No product pass is
inferred from the successful build or these source-level results.

## Second hosted run: 51811467885

The three transport browser jobs passed again. Product admission stopped
before browser testing: GitHub's default pull-request checkout was synthetic
merge `8254bc6`, which merged our branch head `5c981f18` into upstream v44
`c3ed576923a27b993c2b2560f8269002d3fdba78`. The actual check artifact
(`17858397612`) contains six errors for unlicensed/nonportable
`symbol:sf/*` image sources (three chevron.right, one pencil, one pin.slash,
one tag). This is a genuine integration failure, not a transport or search
failure. Do not mask it with app-specific icon substitutions.

CI now checks and builds the immutable isolated branch head first, exercises
both viewport profiles across all three browsers, and runs a separate
mandatory admission check on the actual merge checkout even after a browser
failure. The branch, Exact and merge commit SHAs plus CLI binary hash are
retained in evidence. The compiler binary cache is keyed by immutable Exact
commit, Cargo lock hash, rustc version, runner OS and architecture; no
cross-branch fallback cache is requested. The integration result remains a
blocking red gate until the upstream portable symbols are corrected.
