package exact.android

/** JVM tests against the actual immutable Exact host JAR, not a fake Scene type. */
object WearCatalogProjectionTest {
    @JvmStatic fun main(args: Array<String>) {
        fun scene(): SceneState = SceneState().apply {
            revision = 8
            roots = intArrayOf(1)
            fun node(id: Int, parent: Int, kind: Int, role: Int = ROLE_NONE) =
                SceneNode(id).also {
                    it.parentId = parent; it.kind = kind; it.role = role
                    it.width = 160f; it.height = 48f; it.generation = 3
                    nodes[id] = it
                }
            node(1, 0, KIND_SCROLL, ROLE_LIST).apply {
                children = intArrayOf(2, 3, 6, 7, 8); flags = FLAG_SCROLLS
            }
            node(2, 1, KIND_TEXT, ROLE_HEADING).text = "Machines"
            node(3, 1, KIND_BUTTON, ROLE_BUTTON).apply {
                children = intArrayOf(4, 5, 9); flags = FLAG_PRESSABLE or FLAG_AX_SELECTED
                label = "Desktop Linux, Remote"
            }
            node(4, 3, KIND_TEXT).text = "Desktop Linux"
            node(5, 3, KIND_TEXT).text = "Remote"
            node(9, 3, KIND_IMAGE).apply { imageUrl = "symbol:open-app"; flags = FLAG_AX_HIDDEN }
            node(6, 1, KIND_BUTTON, ROLE_RADIO).apply {
                text = "Pinned"; flags = FLAG_PRESSABLE or FLAG_AX_CHECKED
            }
            node(7, 1, KIND_BUTTON, ROLE_SWITCH).apply {
                text = "Thumbnails"; flags = FLAG_DISABLED or FLAG_AX_CHECKED
            }
            node(8, 1, KIND_TEXT).apply { text = "Covered"; flags = FLAG_COVERED }
        }
        fun ready(s: SceneState) = (WearCatalogProjection.project(s, 1) as WearCatalogProjection.Result.Ready).value
        fun refused(s: SceneState) = check(WearCatalogProjection.project(s, 1) is WearCatalogProjection.Result.Refused)
        val s = scene()
        val r = ready(s)
        check(r.rows.map { it.kind } == listOf(
            WearCatalogProjection.Kind.Heading, WearCatalogProjection.Kind.Command,
            WearCatalogProjection.Kind.Radio, WearCatalogProjection.Kind.Toggle))
        check(r.rows[1].labels == listOf("Desktop Linux", "Remote"))
        check(r.rows[1].symbols == listOf(WearCatalogProjection.Symbol("symbol:open-app", null, 160f, 48f)))
        check(r.rows[1].accessibleLabel == "Desktop Linux, Remote" && r.rows[1].selected)
        check(r.rows[2].checked && r.rows[2].enabled)
        check(r.rows[3].checked && !r.rows[3].enabled && r.rows[3].target == null)
        var calls = 0
        val token = checkNotNull(r.rows[1].target)
        check(WearCatalogProjection.dispatch(s, token) { rev, id, gen ->
            check(rev == 8L && id == 3 && gen == 3)
            calls++
        })
        check(calls == 1)
        s.revision++
        check(!WearCatalogProjection.dispatch(s, token) { _, _, _ -> error("stale revision dispatched") })
        s.revision--
        s.nodes.getValue(3).generation++
        check(!WearCatalogProjection.dispatch(s, token) { _, _, _ -> error("stale generation dispatched") })
        s.nodes.getValue(3).generation--
        s.nodes.getValue(3).flags = FLAG_PRESSABLE or FLAG_DISABLED
        check(!WearCatalogProjection.dispatch(s, token) { _, _, _ -> error("disabled dispatched") })
        s.nodes.getValue(3).flags = FLAG_PRESSABLE
        s.nodes.getValue(1).flags = FLAG_SCROLLS or FLAG_COVERED
        check(!WearCatalogProjection.dispatch(s, token) { _, _, _ -> error("covered dispatched") })
        refused(s)
        val nested = scene()
        nested.nodes.getValue(4).kind = KIND_BUTTON
        nested.nodes.getValue(4).flags = FLAG_PRESSABLE
        refused(nested)
        val fields = scene()
        fields.nodes.getValue(6).kind = KIND_FIELD
        refused(fields)
        val resolved = scene()
        resolved.nodes.getValue(9).apply {
            imageUrl = "exact-vec:0,0,24,24,1:M0,0;L24,24;Z"
            textFlags = 16; textColor = 0xFF00AA44.toInt()
        }
        check(ready(resolved).rows[1].symbols == listOf(WearCatalogProjection.Symbol("exact-vec:0,0,24,24,1:M0,0;L24,24;Z", 0xFF00AA44.toInt(), 160f, 48f)))
        val image = scene()
        image.nodes.getValue(9).imageUrl = "assets/private.png"
        refused(image)
        val duplicate = scene()
        duplicate.nodes.getValue(1).children = intArrayOf(2, 3, 3)
        refused(duplicate)
        val missing = scene()
        missing.nodes.remove(5)
        refused(missing)
        val owner = scene()
        owner.nodes.getValue(4).parentId = 6
        refused(owner)
        val noName = scene()
        noName.nodes.getValue(6).text = ""
        refused(noName)
        val reorder = scene()
        reorder.nodes.getValue(1).children = intArrayOf(2, 6, 3, 7, 8)
        check(ready(reorder).rows[1].identity == (6 to 3) && ready(reorder).rows[2].identity == (3 to 3))
        println("Wear native catalog semantic projection: actual Exact SceneState; all assertions passed")
    }
}
