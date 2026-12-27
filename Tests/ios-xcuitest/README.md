# Local simulator lane

Use a dedicated booted simulator with a unique remote machine already configured.
Build the simulator product from the adjacent Exact checkout and the pinned Wawona contract.
Set WWN_APP to the canonical simulator bundle if it lives elsewhere.

    WWN_PROFILE="Remote Linux" WWN_OUTPUT_DIR=/tmp/apple-proof scripts/run_ios_xcuitest.sh "$UDID" iphone

Repeat with the tablet UDID and ipad. Use a simulator-accessible output parent.
Runs require a real socket per Start and unlink after each Stop. Test the center
of each saved screenshot with absolute error at most 2 per channel for red
(235,52,52), green (40,200,90), blue (45,110,245) and purple (165,75,225).
The local fixture connects directly to the simulator socket. It does not
establish remote transport, physical device operation or cancellation.

The drag must complete on one contact before green. Separate barriers bracket
a tap in the calculated unused strip and a pinch. The pinch requires two
overlapping wire IDs, each with motion and release. A cancel fails the gesture.
Blue requires a changed landscape configure acknowledged by xdg_surface.
Each submitted buffer must be released exactly once before disconnect.
Run `python3 -B -m unittest -v test_handshake` here for the predicate tests.
These tests alone establish no live product session.

Historical 037 used the original profile and looser test assertions. Verify
its unchanged PNG and client logs from docs/evidence/exact3-037 with
`shasum -a 256 -c SHA256SUMS`. Keep new runs separate.
