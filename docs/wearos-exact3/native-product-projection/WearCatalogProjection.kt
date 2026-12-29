package exact.android

/**
 * Native Wear catalog admission candidate. Extract a semantic list directly
 * from Exact's live SceneState, never from product IDs or a parallel model.
 * Rendering/admission are kept separate: unsupported interactive descendants
 * refuse the entire list instead of silently dropping an action.
 *
 * Caller chooses the active ROLE_LIST node and owns mounting, scroll, and
 * event dispatch. A successful projection alone is not native painting.
 */
object WearCatalogProjection {
    data class Target(val revision: Long, val id: Int, val generation: Int)
    data class Symbol(val spec: String, val tint: Int?, val widthDp: Float = 0f, val heightDp: Float = 0f)
    data class Row(
        val target: Target?,
        val identity: Pair<Int, Int>,
        val kind: Kind,
        val labels: List<String>,
        val accessibleLabel: String,
        val symbols: List<Symbol>,
        val enabled: Boolean,
        val selected: Boolean,
        val checked: Boolean,
    )
    enum class Kind { Heading, Information, Command, Toggle, Radio }
    data class Catalog(val revision: Long, val listId: Int, val rows: List<Row>)
    sealed interface Result {
        data class Ready(val value: Catalog) : Result
        data class Refused(val reason: String) : Result
    }

    private class Refusal(message: String) : IllegalArgumentException(message)
    private fun refuse(reason: String): Nothing = throw Refusal(reason)

    private fun visible(node: SceneNode): Boolean =
        !node.inert && !node.isCovered && node.opacity > 0f &&
            node.width > 0f && node.height > 0f

    private fun active(scene: SceneState, id: Int): Boolean {
        var current = scene.nodes[id] ?: return false
        val visited = HashSet<Int>()
        while (true) {
            if (!visited.add(current.id) || !visible(current)) return false
            val parent = current.parentId
            if (parent == 0) return scene.roots.contains(current.id)
            val owner = scene.nodes[parent] ?: return false
            if (!owner.children.contains(current.id)) return false
            current = owner
        }
    }

    fun project(scene: SceneState, listId: Int): Result = try {
        val root = scene.nodes[listId] ?: refuse("missing list")
        if (root.role != ROLE_LIST || !active(scene, listId) || root.isAxHidden) {
            refuse("not an active semantic list")
        }
        val rows = ArrayList<Row>()
        val visited = HashSet<Int>()
        fun enter(node: SceneNode, depth: Int) {
            if (depth > MAX_SCENE_DEPTH || !visited.add(node.id)) {
                refuse("cyclic or duplicate scene node")
            }
        }
        fun children(node: SceneNode): List<SceneNode> = node.children.map { id ->
            val child = scene.nodes[id] ?: refuse("missing scene child")
            if (child.parentId != node.id) refuse("invalid child ownership")
            child
        }
        fun isAction(node: SceneNode): Boolean =
            node.kind == KIND_BUTTON || node.kind == KIND_PRESSABLE || node.isPressable

        fun projectAction(node: SceneNode, depth: Int): Row {
            if (scene.isEffectivelyAxHidden(node.id) || node.isPointerNone) refuse("action has no accessible target")
            if (!node.isDisabled && !node.isPressable) refuse("action lacks native press")
            if (node.gestureSpec.isNotEmpty()) refuse("gesture-bearing action needs an explicit native mapping")
            val labels = ArrayList<String>()
            val symbols = ArrayList<Symbol>()
            fun collect(child: SceneNode, level: Int) {
                if (!visible(child)) return
                enter(child, level)
                if (isAction(child) || child.isEditable || child.isScrollable ||
                    child.kind == KIND_NATIVE_VIEW || child.kind == KIND_VIDEO) {
                    refuse("mixed/nested interactive row")
                }
                when (child.kind) {
                    KIND_TEXT -> if (child.text.isNotBlank()) labels.add(child.text)
                    KIND_IMAGE -> {
                        if (!child.imageUrl.startsWith("symbol:") && !child.imageUrl.startsWith("exact-vec:")) refuse("non-symbol image needs a native mapping")
                        symbols.add(Symbol(child.imageUrl, if (child.hasTextColor) child.textColor else null, child.shownWidth, child.shownHeight))
                    }
                    KIND_BOX -> Unit
                    else -> refuse("unsupported action descendant")
                }
                children(child).forEach { collect(it, level + 1) }
            }
            if (node.text.isNotBlank()) labels.add(node.text)
            children(node).forEach { collect(it, depth + 1) }
            val accessible = node.label.ifBlank { labels.joinToString(", ") }
            if (accessible.isBlank()) refuse("unnamed action")
            val kind = when (node.role) {
                ROLE_SWITCH, ROLE_CHECKBOX, ROLE_MENUITEM_CHECKBOX -> Kind.Toggle
                ROLE_RADIO, ROLE_MENUITEM_RADIO -> Kind.Radio
                ROLE_NONE, ROLE_BUTTON, ROLE_OPTION, ROLE_MENUITEM, ROLE_LINK, ROLE_TAB -> Kind.Command
                else -> refuse("unsupported action role ${node.role}")
            }
            return Row(
                target = if (node.isDisabled) null else Target(scene.revision, node.id, node.generation),
                identity = node.id to node.generation, kind = kind,
                labels = labels.ifEmpty { listOf(accessible) }, accessibleLabel = accessible,
                symbols = symbols, enabled = !node.isDisabled, selected = node.isAxSelected,
                checked = node.isAxChecked,
            )
        }
        fun visit(node: SceneNode, depth: Int) {
            if (!visible(node)) return
            enter(node, depth)
            if (node.isEditable || node.kind == KIND_NATIVE_VIEW || node.kind == KIND_VIDEO ||
                (node.id != root.id && node.isScrollable)) {
                refuse("independent field/scroll/presenter requires a separate native adapter")
            }
            if (isAction(node)) {
                rows.add(projectAction(node, depth))
                return
            }
            when (node.kind) {
                KIND_TEXT -> if (node.text.isNotBlank()) {
                    rows.add(Row(
                        target = null, identity = node.id to node.generation,
                        kind = if (node.role == ROLE_HEADING) Kind.Heading else Kind.Information,
                        labels = listOf(node.text), accessibleLabel = node.label.ifBlank { node.text },
                        symbols = emptyList(), enabled = false, selected = false, checked = false,
                    ))
                }
                KIND_BOX, KIND_SCROLL -> Unit
                // A standalone icon/image must not silently disappear.
                else -> refuse("unsupported list content kind ${node.kind}")
            }
            children(node).forEach { visit(it, depth + 1) }
        }
        visit(root, 0)
        Result.Ready(Catalog(scene.revision, listId, rows))
    } catch (e: Refusal) {
        Result.Refused(requireNotNull(e.message))
    }

    /** Native click handlers must bind this exact generation/revision and
     * verify target liveness again before invoking Exact's owner dispatch. */
    fun dispatch(scene: SceneState, target: Target, press: (Long, Int, Int) -> Unit): Boolean {
        if (scene.revision != target.revision || !active(scene, target.id)) return false
        val current = scene.nodes[target.id] ?: return false
        if (current.generation != target.generation || !current.isPressable ||
            current.isDisabled || current.isPointerNone || scene.isEffectivelyAxHidden(current.id)) return false
        press(target.revision, target.id, target.generation)
        return true
    }
}
