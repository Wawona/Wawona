import Foundation

func rejected(_ result: Result<Void, WWNShmReject>, _ err: WWNShmReject) -> Bool {
    if case .failure(let got) = result { return got == err }
    return false
}
func check(_ name: String, _ ok: Bool) {
    if ok {
        print("PASS \(name)")
    } else {
        print("FAIL \(name)")
        fputs("FAIL \(name)\n", stderr)
        exit(1)
    }
}

func frame(_ w: Int, _ h: Int, scale: Int = 1) -> (Data, Int, Int, Int) {
    let stride = w * 4
    return (Data(count: stride * h), w, h, stride)
}

let s = WWNPresentScheduler()
s.noteNativeGeometry(width: 400, height: 300, backingScale: 2)
let first = frame(100, 80)
_ = s.submit(bytes: first.0, width: 100, height: 80, stride: first.3, format: 0, bufferScale: 1)
s.uploadBarrier = { s.noteNativeGeometry(width: 120, height: 90, backingScale: 2) }
guard case .upload(let pending, _)? = s.begin() else { fatalError("no upload") }
s.runUploadBarrier()
s.commitUpload(pending)
check("Q-T01", s.native.widthPoints == 120 && s.native.generation == 2)
let snap1 = s.snapshot()
check("Q-T01-render", snap1.drawableWidth == 240 && snap1.geometryGeneration == 2)

let s2 = WWNPresentScheduler()
let early = frame(40, 20)
_ = s2.submit(bytes: early.0, width: 40, height: 20, stride: early.3, format: 0, bufferScale: 1)
guard case .upload? = s2.begin() else { fatalError("upload2") }
s2.noteNativeGeometry(width: 50, height: 40, backingScale: 2)
check("Q-T02-during", s2.surface == nil && s2.native.widthPoints == 50)
var uploaded = WWNSurfaceState(
    bufferWidth: 40, bufferHeight: 20, stride: 160, format: 0, bufferScale: 1, byteCount: 160 * 20, generation: 0
)
s2.commitUpload(uploaded)
check("Q-T02-keeps", s2.finishBusy() && s2.snapshot().drawableWidth == 100)

let s3 = WWNPresentScheduler()
s3.noteNativeGeometry(width: 10, height: 10, backingScale: 1)
_ = s3.submit(bytes: frame(8, 8).0, width: 8, height: 8, stride: 32, format: 0, bufferScale: 1)
_ = s3.begin()
s3.commitUpload(WWNSurfaceState(
    bufferWidth: 8, bufferHeight: 8, stride: 32, format: 0, bufferScale: 1, byteCount: 256, generation: 0
))
let inflight = s3.snapshot()
s3.noteSubmitted(inflight)
_ = s3.submit(bytes: frame(9, 9).0, width: 9, height: 9, stride: 36, format: 0, bufferScale: 1)
s3.noteCompleted(ok: true, snap: inflight)
check("Q-T03", s3.finishBusy())
if case .upload(let next, _)? = s3.begin() {
    check("Q-T03-frame", next.bufferWidth == 9)
} else { check("Q-T03-frame", false) }

let s4 = WWNPresentScheduler()
s4.noteNativeGeometry(width: 30, height: 30, backingScale: 1)
_ = s4.submit(bytes: frame(4, 4).0, width: 4, height: 4, stride: 16, format: 0, bufferScale: 1)
_ = s4.begin()
s4.commitUpload(WWNSurfaceState(
    bufferWidth: 4, bufferHeight: 4, stride: 16, format: 0, bufferScale: 1, byteCount: 64, generation: 0
))
let token = s4.failAcquire()
check("Q-T04", token != nil && s4.retryStillValid(token!) && s4.acquireFailures == 1)
check("Q-T13", { s4.close(); return !s4.retryStillValid(token!) }())

let s5 = WWNPresentScheduler()
s5.noteNativeGeometry(width: 20, height: 20, backingScale: 1)
_ = s5.submit(bytes: frame(4, 4).0, width: 4, height: 4, stride: 16, format: 0, bufferScale: 1)
_ = s5.begin()
uploaded = WWNSurfaceState(
    bufferWidth: 4, bufferHeight: 4, stride: 16, format: 0, bufferScale: 1, byteCount: 64, generation: 0
)
s5.commitUpload(uploaded)
check("Q-T05", s5.surface?.bufferWidth == 4 && !s5.closed && s5.submitted == 0 && s5.finishBusy())

let s6 = WWNPresentScheduler()
let bad = s6.snapshot()
s6.noteCompleted(ok: false, snap: bad)
check("Q-T06", s6.completedError == 1 && s6.completedOK == 0 && !s6.finishBusy())

let s7 = WWNPresentScheduler()
check("Q-T07", rejected(s7.submit(bytes: Data(), width: 0, height: 4, stride: 16, format: 0, bufferScale: 1), .nonPositive))
check("Q-T08", rejected(s7.submit(bytes: Data(count: 8), width: 4, height: 1, stride: 4, format: 0, bufferScale: 1), .stride))
check("Q-T09", rejected(s7.submit(bytes: Data(count: 4), width: 2, height: 2, stride: 8, format: 0, bufferScale: 1), .truncated))
check("Q-T09-empty", rejected(s7.submit(bytes: Data(), width: 2, height: 2, stride: 8, format: 0, bufferScale: 1), .truncated))
check("Q-T07-xrgb", { if case .success = s7.submit(bytes: Data(count: 16), width: 2, height: 2, stride: 8, format: 1, bufferScale: 1) { return true }; return false }())

