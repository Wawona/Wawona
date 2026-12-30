# SHM tip client

Wire-protocol SHM client work is deferred. The tip host proves Metal present
via `wwn_tip_inject_test_pattern` (and synthesizes the tip checker when a
client completes create_buffer without an SCM_RIGHTS pool fd).

Product clients should use `WWNCore*` / weston-simple-shm against the Nix
product compositor once `wawona-tvos-app-sim` / `wawona-visionos-app-sim` are
built.
