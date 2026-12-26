# Verified native Linux authenticated pointer and causal Wayland CPU frame

**Scope:** actual GTK Wawona product, one authenticated loopback v2 bridge session, a private isolated real Linux WawonaCore/Smithay compositor, dedicated real xdg-shell/wl_shm client, native primary mouse button; hosted Ubuntu 24.04 x86_64 with nested Weston/Xvfb software renderer. Not physical hardware, GPU, touch, keyboard, scrolling, IME, multi-surface, general desktop window integration, or full Linux platform support.

Source Wawona candidate 1aa088c38da339c516b1a283ccd7cd41966e5a28; production source same as 338ca16c7d61a8ba8233d375ad52e83fa6389064 (actual fresh linked core and prior real stock GTK viewer). Exact framework e7abe9d7a231bafac10007bb972b05275a495d9a, Wawona shared product Contract 1d60412135635341837a82720fd02f6baad29656 plus checked diagnostic responsive-v54 patch and portable role normalization; source hashes in staged-inputs.txt. This remains an isolated convergence candidate, not merged or a claim about current development.

[Actual hosted run 52010081857](https://github.com/Wawona/Wawona/actions/runs/52010081857), job 160810162305, every step passed:
- immutable source closure / prior linked native .so verification and actual ELF/link dependencies
- actual v2 guest/client executables; exact generated product admission, package and verify
- real native selected Desktop Linux profile Start Bridge and Connect with distinct ephemeral credentials
- actual 96×64 client initial yellow→red/green/blue/white quadrants after real wl_buffer release
- before grant, native mouse click refused; no client pointer presses or releases, exact four quadrant samples
- wrong token refused; distinct explicit pointer grant via native GtkPasswordEntry/GtkButton, granted quadrants unchanged
- actual native mouse press/release → authenticated bridge → real wl_pointer events (exactly one each) → new wl_shm commit → real rendered magenta frame, all four RGB samples exactly [255,0,255]
- native Release pointer control, state read-only and magenta frame remains; subsequent actual click produces no new client button event
- Close session returns actual Machine inspector; authenticated TCP connection gone, dedicated fixture processes cleaned by trap. This is transport teardown, not hardware or general multi-surface lifecycle proof.

Measured native window 1280×900: actual fitted read-only image 1072×715 (79.44% height), active grant 1108×739 (82.11%). Strict tolerance ≤12 unchanged; the 5 original PNGs pictured color samples were independently remeasured against exact captured geometry using Pillow, 20/20 sample positions exact expected RGB. Original unmodified captures include nested desktop outer screen; crop was not used for proof.

## Original screenshots
1. pointer-before-grant.png / pointer-read-only-refused.png (actual view-only frame and refused click)
2. pointer-granted-quadrants.png (explicit native control mode with real unchanged client)
3. pointer-after-causal-magenta.png (actual causal client frame after one primary button pair)
4. pointer-revoked-magenta.png (read-only, explicit revoke)
5. pointer-session-stopped.png (actual profile inspector after Close)

Raw native interaction receipt, AT-SPI observations, actual client callbacks, guest/host logs and window geometry alongside. Actual guest log shows wl_shm copies / owned release sequence 1,2,3; host log confirms v2 Hello, owned commits 1,2,3 and WebSocket disconnection. Global protocol registration lines in logs do NOT constitute native protocol support.

## Immutable artifacts and reproducibility
- Evidence ZIP artifact 17936930814, 1,056,229 bytes, SHA256 ecda9042910b6692d981a92180b2b408378bb4d4a866b591784f5a19ac12736f; independently verified all 55 member hashes.
- Native executable archive artifact 17936582469 (retention 7 days), 36,324,880 bytes, SHA256 037785d183ecf0187022afed012164565138e6ecd41d491478b1c469bf4c006f; inner tar SHA256 dacf1fb98c0f7f998a4b59459fe7c34b04f4f4fc8995024966ae41ad973b35b7; independently verified 12 file hashes.
- Actual product app, linked core, host, guest and client executable hashes match previous actual run 52003735387 byte-for-byte. No production source fix or weaker pixel check was needed; observer now parks native cursor outside fitted image. Prior actual native proof and 41 hosted bridge/wire tests from run 52003735387 remain separate evidence.
- Portable product app SHA256 2d202bcd3f44bf4de13d3fdc9660167aa67579b6e9de9eeea4708e1ca0ace5e5 (127,298,912 bytes); linked core SHA256 4c16cc08bd29292912b58710ca0c3dae13b1270b1a61a33bfda92e90f194eb8e (17,993,608 bytes).
- Real host SHA256 16d7fbec339e956a74231389c4d0026ca24a0cdc35e27157191c428e0d93f291; guest f281d04883159083f6f8b047e762fb4ed18d84da3e7865642ea6f5a084490ba9; client 7b10dc1e8cf408936edfc5927ed3663138377880a4fa510b9c558ad590c90f6b.
- Gate command: `dbus-run-session -- bash verification/linux-exact3/run-product-profile.sh product-pointer-1280 106 1280`, with pinned hosted SDK and separate ephemeral actual bridge view/seat credentials, canonical guest/client and test state prepared by workflow. Exit 0. No credential exposed or persisted. No support promotion or extra launch before convergence.
