package exact.wear.material3

import android.app.Activity
import android.content.pm.PackageManager
import android.graphics.Rect
import android.util.Log
import android.view.MotionEvent
import android.view.View
import android.view.ViewConfiguration
import android.view.ViewTreeObserver
import android.widget.FrameLayout
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Recomposer
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.ViewCompositionStrategy
import androidx.compose.ui.platform.createLifecycleAwareWindowRecomposer
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleRegistry
import androidx.lifecycle.ViewModelStore
import androidx.lifecycle.ViewModelStoreOwner
import androidx.lifecycle.setViewTreeLifecycleOwner
import androidx.lifecycle.setViewTreeViewModelStoreOwner
import androidx.savedstate.SavedStateRegistry
import androidx.savedstate.SavedStateRegistryController
import androidx.savedstate.SavedStateRegistryOwner
import androidx.savedstate.setViewTreeSavedStateRegistryOwner
import androidx.wear.compose.material3.MaterialTheme
import androidx.wear.compose.material3.TimeText
import androidx.wear.compose.material3.dynamicColorScheme
import exact.android.ExactWearStockCallbacks
import exact.android.ExactWearStockControl
import exact.android.isEdgeButton
import exact.android.isIconButton
import exact.android.ExactWearStockRenderer
import exact.android.ExactWearStockRendererFactory
import exact.android.ExactWearRowFrame
import exact.android.rememberExactWearRowTransform
import exact.android.WearStockFrame
import exact.android.WearCatalogProjection
import kotlin.math.abs
import kotlin.math.roundToInt

/** Fixed audited SDK entry point; no product-specific state or route. */
class ExactWearStockRendererFactoryImpl : ExactWearStockRendererFactory {
    override fun create(activity: Activity, callbacks: ExactWearStockCallbacks): ExactWearStockRenderer =
        StockRenderer(activity, callbacks)
}

