# Disposable Windows portable Smithay convergence

This source convergence candidate stacks on #277 verified source-only bootstrap. It does not alter Windows PR #256, the owner branch, the default root Cargo manifest or any committed lock. It uses one free native Windows Server runner; no third-party agent dispatch and no product merge.

Pinned independent sources:
- Verified common Smithay source bootstrap/control: `7b2667fda6fcd6c04c43add94ea7d4aefe922c4a`, with verified source tree SHA `37d15fa5feb28fb7cafd35df585cd4eb08ddee2bfe25276a3f2d87401deae7e3`.
- Actual Windows portable dependency checkout: `7bdc3b9dd6144b393382b850a171f5a2904d7d36` (#256).
- Actual framebuffer and Terminal sources: `5ae418aafcb011153f3fdefa19e8cc741f1918b7` and `607f3f12acdc910726e4d852207d034510207cd7`.

The Windows Smithay 0.7.0 vendored touch module is byte-identical to upstream (Git blob `723148b225d721980fbba12d2b1b77f06ab41d00`). Its actual manifest `ff54ae1e378e32225d94a3bab1191ffaae4a5dca` includes the portable I/O path dependency; root lock `221e48aeef3da3c20bbabe9a3f63f96520212695` is already source-less and retains the Windows-specific dependency. The stock source-only bootstrap deliberately refuses that alternate lock profile. We do not bypass it; it materializes the independent common profile in the control checkout, verifies all source bytes, then copies only the exact corrected touch module into a disposable Windows checkout.

Acceptance:
1. Actual Rust source-only control binary materializes the known full tree and exact touch digest on native Windows. No remote patch-provider trust or fuzzy source correction.
2. Every protected tracked blob from Windows manifest, lock, portable I/O, Smithay, Wayland, XKB and host sources is checked byte-for-byte before and after; no unrelated change. The root and independent Wayland backend locks must stay identical. Existing terminal links are resolved to actual pinned source bytes, never stubbed. A pinned, already-proven public TouchHandle test is copied into the disposable checkout.
3. Actual unpatched Windows TouchHandle test must compile and demonstrate the two existing regression failures. Compilation failure is not the expected test failure. Only then copy exactly the verified common corrected source, require recompilation of Smithay, and both actual regressions pass.
4. Existing 3 peer-handle and 4 transfer ABI tests pass, and 24 native Windows Rust/C paired frame ABI tests pass with `--locked`. Raw logs and before/after source manifests are archived, even when coverage blocks.
5. No other platform product claim, physical touchscreen, actual Windows client input, GPU or IME claim from these focused source/ABI tests. Convergence of the complete ordered patch stack, package ABI and actual Windows compositor/device gates remains separate.

If real source/lock/terminal/build prerequisites prevent these tests, report the exact reproducible boundary and do not substitute stubs or alter platform source/locks to force green.
