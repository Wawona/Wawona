# Native desktop resizing and actual Linux product interactions, 51962317949

[Run](https://github.com/Wawona/Wawona/actions/runs/51962317949), job160658150087. Wawona974e14ea0d697830dcf7d203a724ab91ec136449, Exact cbd70ecf2ded3b235052a424436fe955767d0f72, pinned shared v54 + explicit diagnostic patch. Product ZIP artifact17918453359 3160507 bytes, SHA256 0c6a201f2f1431e55c9279171631a525b8d98dd757c3297a21c28f8d38bc4544; all 128 file hashes independently matched. Core reuse ZIP artifact17918511544 4262514 bytes SHA256 77b628521b625b78230d33bed55a0d5f54d51bb6e7c32aa3aff3daac39500d73; all 5 hashes matched. Canonical reusable ELF SHA 7b573ac558e6d3a75b0d06cdc0c031c0e2dfa8a69f9097dd9fd6b82446fe9c4c.

## Gates
- **PASS actual desktop native resize:** observed actual stable 540 width, physical Weston Super+right pointer resize to 740, 780, and 1280 light/dark; exact window width independently detected from raw frame. Native stock GTK wide header gear/+ actually visible. No kiosk.
- **PASS scoped actual native AT-SPI interactions at 740:** Add→Cancel→select Desktop Linux actual compact detail→Edit→Cancel→Back→Settings→Display→Back. Real GUI screen captures below; no saved or mutated profile. Failure after returning from Settings due harness receiving null child during changed accessibility tree traversal. At 540, Add click occurred, but subsequent tree traversal null. No full interaction or keyboard pass.
- **FAIL wide accessibility:** native real titlebar controls visually present, but absent in AT-SPI tree. Do not mislabel body or physical pointer tests as accessible native titlebar proof.
- **PASS coherent dark first frame:** real private GNOME preference and GTK matching theme. Still visual issues e.g. selected icon/Start symbol contrast and compact vertically stacked body toolbar; not overall visual acceptance.
- **FAIL symbol:** actual test shows authored image has no scene ColourRoles row, despite portable vector source. Host-only fallback correction cannot prove semantic role; shared scene/media colour propagation required.
- Canonical Rust core, Exact CLI, actual package/launch, stock GtkButton/worker toolbar tests and independent native local GtkPicture client display/Stop cleanup passed. Prior verified fixture remains separate; no product remote or hardware/input claim.
- No product pin or support atlas promotion.

```text
148K	product-compact-540/product-first-frame.png
152K	product-compact-740/product-first-frame.png
172K	product-wide-1280-dark/product-first-frame.png
176K	product-wide-1280/product-first-frame.png
176K	product-wide-780/product-first-frame.png
148K	product-compact-740/product-add.png
148K	product-compact-740/product-edit.png
148K	product-compact-740/product-desktop-linux.png
144K	product-compact-740/product-settings.png
156K	product-compact-740/product-display.png
7b573ac558e6d3a75b0d06cdc0c031c0e2dfa8a69f9097dd9fd6b82446fe9c4c  libwawona.so
ee5615ed19861170b520e8731dab115a5f8a85b08798d0d122a0c1277f32afe3  build-receipt.json
826e27f30ff01f85d2f99999cd695c148dc791b27b85bc06a2e54760fb35d847  terminal-abi-files.txt
7ac93739c4cfb5ed747c76382cc78657757128b4a4fec123480ae1b23feda8c0  wawona-source-sha.txt
a58fabd6cba545e0b0fd8ddbe27dde568ae653ebdf3c5c5c43c2455310d896cf  wawona-git-tree.txt
Linux provider cargo compile/link ms=100912 fresh=0 rebuilt=271 root_fresh=Some(false)
Linux provider package copy ms=42
Linux provider cargo compile/link ms=152 fresh=271 rebuilt=0 root_fresh=Some(true)
Linux provider package copy ms=42
Linux provider cargo compile/link ms=1226 fresh=270 rebuilt=1 root_fresh=Some(false)
Linux provider package copy ms=43
673f9382bb1367777588f35350baccd410aba4b4dfbac7717bbbe188d17e00f5  product-compact-540/product-first-frame.png
5a331438742dc7e70b731a1f0e076e63ec2e49e914a43b24827cc400d91e2d86  product-compact-740/product-first-frame.png
9763dadb19438da83bb6aaf293f31e1ec1bcf2ee1c374666e51e12a8f8a6121d  product-wide-1280-dark/product-first-frame.png
d01f03cb4ecb2a4e8062f9854d63553ddc6041f78f5be8f2e717e968fc452ba4  product-wide-1280/product-first-frame.png
8fa50881a42d971573f28006063cda1532ccb6e53019b8fcde0897e757723237  product-wide-780/product-first-frame.png

```

## Unmodified first frames
![product-compact-540](product-compact-540/product-first-frame.png)

![product-compact-740](product-compact-740/product-first-frame.png)

![product-wide-780](product-wide-780/product-first-frame.png)

![product-wide-1280](product-wide-1280/product-first-frame.png)

![product-wide-1280-dark](product-wide-1280-dark/product-first-frame.png)

## Actual 740 route captures
![add](product-compact-740/product-add.png)

![edit](product-compact-740/product-edit.png)

![desktop-linux](product-compact-740/product-desktop-linux.png)

![settings](product-compact-740/product-settings.png)

![display](product-compact-740/product-display.png)

## Archive hashes, raw measured geometry, interaction receipts, failed semantic test
```text
7ac93739c4cfb5ed747c76382cc78657757128b4a4fec123480ae1b23feda8c0  evidence/adapter-core-sha.txt
5afc13175c87491ff551cbb4aa709de56347a7ab1216c17660452f9e5f9101a0  evidence/cli-build.txt
f285a67e99ec0ad92c6db8405c0671efe6d390943c81f807d86bf375965c7174  evidence/contract-sha.txt
ee5615ed19861170b520e8731dab115a5f8a85b08798d0d122a0c1277f32afe3  evidence/core-build.json
dcf14cc89266e0aa5db63de1f5a87fc85b10931f0cab55302507b4b09ee8a965  evidence/core-build.txt
6a431047f2b4e5e4ad37a044829908366272e212c6a43e8782338529ac410f30  evidence/core-ldd.txt
6da3126299d001fdf6d996ee84ad374c4f3b01f3db743a4f81114a7268e3bea4  evidence/core-sha256.txt
6cc7a53c705a207236e93d19f2b3bc17433444956147bc01add8ed188ff551a2  evidence/core-symbols.txt
8e1c03be70de2d548cb58f8ce23f2eeeaf7cb0e163184e346073b7d00ebc2866  evidence/diagnostic-contract.diff
3f697f581975a9f3b41fc6585b98e9acc6742239625e56f63e2649836e286a69  evidence/exact-sha.txt
1d3977a90641b1527342d734c61aab62cad92b1ce47d548b7d363697738aa031  evidence/fixture-build.json
bae385f1a0b45c1773d955c579f8aae0345e34ebd7e260d4a544b95b0a278173  evidence/fixture-bundle-sha256.txt
6b6b04e27b62fb6dda1625dae6943226be9ae14fa4124be174f6e96fe275db6f  evidence/fixture-check.json
4539b285506ee4d51f3f76029732bb92604d46dc4100338ef1cf113ef39beb2f  evidence/fixture-first-frame.png
124f778760e45fbcad83be96232449ee109bac40933af8c819993f4f53fa891b  evidence/fixture-inputs.txt
b766a0b8a1872ae140cb1a1de06370ac3d28c89904425ac8f15b3c1c1eba5e3f  evidence/fixture-interaction.json
c273440dbbf9b93aeaac34435e3ac41c6701101561e16762bef81eeda56ab3ec  evidence/fixture-launch.log
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  evidence/fixture-verify.txt
7f405d5a66b1cebc4037358ee154b6ca6b95531f13769fe1c89c37445583a283  evidence/fixture-weston.log
f55e2a6894d1dfbec3e5fcb281a8d1d729dfe04923cdfe02ca3a4e801739b3f2  evidence/fixture-xvfb.log
bfe1ff508e0be2bdcef09a9af5fc3e4558b1975d90c878c5c432bd76ab044ffd  evidence/local-gtk-client-fixture-atspi.json
4539b285506ee4d51f3f76029732bb92604d46dc4100338ef1cf113ef39beb2f  evidence/local-gtk-client-fixture.png
a07c0e3f1c693280cda14c873ffa8114c3ba7a0003ea3db2d152c6d56c352e75  evidence/local-gtk-client-stopped-atspi.json
626d1e08a80e2a96e23f12ee37ee90fe716a0b6eea5aa386a6b4a24a83cc6ea7  evidence/local-gtk-client-stopped.png
39b8dc3fc8b44765c8e6f1adee04c5b465e555ab791cc42d0d9e810d5b64297c  evidence/native-symbol-exit.txt
fd927dd4aa64e473f7840cbc8012484b1aeef670391c952d48cc0b866a0b1f2b  evidence/native-symbol-foreground.txt
88bf6a54ad710c516eaf6c380a35ba1480b491624c563ae427f69a48160873fa  evidence/native-title-admission.txt
3edc0eff1e31bb03d52915dc06335e1e8c8474275f6a5449abd180c3c996c4e1  evidence/native-title-runtime.txt
44d7d6ca1e2e43c70437eb9874ffb88fffcd6235f9442b1ba4142294197795df  evidence/native-toolbar-runtime.txt
9f85d1c86a44e9179028cc545df78d37ee91d844c17baa4546575caf136a8208  evidence/native-toolbar-spec.txt
b2d73df0103439f511097c1715da7b3af0f4c1d275659efff5c35e43aa1df0f8  evidence/product-build.json
c011e6d4039b6809486f73756adbb9b65d352be6b5061ba4a1b5ae68e2a713b6  evidence/product-bundle-sha256.txt
fc7a1ea649c16288c82b095dbac169109fd33e383970dd2c64ef218f4654c418  evidence/product-check.json
9cdf5ec433b76417caff73ea6e667a0ab9b7998725ad93513433b52fd8bd4297  evidence/product-compact-540/desktop-color-scheme.txt
2f76d5e7cb16b365307cb654981ed85436027e99f96e91f1b6134b162c737805  evidence/product-compact-540/launch.log
756e333df974c76f350cfa0cb5645aad385155ab637c336ceef191f3ca46ab4c  evidence/product-compact-540/native-toolbar-gtk.txt
ae6da61cc88aeba32c44db99322b9d5da11b2269c734d8fd8c1b5b9d4170743b  evidence/product-compact-540/native-window-geometry.json
9541df906b9ba9f89cf598fa0da8833ed036226760756cf4b4c0e383e09b7a7b  evidence/product-compact-540/outer-native-window.txt
1b46d6d3e002cf25b41c72b1e06ac8debe9ceb8d25113f7b3ee8de26014eb34d  evidence/product-compact-540/outer-window-id.txt
10f02e71191c42031bb41e61b74c26939ad8ea1fcf858ec7df7adedf0f1e2bc0  evidence/product-compact-540/product-compact-540-failure-atspi.json
ecbfa03d4fd40387fcf2c60997be9283f0e3100a7bb52aa5e16793458f133021  evidence/product-compact-540/product-compact-540-failure.png
11a9e92dbb6f0a476be4850c8751a904f238ae5ecdae01b6053923a8cdaecfa6  evidence/product-compact-540/product-compact-540-interaction.json
673f9382bb1367777588f35350baccd410aba4b4dfbac7717bbbe188d17e00f5  evidence/product-compact-540/product-default-window.png
673f9382bb1367777588f35350baccd410aba4b4dfbac7717bbbe188d17e00f5  evidence/product-compact-540/product-first-frame.png
53828827640624418f45e097f4bca35c0be1fd10c441e9052f523219bedc1796  evidence/product-compact-540/product-machines-atspi.json
673f9382bb1367777588f35350baccd410aba4b4dfbac7717bbbe188d17e00f5  evidence/product-compact-540/product-machines.png
dd25d58a698d15a7a372b800d2eee8b2ab28ecb03f19e7a3644f1192ea254182  evidence/product-compact-540/weston.log
f55e2a6894d1dfbec3e5fcb281a8d1d729dfe04923cdfe02ca3a4e801739b3f2  evidence/product-compact-540/xvfb.log
9cdf5ec433b76417caff73ea6e667a0ab9b7998725ad93513433b52fd8bd4297  evidence/product-compact-740/desktop-color-scheme.txt
5821f5cca62fcc165ca32ffa55c4f85b9571a628181d567c4df68a461bfc47fa  evidence/product-compact-740/launch.log
4e19b72eb486293b24d28e19ea22637977ef5692f7386975937684cf8eb661df  evidence/product-compact-740/native-window-geometry.json
9541df906b9ba9f89cf598fa0da8833ed036226760756cf4b4c0e383e09b7a7b  evidence/product-compact-740/outer-native-window.txt
1b46d6d3e002cf25b41c72b1e06ac8debe9ceb8d25113f7b3ee8de26014eb34d  evidence/product-compact-740/outer-window-id.txt
10f02e71191c42031bb41e61b74c26939ad8ea1fcf858ec7df7adedf0f1e2bc0  evidence/product-compact-740/product-add-atspi.json
9bb2215399898be21501e46718077f5859690b3720579e815751f5b2c9eb7849  evidence/product-compact-740/product-add.png
219f33357cfd0c236bc7bd9ba9a27ef1ebaff29c52b4e620b560dc51eb5717ff  evidence/product-compact-740/product-compact-740-failure-atspi.json
90a3c913a27ebe9aa39294e7de83a71686f168003f7eaf8247d7e6dea2b20a7e  evidence/product-compact-740/product-compact-740-failure.png
950e4ea98c2235a6d5703a893f4bfbed4fe6f71c89d70fbf71662a2c9c5cb4af  evidence/product-compact-740/product-compact-740-interaction.json
673f9382bb1367777588f35350baccd410aba4b4dfbac7717bbbe188d17e00f5  evidence/product-compact-740/product-default-window.png
48a62dfc96816f982ac58990581f9df8b7bb7b45d09802a2a3bf246b288040fa  evidence/product-compact-740/product-desktop-linux-atspi.json
38903bb2b75544239cb1678a8747e6296ff15b50d37de10208da59cffaaec40d  evidence/product-compact-740/product-desktop-linux.png
fab9447df2e1913f1a8beed8f39991d4df7778d6868d2fb0e55922ddafec2186  evidence/product-compact-740/product-display-atspi.json
517b4b45efd83f4c38ae899bb82ef86dec0979e2630958543528d2dc9dc6b870  evidence/product-compact-740/product-display.png
bc68a60cb76c5522002ef940d33f7f94ae20fd1bff239874671ebb871408c817  evidence/product-compact-740/product-edit-atspi.json
6bbef582450007ccb243642f0926e388a01abff6f9a8ec1ca53fd57c215fdb28  evidence/product-compact-740/product-edit.png
5a331438742dc7e70b731a1f0e076e63ec2e49e914a43b24827cc400d91e2d86  evidence/product-compact-740/product-first-frame.png
7aa9a96639c47b5096cca8ed170bfb8f1a553cb0c09a01c66f09f7ea94a48a9f  evidence/product-compact-740/product-machines-atspi.json
5a331438742dc7e70b731a1f0e076e63ec2e49e914a43b24827cc400d91e2d86  evidence/product-compact-740/product-machines.png
219f33357cfd0c236bc7bd9ba9a27ef1ebaff29c52b4e620b560dc51eb5717ff  evidence/product-compact-740/product-settings-atspi.json
90a3c913a27ebe9aa39294e7de83a71686f168003f7eaf8247d7e6dea2b20a7e  evidence/product-compact-740/product-settings.png
a547178a9736469de33cbbaaec8aaf0929062ffb921a214e87135b10a9f33f47  evidence/product-compact-740/weston.log
f55e2a6894d1dfbec3e5fcb281a8d1d729dfe04923cdfe02ca3a4e801739b3f2  evidence/product-compact-740/xvfb.log
f6ccc16f1704dd49d0ecab43d6e9ef3471588e51d1db1a7038eee3611671083f  evidence/product-ldd.txt
39ae4fc6ef66be2b2169c0fdefac7f6cadb90aceaacb1287b6a3a7d02a6222a3  evidence/product-repeat-sha256.txt
cbefd9e6ba42114fee62c326d159b9027700fb4b3072753ba826a0c7f78400d9  evidence/product-repeat.json
e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855  evidence/product-verify.txt
1daa5c5088f8d2b7ab6fb1815b401d36398fd42dada4b789dce4780a84729919  evidence/product-wide-1280-dark/desktop-color-scheme.txt
f18527501bdd01f81c4874e01ff979c4ddbe81d5b167ddd42eb8c005bfc5c612  evidence/product-wide-1280-dark/failure-native-toolbar-add-atspi.json
9763dadb19438da83bb6aaf293f31e1ec1bcf2ee1c374666e51e12a8f8a6121d  evidence/product-wide-1280-dark/failure-native-toolbar-add.png
d8a850f3f61cd365fcd164b3d693256ab2e7a9e3a6ac966e4f8d0361feb38080  evidence/product-wide-1280-dark/launch.log
6aa93b0c12b2bb224f2356b940d77a9950100827ffcb5760fdb07feebc2d3f1a  evidence/product-wide-1280-dark/native-window-geometry.json
9541df906b9ba9f89cf598fa0da8833ed036226760756cf4b4c0e383e09b7a7b  evidence/product-wide-1280-dark/outer-native-window.txt
1b46d6d3e002cf25b41c72b1e06ac8debe9ceb8d25113f7b3ee8de26014eb34d  evidence/product-wide-1280-dark/outer-window-id.txt
7eeaf5ad11e73e2525b420213d23acc8cb9ddde94ae2761d95fb6457cedb0368  evidence/product-wide-1280-dark/product-default-window.png
9763dadb19438da83bb6aaf293f31e1ec1bcf2ee1c374666e51e12a8f8a6121d  evidence/product-wide-1280-dark/product-first-frame.png
f18527501bdd01f81c4874e01ff979c4ddbe81d5b167ddd42eb8c005bfc5c612  evidence/product-wide-1280-dark/product-wide-1280-dark-failure-atspi.json
9763dadb19438da83bb6aaf293f31e1ec1bcf2ee1c374666e51e12a8f8a6121d  evidence/product-wide-1280-dark/product-wide-1280-dark-failure.png
369303672606591297ab9fb2110a1acea7d0d1991f82dc7bc9b92f6393305409  evidence/product-wide-1280-dark/product-wide-1280-dark-interaction.json
2720a7ccbad063b126f22a3d62cb70b346605e3869f419193a7b861015e01508  evidence/product-wide-1280-dark/weston.log
f55e2a6894d1dfbec3e5fcb281a8d1d729dfe04923cdfe02ca3a4e801739b3f2  evidence/product-wide-1280-dark/xvfb.log
9cdf5ec433b76417caff73ea6e667a0ab9b7998725ad93513433b52fd8bd4297  evidence/product-wide-1280/desktop-color-scheme.txt
f18527501bdd01f81c4874e01ff979c4ddbe81d5b167ddd42eb8c005bfc5c612  evidence/product-wide-1280/failure-native-toolbar-add-atspi.json
d01f03cb4ecb2a4e8062f9854d63553ddc6041f78f5be8f2e717e968fc452ba4  evidence/product-wide-1280/failure-native-toolbar-add.png
7214338b8e6810a8c11c118d5eb6aae566645b55460a6a33cab6a12af851817d  evidence/product-wide-1280/launch.log
3e4973d1cd18f5acfcc40233b5f82deb3cc05b7ae8d02dd4a89e126761cb61d6  evidence/product-wide-1280/native-window-geometry.json
9541df906b9ba9f89cf598fa0da8833ed036226760756cf4b4c0e383e09b7a7b  evidence/product-wide-1280/outer-native-window.txt
1b46d6d3e002cf25b41c72b1e06ac8debe9ceb8d25113f7b3ee8de26014eb34d  evidence/product-wide-1280/outer-window-id.txt
1c874ffe47d606681b62f3fc75c98852803c6f5cdb7171b6bc85609aae263e7d  evidence/product-wide-1280/product-default-window.png
d01f03cb4ecb2a4e8062f9854d63553ddc6041f78f5be8f2e717e968fc452ba4  evidence/product-wide-1280/product-first-frame.png
f18527501bdd01f81c4874e01ff979c4ddbe81d5b167ddd42eb8c005bfc5c612  evidence/product-wide-1280/product-wide-1280-failure-atspi.json
d01f03cb4ecb2a4e8062f9854d63553ddc6041f78f5be8f2e717e968fc452ba4  evidence/product-wide-1280/product-wide-1280-failure.png
b4bbf373b4d5ffd747f83c59c9d2426a7b6ed14b77d286cc980b4fdacf9ce27d  evidence/product-wide-1280/product-wide-1280-interaction.json
1c622c34fdba8f74d941daa12ddb75a02db1672fc2261e96e29f1e41a50cc447  evidence/product-wide-1280/weston.log
f55e2a6894d1dfbec3e5fcb281a8d1d729dfe04923cdfe02ca3a4e801739b3f2  evidence/product-wide-1280/xvfb.log
9cdf5ec433b76417caff73ea6e667a0ab9b7998725ad93513433b52fd8bd4297  evidence/product-wide-780/desktop-color-scheme.txt
f18527501bdd01f81c4874e01ff979c4ddbe81d5b167ddd42eb8c005bfc5c612  evidence/product-wide-780/failure-native-toolbar-add-atspi.json
8fa50881a42d971573f28006063cda1532ccb6e53019b8fcde0897e757723237  evidence/product-wide-780/failure-native-toolbar-add.png
ed3cb7c09dead09d6ef48de95cb9f280c27dab24be5ea9f0e6792ae28c924a25  evidence/product-wide-780/launch.log
ff7cd3bde83079497775baaaa44f1e7cb5f95d1a16dd0fd5728afecd6ab9eeae  evidence/product-wide-780/native-window-geometry.json
9541df906b9ba9f89cf598fa0da8833ed036226760756cf4b4c0e383e09b7a7b  evidence/product-wide-780/outer-native-window.txt
1b46d6d3e002cf25b41c72b1e06ac8debe9ceb8d25113f7b3ee8de26014eb34d  evidence/product-wide-780/outer-window-id.txt
673f9382bb1367777588f35350baccd410aba4b4dfbac7717bbbe188d17e00f5  evidence/product-wide-780/product-default-window.png
8fa50881a42d971573f28006063cda1532ccb6e53019b8fcde0897e757723237  evidence/product-wide-780/product-first-frame.png
f18527501bdd01f81c4874e01ff979c4ddbe81d5b167ddd42eb8c005bfc5c612  evidence/product-wide-780/product-wide-780-failure-atspi.json
8fa50881a42d971573f28006063cda1532ccb6e53019b8fcde0897e757723237  evidence/product-wide-780/product-wide-780-failure.png
d326ffec9c50a3811c2b821977ec1c0f1e8ef93fdec072f0daefe9a34f62cdea  evidence/product-wide-780/product-wide-780-interaction.json
a4ada0689e803c1ef719d016f1d0eb89ce66f28aa23f0f4a922f4b4f98f6a547  evidence/product-wide-780/weston.log
f55e2a6894d1dfbec3e5fcb281a8d1d729dfe04923cdfe02ca3a4e801739b3f2  evidence/product-wide-780/xvfb.log
6b85453cfff4281b18613fed3338083d64f9abcb8c67f40ba95aee7b16cc320b  evidence/provider-invalid-cache-test.txt
36e3e4514db23359ffd244b3fe6460472b35e1b8ae00b07c5d831c8f5f387b89  evidence/provider-recovery-test.txt
9a0453405beef3a5792c89b88d01d61d003bacf6ca4d6bdc2758b13833e58d43  evidence/responsive-v54.diff
cf6aa0ca76273c18ab5d0cc354cda2b524899e8e6174dfec2e30428e180aa257  evidence/sdk-fetch.txt
d17c207247dd70c0c94a5cfecaa0c164af0beecd4f943befa1a670f2265fa919  evidence/sdk.json
1025524f686874e2e7f538c181bc984c4f28f0a117aa051b2d03c9471ee19bd5  evidence/staged-inputs.txt
8a6c7e3df39ad367fa64a38e6c9d9afba433ef322503fc584caa611d37b97427  evidence/terminal-abi-check.txt
826e27f30ff01f85d2f99999cd695c148dc791b27b85bc06a2e54760fb35d847  evidence/terminal-abi-files.txt
3d8aab147614dd25d415189afc6a50faac0d20b246509914f08dffe8c348de76  evidence/terminal-abi-sha.txt
832fa1caa46e2c93221fad4cba847852fea26ec486f5ffd263f757bab20d5d44  evidence/toolkit.txt
{
  "profile": "product-compact-540",
  "method": "Weston desktop-shell Super+right-button real resize",
  "before": {
    "left": 677,
    "right": 1217,
    "width": 540,
    "top": 618,
    "screenWidth": 2048,
    "screenHeight": 1200,
    "supportingRows": 161
  },
  "after": {
    "left": 677,
    "right": 1217,
    "width": 540,
    "top": 618,
    "screenWidth": 2048,
    "screenHeight": 1200,
    "supportingRows": 161
  }
}
{
  "mode": "product-compact-540",
  "steps": [
    {
      "action": "AT-SPI",
      "control": {
        "name": "Add Machine",
        "role": "push button",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      },
      "actualAction": "click"
    }
  ],
  "error": "'NoneType' object has no attribute 'getState'"
}
{
  "profile": "product-compact-740",
  "method": "Weston desktop-shell Super+right-button real resize",
  "before": {
    "left": 677,
    "right": 1217,
    "width": 540,
    "top": 618,
    "screenWidth": 2048,
    "screenHeight": 1200,
    "supportingRows": 161
  },
  "after": {
    "left": 677,
    "right": 1417,
    "width": 740,
    "top": 612,
    "screenWidth": 2048,
    "screenHeight": 1200,
    "supportingRows": 149
  }
}
{
  "mode": "product-compact-740",
  "steps": [
    {
      "action": "AT-SPI",
      "control": {
        "name": "Add Machine",
        "role": "push button",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      },
      "actualAction": "click"
    },
    {
      "action": "AT-SPI",
      "control": {
        "name": "Cancel",
        "role": "push button",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      },
      "actualAction": "click"
    },
    {
      "action": "AT-SPI",
      "control": {
        "name": "Desktop Linux, pairing helper \u00b7 bridge, No open session",
        "role": "push button",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      },
      "actualAction": "click"
    },
    {
      "state": "actual selected machine",
      "presentation": "compact-detail",
      "control": {
        "name": "Desktop Linux",
        "role": "label",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      }
    },
    {
      "action": "AT-SPI",
      "control": {
        "name": "Edit machine",
        "role": "push button",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      },
      "actualAction": "click"
    },
    {
      "action": "AT-SPI",
      "control": {
        "name": "Cancel",
        "role": "push button",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      },
      "actualAction": "click"
    },
    {
      "action": "AT-SPI",
      "control": {
        "name": "Back",
        "role": "push button",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      },
      "actualAction": "click"
    },
    {
      "action": "AT-SPI",
      "control": {
        "name": "Settings",
        "role": "push button",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      },
      "actualAction": "click"
    },
    {
      "state": "actual Settings catalog",
      "control": {
        "name": "Display",
        "role": "push button",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      }
    },
    {
      "action": "AT-SPI",
      "control": {
        "name": "Display",
        "role": "push button",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      },
      "actualAction": "click"
    },
    {
      "action": "AT-SPI",
      "control": {
        "name": "Back",
        "role": "push button",
        "description": "",
        "visible": true,
        "showing": true,
        "enabled": false
      },
      "actualAction": "click"
    }
  ],
  "error": "'NoneType' object has no attribute 'getState'"
}
{
  "profile": "product-wide-1280-dark",
  "method": "Weston desktop-shell Super+right-button real resize",
  "before": {
    "left": 677,
    "right": 1217,
    "width": 540,
    "top": 617,
    "screenWidth": 2048,
    "screenHeight": 1200,
    "supportingRows": 162
  },
  "after": {
    "left": 677,
    "right": 1957,
    "width": 1280,
    "top": 610,
    "screenWidth": 2048,
    "screenHeight": 1200,
    "supportingRows": 7
  }
}
{
  "mode": "product-wide-1280-dark",
  "steps": [],
  "error": "actual visible accessible control missing: native-toolbar-add"
}
{
  "profile": "product-wide-1280",
  "method": "Weston desktop-shell Super+right-button real resize",
  "before": {
    "left": 677,
    "right": 1217,
    "width": 540,
    "top": 618,
    "screenWidth": 2048,
    "screenHeight": 1200,
    "supportingRows": 161
  },
  "after": {
    "left": 677,
    "right": 1957,
    "width": 1280,
    "top": 646,
    "screenWidth": 2048,
    "screenHeight": 1200,
    "supportingRows": 6
  }
}
{
  "mode": "product-wide-1280",
  "steps": [],
  "error": "actual visible accessible control missing: native-toolbar-add"
}
{
  "profile": "product-wide-780",
  "method": "Weston desktop-shell Super+right-button real resize",
  "before": {
    "left": 677,
    "right": 1217,
    "width": 540,
    "top": 618,
    "screenWidth": 2048,
    "screenHeight": 1200,
    "supportingRows": 161
  },
  "after": {
    "left": 677,
    "right": 1457,
    "width": 780,
    "top": 646,
    "screenWidth": 2048,
    "screenHeight": 1200,
    "supportingRows": 6
  }
}
{
  "mode": "product-wide-780",
  "steps": [],
  "error": "actual visible accessible control missing: native-toolbar-add"
}
    |
173 -     Submit(Target, u64),
173 +     Submit(Target, ()),
    |

warning: `exact-linux` (lib test) generated 1 warning
    Finished `test` profile [unoptimized] target(s) in 0.22s
     Running unittests src/lib.rs (target/debug/build/exact-linux/5b7b03ac12a5c857/out/exact_linux-5b7b03ac12a5c857)

running 1 test

thread 'desktop::worker::seeded_symbol_foreground_resolves_actual_authored_accent_role' (14290) panicked at host/linux/src/desktop/worker.rs:109:70:
called `Option::unwrap()` on a `None` value
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test desktop::worker::seeded_symbol_foreground_resolves_actual_authored_accent_role ... FAILED

failures:

failures:
    desktop::worker::seeded_symbol_foreground_resolves_actual_authored_accent_role

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 201 filtered out; finished in 0.01s

error: test failed, to rerun pass `-p exact-linux --lib`

```
