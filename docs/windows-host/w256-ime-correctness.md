# W256 IME input correctness and privacy

Windows Server 2022. Microsoft Japanese IME, layout 0411, TIP `0411:{03B5835F-F03C-411B-9CE2-AA23E1171E36}{A76C93D9-5523-4E90-AAFA-4DB112F9AC76}`. Host and lab clients built in `C:\tmp\wawona-w256-015`. This proof is from the tree that continues `83286a00b8c88c0c47caa990c44adc6f64401685`.

Production host logs keep aggregate IME metadata only. They do not record typed text, surrounding text, or `U+` code points. The lab text-input client records synthetic test strings so the assertions below can be checked. Those client records are not production logs.

## Commands

```text
cargo build -p wawona-windows-host --bins --target-dir C:\tmp\wawona-w256-015
cargo test -p wawona-windows-host --bin wawona-windows-host --target-dir C:\tmp\wawona-w256-015 --offline -- --test-threads=1
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-ime-correct.ps1
$env:WAWONA_GATE_ARTIFACTS = "C:\tmp\w256-ime-gate"
C:\tmp\wawona-w256-015\debug\wawona-windows-gate.exe
powershell -NoProfile -ExecutionPolicy Bypass -File C:\tmp\w256-id-deco.ps1
C:\tmp\wawona-w256-015\debug\wawona-machine-session.exe start --id ime-correct --decoration ssd --runtime C:\tmp\w256-ime-session-rt --display wayland-ime-session --host C:\tmp\wawona-w256-015\debug\wawona-windows-host.exe
C:\tmp\wawona-w256-015\debug\wawona-machine-session.exe status --id ime-correct
C:\tmp\wawona-w256-015\debug\wawona-machine-session.exe stop --id ime-correct
```

The IME script focuses the lab window, switches that window to the Japanese layout, and sends the same physical keys a user would type. Non-BMP coverage uses `SendMessageW` of a surrogate pair after `WM_IME_STARTCOMPOSITION`. That injection is lab-only. It is not a GTK result and not a claim that the Japanese IME itself produced the non-BMP character.

## Assertions

`C:\tmp\w256-ime-correct.ps1` exited 0 and printed `IME_CORRECT_OK`.

- Japanese preedit reached the lab client. After `n` `i`, status `preedit` length was 1. The candidate window was visible.
- Escape cancelled composition. Preedit cleared, committed stayed empty, and composed keys stayed with the IME (`keys=0`).
- `n` `i` `h` `o` `n`, Space, Enter committed a 2-character result and cleared preedit.
- Lab surrogate injection committed one non-BMP character. The committed string grew and ended with that character.
- English layout `A` did not change the committed string. The client received one key press and one key release.
- After IME cancel, Shift press and release reached the client once each. Modifier state rose and returned to 0.
- Two text-input clients stayed independent. Client B committed its own IME text. Client A kept its previous commit. Focusing B cancelled A's preedit and did not commit A's composition into B. Shift release after that focus switch reached B.
- A client started with `WWN_TEXT_NO_ENABLE=1` stayed disabled and received no preedit or commit.
- A non-text `wawona-wayland-client` focus did not commit into either text client.
- Destroying client A during preedit exited A and left the host alive. Client B still accepted a later IME commit.
- Host log checks: no `U+`, no `text_input commit:` text, no `text_input preedit:` text, no `codes=`, aggregate `ime commit chars=` and `text_input commit chars=` present, and none of the synthetic lab strings present.

Unit tests: 21 passed, including `utf16_decodes_bmp_and_surrogate_pair`, `utf16_rejects_unpaired_and_malformed_surrogates`, `char_path_holds_high_surrogate_until_pair`, and `desktop::layout_tests::us_layout_letters_and_return_map_to_evdev`.

`wawona-windows-gate` printed `wawona-windows-gate: pass`. Client status `key=30`.

CSD decoration client: `done frames=8 mode=client`, exit 0, buffer `512x352`.
SSD decoration client: `done frames=8 mode=server`, exit 0, buffer `480x320`.

Machine session `ime-correct` started `state=running`, status stayed `running`, and stop returned `state=stopped`. All three commands exited 0.

## Sanitized host metadata

```text
[wawona-windows-host] ime attach hwnd=590416 himc_ok=true
[wawona-windows-host] ime preedit chars=1
[wawona-windows-host] ime cancel chars=0
[wawona-windows-host] ime preedit chars=3
[wawona-windows-host] ime commit chars=2
[wawona-windows-host] ime commit chars=1
2026-12-24 10:41:31 [INPUT] text_input commit chars=2
2026-12-24 10:41:31 [INPUT] text_input preedit chars=0
```

## Lab client synthetic records

These lines are from the lab client status for the synthetic key sequence, not from the host log.

```text
preedit length 1 after n i
cancel cleared preedit
committed length 2 after nihon conversion
non-BMP lab commit length grew by 1
plain A left committed unchanged
```

## GTK

Real GTK IME was not run. `C:\tmp\gtk-wl-build-124b\demos\gtk-demo\gtk4-demo.exe` and `C:\tmp\wwn-gtk-124-rt` are absent. The lab text-input-v3 client is not a GTK test.

![Japanese IME candidate window on the Windows text-input client](windows-ime-candidate.png)

![Text-input client after a multi-character Japanese IME commit](windows-ime-commit-multi.png)
