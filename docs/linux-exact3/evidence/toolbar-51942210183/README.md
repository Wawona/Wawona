# Native toolbar interaction failure receipt

- Run: https://github.com/Wawona/Wawona/actions/runs/51942210183
- Job: https://github.com/Wawona/Wawona/actions/runs/51942210183/job/160595076578
- Orchestration source: ad606dd58876d1984a786bfadb307f3dc2cada3f
- Exact source: ae11a967c1ff31a5ab05c51e7978816b85f4a0ae
- Shared Wawona Contract: 1d60412135635341837a82720fd02f6baad29656
- Artifact 17911600391: 47289 bytes, SHA256 d9829fca06c7f5cf39f1758467b2bdacc2b111d133a7ea5a0d9a59adab507e7e.
- Independently downloaded; ZIP hash and all 20 SHA256SUMS entries matched.

Actual core link, Exact CLI, native provider SDK materialization, cache recovery/invalid cache and document-title admission/runtime passed. The new stock GTK toolbar code compiled. Its engine-worker test failed exit 101 before product package or interaction.

The worker explicitly waits for a `Presented` acknowledgment before dispatching actions from its staged frame; the new test accidentally omitted it. Other existing worker tests provide that acknowledgment. The candidate correction acknowledges frames 1 and 2, tests stale generation and visit, and asserts the actual authored count is one and the button is disabled. It is **pending hosted verification** at Exact a9ae252a9a1db937d81dfe2d437c315de22c435e. Exact source patch validated against immutable original Git blob 7026789304ee0367c7084dadd938f274faea0375, candidate bc3c55b82f37f5af88ce4d430040fd16891329e9; git apply --check and pinned rustfmt syntax parse passed.

No product interaction or provider fixture claim from this run. Previous verified product launch remains separate, in product-51934621550.

## Original artifact SHA256SUMS and native test log

```text
d932f60363f39787f495bef6843353dbddbd5d0c7db93bc5eb169cbf0e394fff  evidence/adapter-core-sha.txt
4875599b7bbc008fa6798f367a7e8e31b5d10e5f2919a073aeb520aabe2060f1  evidence/cli-build.txt
f285a67e99ec0ad92c6db8405c0671efe6d390943c81f807d86bf375965c7174  evidence/contract-sha.txt
fe6ec6e1c9570ce669ffcce63f27c3fcb36891845dffbcfac5c68305b6b3890b  evidence/core-build.json
a983b1f271ffb43577acc9249cf1b5298419728aae34a94696bca4bd5e74983a  evidence/core-build.txt
00f28841ae535a870df7e4237c2c97abae3ef82e59f383656c2317ecc715de2a  evidence/core-ldd.txt
6da3126299d001fdf6d996ee84ad374c4f3b01f3db743a4f81114a7268e3bea4  evidence/core-sha256.txt
6cc7a53c705a207236e93d19f2b3bc17433444956147bc01add8ed188ff551a2  evidence/core-symbols.txt
f066da836766cfc485fe281f183423bd44defd2c7d585a689ce88911b7250cfa  evidence/exact-sha.txt
89eb8b2be79687a7cf8917e251dace4e4673095323cb05481892c3bc7edac159  evidence/native-title-admission.txt
0e0c01e04768f2d0551ecf9a2ab5d7e7f3de05a2318d99a3936ce0aa9910e659  evidence/native-title-runtime.txt
1ad782d231adc3e674cbc6e8abccb969a4c8f5f21865d6fc82c38f5043aaa24f  evidence/native-toolbar-runtime.txt
adac0a10405f42b57c6b0541bd84f8657bab9f53aa35f87a0e27c2e48059cffe  evidence/provider-invalid-cache-test.txt
0363908fe94c8bb5048d429a6325125c270d01320fb80e4fb74336f3bdcf9a7e  evidence/provider-recovery-test.txt
8bfeef0d48a7a0874c8dde895c612590380f303c4f96fb9d7a7dca6f31b52662  evidence/sdk-fetch.txt
26856192b316ec9ab6084a7c2a02c85f720ca1e18d286c1ea82d0bb88ae0bfa0  evidence/sdk.json
8a6c7e3df39ad367fa64a38e6c9d9afba433ef322503fc584caa611d37b97427  evidence/terminal-abi-check.txt
826e27f30ff01f85d2f99999cd695c148dc791b27b85bc06a2e54760fb35d847  evidence/terminal-abi-files.txt
3d8aab147614dd25d415189afc6a50faac0d20b246509914f08dffe8c348de76  evidence/terminal-abi-sha.txt
832fa1caa46e2c93221fad4cba847852fea26ec486f5ffd263f757bab20d5d44  evidence/toolkit.txt
===
warning: unused variable: `presenter`
   --> host/linux/api/src/live.rs:265:39
    |
265 |     pub(super) fn parse(bytes: &[u8], presenter: Provider) -> Result<(Self, &[u8]), String> {
    |                                       ^^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_presenter`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: `exact-linux-api` (lib) generated 1 warning (run `cargo fix --lib -p exact-linux-api` to apply 1 suggestion)
   Compiling exact-linux v0.1.0 (/home/runner/work/Wawona/Wawona/exact-candidate/host/linux)
warning: field `1` is never read
   --> host/linux/src/desktop/worker/input.rs:173:20
    |
173 |     Submit(Target, u64),
    |     ------         ^^^
    |     |
    |     field in this variant
    |
    = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default
help: consider changing the field to be of unit type to suppress this warning while preserving the field numbering, or remove the field
    |
173 -     Submit(Target, u64),
173 +     Submit(Target, ()),
    |

warning: `exact-linux` (lib test) generated 1 warning
    Finished `test` profile [unoptimized] target(s) in 11.09s
     Running unittests src/lib.rs (target/debug/build/exact-linux/5b7b03ac12a5c857/out/exact_linux-5b7b03ac12a5c857)

running 1 test

thread 'desktop::worker::tests::semantics::seeded_native_toolbar_actions_respect_visit_generation_and_disabled_state' (32142) panicked at host/linux/src/desktop/../../tests/desktop/semantics.rs:1342:5:
the genuine action must run once then become disabled
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test desktop::worker::tests::semantics::seeded_native_toolbar_actions_respect_visit_generation_and_disabled_state ... FAILED

failures:

failures:
    desktop::worker::tests::semantics::seeded_native_toolbar_actions_respect_visit_generation_and_disabled_state

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 200 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p exact-linux --lib`

```
