package exact.android

import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.wear.compose.material3.Button
import androidx.wear.compose.material3.ButtonDefaults
import androidx.wear.compose.material3.EdgeButton
import androidx.wear.compose.material3.EdgeButtonSize
import androidx.wear.compose.material3.FilledTonalIconButton
import androidx.wear.compose.material3.ListHeader
import androidx.wear.compose.material3.MaterialTheme
import androidx.wear.compose.material3.SurfaceTransformation
import androidx.wear.compose.material3.SwitchButton
import androidx.wear.compose.material3.Text

/**
 * Paint exactly one already positioned Exact scene row using stock Wear
 * Material 3. Caller owns all geometry, scroll/rotary and lifecycle.
 * No lazy list, navigation, local route, chosen-machine state or layout
 * computation. The caller's dimensions come from the shared Rust scene.
 *
 * Symbol paint must be supplied by Exact's admitted native symbol resolver,
 * including resolved exact-vec tint. Unsupported rows refuse before mounting.
 */
@Composable
fun ExactWearStockControl(
    row: WearCatalogProjection.Row,
    modifier: Modifier,
    transformation: SurfaceTransformation?,
    canPaintSymbol: (WearCatalogProjection.Symbol) -> Boolean,
    paintSymbol: @Composable (WearCatalogProjection.Symbol) -> Unit,
    onPress: (WearCatalogProjection.Target) -> Unit,
    iconButton: Boolean = false,
    edgeButton: Boolean = false,
) {
    require(row.labels.isNotEmpty() &&
        row.kind != WearCatalogProjection.Kind.Radio &&
        row.symbols.all(canPaintSymbol)) { "Unadmitted Exact native control semantics" }
    val control = modifier.semantics {
        if (row.accessibleLabel != row.labels.joinToString(", ")) {
            contentDescription = row.accessibleLabel
        }
        if (row.selected) selected = true
    }
    val icon: (@Composable BoxScope.() -> Unit)? =
        if (row.symbols.isEmpty()) null else ({ Row { row.symbols.forEach { paintSymbol(it) } } })
    // A two-line Button is stock's: one line of label, one of secondary label, each
    // ellipsized (the reference on square: "Apple Cont…" over "Apple Contai…"). A
    // one-label row may wrap to three lines, as stock's does.
    val lines = if (row.labels.size > 1) 1 else 3
    val secondary: (@Composable RowScope.() -> Unit)? =
        if (row.labels.size <= 1) null else ({
            Text(row.labels.drop(1).joinToString("\n"), maxLines = lines, overflow = TextOverflow.Ellipsis)
        })
    val label: @Composable RowScope.() -> Unit = {
        Text(row.labels.first(), maxLines = lines, overflow = TextOverflow.Ellipsis)
    }
    val action = { row.target?.let(onPress); Unit }
    when (row.kind) {
        // A stock button group member: icon only, filled tonal, as in the stock list's
        // ButtonGroup. Stock applies no surface transformation to its icon buttons.
        // The screen's primary trailing action: stock's EdgeButton at the list's end. Its
        // shape follows the bottom edge; stock applies no surface transformation to it.
        WearCatalogProjection.Kind.Command -> if (edgeButton) {
            EdgeButton(
                onClick = action, enabled = row.enabled, buttonSize = EdgeButtonSize.Medium,
                modifier = modifier.exactWearCommandSemantics(row, action),
            ) { Row { row.symbols.forEach { paintSymbol(it) } } }
        } else if (iconButton) {
            FilledTonalIconButton(
                onClick = action, enabled = row.enabled,
                modifier = modifier.exactWearCommandSemantics(row, action),
            ) { Row { row.symbols.forEach { paintSymbol(it) } } }
        } else {
            val colors = if (row.selected) ButtonDefaults.buttonColors(
                containerColor = MaterialTheme.colorScheme.primaryContainer,
                contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
            ) else ButtonDefaults.buttonColors()
            Button(
                label = label, secondaryLabel = secondary, icon = icon,
                onClick = action, enabled = row.enabled,
                modifier = modifier.exactWearCommandSemantics(row, action),
                colors = colors, transformation = transformation,
            )
        }
        WearCatalogProjection.Kind.Toggle -> SwitchButton(
            checked = row.checked, onCheckedChange = { action() }, label = label,
            secondaryLabel = secondary, icon = icon, enabled = row.enabled,
            modifier = control, transformation = transformation,
        )
        WearCatalogProjection.Kind.Heading -> ListHeader(modifier = control, transformation = transformation) {
            Text(row.labels.joinToString("\n"))
        }
        WearCatalogProjection.Kind.Information -> Text(row.labels.joinToString("\n"), modifier = control)
        WearCatalogProjection.Kind.Radio -> error("No native radio group admission")
    }
}

/**
 * Whether a Command is a stock icon button in a button group: the Contract
 * wrote symbols and no visible text (its only label is the accessible-name
 * fallback), and Exact placed it narrower than 60% of the list's width, as
 * buttons sharing one row are. Anything else paints as a full stock Button.
 */
fun WearCatalogProjection.Row.isIconButton(widthPx: Int, viewportWidthPx: Int): Boolean =
    kind == WearCatalogProjection.Kind.Command && symbols.isNotEmpty() &&
        labels == listOf(accessibleLabel) && viewportWidthPx > 0 && widthPx > 0 &&
        widthPx * 10 < viewportWidthPx * 6

/**
 * Whether a Command is the screen's EdgeButton: the Contract wrote symbols and
 * no visible text, and Exact placed it across at least 80% of the list's width
 * and at least 60 dp high, as a list's closing primary action is (Add Machine).
 * An icon-only row that narrow is a button-group member instead.
 */
fun WearCatalogProjection.Row.isEdgeButton(widthPx: Int, heightPx: Int, viewportWidthPx: Int, density: Float): Boolean =
    kind == WearCatalogProjection.Kind.Command && symbols.isNotEmpty() &&
        labels == listOf(accessibleLabel) && viewportWidthPx > 0 && widthPx > 0 &&
        widthPx * 10 >= viewportWidthPx * 8 && heightPx >= 60f * density

/**
 * Expose a Command row as one clickable Button node named by the Contract's
 * aria-label, as other platforms do.
 *
 * A merging node that keeps semantic children gets its role and content
 * description moved onto synthetic child nodes (SemanticsNode.emitFakeNodes
 * in compose-ui 1.10.6). So the stock Button's merged Row showed up as a
 * nameless View, and its name and Button class sat on separate children.
 * Clearing the descendants keeps the row a leaf, which keeps both on the
 * clickable node.
 *
 * The clearing node sits at the head of the chain and the LayoutNode folds
 * tail to head, so it replaces the Button's own click semantics. That is
 * why the click, role and enabled state are restated here. Pointer input
 * and the drawn label text are unchanged.
 */
internal fun Modifier.exactWearCommandSemantics(
    row: WearCatalogProjection.Row,
    onClick: () -> Unit,
): Modifier = clearAndSetSemantics {
    contentDescription = row.accessibleLabel
    role = Role.Button
    if (row.selected) selected = true
    if (!row.enabled) disabled()
    onClick { onClick(); true }
}
