# Windows session identity reliability

Host: Windows Server 2022.
Before tree: `e17ac73c`, with local `WWN_IDENTITY_STATS` timing only.
After tree: `77f1d42a`.
Raw samples: `docs/windows-host/w256-identity-bench.json`.

## Method

The same idle scene was used for both hosts: no Wayland client, machine-session lock set, `WWN_IDENTITY_STATS=1`, three repetitions, 5 s idle after `clients.json` appeared.

- Write count: `clients.json` timestamp changes during the idle window, plus the host log `writes=` value.
- CPU interval: `GetProcessTimes` kernel plus user time over that same 5 s window.
- Render-work p99: microseconds from the start of each host loop until identity bookkeeping finishes. This excludes the later `MsgWaitForMultipleObjects` presentation wait.

The before host still published on every render loop. The after host published only when identity changed.

## Results

| Scene | Writes during 5 s | Render-work p99 | CPU interval |
| --- | --- | --- | --- |
| Before, 3 reps | 286, 295, 308 timestamp writes; log writes 322, 320, 323 | 3848, 3449, 2852 us | 15.6, 0.0, 15.6 ms |
| After, 3 reps | 1 timestamp write; log writes 1, 1, 1 | 264, 222, 221 us | 0.0, 0.0, 0.0 ms |

After the change, unchanged idle frames did not rewrite `clients.json`. The before host wrote on every counted frame.

CPU interval values sit on the 15.6 ms accounting tick. Lifetime CPU at the end of the window was 78.1, 62.5, 62.5 ms before and 46.9, 46.9, 62.5 ms after.

## Reliability checks

`cargo test -p wawona-windows-host --bin wawona-windows-host -- --test-threads=1` exited 0 with 18 tests. Those tests cover one write for an unchanged snapshot, a newer generation replacing a failed publication, bounded publication failure visible in `clients.status`, shutdown without a lost stop wake, scoped close requests, malformed and unscoped close rejection, watcher start failure fallback, and rearm failure that still delivers the next request.

`wawona-windows-gate` exited 0. The lab client committed `784x561`, pointer 17, and key 30.

Machine-session start, launch, focus, stop, and relaunch of `wawona-wayland-client` each exited 0. Status stayed `app: running` for the launched peer while an unrelated mapped client and a nonmapping sleeper were alive. Stop left those unrelated processes running. Stop waits for a fresh published generation and does not close from a stale snapshot. During that mapped idle window, `clients.json` changed because this VM still accepted short-lived extra Wayland peers. The launched window and peer stayed the same.

CSD client: `decoration-client: done frames=8 mode=client`, exit 0, buffer `512x352`.
SSD client: `decoration-client: done frames=8 mode=server`, exit 0, buffer `480x320`.

GTK launch, focus, exit, relaunch, and clipboard were not replayed. `C:\tmp\gtk-wl-build-124b\demos\gtk-demo\gtk4-demo.exe` and `C:\tmp\wwn-gtk-124-rt` are absent. Rematerializing the pinned GTK source was not practical on this VM: `meson`, `ninja`, the GTK 4.24.2 tarball, and the Wayland prefix are missing.
