#if os(macOS)
import Foundation

public struct WWNNativeGeometry: Equatable {
    public var widthPoints: Double
    public var heightPoints: Double
    public var backingScale: Double
    public var generation: UInt64
}

public enum WWNUnshownDiscard: Equatable { case none, oldest, second }

public struct WWNSurfaceState: Equatable {
    public var bufferWidth: Int
    public var bufferHeight: Int
    public var stride: Int
    public var format: UInt32
    public var bufferScale: Int
    public var byteCount: Int
    public var generation: UInt64
    /// Wayland content update. Geometry redraws keep this value.
    public var contentSeq: UInt64 = 0
}

public struct WWNPresentSnapshot: Equatable {
    public var geometryGeneration: UInt64
    public var surfaceGeneration: UInt64
    public var destWidth: Int
    public var destHeight: Int
    public var drawableWidth: Int
    public var drawableHeight: Int
    public var contentSeq: UInt64
}

public enum WWNPresentMode: Equatable {
    case none
    case shm
    case ioSurface
}

public enum WWNShmReject: Error, Equatable {
    case closed
    case nonPositive
    case format
    case stride
    case overflow
    case truncated
    case tooLarge
}

public enum WWNPresentJob {
    case upload(WWNSurfaceState, Data)
    case redraw
}

public func wwnDestinationPixels(bufferPixels: Int, bufferScale: Int, nativeScale: Double) -> Int {
    let scale = max(bufferScale, 1)
    let logical = Double(bufferPixels) / Double(scale)
    return max(1, Int((logical * max(nativeScale, 1)).rounded()))
}

/// Metal `[[position]]` is already the pixel center. Do not add another half pixel.
public func wwnSampleUV(fragmentX: Float, fragmentY: Float, destW: Float, destH: Float) -> (Float, Float) {
    (fragmentX / destW, fragmentY / destH)
}

/// Handler invocation is not presentation. Zero and non-finite times are not evidence.
public func wwnPresentationConfirmed(_ presentedSeconds: Double) -> Bool {
    presentedSeconds.isFinite && presentedSeconds > 0
}

public func wwnValidateShm(
    width: Int, height: Int, stride: Int, format: UInt32, byteCount: Int, maxEdge: Int
) -> Result<Int, WWNShmReject> {
    if width <= 0 || height <= 0 { return .failure(.nonPositive) }
    if width > maxEdge || height > maxEdge { return .failure(.tooLarge) }
    if format != 0 && format != 1 { return .failure(.format) }
    let row = width * 4
    if stride < row { return .failure(.stride) }
    let height64 = Int64(height)
    let stride64 = Int64(stride)
    let product = stride64 * height64
    if product < 0 || product > Int64(Int.max) { return .failure(.overflow) }
    let need = Int(product)
    if byteCount < need { return .failure(.truncated) }
    return .success(need)
}

/// Native geometry and the committed surface are separate. An upload must not
/// write the geometry it observed when it was queued.
/// One compositor session. The lock covers the pointer and the generation together.
/// Callers do not copy the pointer out. `end` waits until an in-flight FFI returns.
public final class WWNRootlessSession: @unchecked Sendable {
    private let lock = NSLock()
    private var generation: UInt64 = 0
    private var core: UnsafeMutableRawPointer?

    public func begin(_ next: UnsafeMutableRawPointer?) {
        lock.lock()
        generation &+= 1
        core = next
        lock.unlock()
    }

    public func end() {
        lock.lock()
        generation &+= 1
        core = nil
        lock.unlock()
    }

    public func currentGeneration() -> UInt64 {
        lock.lock()
        defer { lock.unlock() }
        return generation
    }

    public func withCore<T>(generation expected: UInt64, _ body: (UnsafeMutableRawPointer) -> T) -> T? {
        lock.lock()
        defer { lock.unlock() }
        guard expected == generation, let core else { return nil }
        return body(core)
    }

