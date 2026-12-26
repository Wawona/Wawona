# Tablet retry 003: blocked by Android System UI ANR

Source harness: c8366742cd8678ca559b62660ab5c0ac32cf7045. Same signed immutable x86_64 Wawona APK from run 51926138112, unchanged. Actual Pixel Tablet official API36 x86_64 AVD, 2560×1600, KVM with software graphics.

Run [51934752077](https://github.com/Wawona/Wawona/actions/runs/51934752077), job 160571665167: exit 1. Artifact [17907426236](https://github.com/Wawona/Wawona/actions/runs/51934752077/artifacts/17907426236), verified ZIP SHA-256 0f08bc986951702f152508e65c5eef16886daa1eb25033e2e63697fc1b879395.

APK install succeeded, activity launch returned Status: ok, topResumedActivity and ResumedActivity showed the actual Wawona package. But visible hierarchy showed Android system dialog "System UI isn't responding" instead of Machines. No verified product screenshot or interaction in this retry. Existing earlier tablet screenshot is independent and remains partial, not superseded by this failed replay.

Updated proof script permits at most twice the normal visible Android Wait button on this specific System UI dialog only, verified by package, exact dialog title, exact button resource ID and enabled clickable bounds; captures modal screenshots and XML separately, waits 15 seconds, then still requires actual product foreground labels before and after each product screenshot. It does not dismiss arbitrary permission dialogs or disable system UI. Java source test against captured hierarchy returned 1280 892; wrong title and wrong resource ID both refused. Bash syntax passed. This correction has not yet been verified on an actual tablet run.
