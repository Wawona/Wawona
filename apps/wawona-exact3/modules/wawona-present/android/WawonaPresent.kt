package exact.local.wawona_present

import android.content.Context
import android.view.Gravity
import android.view.SurfaceView
import android.widget.FrameLayout
import android.widget.TextView
import exact.android.ExactModule
import exact.android.ExactModuleContext
import exact.android.ExactNativeEvents
import exact.android.ExactNativeFactory
import exact.android.ExactNativeInstance
import exact.android.ExactNativeView

// Local startup proof only. Neither loading a DSO nor starting a native
// compositor establishes remote transport, client pixels, or input.
private object CoreLibrary {
    private external fun nativeProbeCore(): Int
    private external fun nativeProbeStartStop(): Int

    @Synchronized
    fun startup(context: Context): Boolean {
        return try {
            AndroidRuntimeData.prepare(context)
            System.loadLibrary("wawona")
            val idle = nativeProbeCore()
            val started = if (idle == 1) nativeProbeStartStop() else 0
            android.util.Log.i("WawonaPresent", "Idle native core JNI probe result=$idle")
            android.util.Log.i("WawonaPresent", "Native core startup/teardown probe result=$started")
            idle == 1 && started == 1
        } catch (error: Exception) {
            android.util.Log.e("WawonaPresent", "Native core startup probe failed", error)
            false
        } catch (error: UnsatisfiedLinkError) {
            android.util.Log.e("WawonaPresent", "Native core load failed", error)
            false
        }
    }
}

private class WawonaPresentInstance(
    module: WawonaPresentModule,
    events: ExactNativeEvents,
) : ExactNativeInstance(events) {
    private val container = FrameLayout(module.androidContext)
    private val surface = SurfaceView(module.androidContext)
    private val status = TextView(module.androidContext)

    override val view: ExactNativeView = container
    @Volatile private var destroyed = false
    private var shmProof: SharedNativeShm? = null

    init {
        container.addView(surface, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.MATCH_PARENT,
        ))
        status.gravity = Gravity.CENTER
        status.text = "Starting local native Wayland core proof…"
        container.addView(status, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.WRAP_CONTENT,
            if (AndroidShmProofConfig.enabled) Gravity.TOP else Gravity.CENTER,
        ))
        if (AndroidShmProofConfig.enabled) {
            status.setBackgroundColor(0xCCFFFFFF.toInt())
            status.setTextColor(0xFF000000.toInt())
            status.setPadding(12, 12, 12, 12)
            shmProof = SharedNativeShm(surface, status)
        }
        // Keep the surface gate blocked until core frame and input integration
        // exist. Do not emit a frame-ready event or synthetic client pixels.
        events.load()
        val context = module.androidContext.applicationContext
        Thread({
            val ready = CoreLibrary.startup(context)
            container.post {
                if (!destroyed) {
                    status.text = if (ready) {
                        "Native Wayland core started and stopped; no Wayland client attached"
                    } else {
                        "Native Wayland core startup failed; no client attached"
                    }
                    if (ready) shmProof?.enable()
                }
            }
        }, "wawona-native-startup-proof").start()
    }

    override fun setProps(props: Map<String, String>) = Unit
    override fun destroy() {
        destroyed = true
        shmProof?.close()
        shmProof = null
    }
}

class WawonaPresentModule(context: ExactModuleContext) : ExactModule(context) {
    override val views: Map<String, ExactNativeFactory> = mapOf(
        "wayland-present" to ExactNativeFactory.of<WawonaPresentModule>(separateSurface = true) { mod, _, events ->
            WawonaPresentInstance(mod, events)
        },
    )
}

fun exactModule(context: ExactModuleContext): ExactModule = WawonaPresentModule(context)