    public func withCurrent<T>(_ body: (UnsafeMutableRawPointer) -> T) -> T? {
        lock.lock()
        defer { lock.unlock() }
        guard let core else { return nil }
        return body(core)
    }
}

public final class WWNPresentScheduler {
    public private(set) var native: WWNNativeGeometry
    public private(set) var surface: WWNSurfaceState?
    public private(set) var mode: WWNPresentMode = .none
    public private(set) var closed = false
    public private(set) var hidden = false
    public var uploadBarrier: (() -> Void)?
    public private(set) var received = 0
    public private(set) var uploaded = 0
    public private(set) var scheduled = 0
    public private(set) var superseded = 0
    public private(set) var acquireAttempts = 0
    public private(set) var acquireFailures = 0
    public private(set) var submitted = 0
    public private(set) var completedOK = 0
    public private(set) var completedError = 0
    public private(set) var displayed = 0
    /// `.oldest` replaces a frame that was never submitted. `.second` replaces
    /// a queued frame while an older frame is already on the GPU.
    public private(set) var unshownDiscard: WWNUnshownDiscard = .none
    public var isBusy: Bool { lock.lock(); defer { lock.unlock() }; return busy }
    public private(set) var lastDisplayedMs: UInt64 = 0
    public private(set) var lastSubmitted: WWNPresentSnapshot?
    public private(set) var lastCompleted: WWNPresentSnapshot?
    public private(set) var lastDisplayedSnap: WWNPresentSnapshot?
    public let maxEdge: Int
    private var pending: WWNSurfaceState?
    private var pendingBytes: Data?
    private var geometryDirty = false
    private var busy = false
    private var queued = false
    private var retryArmed = false
    private var retryToken: UInt64 = 0
    private let lock = NSLock()

    public init(maxEdge: Int = 16384) {
        self.maxEdge = maxEdge
        native = WWNNativeGeometry(widthPoints: 0, heightPoints: 0, backingScale: 1, generation: 0)
    }

    public func close() {
        lock.lock()
        closed = true
        pending = nil
        pendingBytes = nil
        retryToken &+= 1
        retryArmed = false
        busy = false
        queued = false
        lock.unlock()
    }

    public func setHidden(_ value: Bool) {
        lock.lock()
        hidden = value
        if value {
            retryToken &+= 1
            retryArmed = false
        }
        lock.unlock()
    }

    public func noteNativeGeometry(width: Double, height: Double, backingScale: Double) {
        lock.lock()
        defer { lock.unlock() }
        guard !closed else { return }
        native.widthPoints = width
        native.heightPoints = height
        native.backingScale = max(backingScale, 1)
        native.generation &+= 1
        geometryDirty = true
    }

    public func submit(
        bytes: Data, width: Int, height: Int, stride: Int, format: UInt32, bufferScale: Int,
        contentSeq: UInt64 = 0
    ) -> Result<Void, WWNShmReject> {
        let checked = wwnValidateShm(
            width: width, height: height, stride: stride, format: format,
            byteCount: bytes.count, maxEdge: maxEdge
        )
        switch checked {
        case .failure(let err):
            return .failure(err)
        case .success(let need):
            lock.lock()
            defer { lock.unlock() }
            if closed { return .failure(.closed) }
            if pending != nil {
                superseded += 1
                unshownDiscard = busy ? .second : .oldest
            } else {
                unshownDiscard = .none
            }
            pending = WWNSurfaceState(
                bufferWidth: width, bufferHeight: height, stride: stride, format: format,
                bufferScale: max(bufferScale, 1), byteCount: need, generation: 0, contentSeq: contentSeq
            )
            pendingBytes = bytes
            received += 1
            mode = .shm
            return .success(())
        }
    }

    public func claimIOSurface() {
        lock.lock()
        if !closed {
            mode = .ioSurface
            pending = nil
            pendingBytes = nil
        }
        lock.unlock()
    }

