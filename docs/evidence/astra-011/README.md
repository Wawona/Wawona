# ASTRA-011. Rust engine replay

The first commit replaces the Python runner without changing the #290 product. Run from Wawona using EXACT_ROOT at 81f0fb5b55dda5f67ad267878988b08efb3db98a with apps/wawona linked to this checkout's apps/wawona-exact3. Supply absolute paths to the two original #290 bundles built from 176b6bdf4bcaa4f9c56ba383bd0dee56147d287c.

    out=$(mktemp -d)
    bash apps/wawona-exact3/tests/engine.sh "$out" "$ios/Wawona.app" "$ipados/Wawona.app" > "$out/results"
    cmp "$out/results" docs/evidence/astra-010/engine.txt

Both commands exited 0. The locked offline build reuses Exact's Cargo workspace. The Rust driver uses test text metrics, dynamic Exact links and a controlled data reply. Its route log and nine ordering cases match the prior receipt including the deliberately wrong bacz result without the ID tie-break. The launcher compares hello.plan and app.ibc for every supplied bundle. Omitting bundles runs only the hostless tests. No simulator or device execution.
