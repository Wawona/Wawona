# ASTRA-011. Rust engine replay

The first commit replaces the Python runner without changing the #290 product. Run from Wawona using EXACT_ROOT at 81f0fb5b55dda5f67ad267878988b08efb3db98a with apps/wawona linked to this checkout's apps/wawona-exact3. Supply absolute paths to the two original #290 bundles built from 176b6bdf4bcaa4f9c56ba383bd0dee56147d287c.

    out=$(mktemp -d)
    bash apps/wawona-exact3/tests/engine.sh "$out" "$ios/Wawona.app" "$ipados/Wawona.app" > "$out/results"
    cmp "$out/results" docs/evidence/astra-010/engine.txt

Both commands exited 0. The locked offline build reuses Exact's Cargo workspace. The Rust driver uses test text metrics, dynamic Exact links and a controlled data reply. Its route log and nine ordering cases match the prior receipt including the deliberately wrong bacz result without the ID tie-break. The launcher compares hello.plan and app.ibc for every supplied bundle. Omitting bundles runs only the hostless tests. No simulator or device execution.

## Bounded pagination

Use 58a3679a for the original Rust equivalence check above. The paginated plan deliberately differs from #290. Run from the paginated checkout with the same environment and the previous plan produced by that earlier command.

    after=$(mktemp -d)
    bash apps/wawona-exact3/tests/engine.sh "$after"
    "$after/engine" "$after/ios.plan" "$out/ios.plan"
    bun apps/wawona-exact3/tests/catalog-010.ts

Both plans received the same 132 synthetic profiles. The old one exposed 128 row labels. The new one exposes 32 at a time, traverses all 132 and retains the final page on return from /remote/id-132. Previous, Pinned and All verify page movement and reset. The order fixture also checks a shifted slice including equal names. The stress input reverses the first 2048 numeric names, then appends a sentinel. Each page's label set is checked in sequence. The test does not infer native visual order from a table's iteration order.

The resource reply remains authoritative. The only new navigation state is an offset. Sorting and filtering precede paging within the first 2048 profiles or search hits. Beyond that window the UI advises refining search. The TypeScript store found profile 2049 by name. This is not unlimited browsing or a guarantee of globally sorted results beyond the window. The tag list retains its separate 128-tag bound.

Removing input caps produced lower-termination-bound on the 65,536 list-step budget. Keeping the original nested tag split at 2048 would still exceed that budget. Both stores project validated comma-separated tags. Delimiter matching and computing tab membership on the already bounded ID list kept the revised plan free of that diagnostic. The unchanged width and style warnings remain. Contract exit codes match #290, including missing presenter support on Android, Windows and tvOS. These are compiler and hostless results only.
