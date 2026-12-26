# Actual product attempt 51931011462

[Hosted run](https://github.com/Wawona/Wawona/actions/runs/51931011462), Wawona 80257cdb374cab0fdc85159a01be9720fe7a6c9b, Exact 04d34ceb0da93bcfb6b87556e0e6561807dfaf84, Contract 1d60412135635341837a82720fd02f6baad29656.

Pinned Git source and canonical Rust core link passed (206764ms, 202 compiler artifacts; same verified core SHA-256). Integrated cache regression passes: cold 974ms, no-op 11ms fresh, changed source 85ms rebuilt, no-op 11ms, missing receipt 99ms rebuilt, subsequent no-op 11ms. External include rejected. Existing missing/invalid cache tag and symlink tests pass. No weakened Cargo cleanup.

Actual CLI and offline generated SDK pass: CLI SHA-256 fd4d3df4ef540bb545baf994fd40290943ea1d5eb7e4f5dc739bd88ffd985641; lock SHA-256 0f183268c99c850b75a70d40e15ddb765d9ca642f9dd2c5f65ce9faaeb1b604a; tree SHA-256 3634a18dc91bd4d912fb7c3b3252ba31f6214e7a46560eaa89fc8bdf99e42b04; 221 locked packages, 50 links. Diagnostic shared Contract admission passes.

The actual generated Wawona native provider built/linked 271 compiler artifacts in 133383ms; package-copy 44ms. The resulting executable's own verifier refused `node.Head:2` and `prop.headTitle:2`, so packaging was not finalized and launch was not attempted. This is genuine CLI-versus-native-scene mismatch, not a loader or compiler refusal.

Source analysis: GTK already reads companion head_title through Surface::title, emits Frame.title, and sets GtkWindow title. The linked provider used exact_native without exact_scene_admission, intentionally omitting the existing DocumentTitle scene reader. Exact correction 7bc6b45b130f16b941ee918df5d33be271aaa3dc enables both flags exclusively for native-view providers, includes flags in build identity, and adds a dynamic host title test. The shared Contract and runtime verification gate are unchanged. Product-only retry 130bf221cdaaf4c56c1792cd4157c202d6eac47c also runs focused actual native document-title admission and dynamic title tests with those same flags.

Artifact 17906242335, 43839 bytes, ZIP SHA-256 2819ff1731d5ad2e2917d172f997fdea7e8f465917dade62f5f041d9da16fdc1; independently downloaded and all 21 extracted checksums passed. No product package, launch, GPU, remote, or compatibility claim.
