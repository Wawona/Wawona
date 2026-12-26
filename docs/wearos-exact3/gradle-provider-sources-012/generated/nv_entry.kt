package exact.android.app

import exact.android.*

class GeneratedExactModuleEntry : ExactModuleEntry {
    override fun create(context: ExactModuleContext) = object : ExactModule(context) {
        private val m0 = lazy<ExactModule> { exact.local.wear_material3.exactModule(context) }
        override val views = mapOf(
            "local-s14-wear-material3-wear-material-screen" to ExactNativeFactory.bind(m0, "wear-material-screen"),
        )
        override fun destroy() {
            if (m0.isInitialized()) runCatching { m0.value.destroy() }
        }
    }
}
