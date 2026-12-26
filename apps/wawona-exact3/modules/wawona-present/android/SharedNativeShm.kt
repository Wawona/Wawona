package exact.local.wawona_present

import android.graphics.PixelFormat
import android.util.Log
import android.view.Surface
import android.view.MotionEvent
import android.view.InputDevice
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.widget.TextView

/** Explicit local protocol witness only; the ordinary product session must
 * never silently substitute this client for an actual remote bridge. */
internal class SharedNativeShm(
    private val surface: SurfaceView,
    private val status: TextView,
) : SurfaceHolder.Callback {
    private external fun nativeStart(surface: Surface, width: Int, height: Int): Long
    private external fun nativeResize(handle: Long, width: Int, height: Int): Boolean
    private external fun nativeStatus(handle: Long): Int
    private external fun nativeStop(handle: Long): Int
    private external fun nativeTouch(handle: Long, action: Int, id: Int, x: Float, y: Float,
                                     width: Int, height: Int, eventTime: Long): Boolean

    private var enabled = false
    private var disposed = false
    private var failed = false
    private var handle = 0L
    private var lastStatus = Int.MIN_VALUE
    private var width = 0
    private var height = 0

    init {
        surface.holder.setFormat(PixelFormat.RGBA_8888)
        surface.holder.addCallback(this)
        if (AndroidShmProofConfig.inputEnabled) {
            surface.setOnTouchListener { view, event ->
                val ready = lastStatus != Int.MIN_VALUE && (lastStatus and 255) == 2 &&
                    ((lastStatus shr 8) and 15) == 15
                if (!ready || handle == 0L || disposed || failed ||
                    !event.isFromSource(InputDevice.SOURCE_TOUCHSCREEN)) {
                    false
                } else if (event.pointerCount != 1 || event.actionMasked !in
                    listOf(MotionEvent.ACTION_DOWN, MotionEvent.ACTION_MOVE, MotionEvent.ACTION_UP)) {
                    fail("Native touch diagnostic refused non-single-contact sequence")
                    false
                } else {
                    val accepted = nativeTouch(handle, event.actionMasked, event.getPointerId(0),
                        event.x, event.y, view.width, view.height, event.eventTime)
                    if (!accepted) fail("Native touch diagnostic ingress refused")
                    accepted
                }
            }
        }
    }

    /** Main-thread callback after real native XKB/startup preflight. */
    fun enable() {
        if (disposed) return
        enabled = true
        tryStart()
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        tryStart()
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        this.width = width
        this.height = height
        if (handle != 0L && !nativeResize(handle, width, height)) {
            stopActive()
            fail("Native resize refused")
        } else tryStart()
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        stopActive()
        width = 0
        height = 0
    }

    private fun tryStart() {
        if (!enabled || disposed || failed || handle != 0L ||
            !surface.holder.surface.isValid || width <= 0 || height <= 0) return
        handle = nativeStart(surface.holder.surface, width, height)
        if (handle == 0L) {
            fail("Native local SHM proof could not start")
            return
        }
        lastStatus = Int.MIN_VALUE
        poll()
    }

    private val pollTask = Runnable { poll() }
    private fun poll() {
        if (disposed || failed || handle == 0L) return
        val observed = nativeStatus(handle)
        if (observed < 0) {
            stopActive()
            fail("Native local SHM proof failed")
            return
        }
        if (observed != lastStatus) {
            lastStatus = observed
            val posted = observed and 255
            val progress = (observed shr 8) and 127
            status.text = when {
                posted == 3 && progress == 127 -> "Local Wayland SHM: native touch produced third client frame"
                posted == 2 && progress == 15 -> "Local Wayland SHM: two client frames posted and released"
                posted == 1 && (progress and 3) == 3 -> "Local Wayland SHM: first client frame posted and released"
                else -> "Local Wayland SHM proof: waiting for actual client"
            }
            Log.i("WawonaPresent", "Local SHM proof native_posted=$posted client_protocol_progress=$progress; no scanout claim")
        }
        surface.postDelayed(pollTask, 100)
    }

    private fun stopActive() {
        surface.removeCallbacks(pollTask)
        if (handle == 0L) return
        val stopped = nativeStop(handle)
        if (stopped == 1) {
            Log.i("WawonaPresent", "Local SHM proof worker stopped and native socket removed")
            handle = 0L
            lastStatus = Int.MIN_VALUE
        } else if (stopped < 0) {
            handle = 0L
            fail("Native SHM worker exited without verified core cleanup")
        } else {
            // Native ownership is retained rather than releasing a still
            // drawing reference. Fail closed and never start another session.
            fail("Native SHM teardown missed its bounded stop")
        }
    }

    private fun fail(message: String) {
        failed = true
        surface.removeCallbacks(pollTask)
        status.text = message
        Log.e("WawonaPresent", message)
    }

    fun close() {
        disposed = true
        surface.holder.removeCallback(this)
        if (AndroidShmProofConfig.inputEnabled) surface.setOnTouchListener(null)
        stopActive()
    }
}
