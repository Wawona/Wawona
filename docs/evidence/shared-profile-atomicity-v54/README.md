# Shared profile mutation acknowledgment atomicity

Base: Wawona v54 closeout `1d60412135635341837a82720fd02f6baad29656`.
Verified Exact framework: `8fe5afddb6dfd8d171fc210c00f75fcaee6f0c53`
(shared Exact #2 `75bdb420d9406ffa33b0328dfd855e8c7a7094ab` ancestor).
Exact CLI SHA-256:
`15bb561cb9a14d6c6897cb9248651c09c371bf423e70fa1d5306fa7654f15a7e`.

## Reproduced defect and narrow correction

The actual v54 shared Contract applied ten persisted per-profile override
arrays before issuing the profile save mutation. On an injected refused
reply, all ten previously empty arrays remained changed. URL navigation
was not the only state requiring rollback. Delete had the analogous
pre-acknowledgment mutation of profile state.

Stage an immutable, nonpersisted pending profile mutation with its original
route id, operation, and all override inputs. The mutation reply only
applies catalog, override and route changes on a nonempty successful
acknowledgment. Refusal preserves the editor and prior committed state.
Delete similarly removes only the acknowledged target, not state from a
different machine that the user switched to while waiting. Completion
cannot close a different route. No platform-specific duplicated Contract
is introduced. The original target declarations remain intact.

## Actual test evidence

The ordinary hostless exact test transport was blocked by this environment's
AF_UNIX socket restriction. The checked-in runner instead exercises the
actual compiled product Contract using Exact's in-process shared engine,
not a simulated JavaScript copy and not a UI screenshot. The test-only
copy restricts module admission to the existing Web provider and replaces
four rotated reorder arrows with their equivalent portable vertical roles
because the pinned shared hostless runner does not yet implement image
rotation. Neither diagnostic is in the production patch.

Run after building the pinned Exact CLI:

```sh
EXACT_ROOT=/path/to/exact EXACT_TS_TOOLS_DIR=/path/to/pinned-tools \
  bash apps/wawona-exact3/tests/check-profile-atomicity.sh
```

The runner was executed successfully and prints the actual outcomes in
[engine-test-output.txt](engine-test-output.txt). It uses an explicit
deterministic memory-backed RootSettings adapter with native Plan wire
bytes and opens fresh shared-engine sessions to verify persisted reload.
For each of five style columns (Web, Neutral for Linux, Mac, iOS, Material
for Android), the test proves:

- All ten override values and stored values remain unchanged before and
  after a refused save reply, with the prior editor route and draft intact.
- A successful reply commits the ten distinct inputs and catalog, leaves
  the editor, and the values reload in a new actual engine session.
- A refused delete preserves all ten values and catalog. Acknowledged
  delete clears them and the result reloads.

Baseline actual direct-engine test intentionally failed (all ten values
were already written before the refusal). Its raw log SHA-256:
`197b2da962694dfc0bf1c8f5ec5fbbe0551273e5103815e67997387176d9e979`.
Corrected first focused failure test SHA-256:
`9ad2c32371d60568c4b95fd6377b7cf69bd5bb4f1a5983ecd2e26f860d74d198`.
Full reproducible checked-in runner output SHA-256:
`2f1a51cb7b8f8712c02c2baf1befc86be3b78adcd6d0db4554c94ba384ef9052`.

## Actual Contract admission

Using the same built Exact CLI:
- Web, macOS, iOS: each exit 0, 0 errors and 5 preexisting warnings.
- Linux: exit 0, 0 errors and 5 warnings with the already-established
  diagnostic `host.linux.store=false` and four vertical symbol role
  substitutions only. The production Contract/manifest do not duplicate hosts.
- Android: unchanged current product and patched product both exit 1 with
  the same preexisting local/wawona-present Android implementation missing
  refusal (owned by the separate Android integration track). Its shared
  engine mutation semantics still passed above; no native Android admission
  or launch is inferred.

Raw check output SHA-256:
- Web `e18772a87a8ec3081788808b7f5102810a43e3ad282bedeebd32cc01ba09c9cf`
- macOS `2ed3bbc9cff0bb32630f9ff6704a012f7da8fda95e8f2292096acc6e01420d7c`
- iOS `53f3cecc70e6dd1f5e32610ee813fe4a49aeb480ad51773e40ba3918a3e9b629`
- Linux diagnostic `dbcc38ddbd000ced025e00136b3418313f14dac72c8b0ad14ea06e00ce5f4dda`
- Android patched `7d701fc0acda0964824070136a93ab23f66d24c276c68d6ee0136817f56b6c73`
- Android baseline `6415e46d27c1b5e15f4b82c1db88973523d6c6365a46b8505a397618dc00547a`

## Remaining North Star durability gate

This proves acknowledgment atomicity and shared-engine persistence
behavior with a deterministic store. It does not prove a disk write
acknowledgment, real filesystem failure rollback, native input, product
package, launch, client frames or hardware. The current app.ts catalog
reply still acknowledges an encoded state before the framework persists
it. Existing RootSettings.save returns no failure and is called after
accepted turn installation; Apple CFPreferences is intentionally async,
and the shared sibling broadcast also cannot distinguish failed saves.
A separate shared durable catalog operation must return a real committed
acknowledgment for the entire profile plus overrides, preserve previous
data on failure, prevent stale concurrent revisions, and verify actual
private file or browser transaction behavior. Do not mark this gate passed
from the current test or from another platform's probe.
