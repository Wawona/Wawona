# Actual Windows portable Smithay convergence verified

Source gate `02654c2ebf7c94c7a8c33b2b5aafdb59f65dc41f`; Windows #256 immutable pin `7bdc3b9dd6144b393382b850a171f5a2904d7d36`; verified control #277 `7b2667fda6fcd6c04c43add94ea7d4aefe922c4a`. [Run 51960911130](https://github.com/Wawona/Wawona/actions/runs/51960911130), job 160653728242, succeeded on Windows Server 2022. Artifact 17917182324 downloaded independently and SHA256 `50c9cabd9897e2ada6802deac1a0bb229864520e67c6fd5f9d1d7381168fb1fd` matched.

Actual result:
- Native Windows root Wawona target compiled with actual pinned Terminal and framebuffer sources, no stand-ins.
- Unpatched Windows vendored Smithay public TouchHandle regressions: 0/2 passed, both expected failures after actual execution, Cargo exit 101.
- Recompiled same vendored Windows portable Smithay after copying only exact verified common touch source: 2/2 passed.
- Existing portable I/O peer handle 3/3, transfer 4/4, Windows Rust/C paired frame ABI 24/24 all passed with locked dependencies. The paired frame fixture also launches an internal child test, not counted twice.
- All 1,055 protected files were independently compared. Exactly one intended touch module changed (`c17ba228...` to `c11deb98...`); every other 1,054 file remained byte-identical, including Windows root and Smithay manifests, root and independent Wayland backend locks, portable I/O, patched Wayland/host and XKB sources. The stock 270-file common tree hash was independently recomputed from its manifest.
- Two materialized tracked Terminal symlink paths use actual pinned source contents, unchanged throughout the run. Source branch #256 was not edited; every operation occurred in a disposable read-only-authenticated checkout, no write credentials.

This proves compatibility of the exact common cancellation fix with the existing pinned Windows portable source and focused native ABI tests. It is not actual Windows host input, physical touchscreen, GPU, IME, broad protocol, packaged app or release proof. Existing platform branches and canonical root lock stay unchanged. The ordered source stack must still be collected and admitted across the platform build entry points before replacing any canonical lock.

The complete compact protected manifest records tracked mode/blob and actual before/after file SHA256. Receipt preserves original artifact file hashes. Log excerpts are final output excerpts only; full raw logs remain in original hosted artifact.