    public func begin() -> WWNPresentJob? {
        lock.lock()
        defer { lock.unlock() }
        if closed {
            busy = false
            queued = false
            return nil
        }
        queued = false
        if let frame = pending, let bytes = pendingBytes {
            pending = nil
            pendingBytes = nil
            scheduled += 1
            busy = true
            return .upload(frame, bytes)
        }
        if geometryDirty, surface != nil {
            geometryDirty = false
            scheduled += 1
            busy = true
            return .redraw
        }
        busy = false
        return nil
    }

    public func runUploadBarrier() {
        uploadBarrier?()
    }

    /// Stores the committed surface. Does not read or write native geometry.
    public func commitUpload(_ frame: WWNSurfaceState) {
        lock.lock()
        var stored = frame
        stored.generation = (surface?.generation ?? 0) &+ 1
        surface = stored
        uploaded += 1
        lock.unlock()
    }

    public func snapshot() -> WWNPresentSnapshot {
        lock.lock()
        let snap = makeSnapshotLocked()
        lock.unlock()
        return snap
    }

    public func noteAcquire() {
        lock.lock()
        acquireAttempts += 1
        lock.unlock()
    }

    public func noteSubmitted(_ snap: WWNPresentSnapshot) {
        lock.lock()
        submitted += 1
        lastSubmitted = snap
        if native.generation == snap.geometryGeneration {
            geometryDirty = false
        }
        lock.unlock()
    }

    public func noteCompleted(ok: Bool, snap: WWNPresentSnapshot) {
        lock.lock()
        if ok { completedOK += 1 } else { completedError += 1 }
        lastCompleted = snap
        lock.unlock()
    }

    public func noteDisplayed(snap: WWNPresentSnapshot, ms: UInt64) {
        lock.lock()
        displayed += 1
        lastDisplayedSnap = snap
        lastDisplayedMs = ms
        lock.unlock()
    }

    /// True when another job is waiting. Clears busy only when idle.
    public func finishBusy() -> Bool {
        lock.lock()
        let more = !closed && (pending != nil || (geometryDirty && surface != nil))
        if !more { busy = false }
        lock.unlock()
        return more
    }

    public func requestDrain() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        if closed || busy || queued { return false }
        queued = true
        return true
    }

    public func failAcquire() -> UInt64? {
        lock.lock()
        defer { lock.unlock() }
        if surface != nil { geometryDirty = true }
        acquireFailures += 1
        if closed || hidden {
            busy = false
            return nil
        }
        if retryArmed { return nil }
        retryArmed = true
        retryToken &+= 1
        busy = true
        return retryToken
    }

    public func retryStillValid(_ token: UInt64) -> Bool {
        lock.lock()
        let ok = !closed && !hidden && token == retryToken
        lock.unlock()
        return ok
    }

    public func clearRetry() {
        lock.lock()
        retryArmed = false
        lock.unlock()
    }

    private func makeSnapshotLocked() -> WWNPresentSnapshot {
        let bufW = surface?.bufferWidth ?? 1
        let bufH = surface?.bufferHeight ?? 1
        let bufScale = surface?.bufferScale ?? 1
        let destW = wwnDestinationPixels(
            bufferPixels: bufW, bufferScale: bufScale, nativeScale: native.backingScale
        )
        let destH = wwnDestinationPixels(
            bufferPixels: bufH, bufferScale: bufScale, nativeScale: native.backingScale
        )
        let drawableW = max(1, Int((native.widthPoints * native.backingScale).rounded()))
        let drawableH = max(1, Int((native.heightPoints * native.backingScale).rounded()))
        return WWNPresentSnapshot(
            geometryGeneration: native.generation,
            surfaceGeneration: surface?.generation ?? 0,
            destWidth: destW,
            destHeight: destH,
            drawableWidth: drawableW,
            drawableHeight: drawableH,
            contentSeq: surface?.contentSeq ?? 0
        )
    }
}
#endif
