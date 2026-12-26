# Actual native Linux adaptive first-frame evidence, run 51955528516

[CI run](https://github.com/Wawona/Wawona/actions/runs/51955528516), job 160636879404. Orchestration c2735708467884b9f5a9ec80dfc4b5885cafc554, Exact 43483bf954c790515fd4f3caeaf82194ad38a14a, pinned shared v54 1d60412135635341837a82720fd02f6baad29656 + explicitly recorded adaptive/portable diagnostic patch. No production pin change.

Artifact 17916032573, 1203773 bytes, ZIP SHA256 ab22fa82c0dd34d4fedee6ae35a93b266ec12a643ed099e60ed275d27ba7a567. Independently downloaded, ZIP and 101 member hashes matched.

- Package, native host worker + stock GTK toolbar regression, linked core, native launch, generated GtkPicture real client preview + stop/cleanup: passed again.
- 540px actual default desktop-shell and 740px kiosk compact first frames are legible single-pane list. No narrow one-letter inspector wrapping.
- 780/1280 wide kiosk frames preserve split and truthful Mac-only copy correction, but kiosk fullscreen suppresses native header bar (thus Add/Settings missing from accessibility tree and test fails). Kiosk frames are **not** stock desktop-window interaction proof.
- Compact native AT-SPI observed Settings, Add Machine, Search machines and actual profiles. The harness failed at GtkSearchEntry wrapper's real `grabFocus()` throwing `atspi_error (1)` before typing. No product interaction verified.
- Dark profile screenshot shows actual background/text mismatch (GTK debug theme override did not change native engine palette); failed visual gate, not dark support.
- Selected vector icon remains dark on blue in the light wide frame. Must fix native semantic role; no contrast pass.
- Local provider fixture is separate, not a product profile/remote session. Prior immutable fixture evidence remains valid; no client input or physical hardware claim.

```text
101 SHA256SUMS
Linux provider cargo compile/link ms=134008 fresh=0 rebuilt=271 root_fresh=Some(false)
Linux provider package copy ms=44
Linux provider cargo compile/link ms=221 fresh=271 rebuilt=0 root_fresh=Some(true)
Linux provider package copy ms=44
Linux provider cargo compile/link ms=1496 fresh=270 rebuilt=1 root_fresh=Some(false)
Linux provider package copy ms=44
f4a17a4932af677b37363f562b4819d65f26718d2c74160b69d84369dfb77768  /home/runner/work/_temp/linux-product-out/app-IeAekw/app
7b573ac558e6d3a75b0d06cdc0c031c0e2dfa8a69f9097dd9fd6b82446fe9c4c  /home/runner/work/_temp/linux-product-out/app-IeAekw/lib/libwawona.so
{
  "mode": "fixture",
  "steps": [
    {
      "state": "actual generated GtkPicture provider frame delivered",
      "control": {
        "name": "Local CPU client preview \u00b7 input not connected",
        "role": "label",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      },
      "child": "gtk4-demo",
      "privateSessionCount": 1
    },
    {
      "action": "AT-SPI",
      "control": {
        "name": "Stop preview",
        "role": "push button",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      },
      "actualAction": "click"
    },
    {
      "state": "actual child and isolated runtime reclaimed after native view removal"
    }
  ],
  "passed": true
}
a7fa80d1491202955f3b9510432aaa0b85ca34c7fd0fb6fbda5000cd180c44b2  product-compact-540/product-first-frame.png
cc86e7ebd37c10cdf06c32a608486a82a75d96055eb918cd98a3c79bb908c971  product-compact-740/product-first-frame.png
f30ff49a1033d6174393a26968942cf9d2cf4cfd3ded8a4a96de0aec48816d15  product-wide-1280-dark/product-first-frame.png
9be36556c2a29eec9d91436843c9aaa9ef39d4ed7d545df5d3ec4de11a35275b  product-wide-1280/product-first-frame.png
dfed3b2cafc2eb221e4004ef18724f3afa5abe523dcb9c0fea941f9ee9f5b719  product-wide-780/product-first-frame.png

```

## Unmodified first frames
![product-compact-540](product-compact-540/product-first-frame.png)

![product-compact-740](product-compact-740/product-first-frame.png)

![product-wide-780](product-wide-780/product-first-frame.png)

![product-wide-1280](product-wide-1280/product-first-frame.png)

![product-wide-1280-dark](product-wide-1280-dark/product-first-frame.png)

## Archive member hashes and per-profile failure
```text
ceca6502a287f8b29561f1a6bd8a0ec037053e744a1a873b9d9c910bccd21596  evidence/adapter-core-sha.txt
15f860dd09bb62450622ae66d4a47e8e2f96499cbbbd6984b69f8f2bf2689cf5  evidence/cli-build.txt
f285a67e99ec0ad92c6db8405c0671efe6d390943c81f807d86bf375965c7174  evidence/contract-sha.txt
32ed099fc6bfec296e19f09ab54f5dfd2e2b55874d25fb98030947262cf3e5b8  evidence/core-build.json
d00aae5b86828b0a5d2e053cfd76be0c93b84aafaf5b756c84893b680426f9fa  evidence/core-build.txt
b4f0c184e401b43ace4f050d5a9b47027c7a59173ed48d39d1b34355f9fd942a  evidence/core-ldd.txt
6da3126299d001fdf6d996ee84ad374c4f3b01f3db743a4f81114a7268e3bea4  evidence/core-sha256.txt
6cc7a53c705a207236e93d19f2b3bc17433444956147bc01add8ed188ff551a2  evidence/core-symbols.txt
6ec641f92df573abeb3e4c81caac9fd2ee869ee05fae6cc709f0710d7f6e0f16  evidence/diagnostic-contract.diff
7c49d8374d1cd318b81c5f4f3c8b877243cfb9cbc5365cef6fd1c81dbaec4edb  evidence/exact-sha.txt
ccee2b6fc99e1da8d83df2d1ade4fad3d0b29a75c08c54b5afa0ec585d66bd08  evidence/fixture-build.json
d4e0579a73dd2ac54121067ffef42040dfc119db74fbcaeb39e90ed5275c99d6  evidence/fixture-bundle-sha256.txt
afc50e1ffc195bf6515f0cfc57ee10369dbb807c03b7a783244bbbc2701eca1e  evidence/fixture-check.json
4539b285506ee4d51f3f76029732bb92604d46dc4100338ef1cf113ef39beb2f  evidence/fixture-first-frame.png
124f778760e45fbcad83be96232449ee109bac40933af8c819993f4f53fa891b  evidence/fixture-inputs.txt
b766a0b8a1872ae140cb1a1de06370ac3d28c89904425ac8f15b3c1c1eba5e3f  evidence/fixture-interaction.json
3a115ce859831863b3315c46776671630b6c12c2786233ce1eed9631d93913f9  evidence/fixture-launch.log
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  evidence/fixture-verify.txt
29496f26bd465626bc2475e8d3ff1a1a5237c4cb2f998c3b7d3f2e92b819b5f6  evidence/fixture-weston.log
f55e2a6894d1dfbec3e5fcb281a8d1d729dfe04923cdfe02ca3a4e801739b3f2  evidence/fixture-xvfb.log
bfe1ff508e0be2bdcef09a9af5fc3e4558b1975d90c878c5c432bd76ab044ffd  evidence/local-gtk-client-fixture-atspi.json
4539b285506ee4d51f3f76029732bb92604d46dc4100338ef1cf113ef39beb2f  evidence/local-gtk-client-fixture.png
a07c0e3f1c693280cda14c873ffa8114c3ba7a0003ea3db2d152c6d56c352e75  evidence/local-gtk-client-stopped-atspi.json
626d1e08a80e2a96e23f12ee37ee90fe716a0b6eea5aa386a6b4a24a83cc6ea7  evidence/local-gtk-client-stopped.png
915cd17568c2d229396663a13e2c491dbcca3fbdd5445e6c346c6c6cf8b7561d  evidence/native-title-admission.txt
a85baeeff6f6ec4b0a9f48709b904c401a5d85645404de74e62f1c7ba3d50bf5  evidence/native-title-runtime.txt
657db35b4490ff901be2a489b663ed559ca9e4388422c9b27f7d1e3efccaf222  evidence/native-toolbar-runtime.txt
4f6c4bdd4fa2289d4e5330a913be4b5d3135825eb91bdcbba7505071d9a62e41  evidence/native-toolbar-spec.txt
b1347f85204e4f09a8d812db7947bd1a15cefd805ab0ea344d0e4ac3ed66003a  evidence/product-build.json
5579ffa83fc3809a526a5c0de03bc9f46de294b926267ec948273536c8085c24  evidence/product-bundle-sha256.txt
f65c0a465fa339e8d4dc3d8c70ab1c48dab9a6da30c4ae6f6cbccecfbcd7cd2d  evidence/product-check.json
4e0b8e9194c32b8be345f72d8c1d24990afa5074841ab45a809dfe92e2b9925b  evidence/product-compact-540/launch.log
5a8a12485f75ddad36c0e28ff3547384c93a9f3e0366c12bff2fde097f65176c  evidence/product-compact-540/native-toolbar-gtk.txt
42c50e6cac937b63980c1217fc0e34849bc4236127401bb5aaf6a6eccb93dfcc  evidence/product-compact-540/outer-native-window.txt
1b46d6d3e002cf25b41c72b1e06ac8debe9ceb8d25113f7b3ee8de26014eb34d  evidence/product-compact-540/outer-window-id.txt
32a65b85161675a4f415b27351fa81cddb0b5a56ac1adf58488acaef1d2eca40  evidence/product-compact-540/product-compact-540-failure-atspi.json
a7fa80d1491202955f3b9510432aaa0b85ca34c7fd0fb6fbda5000cd180c44b2  evidence/product-compact-540/product-compact-540-failure.png
051ffd9277c540707afc0143f2834506b2c4c3700e1c5caf558ed1009cd96dd5  evidence/product-compact-540/product-compact-540-interaction.json
a7fa80d1491202955f3b9510432aaa0b85ca34c7fd0fb6fbda5000cd180c44b2  evidence/product-compact-540/product-first-frame.png
32a65b85161675a4f415b27351fa81cddb0b5a56ac1adf58488acaef1d2eca40  evidence/product-compact-540/product-machines-atspi.json
a7fa80d1491202955f3b9510432aaa0b85ca34c7fd0fb6fbda5000cd180c44b2  evidence/product-compact-540/product-machines.png
5798aafb9dd9fa0d1446ac5c2371209fc057d3b4772ce86ce885d0e3b818a38b  evidence/product-compact-540/weston.log
f55e2a6894d1dfbec3e5fcb281a8d1d729dfe04923cdfe02ca3a4e801739b3f2  evidence/product-compact-540/xvfb.log
f9261b495b826da6237ad746f6c4a7b14bf2b81aab9b8befde2bf8f53d72d9da  evidence/product-compact-740/launch.log
c6ba933eac3ece2fed402427ff3f2f904b0d966db24daf08d48887893298432b  evidence/product-compact-740/outer-native-window.txt
1b46d6d3e002cf25b41c72b1e06ac8debe9ceb8d25113f7b3ee8de26014eb34d  evidence/product-compact-740/outer-window-id.txt
a4f3ca9fb2cb158a92359190d85b54c6b630dc091365fdb1a9687d9b7f911c5b  evidence/product-compact-740/product-compact-740-failure-atspi.json
cc86e7ebd37c10cdf06c32a608486a82a75d96055eb918cd98a3c79bb908c971  evidence/product-compact-740/product-compact-740-failure.png
807696f6d0dd4cfce61deb73255847673b8c79d980767b17b9f48cafaa4cbcc2  evidence/product-compact-740/product-compact-740-interaction.json
cc86e7ebd37c10cdf06c32a608486a82a75d96055eb918cd98a3c79bb908c971  evidence/product-compact-740/product-first-frame.png
a4f3ca9fb2cb158a92359190d85b54c6b630dc091365fdb1a9687d9b7f911c5b  evidence/product-compact-740/product-machines-atspi.json
cc86e7ebd37c10cdf06c32a608486a82a75d96055eb918cd98a3c79bb908c971  evidence/product-compact-740/product-machines.png
8e763c532efaba5b3b1da8fdf3a1766eaff865da223981d3a3bd6b26a632a82d  evidence/product-compact-740/weston.log
f55e2a6894d1dfbec3e5fcb281a8d1d729dfe04923cdfe02ca3a4e801739b3f2  evidence/product-compact-740/xvfb.log
4680712df55240e829db577c8e0cfec2489be056d90674b522ad99ca88d8abc3  evidence/product-ldd.txt
7c0913ea6e553a5f99aef19f6a0cb752bb13ae64fe0c75a052602f22f7643c0e  evidence/product-repeat-sha256.txt
1a23866323a21d5d9c750b1c7efb5baa1810b3b6c79abea306b3dcbc43eb77ea  evidence/product-repeat.json
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  evidence/product-verify.txt
d40e0aae7274a79bf56aeb1c5c7064636eadea5f62644fefaedcebfd4f1f891f  evidence/product-wide-1280-dark/failure-native-toolbar-add-atspi.json
f30ff49a1033d6174393a26968942cf9d2cf4cfd3ded8a4a96de0aec48816d15  evidence/product-wide-1280-dark/failure-native-toolbar-add.png
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  evidence/product-wide-1280-dark/launch.log
42c50e6cac937b63980c1217fc0e34849bc4236127401bb5aaf6a6eccb93dfcc  evidence/product-wide-1280-dark/outer-native-window.txt
1b46d6d3e002cf25b41c72b1e06ac8debe9ceb8d25113f7b3ee8de26014eb34d  evidence/product-wide-1280-dark/outer-window-id.txt
f30ff49a1033d6174393a26968942cf9d2cf4cfd3ded8a4a96de0aec48816d15  evidence/product-wide-1280-dark/product-first-frame.png
d40e0aae7274a79bf56aeb1c5c7064636eadea5f62644fefaedcebfd4f1f891f  evidence/product-wide-1280-dark/product-wide-1280-dark-failure-atspi.json
f30ff49a1033d6174393a26968942cf9d2cf4cfd3ded8a4a96de0aec48816d15  evidence/product-wide-1280-dark/product-wide-1280-dark-failure.png
369303672606591297ab9fb2110a1acea7d0d1991f82dc7bc9b92f6393305409  evidence/product-wide-1280-dark/product-wide-1280-dark-interaction.json
d6f6b01f80fd9f9fbcddbe9a28dccde4a630cd7afa3a0f80649af9629e8924a9  evidence/product-wide-1280-dark/weston.log
f55e2a6894d1dfbec3e5fcb281a8d1d729dfe04923cdfe02ca3a4e801739b3f2  evidence/product-wide-1280-dark/xvfb.log
d40e0aae7274a79bf56aeb1c5c7064636eadea5f62644fefaedcebfd4f1f891f  evidence/product-wide-1280/failure-native-toolbar-add-atspi.json
9be36556c2a29eec9d91436843c9aaa9ef39d4ed7d545df5d3ec4de11a35275b  evidence/product-wide-1280/failure-native-toolbar-add.png
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  evidence/product-wide-1280/launch.log
42c50e6cac937b63980c1217fc0e34849bc4236127401bb5aaf6a6eccb93dfcc  evidence/product-wide-1280/outer-native-window.txt
1b46d6d3e002cf25b41c72b1e06ac8debe9ceb8d25113f7b3ee8de26014eb34d  evidence/product-wide-1280/outer-window-id.txt
9be36556c2a29eec9d91436843c9aaa9ef39d4ed7d545df5d3ec4de11a35275b  evidence/product-wide-1280/product-first-frame.png
d40e0aae7274a79bf56aeb1c5c7064636eadea5f62644fefaedcebfd4f1f891f  evidence/product-wide-1280/product-wide-1280-failure-atspi.json
9be36556c2a29eec9d91436843c9aaa9ef39d4ed7d545df5d3ec4de11a35275b  evidence/product-wide-1280/product-wide-1280-failure.png
b4bbf373b4d5ffd747f83c59c9d2426a7b6ed14b77d286cc980b4fdacf9ce27d  evidence/product-wide-1280/product-wide-1280-interaction.json
819c162ac113b438ab0f52891d8f73e23f99a0bfcbbd484a044a3928ba58d316  evidence/product-wide-1280/weston.log
f55e2a6894d1dfbec3e5fcb281a8d1d729dfe04923cdfe02ca3a4e801739b3f2  evidence/product-wide-1280/xvfb.log
d40e0aae7274a79bf56aeb1c5c7064636eadea5f62644fefaedcebfd4f1f891f  evidence/product-wide-780/failure-native-toolbar-add-atspi.json
dfed3b2cafc2eb221e4004ef18724f3afa5abe523dcb9c0fea941f9ee9f5b719  evidence/product-wide-780/failure-native-toolbar-add.png
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  evidence/product-wide-780/launch.log
1bbebcb38f864de207228718b943b13a5d1a3c23bb9950b67b9db305965d051e  evidence/product-wide-780/outer-native-window.txt
1b46d6d3e002cf25b41c72b1e06ac8debe9ceb8d25113f7b3ee8de26014eb34d  evidence/product-wide-780/outer-window-id.txt
dfed3b2cafc2eb221e4004ef18724f3afa5abe523dcb9c0fea941f9ee9f5b719  evidence/product-wide-780/product-first-frame.png
d40e0aae7274a79bf56aeb1c5c7064636eadea5f62644fefaedcebfd4f1f891f  evidence/product-wide-780/product-wide-780-failure-atspi.json
dfed3b2cafc2eb221e4004ef18724f3afa5abe523dcb9c0fea941f9ee9f5b719  evidence/product-wide-780/product-wide-780-failure.png
d326ffec9c50a3811c2b821977ec1c0f1e8ef93fdec072f0daefe9a34f62cdea  evidence/product-wide-780/product-wide-780-interaction.json
97ebc063386ecddf5192271a7aa93932708f3d679e417c1ceb32c5c66782c2ab  evidence/product-wide-780/weston.log
f55e2a6894d1dfbec3e5fcb281a8d1d729dfe04923cdfe02ca3a4e801739b3f2  evidence/product-wide-780/xvfb.log
adac0a10405f42b57c6b0541bd84f8657bab9f53aa35f87a0e27c2e48059cffe  evidence/provider-invalid-cache-test.txt
239846cae36d737c40532567ef7b25ff2aec099fdaebc32e7accedbbd237b0a4  evidence/provider-recovery-test.txt
2548869fd7a7951b20135e7274341fa1dda6ca86b507cc1340aa50d464ea009f  evidence/responsive-v54.diff
30b4c4aa79c91ac45b061e40a278488e0c17e88a46e84dd54647edbadb81cc69  evidence/sdk-fetch.txt
1d0d46628827f058b076590ef1a67ad87be9ded31d0f983238d1fad6fec39b20  evidence/sdk.json
65d29383c4e2ba41f1364ab93b453da441597b40d6ae08a0b07e4f68ce517931  evidence/staged-inputs.txt
8a6c7e3df39ad367fa64a38e6c9d9afba433ef322503fc584caa611d37b97427  evidence/terminal-abi-check.txt
826e27f30ff01f85d2f99999cd695c148dc791b27b85bc06a2e54760fb35d847  evidence/terminal-abi-files.txt
3d8aab147614dd25d415189afc6a50faac0d20b246509914f08dffe8c348de76  evidence/terminal-abi-sha.txt
832fa1caa46e2c93221fad4cba847852fea26ec486f5ffd263f757bab20d5d44  evidence/toolkit.txt
--- product-compact-540/product-compact-540-interaction.json
{
  "mode": "product-compact-540",
  "steps": [],
  "error": "atspi_error:  (1)"
}
--- product-compact-740/product-compact-740-interaction.json
{
  "mode": "product-compact-740",
  "steps": [],
  "error": "atspi_error:  (1)"
}
--- product-wide-1280-dark/product-wide-1280-dark-interaction.json
{
  "mode": "product-wide-1280-dark",
  "steps": [],
  "error": "actual visible accessible control missing: native-toolbar-add"
}
--- product-wide-1280/product-wide-1280-interaction.json
{
  "mode": "product-wide-1280",
  "steps": [],
  "error": "actual visible accessible control missing: native-toolbar-add"
}
--- product-wide-780/product-wide-780-interaction.json
{
  "mode": "product-wide-780",
  "steps": [],
  "error": "actual visible accessible control missing: native-toolbar-add"
}

```
