package com.wawona.wearreference

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.runtime.Composable
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.style.TextOverflow
import androidx.wear.compose.foundation.lazy.TransformingLazyColumn
import androidx.wear.compose.foundation.lazy.rememberTransformingLazyColumnState
import androidx.wear.compose.material3.AppScaffold
import androidx.wear.compose.material3.Button
import androidx.wear.compose.material3.ButtonDefaults
import androidx.wear.compose.material3.ButtonGroupDefaults
import androidx.wear.compose.material3.ButtonGroup
import androidx.wear.compose.material3.EdgeButton
import androidx.wear.compose.material3.EdgeButtonSize
import androidx.wear.compose.material3.FilledTonalIconButton
import androidx.wear.compose.material3.Icon
import androidx.wear.compose.material3.ListHeader
import androidx.wear.compose.material3.MaterialTheme
import androidx.wear.compose.material3.ScreenScaffold
import androidx.wear.compose.material3.dynamicColorScheme
import androidx.wear.compose.material3.SurfaceTransformation
import androidx.wear.compose.material3.Text
import androidx.wear.compose.material3.lazy.rememberTransformationSpec
import androidx.wear.compose.material3.lazy.transformedHeight

/** The four sample machines Wawona's Contract shows on a watch. */
data class Machine(val id: String, val name: String, val subtitle: String, val icon: Int, val tint: Color)

val sampleMachines = listOf(
    Machine("apple-container", "Apple Container", "Apple Container · bridge", R.drawable.ic_machine_container, Color(0xFF8E8E93)),
    Machine("desktop-linux", "Desktop Linux", "pairing helper · bridge", R.drawable.ic_machine_desktop, Color(0xFF34C759)),
    Machine("lab-box", "Lab box", "ssh · bridge advanced", R.drawable.ic_machine_link, Color(0xFFAF52DE)),
    Machine("travel-laptop", "Travel laptop", "wawona-bridge · socket", R.drawable.ic_machine_open, Color(0xFFFF9500)),
)

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent { MachinesApp() }
    }
}

/**
 * Stock Wear OS list screen, written the way the Wear Compose Material3
 * samples write one: AppScaffold (TimeText), ScreenScaffold with an
 * EdgeButton for the primary action, and a TransformingLazyColumn whose items
 * use transformedHeight + SurfaceTransformation from one TransformationSpec.
 * Test tags are exported as resource ids only so the CI job can measure it.
 */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun MachinesApp() {
    // Same colour scheme and default Wear typography as Exact's stock renderer,
    // so the side-by-side compares layout and not theme.
    val scheme = dynamicColorScheme(LocalContext.current) ?: MaterialTheme.colorScheme
    MaterialTheme(colorScheme = scheme) {
        AppScaffold(modifier = Modifier.semantics { testTagsAsResourceId = true }) {
            val listState = rememberTransformingLazyColumnState()
            val transformationSpec = rememberTransformationSpec()
            ScreenScaffold(
                scrollState = listState,
                edgeButton = {
                    EdgeButton(
                        onClick = {},
                        modifier = Modifier.testTag("ref-add"),
                        buttonSize = EdgeButtonSize.Medium,
                    ) {
                        Icon(painterResource(R.drawable.ic_add), contentDescription = "Add machine")
                    }
                },
            ) { contentPadding ->
                TransformingLazyColumn(
                    state = listState,
                    contentPadding = contentPadding,
                    modifier = Modifier.fillMaxSize().testTag("ref-list"),
                ) {
                    item(key = "title") {
                        ListHeader(
                            modifier = Modifier.fillMaxWidth().transformedHeight(this, transformationSpec).testTag("ref-title"),
                            transformation = SurfaceTransformation(transformationSpec),
                        ) { Text("Machines") }
                    }
                    item(key = "actions") {
                        // Secondary actions: one ButtonGroup row of icon buttons under the title.
                        ButtonGroup(
                            modifier = Modifier.fillMaxWidth().transformedHeight(this, transformationSpec)
                                .minimumVerticalContentPadding(ButtonGroupDefaults.minimumVerticalListContentPadding)
                                .testTag("ref-actions"),
                        ) {
                            FilledTonalIconButton(onClick = {}, modifier = Modifier.weight(1f).testTag("ref-search")) {
                                Icon(painterResource(R.drawable.ic_search), contentDescription = "Search machines")
                            }
                            FilledTonalIconButton(onClick = {}, modifier = Modifier.weight(1f).testTag("ref-settings")) {
                                Icon(painterResource(R.drawable.ic_settings), contentDescription = "Settings")
                            }
                        }
                    }
                    items(sampleMachines.size, key = { sampleMachines[it].id }) { index ->
                        val m = sampleMachines[index]
                        Button(
                            onClick = {},
                            modifier = Modifier.fillMaxWidth().transformedHeight(this, transformationSpec)
                                .minimumVerticalContentPadding(ButtonDefaults.minimumVerticalListContentPadding)
                                .testTag("ref-row-${m.id}"),
                            transformation = SurfaceTransformation(transformationSpec),
                            icon = { Icon(painterResource(m.icon), contentDescription = null, tint = m.tint) },
                            label = { Text(m.name, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                            secondaryLabel = { Text(m.subtitle, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                        )
                    }
                }
            }
        }
    }
}
