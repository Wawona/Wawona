package exact.android

import android.app.Activity
import android.graphics.Rect
import android.graphics.drawable.Drawable
import android.view.MotionEvent
import android.view.View

/** Exact host owns these physical, root-relative row frames. */
data class WearStockFrame(
    val row: WearCatalogProjection.Row,
    val bounds: Rect,
    val clip: Rect,
) {
    init {
        require(bounds.width() > 0 && bounds.height() > 0)
        require(clip.left >= 0 && clip.top >= 0 &&
            clip.right <= bounds.width() && clip.bottom <= bounds.height() &&
            clip.width() > 0 && clip.height() > 0)
    }
}

/** Host binds native events only to a revision/generation validated Exact owner. */
interface ExactWearStockCallbacks {
    fun canPaintSymbol(symbol: WearCatalogProjection.Symbol): Boolean
    fun drawableForSymbol(symbol: WearCatalogProjection.Symbol): Drawable
    fun press(target: WearCatalogProjection.Target)
    fun handoffTouch(event: MotionEvent): Boolean
    fun rotary(event: MotionEvent): Boolean
}

interface ExactWearStockRenderer : AutoCloseable {
    val view: View
    /** Only Exact-projected visible rows; no independent list or scrolling. */
    fun update(frames: List<WearStockFrame>): Boolean
}

interface ExactWearStockRendererFactory {
    fun create(activity: Activity, callbacks: ExactWearStockCallbacks): ExactWearStockRenderer
}
