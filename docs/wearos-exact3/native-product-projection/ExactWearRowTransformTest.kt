package exact.android

import androidx.compose.ui.unit.dp
import androidx.wear.compose.material3.lazy.ResponsiveTransformationSpecDefaults
import androidx.wear.compose.material3.lazy.responsiveTransformationSpec

/**
 * JVM check that Exact row positions drive the stock Wear Material3 edge
 * scaling: the same responsive spec rememberTransformationSpec() picks for the
 * screen height, applied through ExactWearRowTransform. Painting happens only
 * on a device.
 */
object ExactWearRowTransformTest {
    @JvmStatic fun main(args: Array<String>) {
        // wearos_large_round: 454 px at density 2 (227 dp).
        val spec = responsiveTransformationSpec(227.dp, ResponsiveTransformationSpecDefaults.Specs)
        val viewport = 454f
        val row = 68
        fun scaleAt(top: Float): Float {
            val t = ExactWearRowTransform(spec) { ExactWearRowFrame(top, top + row, 0f, viewport) }
            return t.measuredHeightPx(row) / row.toFloat()
        }
        val positions = listOf(-34f, 0f, 40f, 100f, 193f, 280f, 346f, 386f, 420f)
        val scales = positions.associateWith(::scaleAt)
        println("row top px -> native scale: " + scales.entries.joinToString { "${it.key.toInt()}=${"%.3f".format(it.value)}" })
        check(scales.getValue(193f) == 1f) { "centred row must be unscaled" }
        check(scales.getValue(0f) < 1f && scales.getValue(386f) < 1f) { "edge rows must shrink" }
        check(scales.getValue(-34f) <= scales.getValue(0f) && scales.getValue(0f) <= scales.getValue(40f)) { "top: shrinks toward the edge" }
        check(scales.getValue(420f) <= scales.getValue(386f) && scales.getValue(386f) <= scales.getValue(346f)) { "bottom: shrinks toward the edge" }
        check(scales.values.all { it > 0f && it <= 1f })
        check(runCatching { ExactWearRowFrame(10f, 10f, 0f, viewport) }.isFailure)
        println("Exact row position -> stock Wear edge scaling: centre, top edge, bottom edge, monotonic, bounds all PASS")
    }
}