private class StockRenderer(
    private val activity: Activity,
    private val callbacks: ExactWearStockCallbacks,
) : ExactWearStockRenderer {
    private val owner = CompositionOwner()
    private val slots = LinkedHashMap<Pair<Int, Int>, Slot>()
    private var recomposer: Recomposer? = null
    private var closed = false
    private var observer: ViewTreeObserver? = null
    private val focusChanged = ViewTreeObserver.OnWindowFocusChangeListener { syncLifecycle() }
    private val slop = ViewConfiguration.get(activity).scaledTouchSlop
    private var down: MotionEvent? = null
    private var handoff = false
    // Height of the Exact viewport the rows are positioned in (the renderer fills the root).
    private var viewportHeightPx by mutableIntStateOf(0)
    private var viewportWidthPx by mutableIntStateOf(0)

    private inner class Slot(initial: WearStockFrame) {
        var frame by mutableStateOf(initial)
        private var reportedScale = Float.NaN
        fun reportScale(row: WearStockFrame, viewport: Int, scale: Float) {
            val rounded = Math.round(scale * 100) / 100f
            if (rounded == reportedScale) return
            reportedScale = rounded
            val b = row.bounds
            Log.i("ExactWearStock", "Row transform topPx=${b.top} bottomPx=${b.bottom} viewportPx=$viewport " +
                "scale=$rounded label=${row.row.accessibleLabel}")
        }
        val view = ComposeView(activity).apply {
            setViewCompositionStrategy(ViewCompositionStrategy.DisposeOnDetachedFromWindowOrReleasedFromPool)
            recomposer?.let { setParentCompositionContext(it) }
            setContent {
                val placed = frame
                val current = placed.row
                val viewport = viewportHeightPx
                val scheme = dynamicColorScheme(LocalContext.current) ?: MaterialTheme.colorScheme
                MaterialTheme(colorScheme = scheme) {
                    // Exact placed and scrolls the row. The stock Wear transformation
                    // (the TransformingLazyColumn spec) scales and fades it near the top
                    // and bottom edges, using its position in Exact's viewport, on round
                    // and square alike, as the stock reference measures (square: 220 px
                    // at the bottom edge against 320 px mid-screen, run 52683956162).
                    // Exact's layout is not changed by it.
                    val b = placed.bounds
                    val edge = current.isEdgeButton(b.width(), b.height(), viewportWidthPx, activity.resources.displayMetrics.density)
                    val transformation = if (viewport > 0 && !edge) {
                        val transform = rememberExactWearRowTransform(
                            ExactWearRowFrame(b.top.toFloat(), b.bottom.toFloat(), 0f, viewport.toFloat()),
                        )
                        val scale = transform.measuredHeightPx(b.height()) / b.height().toFloat()
                        SideEffect { reportScale(placed, viewport, scale) }
                        transform
                    } else null
                    ExactWearStockControl(
                        row = current, modifier = Modifier.fillMaxSize(), transformation = transformation,
                        canPaintSymbol = callbacks::canPaintSymbol,
                        paintSymbol = { symbol -> SymbolPaint(symbol) },
                        onPress = callbacks::press,
                        iconButton = !edge && current.isIconButton(b.width(), viewportWidthPx),
                        edgeButton = edge,
                    )
                }
            }
        }
    }

    // Stock AppScaffold's TimeText along the top edge (curved on round, straight on
    // square), over the rows as stock draws it; it takes no touches.
    private val timeText = ComposeView(activity).apply {
        setViewCompositionStrategy(ViewCompositionStrategy.DisposeOnDetachedFromWindowOrReleasedFromPool)
        translationZ = 1f
        setContent {
            val scheme = dynamicColorScheme(LocalContext.current) ?: MaterialTheme.colorScheme
            MaterialTheme(colorScheme = scheme) { TimeText() }
        }
    }

    override val view: FrameLayout = object : FrameLayout(activity) {
        override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
            super.onSizeChanged(w, h, oldw, oldh)
            viewportHeightPx = h
            viewportWidthPx = w
        }

        override fun onAttachedToWindow() {
            super.onAttachedToWindow()
            check(!closed && recomposer == null)
            val parent = createLifecycleAwareWindowRecomposer(lifecycle = owner.lifecycle)
            recomposer = parent
            slots.values.forEach { it.view.setParentCompositionContext(parent) }
            timeText.setParentCompositionContext(parent)
            observer = viewTreeObserver.also { it.addOnWindowFocusChangeListener(focusChanged) }
            syncLifecycle()
        }

        override fun onDetachedFromWindow() {
            super.onDetachedFromWindow()
            removeFocusListener()
            cancelTouch(true)
            slots.values.forEach { it.view.disposeComposition() }
            timeText.disposeComposition()
            recomposer?.cancel()
            recomposer = null
            if (!closed) owner.registry.currentState = Lifecycle.State.CREATED
        }

        override fun dispatchTouchEvent(event: MotionEvent): Boolean {
            if (event.actionMasked == MotionEvent.ACTION_DOWN && slots.values.none { slot ->
                val b = slot.frame.bounds; val c = slot.frame.clip
                event.x >= b.left + c.left && event.x < b.left + c.right &&
                    event.y >= b.top + c.top && event.y < b.top + c.bottom
            }) return false
            return super.dispatchTouchEvent(event)
        }

        override fun onInterceptTouchEvent(event: MotionEvent): Boolean {
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    cancelTouch(true)
                    down = MotionEvent.obtain(event)
                }
                MotionEvent.ACTION_MOVE -> {
                    val start = down
                    if (start != null && abs(event.y - start.y) > slop &&
                        abs(event.y - start.y) > abs(event.x - start.x)) {
                        handoff = callbacks.handoffTouch(start)
                        if (handoff) return true
                    }
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> cancelTouch()
            }
            return false
        }

        override fun onTouchEvent(event: MotionEvent): Boolean {
            if (!handoff) return false
            val consumed = callbacks.handoffTouch(event)
            if (event.actionMasked == MotionEvent.ACTION_UP ||
                event.actionMasked == MotionEvent.ACTION_CANCEL) cancelTouch()
            return consumed
        }

        override fun onGenericMotionEvent(event: MotionEvent): Boolean =
            callbacks.rotary(event) || super.onGenericMotionEvent(event)
    }

    init {
        require(activity.packageManager.hasSystemFeature(PackageManager.FEATURE_WATCH))
        view.setViewTreeLifecycleOwner(owner)
        view.setViewTreeSavedStateRegistryOwner(owner)
        view.setViewTreeViewModelStoreOwner(owner)
        view.clipChildren = false
        view.clipToPadding = false
        view.addView(timeText, FrameLayout.LayoutParams(FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.WRAP_CONTENT))
    }

    override fun update(frames: List<WearStockFrame>): Boolean {
        check(!closed)
        // Validate before modifying ownership. No partial mount on refusal.
        if (frames.map { it.row.identity }.toSet().size != frames.size ||
            frames.any { it.row.labels.isEmpty() || it.row.kind == WearCatalogProjection.Kind.Radio ||
                !it.row.symbols.all { symbol -> symbol.widthDp.isFinite() && symbol.heightDp.isFinite() &&
                    symbol.widthDp > 0f && symbol.heightDp > 0f && callbacks.canPaintSymbol(symbol) } }) return false
        val keep = frames.mapTo(HashSet()) { it.row.identity }
        slots.keys.filterNot { it in keep }.forEach { id ->
            val slot = slots.remove(id)!!
            view.removeView(slot.view)
            slot.view.disposeComposition()
        }
        frames.forEach { frame ->
            val slot = slots.getOrPut(frame.row.identity) {
                Slot(frame).also { created -> view.addView(created.view) }
            }
            slot.frame = frame
            val b = frame.bounds
            slot.view.layoutParams = FrameLayout.LayoutParams(b.width(), b.height()).apply {
                leftMargin = b.left
                topMargin = b.top
            }
            slot.view.clipBounds = Rect(frame.clip)
        }
        return true
    }

    @Composable private fun SymbolPaint(symbol: WearCatalogProjection.Symbol) {
        val drawable = callbacks.drawableForSymbol(symbol)
        val painter = object : Painter() {
            override val intrinsicSize: Size = Size.Unspecified
            override fun DrawScope.onDraw() {
                drawable.setBounds(0, 0, size.width.roundToInt(), size.height.roundToInt())
                drawable.draw(drawContext.canvas.nativeCanvas)
            }
        }
        Image(painter, contentDescription = null, modifier = Modifier.size(symbol.widthDp.dp, symbol.heightDp.dp))
    }

    private fun cancelTouch(notifyOwner: Boolean = false) {
        if (notifyOwner && handoff) down?.let { start ->
            val canceled = MotionEvent.obtain(start)
            canceled.action = MotionEvent.ACTION_CANCEL
            try { callbacks.handoffTouch(canceled) } finally { canceled.recycle() }
        }
        down?.recycle()
        down = null
        handoff = false
    }

    private fun removeFocusListener() {
        observer?.let { if (it.isAlive) it.removeOnWindowFocusChangeListener(focusChanged) }
        observer = null
    }

    private fun syncLifecycle() {
        if (closed) return
        owner.registry.currentState = when {
            !view.isAttachedToWindow -> Lifecycle.State.CREATED
            view.hasWindowFocus() -> Lifecycle.State.RESUMED
            else -> Lifecycle.State.STARTED
        }
    }

    override fun close() {
        if (closed) return
        closed = true
        cancelTouch(true)
        removeFocusListener()
        slots.values.forEach { it.view.disposeComposition() }
        timeText.disposeComposition()
        view.removeAllViews()
        slots.clear()
        recomposer?.cancel()
        recomposer = null
        owner.registry.currentState = Lifecycle.State.DESTROYED
        owner.viewModelStore.clear()
    }
}

private class CompositionOwner : SavedStateRegistryOwner, ViewModelStoreOwner {
    val registry = LifecycleRegistry(this)
    private val saved = SavedStateRegistryController.create(this)
    override val lifecycle: Lifecycle get() = registry
    override val savedStateRegistry: SavedStateRegistry get() = saved.savedStateRegistry
    override val viewModelStore = ViewModelStore()
    init {
        saved.performAttach()
        saved.performRestore(null)
        registry.currentState = Lifecycle.State.CREATED
    }
}
