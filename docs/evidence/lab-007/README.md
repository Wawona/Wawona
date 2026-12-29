# Native reproducibility diagnostics from run 52008498091

Linux passed. macOS and Windows failed required clean-repeat output equality. All previous cache graph and policy gates passed. Raw mismatches are in the small ZIP; compare the extracted original file SHA-256 against each host's hashes.json. No normalization of compiled binaries.

Actual Apple output differs only in the LC_UUID and resulting code-signature hash. For this synthetic, no-debug fixture only, the candidate uses Apple linker's documented `-no_uuid`. This is not a product link flag: Apple product UUID and dSYM symbolication must remain intact. The arm64 fixture still requires a nonempty ad-hoc signature. On Windows, the two affected COFF objects differ only in their wall-clock timestamp. Clang's documented `-mno-incremental-linker-compatible` prevents that variance; existing linker `/Brepro` remains. The admission now checks the effective object timestamp and executable metadata in addition to identical original output hashes. Flag arguments are part of the exact cache identity. Both platform candidates await actual hosted verification.

References: [Apple TN3178](https://developer.apple.com/documentation/technotes/tn3178-checking-for-and-resolving-build-uuid-problems), [Clang argument reference](https://clang.llvm.org/docs/ClangCommandLineReference.html), [LLVM reproducible object guidance](https://github.com/llvm/llvm-project/blob/main/llvm/cmake/modules/HandleLLVMOptions.cmake).

Unrelated organization checks remain blocked: the Linux Python prohibition, pre-existing Tests/darwin-assoc lockfile inventory and missing framebuffer-replace workspace dependency before formatting. Changed-file integrity and North Star checks passed. No product/runtime or release claim.
