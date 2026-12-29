package exact.android

import androidx.compose.foundation.BorderStroke
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.graphics.GraphicsLayerScope
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.painter.Painter
import androidx.wear.compose.foundation.lazy.TransformingLazyColumnItemScrollProgress
import androidx.wear.compose.material3.SurfaceTransformation
import androidx.wear.compose.material3.lazy.TransformationSpec
import androidx.wear.compose.material3.lazy.TransformedContainerPainterScope
import androidx.wear.compose.material3.lazy.rememberTransformationSpec

/**
 * Native Wear Material 3 visual transformation of one existing Exact row.
 * The raw item and viewport coordinates come from Rust's scene, prior to
 * applying this transformation. This is NOT a lazy list or scroll owner.
 * It never chooses a row position, reorders rows, or owns application state.
 */
data class ExactWearRowFrame(
    val topPx: Float,
    val bottomPx: Float,
    val viewportTopPx: Float,
    val viewportBottomPx: Float,
) {
    init {
        require(topPx.isFinite() && bottomPx.isFinite() &&
            viewportTopPx.isFinite() && viewportBottomPx.isFinite())
        require(bottomPx > topPx && viewportBottomPx > viewportTopPx)
    }

    fun scrollProgress(): TransformingLazyColumnItemScrollProgress {
        val span = viewportBottomPx - viewportTopPx
        return TransformingLazyColumnItemScrollProgress(
            (topPx - viewportTopPx) / span,
            (bottomPx - viewportTopPx) / span,
        )
    }
}

/**
 * Exposes the stock SDK's transformed intrinsic measurement separately.
 * Exact may consume it as native metrics; it must not recalculate a second
 * host layout or apply a second horizontal/vertical scaling.
 */
class ExactWearRowTransform internal constructor(
    private val nativeSpec: TransformationSpec,
    private val readFrame: () -> ExactWearRowFrame,
) : SurfaceTransformation, TransformedContainerPainterScope {
    fun measuredHeightPx(rawMeasuredHeightPx: Int): Int {
        require(rawMeasuredHeightPx > 0)
        return nativeSpec.getTransformedHeight(
            rawMeasuredHeightPx, readFrame().scrollProgress(),
        )
    }

    override val DrawScope.scrollProgress: TransformingLazyColumnItemScrollProgress
        get() = readFrame().scrollProgress()
    override val DrawScope.itemHeight: Float
        get() = size.height

    override fun createContainerPainter(painter: Painter, shape: Shape, border: BorderStroke?): Painter =
        with(nativeSpec) { this@ExactWearRowTransform.createTransformedContainerPainter(painter, shape, border) }

    override fun GraphicsLayerScope.applyContainerTransformation() {
        val layer = this
        with(nativeSpec) { layer.applyContainerTransformation(readFrame().scrollProgress()) }
    }

    override fun GraphicsLayerScope.applyContentTransformation() {
        val layer = this
        with(nativeSpec) { layer.applyContentTransformation(readFrame().scrollProgress()) }
    }
}

/**
 * Native responsive spec selects the official reduced-motion no-op as
 * appropriate. The updated geometry is a projection, not an additional
 * source of navigation, scroll or selection state.
 */
@Composable
fun rememberExactWearRowTransform(frame: ExactWearRowFrame): ExactWearRowTransform {
    val spec = rememberTransformationSpec()
    val projectedFrame = rememberUpdatedState(frame)
    return remember(spec) { ExactWearRowTransform(spec) { projectedFrame.value } }
}
