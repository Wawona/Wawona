# ASTRA-010. Catalog and routing checkpoint

The initial simulator build used Wawona 3e88c935d32c3e4518fe0cf14af35dc278767a48 and Exact 81f0fb5b55dda5f67ad267878988b08efb3db98a. The canonical verifier accepted initial-receipt.txt with the original bundle, backend and link map. This predates the route correction. It is not a launch receipt.

The subsequent code in source.txt incorporates #287 (668dd14dff568bf9edd9c330176c676ecdaeec4a) on top of #284. Reproduction from the Wawona root with EXACT_ROOT pointing to the clean #9 checkout and apps/wawona linked to this worktree's apps/wawona-exact3 follows.

    shasum -a 256 -c docs/evidence/astra-010/INPUTS
    bun apps/wawona-exact3/tests/catalog-010.ts
    python3 apps/wawona-exact3/tests/engine-010.py "$(mktemp -d)"
    bash docs/evidence/astra-010/link-tests.sh Tests/ios-xcuitest/WawonaProductUITests.swift "$(mktemp -d)"

The catalog test calls the actual TypeScript data functions with isolated serialized state. The store searches before the Contract takes up to 128 results. The unfiltered library also displays up to 128 rows. This does not test disk persistence or pagination. The ordering probe compiles the actual derived expressions with fixed rows, including opposite insertion order for equal names. The negative control removes the ID tie-break.

The route test compiles the entire product Contract, decodes its plan and opens it in Exact's CoreEngine with the iOS platform override and test text metrics. It checks an empty initial catalog input, supplies one controlled remote via the resource boundary and posts logical presses, Back and resizes. The initial inherited rotated tag arrows failed dynamic plan admission on style.rotate and style.rotate_axis. Up and Down now use text. A width hint alone kept the detail in column zero. The declared split uses a 320 point primary and a 760 point threshold. Actual host compact traits can further constrain it.

Engine results are not UIKit layout, hit testing, accessibility, or Wayland receipts. The separate MachineLibraryProbe requires a dedicated simulator with a configured remote named by WWN_PROFILE. Its assertions are pending execution. No changes to #9, #284 or the old receipts.
