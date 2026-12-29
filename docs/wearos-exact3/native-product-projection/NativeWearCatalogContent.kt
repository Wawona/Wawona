package exact.android

import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.wear.compose.foundation.lazy.TransformingLazyColumn
import androidx.wear.compose.foundation.lazy.rememberTransformingLazyColumnState
import androidx.wear.compose.material3.AppScaffold
import androidx.wear.compose.material3.Button
import androidx.wear.compose.material3.ButtonDefaults
import androidx.wear.compose.material3.ListHeader
import androidx.wear.compose.material3.ListHeaderDefaults
import androidx.wear.compose.material3.MaterialTheme
import androidx.wear.compose.material3.ScreenScaffold
import androidx.wear.compose.material3.SurfaceTransformation
import androidx.wear.compose.material3.SwitchButton
import androidx.wear.compose.material3.Text
import androidx.wear.compose.material3.dynamicColorScheme
import androidx.wear.compose.material3.lazy.rememberTransformationSpec
import androidx.wear.compose.material3.lazy.transformedHeight

/**
 * Generic native Wear Material 3 catalog, not a Wawona-specific screen.
 * The accepted semantic rows come only from WearCatalogProjection. Stock
 * transformations own round and rectangular geometry; no CSS, custom Canvas
 * control paint, secondary app state or route IDs.
 *
 * This first mountable content function intentionally declines radio groups
 * until group semantics can be projected, rather than flattening their
 * association. The caller must supply the real native symbol slot.
 */
fun supportsNativeWearCatalog(
    catalog: WearCatalogProjection.Catalog,
    canPaintSymbol: (String) -> Boolean,
): Boolean = catalog.rows.none { row ->
    row.kind == WearCatalogProjection.Kind.Radio ||
        row.labels.isEmpty() || row.symbols.any { !canPaintSymbol(it) }
}

@Composable
fun NativeWearCatalogContent(
    catalog: WearCatalogProjection.Catalog,
    onPress: (WearCatalogProjection.Target) -> Unit,
    canPaintSymbol: (String) -> Boolean,
    paintSymbol: @Composable (String) -> Unit,
) {
    require(supportsNativeWearCatalog(catalog, canPaintSymbol)) {
        "Native catalog requires an admitted radio-group/symbol mapping"
    }
    val scheme = dynamicColorScheme(LocalContext.current) ?: MaterialTheme.colorScheme
    MaterialTheme(colorScheme = scheme) {
        AppScaffold {
            // Key by the semantic list instance, not by the scene revision.
            // This retains scroll across ordinary row state/content changes.
            key(catalog.listId) {
                val scroll = rememberTransformingLazyColumnState()
                val transform = rememberTransformationSpec()
                ScreenScaffold(scrollState = scroll) { padding ->
                    TransformingLazyColumn(state = scroll, contentPadding = padding) {
                        catalog.rows.forEachIndexed { index, row ->
                            item(key = "${row.identity.first}:${row.identity.second}") {
                                val modifier = Modifier.fillMaxWidth()
                                    .transformedHeight(this, transform)
                                val face = SurfaceTransformation(transform)
                                when (row.kind) {
                                    WearCatalogProjection.Kind.Heading -> {
                                        ListHeader(
                                            modifier = if (index == 0) modifier.minimumVerticalContentPadding(
                                                ListHeaderDefaults.minimumTopListContentPadding,
                                            ) else modifier,
                                            transformation = face,
                                        ) {
                                            Text(row.labels.joinToString("\n"), textAlign = TextAlign.Center,
                                                modifier = Modifier.fillMaxWidth())
                                        }
                                    }
                                    WearCatalogProjection.Kind.Information -> {
                                        Text(row.labels.joinToString("\n"), modifier = modifier)
                                    }
                                    WearCatalogProjection.Kind.Command, WearCatalogProjection.Kind.Toggle -> {
                                        val icon: (@Composable BoxScope.() -> Unit)? =
                                            if (row.symbols.isEmpty()) null else {
                                                { Row { row.symbols.forEach { paintSymbol(it) } } }
                                            }
                                        val secondary: (@Composable RowScope.() -> Unit)? =
                                            if (row.labels.size <= 1) null else {
                                                { Text(row.labels.drop(1).joinToString("\n"), maxLines = 3,
                                                    overflow = TextOverflow.Ellipsis) }
                                            }
                                        val label: @Composable RowScope.() -> Unit = {
                                            Text(row.labels.first(), maxLines = 3, overflow = TextOverflow.Ellipsis)
                                        }
                                        val action = { row.target?.let(onPress); Unit }
                                        val control = modifier.heightIn(min = 48.dp).semantics {
                                            if (row.accessibleLabel != row.labels.joinToString(", ")) {
                                                contentDescription = row.accessibleLabel
                                            }
                                            if (row.selected) selected = true
                                        }
                                        if (row.kind == WearCatalogProjection.Kind.Command) {
                                            val colors = if (row.selected) ButtonDefaults.buttonColors(
                                                containerColor = MaterialTheme.colorScheme.primaryContainer,
                                                contentColor = MaterialTheme.colorScheme.onPrimaryContainer,
                                            ) else ButtonDefaults.buttonColors()
                                            Button(
                                                label = label, secondaryLabel = secondary, icon = icon,
                                                onClick = action, enabled = row.enabled,
                                                modifier = control, colors = colors, transformation = face,
                                            )
                                        } else {
                                            SwitchButton(
                                                checked = row.checked, onCheckedChange = { action() },
                                                label = label, secondaryLabel = secondary, icon = icon,
                                                enabled = row.enabled, modifier = control,
                                                transformation = face,
                                            )
                                        }
                                    }
                                    WearCatalogProjection.Kind.Radio ->
                                        error("unadmitted native radio group")
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
