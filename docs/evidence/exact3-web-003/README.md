# Web viewer wording and capability correction

The real [product run 51814605372](https://github.com/Wawona/Wawona/actions/runs/51814605372)
tested the isolated immutable source `73827c7f7820164e54e3b749538b2a40c7c4fd8e`
with Exact `0be9b7aa70e4313a5b7e77402a4897b6b3cb431f` and restored the
pinned compiler from cache. All three transport jobs, actual product
Contract admission, publication and actual browser smoke passed for all
three engines and both viewport profiles. The previous v44 merge
admission remained red; this evidence does not assert integration with v45.

Desktop Web no longer tells the visitor to connect to a Mac, falsely
advertises a new native window or decorations, or claims starting a bridge
before an authenticated connection. Both compact and desktop layouts
use the same truthful "Open viewer" action. The browser regression asserts
actual rendered copy and independently confirms previous interaction checks.

Original [desktop](chromium-product-desktop-detail.png) and
[phone](chromium-product-phone-detail.png) screenshots were inspected;
the [manifest](manifest.json) lists all 42 artifact hashes, recomputed
from exactly downloaded bytes. Neither these captures nor the
[full product artifact](https://github.com/Wawona/Wawona/actions/runs/51814605372/artifacts/17859104360)
prove physical device support, complete accessibility, Wayland client
pixels or authenticated seat input.
