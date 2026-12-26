# Three-host native compile/link fixture receipt

Run [52010820891](https://github.com/Wawona/Wawona/actions/runs/52010820891) tested immutable source `36574f074fdb3656ec6e30674b352096b1d129e2`. All three host jobs passed. All three original archive digests and policy member hashes were verified independently. The pinned runner compares raw output bytes directly without normalization; successful native binary files are not independently archived. The original mismatch files from prior failed runs remain in lab-007. The no-UUID executable failure remains in lab-008.

| Host | Native stages | Codesign | Raw object + executable clean-repeat | Cold compiler driver sum/link driver ms | No-op |
| --- | ---: | --- | --- | ---: | --- |
| macOS ARM64 | 8/8 | 8/8 | verified | 338/43 | 0 compiles, 0 links |
| Windows x86_64 | 8/8 | not applicable | verified | 3488/1234 | 0 compiles, 0 links |
| Linux x86_64 | 8/8 | not applicable | verified | 2401/103 | 0 compiles, 0 links |

The leaf source revision recompiles exactly one object; header revision exactly two; flag change exactly three; tampering restores the affected object and relinks. All stage programs exited zero and printed the expected value. The Mac native linker deterministic fixture retains the nonzero UUID and actual ad-hoc code signature, with `codesign --verify --strict` exit 0 on every stage. Windows emits three zero-timestamp COFF objects. Each host's Rust graph also passed. These are tiny synthetic compiler-driver wall timings, not Wawona product benchmarks or cross-host performance comparisons.

Next: freeze the converging shared framework and product revisions, resolve actual path collisions and immutable pin mismatches, then bind product task/source/package/runtime receipts using the lab. Product build caching needs a separate content-key, platform ABI and exact source/dependency closure test. No device, physical or release claim.
