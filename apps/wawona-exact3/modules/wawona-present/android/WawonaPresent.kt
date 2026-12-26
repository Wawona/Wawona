package exact.local.wawona_present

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

// Packaging readiness only. A successfully loaded library is not a connected
// Wayland session, a rendered frame, or a working input transport.
private object CoreLibrary {
    private external fun nativeProbeCore(): Int

    val loaded: Boolean by lazy {
        try {
            System.loadLibrary("wawona")
            // Exercise the real native construction/free path, not only DSO loading.
            // This does not start a compositor or attach a Wayland client.
            val result = nativeProbeCore()
            android.util.Log.i("WawonaPresent", "Idle native core JNI probe result=$result")
            result == 1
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

    init {
        container.addView(surface, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.MATCH_PARENT,
        ))
        status.gravity = Gravity.CENTER
        status.text = if (CoreLibrary.loaded) {
            "Native core JNI probe passed; no Wayland client attached"
        } else {
            "Native compositor library or JNI probe failed"
        }
        container.addView(status, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.MATCH_PARENT,
            FrameLayout.LayoutParams.WRAP_CONTENT,
            Gravity.CENTER,
        ))
        // Keep the surface gate blocked until core frame and input integration
        // exist. Do not emit a frame-ready event or synthetic client pixels.
        events.load()
    }

    override fun setProps(props: Map<String, String>) = Unit
}

class WawonaPresentModule(context: ExactModuleContext) : ExactModule(context) {
    override val views: Map<String, ExactNativeFactory> = mapOf(
        "wayland-present" to ExactNativeFactory.of<WawonaPresentModule>(separateSurface = true) { mod, _, events ->
            WawonaPresentInstance(mod, events)
        },
    )
}

fun exactModule(context: ExactModuleContext): ExactModule = WawonaPresentModule(context)
