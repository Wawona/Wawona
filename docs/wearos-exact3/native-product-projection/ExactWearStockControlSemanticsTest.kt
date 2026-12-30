package exact.android

import androidx.compose.ui.Modifier
import androidx.compose.ui.node.ModifierNodeElement
import androidx.compose.ui.node.SemanticsModifierNode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsConfiguration
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics

/**
 * JVM check of the Command row semantics against the real compose-ui
 * 1.10.6 modifier nodes.
 *
 * The fold copies LayoutNode.calculateSemanticsConfiguration (tail to head,
 * a clearing node resets). The stock Button's click is modeled by the
 * merging Role.Button + OnClick node it adds. Rendering and accessibility
 * dumps happen only on the emulator.
 */
object ExactWearStockControlSemanticsTest {
    private fun fold(modifier: Modifier): SemanticsConfiguration {
        val nodes = modifier.foldIn(mutableListOf<SemanticsModifierNode>()) { acc, element ->
            val node = (element as? ModifierNodeElement<*>)?.create()
            if (node is SemanticsModifierNode) acc.add(node)
            acc
        }
        var config = SemanticsConfiguration()
        for (node in nodes.asReversed()) {
            if (node.shouldClearDescendantSemantics) {
                config = SemanticsConfiguration()
                config.isClearingSemantics = true
            }
            if (node.shouldMergeDescendantSemantics) config.isMergingSemanticsOfDescendants = true
            with(node) { config.applySemantics() }
        }
        return config
    }

    /** What the stock Wear Material3 Button's combinedClickable contributes. */
    private val stockButtonClick = Modifier.semantics(mergeDescendants = true) {
        role = Role.Button
        onClick { true }
    }

    private fun row(label: String, enabled: Boolean = true, selected: Boolean = false) =
        WearCatalogProjection.Row(
            target = WearCatalogProjection.Target(8, 3, 3), identity = 3 to 3,
            kind = WearCatalogProjection.Kind.Command,
            labels = listOf("Apple Container", "Apple Container · bridge"),
            accessibleLabel = label, symbols = emptyList(),
            enabled = enabled, selected = selected, checked = false,
        )

    /** The accessibility delegate's choices for the row's clickable node, given its unmerged config. */
    private fun SemanticsConfiguration.dumped(hasSemanticChildren: Boolean): Triple<String?, String?, Boolean> {
        val leaf = isClearingSemantics || !hasSemanticChildren
        val role = getOrElseNullable(SemanticsProperties.Role) { null }
        val className = if (role == Role.Button && leaf) "android.widget.Button" else "android.view.View"
        val description = if (!isMergingSemanticsOfDescendants || leaf)
            getOrElseNullable(SemanticsProperties.ContentDescription) { null }?.firstOrNull() else null
        return Triple(className, description, contains(SemanticsActions.OnClick))
    }

    @JvmStatic fun main(args: Array<String>) {
        // Button-group members: icon only when there is no visible text and the slot is narrow.
        val search = "symbol:search"
        fun cmd(labels: List<String>, accessible: String, symbols: Int, kind: WearCatalogProjection.Kind = WearCatalogProjection.Kind.Command) =
            WearCatalogProjection.Row(
                target = WearCatalogProjection.Target(8, 4, 4), identity = 4 to 4, kind = kind,
                labels = labels, accessibleLabel = accessible,
                symbols = List(symbols) { WearCatalogProjection.Symbol(search, null) },
                enabled = true, selected = false, checked = false,
            )
        check(cmd(listOf("Search machines"), "Search machines", 1).isIconButton(130, 406))
        check(!cmd(listOf("Search machines"), "Search machines", 1).isIconButton(406, 406)) { "full-width row stays a Button" }
        check(!cmd(listOf("Search"), "Search machines", 1).isIconButton(130, 406)) { "visible text stays a Button" }
        check(!cmd(listOf("Search machines"), "Search machines", 0).isIconButton(130, 406)) { "no symbol, no icon button" }
        check(!cmd(listOf("Search machines"), "Search machines", 1, WearCatalogProjection.Kind.Toggle).isIconButton(130, 406))
        check(!cmd(listOf("Search machines"), "Search machines", 1).isIconButton(130, 0))
        check(!cmd(listOf("Search machines"), "Search machines", 1).isIconButton(244, 406)) { "60% or wider stays a Button" }
        // EdgeButton: icon only, at least 80% of the list's width and 60 dp high (density 2).
        val add = cmd(listOf("Add Machine"), "Add Machine", 1)
        check(add.isEdgeButton(406, 140, 454, 2f)) { "full-width icon-only closing action is the EdgeButton" }
        check(add.isEdgeButton(322, 140, 360, 2f))
        check(!add.isEdgeButton(406, 104, 454, 2f)) { "a 52 dp row is not an EdgeButton" }
        check(!add.isEdgeButton(199, 140, 454, 2f)) { "a group member is not an EdgeButton" }
        check(!cmd(listOf("Add"), "Add Machine", 1).isEdgeButton(406, 140, 454, 2f)) { "visible text stays a Button" }
        check(!cmd(listOf("Add Machine"), "Add Machine", 0).isEdgeButton(406, 140, 454, 2f)) { "no symbol, no EdgeButton" }
        check(!cmd(listOf("Add Machine"), "Add Machine", 1, WearCatalogProjection.Kind.Toggle).isEdgeButton(406, 140, 454, 2f))
        check(!add.isIconButton(406, 454)) { "the EdgeButton is not also a group member" }
        val label = "Apple Container, Apple Container · bridge, Container"
        var clicks = 0
        val fixed = fold(Modifier.exactWearCommandSemantics(row(label)) { clicks++ }.then(stockButtonClick))
        check(fixed.isClearingSemantics) { "row must not keep semantic children" }
        check(fixed.getOrElseNullable(SemanticsProperties.Role) { null } == Role.Button)
        check(fixed.getOrElseNullable(SemanticsProperties.ContentDescription) { null } == listOf(label))
        check(!fixed.contains(SemanticsProperties.Disabled))
        check(!fixed.contains(SemanticsProperties.Selected))
        check(fixed.dumped(hasSemanticChildren = true) == Triple("android.widget.Button", label, true)) {
            "dump: ${fixed.dumped(true)}"
        }
        check(fixed[SemanticsActions.OnClick].action!!.invoke() && clicks == 1) { "a11y click must reach the row action" }

        val disabled = fold(Modifier.exactWearCommandSemantics(row(label, enabled = false)) {}.then(stockButtonClick))
        check(disabled.contains(SemanticsProperties.Disabled))
        val selected = fold(Modifier.exactWearCommandSemantics(row(label, selected = true)) {}.then(stockButtonClick))
        check(selected.getOrElseNullable(SemanticsProperties.Selected) { null } == true)

        // Negative control: the previous row modifier left the merged Button
        // with children, so its name and class moved to synthetic children.
        val previous = fold(Modifier.semantics { contentDescription = label }.then(stockButtonClick))
        check(previous.dumped(hasSemanticChildren = true) == Triple("android.view.View", null, true)) {
            "previous: ${previous.dumped(true)}"
        }
        println("Wear Command row semantics: one clickable android.widget.Button named by aria-label; enabled, disabled, selected, a11y click, previous-split control, icon-button group members, EdgeButton admission all PASS")
    }
}
