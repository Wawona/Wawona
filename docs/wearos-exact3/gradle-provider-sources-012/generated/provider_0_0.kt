package exact.local.wear_material3

import android.app.Activity
import exact.android.ExactModule
import exact.android.ExactModuleContext
import exact.android.ExactNativeEvents
import exact.android.ExactNativeFactory
import exact.android.ExactNativeInstance
import exact.android.ExactNativeView
import exact.wear.material3.WearMaterialScreen
import exact.wear.material3.WearScreenModel

private class WearMaterialInstance(
    module: WearMaterialModule,
    props: Map<String, String>,
    events: ExactNativeEvents,
) : ExactNativeInstance(events) {
    private val screen = WearMaterialScreen(
        module.androidContext as? Activity ?: error("Wear material requires the active Android Activity"),
        onAction = { events.event("edgePressed") },
        onSelected = { events.event("selected", it) },
    )
    override val view: ExactNativeView get() = screen.view

    init { setProps(props) }

    override fun setProps(props: Map<String, String>) {
        screen.update(WearScreenModel(
            mode = requireNotNull(props["mode"]),
            headline = requireNotNull(props["headline"]),
            actionLabel = props["actionLabel"].orEmpty(),
            cardTitle = props["cardTitle"].orEmpty(),
            cardBody = props["cardBody"].orEmpty(),
            itemLabel = props["itemLabel"].orEmpty(),
        ))
    }

    override fun destroy() = screen.close()
}

class WearMaterialModule(context: ExactModuleContext) : ExactModule(context) {
    override val views = mapOf(
        "wear-material-screen" to ExactNativeFactory.of<WearMaterialModule> { module, props, events ->
            WearMaterialInstance(module, props, events)
        },
    )
}

fun exactModule(context: ExactModuleContext): ExactModule = WearMaterialModule(context)
