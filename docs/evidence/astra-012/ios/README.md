# ASTRA 012 preserved iPhone installation

iPhone 17, iOS 27.2 simulator, Xcode 27.3 (27C47). See session/source.txt and the astra-011 build archive. No reinstall. The UIKit lab reference has different fixtures. Landscape shows the old single column and tab overlap. The selected Pinned button and the populated North / Test capture are separate states. North is a remote pairing profile. The protocol peer runs on the Mac. No external SSH, guest runtime, physical device, cancellation or iOS 15 test here.

Catalog setup exited 0. Earlier parent segment lookup failed. The actual child buttons appear in selection.txt. Stock Settings timed out on cold launch. The reference lab passed. The first session timed out and another inward pinch missed the surface (both exit 65). The successful test uses accessible row buttons, a longer readiness deadline and an outward pinch. Blue was captured during rotation. Use the acknowledged geometry in the client log for the resize. Pixel samples are center points only.

Run from the archived product and Exact revisions with the runner and test sources from this evidence commit, the matching app and receipt, a fresh output directory and a configured North profile.

```sh
WWN_PROFILE=North WWN_INSTALLED=1 WWN_APP="$archive/Wawona.app" WWN_OUTPUT_DIR="$out" WWN_DERIVED="$dd" bash scripts/run_ios_xcuitest.sh "$udid" iphone
```

The original invocation used a staged copy of the same project and a local adapter with the installed comparison enabled unconditionally. Only the lifecycle test ran in that invocation. The separate MachineLibraryProbe selector correction awaits the revised product.