check("Q-T10", wwnDestinationPixels(bufferPixels: 348, bufferScale: 1, nativeScale: 2) == 696)
check("Q-T11", wwnDestinationPixels(bufferPixels: 696, bufferScale: 2, nativeScale: 2) == 696)
let uv = wwnSampleUV(fragmentX: 0.5, fragmentY: 0.5, destW: 2, destH: 2)
check("Q-T12", uv.0 == 0.25 && uv.1 == 0.25)
let shifted = (0.5 + 0.5) / 2
check("Q-T12-not-half", uv.0 != Float(shifted))

let s14 = WWNPresentScheduler()
_ = s14.submit(bytes: frame(20, 10).0, width: 20, height: 10, stride: 80, format: 0, bufferScale: 1)
if case .upload(let f, _)? = s14.begin() { s14.commitUpload(f) }
s14.noteNativeGeometry(width: 8, height: 8, backingScale: 1)
check("Q-T14", s14.finishBusy())
if case .redraw? = s14.begin() {
    let snap = s14.snapshot()
    check("Q-T14-clip", snap.destWidth == 20 && snap.drawableWidth == 8)
} else { check("Q-T14-clip", false) }

let s15 = WWNPresentScheduler()
_ = s15.submit(bytes: frame(20, 10).0, width: 20, height: 10, stride: 80, format: 0, bufferScale: 1)
if case .upload(let f, _)? = s15.begin() { s15.commitUpload(f) }
s15.noteNativeGeometry(width: 800, height: 600, backingScale: 2)
_ = s15.begin()
let full = s15.snapshot()
check("Q-T15", full.destWidth == 40 && full.drawableWidth == 1600)

let s16 = WWNPresentScheduler()
_ = s16.submit(bytes: frame(2, 2).0, width: 2, height: 2, stride: 8, format: 0, bufferScale: 1)
_ = s16.submit(bytes: frame(3, 3).0, width: 3, height: 3, stride: 12, format: 0, bufferScale: 1)
check("Q-T16", s16.superseded == 1 && s16.received == 2)
if case .upload(let only, _)? = s16.begin() {
    check("Q-T16-latest", only.bufferWidth == 3 && s16.begin() == nil)
} else { check("Q-T16-latest", false) }

let a = WWNPresentScheduler()
let b = WWNPresentScheduler()
a.noteNativeGeometry(width: 11, height: 11, backingScale: 1)
b.noteNativeGeometry(width: 22, height: 22, backingScale: 1)
check("Q-T17", a.native.generation == 1 && b.native.widthPoints == 22 && a.native.widthPoints == 11)

let s18 = WWNPresentScheduler()
let snap18 = s18.snapshot()
s18.noteSubmitted(snap18)
check("Q-T18", s18.submitted == 1 && s18.displayed == 0 && s18.completedOK == 0)
s18.noteDisplayed(snap: snap18, ms: 5)
check("Q-T18-shown", s18.displayed == 1 && s18.lastDisplayedMs == 5)

let u01 = WWNPresentScheduler()
u01.noteNativeGeometry(width: 10, height: 10, backingScale: 1)
_ = u01.submit(bytes: frame(4, 4).0, width: 4, height: 4, stride: 16, format: 0, bufferScale: 1, contentSeq: 11)
guard case .upload(let held, _)? = u01.begin() else { fatalError("u01") }
_ = u01.submit(bytes: frame(5, 5).0, width: 5, height: 5, stride: 20, format: 0, bufferScale: 1, contentSeq: 22)
u01.commitUpload(held)
check("U01", u01.snapshot().contentSeq == 11 && held.contentSeq == 11)
check("U02-zero", !wwnPresentationConfirmed(0))
check("U02-nan", !wwnPresentationConfirmed(Double.nan))
check("U02-real", wwnPresentationConfirmed(1.25))
check("U04", rejected(
    WWNPresentScheduler().submit(bytes: Data(count: 4), width: 8, height: 8, stride: 32, format: 0, bufferScale: 1),
    .truncated
))

let session = WWNRootlessSession()
let coreToken = UnsafeMutableRawPointer(bitPattern: 0x10)!
session.begin(coreToken)
let gen = session.currentGeneration()
var seen = false
_ = session.withCore(generation: gen) { core in seen = core == coreToken }
check("U03-live", seen)
session.end()
var afterEnd = false
_ = session.withCore(generation: gen) { _ in afterEnd = true }
check("U03-dead", !afterEnd && session.withCurrent { _ in true } == nil)
session.begin(coreToken)
check("U03-restart", session.withCore(generation: gen) { _ in true } == nil)
check("U03-new", session.withCore(generation: session.currentGeneration()) { _ in true } == true)
check("U04-short", rejected(
    WWNPresentScheduler().submit(bytes: Data(count: 4), width: 8, height: 8, stride: 32, format: 0, bufferScale: 1),
    .truncated
))

print("ALL_PASS")
