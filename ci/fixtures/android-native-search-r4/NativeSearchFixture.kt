package exact.android

import android.app.Activity
import android.app.Instrumentation
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Rect
import android.os.Bundle
import android.os.SystemClock
import android.view.MotionEvent
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.inputmethodservice.InputMethodService
import android.widget.Button
import android.view.accessibility.AccessibilityNodeInfo
import android.graphics.Color
import android.widget.FrameLayout
import android.widget.SearchView
import android.widget.LinearLayout
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.io.File
import kotlin.math.roundToInt

// Independent Android View adapter fixture: no product Activity, Rust JNI or live session claim.
class NativeSearchFixtureActivity : Activity() {
    internal val scene = SceneState()
    internal lateinit var host: ExactFieldHost
    internal lateinit var overlay: FrameLayout
    internal lateinit var stock: SearchView
    internal val edits = mutableListOf<String>()
    internal val submits = mutableListOf<String?>()
    internal var revision = 0L
    private data class FieldSpec(val search:Boolean,val text:String,val flags:Int,val width:Float,val height:Float,
                                 val clipHeight:Float,val rtl:Boolean,val clipLeft:Float,val clipWidth:Float,val secure:Boolean,val submit:Boolean)
    private lateinit var model: FieldSpec
    // Explicit test model updates advance epoch; accepted engine echoes retain that epoch.
    private var modelEpoch=0L
    private var pendingEchoes=0
    private val echoErrors=mutableListOf<String>()
    internal fun requireEchoDrained() { check(pendingEchoes==0 && echoErrors.isEmpty()) { "pending=$pendingEchoes errors=$echoErrors" } }
    private fun acceptedEcho(id:Int, rev:Long, gen:Int, text:String?, settled:FieldSettlement) {
        val epoch=modelEpoch
        if (id!=10 || scene.nodes[id]?.generation!=gen || scene.revision!=rev) {
            echoErrors.add("invalid callback identity id=$id revision=$rev generation=$gen")
            settled(gen,false,false)
            return
        }
        pendingEchoes++
        // Actual native edit arrives first; the isolated fixture models accepted engine
        // response on a queued main-loop turn, then settles the native pending edit.
        // Preserve current scene geometry, traits, direction, clipping and generation.
        overlay.post {
            var accepted=false
            try {
                check(epoch==modelEpoch && scene.nodes[id]?.generation==gen) { "stale model echo" }
                if(text!=null) publishWire(model.copy(text=text))
                accepted=true
            } catch(t:Throwable) { echoErrors.add(t.toString()) }
            finally { pendingEchoes--; settled(gen,accepted,false) }
        }
    }
    internal val dp: Float get() = resources.displayMetrics.density
    internal val dark: Boolean get() = resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
    override fun onCreate(savedInstanceState: Bundle?) {
        setTheme(if (dark) android.R.style.Theme_Material_NoActionBar else android.R.style.Theme_Material_Light_NoActionBar)
        super.onCreate(savedInstanceState)
        val column = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL }
        stock = SearchView(this).apply { setIconifiedByDefault(false); queryHint = "Search items"; setQuery("alpha", false) }
        column.addView(stock, LinearLayout.LayoutParams((300*dp).roundToInt(), (56*dp).roundToInt()))
        overlay = FrameLayout(this)
        column.addView(overlay, LinearLayout.LayoutParams(-1, (230*dp).roundToInt()))
        setContentView(column)
        host = ExactFieldHost(this, packageName, overlay, scene, null,
            onDispatchText = FieldDispatch { id, rev, gen, value, _, settled -> edits.add(value); acceptedEcho(id,rev,gen,value,settled) },
            onDispatchSubmit = FieldDispatch { id, rev, gen, value, _, settled -> submits.add(value); acceptedEcho(id,rev,gen,value,settled) },
            onDispatchFocus = { _, _, _, _ -> })
        publish()
    }
    internal fun publish(search: Boolean = true, text: String = "alpha", flags: Int = 0,
                         width: Float = 300f, height: Float = 56f, clipHeight: Float = height, rtl: Boolean = false, clipLeft: Float = 0f, clipWidth: Float = width, secure: Boolean = false, submit: Boolean = true) {
        requireEchoDrained()
        modelEpoch++
        publishWire(FieldSpec(search,text,flags,width,height,clipHeight,rtl,clipLeft,clipWidth,secure,submit))
    }
    private fun publishWire(spec:FieldSpec) {
        model=spec
        val (search,text,flags,width,height,clipHeight,rtl,clipLeft,clipWidth,secure,submit)=spec
        // Same actual Scene wire encoding used by canonical JVM fixture, root container clips field.
        val b = ByteBuffer.allocate(1024).order(ByteOrder.LITTLE_ENDIAN)
        fun string(s: String) { val a=s.toByteArray(Charsets.UTF_8); b.putInt(a.size).put(a) }
        b.putLong(++revision).putInt(1).put(if (revision == 1L) 1.toByte() else 0.toByte())
        b.putInt(1).putInt(1).putInt(0).putInt(0).putInt(2)
        b.putInt(1).put((MASK_GEOM or MASK_CLIP or MASK_CHILDREN).toByte())
        b.putInt(1).put(KIND_BOX.toByte()).put(ROLE_NONE.toByte()).putInt(0).putInt(0)
        b.putFloat(0f).putFloat(0f).putFloat(width).putFloat(height).put(0.toByte())
        b.put(1.toByte()).putFloat(clipLeft).putFloat(0f).putFloat(clipWidth).putFloat(clipHeight)
        b.putInt(1).putInt(10)
        b.putInt(10).put((MASK_GEOM or MASK_TEXT_STR or MASK_META_STR).toByte())
        b.putInt(1).put(KIND_FIELD.toByte()).put(ROLE_TEXTBOX.toByte())
        b.putInt(FLAG_EDITABLE or flags or (if(submit) FLAG_FIELD_SUBMIT else 0) or (if(rtl) FLAG_LAYOUT_RTL else 0)).putInt(1)
        b.putFloat(0f).putFloat(0f).putFloat(width).putFloat(height).put(0.toByte())
        string(text); string("Search items"); string("native-search"); string(""); string("Search items")
        b.put(1.toByte()).putInt((if(search) SEARCH_BIT else 0) or (if(secure) (1 shl 17) else 0) or (7 shl 3) or (4 shl 6)).putInt(0)
        repeat(4) { b.putInt(0) }
        scene.applyDelta(b.array().copyOf(b.position()))
        overlay.layoutDirection = if (rtl) View.LAYOUT_DIRECTION_RTL else View.LAYOUT_DIRECTION_LTR
        host.sync(dark)
    }
    internal fun editor() = checkNotNull(host.bindings[10]).view
    override fun onDestroy() { if (::host.isInitialized) host.destroy(); super.onDestroy() }
}

class NativeSearchFixtureInstrumentation : Instrumentation() {
    private lateinit var a: NativeSearchFixtureActivity
    private var expectedTheme = ""
    private fun ui(block: () -> Unit) { var failure: Throwable?=null; runOnMainSync { try { block() } catch(t: Throwable) { failure=t } }; failure?.let { throw it }; waitForIdleSync() }
    private fun frames() {
        repeat(3) { SystemClock.sleep(80); waitForIdleSync() }
        if(::a.isInitialized) ui { a.requireEchoDrained() }
    }
    private fun awaitGate(name:String, timeoutMs:Long=10000, condition:()->Boolean) {
        val until=SystemClock.uptimeMillis()+timeoutMs
        while(SystemClock.uptimeMillis()<until) { if(condition()) { requireGate(name,true); return }; SystemClock.sleep(150); waitForIdleSync() }
        error("Timed out: $name")
    }
    private fun state(block: () -> Unit) { ui(block); frames() }
    private fun requireGate(name: String, ok: Boolean) { check(ok) { name }; sendStatus(2, Bundle().apply { putString("gate",name); putString("result","pass") }) }
    private fun xy(clear: Boolean): Pair<Float,Float> { var p=0f to 0f; ui { val v=a.editor(); val origin=IntArray(2); v.getLocationOnScreen(origin)
        val x=if(clear) { requireGate("live alpha before clear touch",v.text.toString()=="alpha" && a.scene.nodes[10]?.text=="alpha"); if(v.layoutDirection==View.LAYOUT_DIRECTION_RTL) v.clearTouchWidthPx/2f else v.width-v.clearTouchWidthPx/2f } else v.width/2f
        p=(origin[0]+x) to (origin[1]+v.height/2f) }; return p }
    private fun event(action:Int, down:Long, p:Pair<Float,Float>) { val e=MotionEvent.obtain(down,SystemClock.uptimeMillis(),action,p.first,p.second,0)
        e.source=android.view.InputDevice.SOURCE_TOUCHSCREEN
        try { check(uiAutomation.injectInputEvent(e,true)) } finally { e.recycle() } }
    private fun tapPoint(p:Pair<Float,Float>) { val t=SystemClock.uptimeMillis(); event(MotionEvent.ACTION_DOWN,t,p); event(MotionEvent.ACTION_UP,t,p); frames() }
    private fun clipProbe(axis:String,size:Float,rtl:Boolean,span:Int) {
        var target=0f to 0f
        ui {
            val v=a.editor(); requireGate("$axis live alpha before boundary touch",v.text.toString()=="alpha" && a.scene.nodes[10]?.text=="alpha"); val clip=v.viewportClip ?: Rect(0,0,v.width,v.height)
            val start=if(rtl) 0 else v.width-span; val end=if(rtl) span else v.width
            val left=maxOf(start,clip.left); val right=minOf(end,clip.right)
            val visible=if(axis=="horizontal") right-left else clip.height()
            requireGate("$axis measured $size dp RTL=$rtl",visible==(size*a.dp).roundToInt())
            val loc=IntArray(2); v.getLocationOnScreen(loc)
            target=loc[0]+(left+right)/2f to loc[1]+(clip.top+clip.bottom)/2f
            requireGate("$axis visual admission $size dp RTL=$rtl",v.hasSearchClear==(size==48f))
        }
        requireGate("$axis retained active AX $size",activeAxCount()==1)
        tapPoint(target)
        ui { requireGate("$axis actual hit $size dp RTL=$rtl",a.editor().text.toString()==(if(size==48f) "" else "alpha")) }
    }
    private fun tap(clear:Boolean) { val p=xy(clear); val t=SystemClock.uptimeMillis(); event(MotionEvent.ACTION_DOWN,t,p); event(MotionEvent.ACTION_UP,t,p); frames() }
    private fun save(tag:String) { val bmp=checkNotNull(uiAutomation.takeScreenshot()); val out=File(a.filesDir,"$tag.png"); out.outputStream().use { check(bmp.compress(android.graphics.Bitmap.CompressFormat.PNG,100,it)) }; bmp.recycle() }
    private fun applicationRoot():AccessibilityNodeInfo {
        val deadline=SystemClock.uptimeMillis()+10000
        while(SystemClock.uptimeMillis()<deadline) {
            val roots=uiAutomation.windows.filter { it.type==android.view.accessibility.AccessibilityWindowInfo.TYPE_APPLICATION }.mapNotNull { it.root }
            val matching=roots.filter { it.packageName?.toString()==a.packageName }
            if(matching.size==1) {
                val result=matching.single(); roots.filter { it!==result }.forEach { it.recycle() }; return result
            }
            roots.forEach { it.recycle() }; SystemClock.sleep(150); waitForIdleSync()
        }
        error("Fixture application AX root absent or ambiguous; cannot assert hidden node")
    }
    private fun activeNodes():List<AccessibilityNodeInfo> {
        val root=applicationRoot()
        val matches=mutableListOf<AccessibilityNodeInfo>()
        // Traverse actual node infos; custom viewIdResourceName need not have a real resource ID.
        fun visit(node:AccessibilityNodeInfo) {
            if(node.viewIdResourceName=="${a.packageName}:id/native-search") matches.add(AccessibilityNodeInfo.obtain(node))
            for(i in 0 until node.childCount) node.getChild(i)?.let { try { visit(it) } finally { it.recycle() } }
        }
        try { visit(root); return matches } finally { root.recycle() }
    }
    private fun activeVisibleCount():Int { val nodes=activeNodes(); return try { nodes.count { it.isVisibleToUser } } finally { nodes.forEach { it.recycle() } } }
    private fun activeAxCount():Int { val nodes=activeNodes(); return try { nodes.filter { it.isVisibleToUser }.sumOf { node->node.actionList.count { it.id==EXACT_SEARCH_CLEAR_ACTION_ID } } } finally { nodes.forEach { it.recycle() } } }
    private fun imeButton(label:String) {
        awaitGate("installed IME button $label") {
            val roots=uiAutomation.windows.mapNotNull { it.root }
            try {
                for(root in roots) {
                    val nodes=root.findAccessibilityNodeInfosByText(label)
                    try { if(nodes.any { it.text?.toString()==label && it.isVisibleToUser && it.performAction(AccessibilityNodeInfo.ACTION_CLICK) }) return@awaitGate true } finally { nodes.forEach { it.recycle() } }
                }
                false
            } finally { roots.forEach { it.recycle() } }
        }; frames()
    }
    private fun axCount(): Int { var count=0; ui { val n=a.editor().createAccessibilityNodeInfo(); count=n.actionList.count { it.id==EXACT_SEARCH_CLEAR_ACTION_ID }; n.recycle() }; return count }
    private fun telemetry(label:String) { ui {
        val v=a.editor(); val r=Rect(); v.getGlobalVisibleRect(r)
        fun luminance(c:Int):Double { fun linear(n:Int):Double { val x=n/255.0; return if(x<=0.04045) x/12.92 else Math.pow((x+0.055)/1.055,2.4) }; return 0.2126*linear(Color.red(c))+0.7152*linear(Color.green(c))+0.0722*linear(Color.blue(c)) }
        val bg=(v.background as? android.graphics.drawable.GradientDrawable)?.color?.defaultColor
            ?: error("Exact actual native solid GradientDrawable unavailable for contrast")
        val f=luminance(v.currentTextColor); val b=luminance(bg); val contrast=(maxOf(f,b)+0.05)/(minOf(f,b)+0.05)
        val line="$label density=${a.dp} themeDark=${a.dark} view=${v.width}x${v.height} clip=${v.viewportClip} visible=$r compoundEnd=${v.compoundPaddingEnd} target=${v.clearTouchWidthPx} textArgb=${v.currentTextColor} bgArgb=$bg contrast=$contrast"
        File(a.filesDir,"geometry.txt").appendText(line+"\n")
        fun findEdit(view:View): android.widget.EditText? {
            if(view is android.widget.EditText) return view
            if(view is android.view.ViewGroup) for(i in 0 until view.childCount) findEdit(view.getChildAt(i))?.let { return it }
            return null
        }
        val stockEdit=checkNotNull(findEdit(a.stock)); val sr=Rect(); stockEdit.getGlobalVisibleRect(sr)
        val stockBg=(stockEdit.background as? android.graphics.drawable.ColorDrawable)?.color
            ?: (stockEdit.background as? android.graphics.drawable.GradientDrawable)?.color?.defaultColor
        val stockContrast=stockBg?.let { val sf=luminance(stockEdit.currentTextColor); val sb=luminance(it); (maxOf(sf,sb)+0.05)/(minOf(sf,sb)+0.05) }
        File(a.filesDir,"geometry.txt").appendText("stock reference bounds=$sr textArgb=${stockEdit.currentTextColor} bgArgb=$stockBg contrast=${stockContrast ?: "not-solid-measurable; inspect captured pixels"}\n")
        requireGate("$label exact text contrast",contrast>=4.5)
    } }
    private fun saveAx(tag:String) {
        applicationRoot().recycle()
        File(a.filesDir,"$tag.xml").outputStream().use { stream ->
            val xml=android.util.Xml.newSerializer(); xml.setOutput(stream,"UTF-8"); xml.startDocument("UTF-8",true)
            fun node(n:AccessibilityNodeInfo) {
                val bounds=Rect(); n.getBoundsInScreen(bounds)
                xml.startTag(null,"node"); xml.attribute(null,"class",n.className.toString()); xml.attribute(null,"id",n.viewIdResourceName.orEmpty())
                xml.attribute(null,"text",n.text?.toString().orEmpty()); xml.attribute(null,"bounds",bounds.flattenToString()); xml.attribute(null,"enabled",n.isEnabled.toString()); xml.attribute(null,"focused",n.isFocused.toString())
                xml.attribute(null,"visible",n.isVisibleToUser.toString()); xml.attribute(null,"important",n.isImportantForAccessibility.toString()); xml.attribute(null,"description",n.contentDescription?.toString().orEmpty());
                xml.attribute(null,"actions",n.actionList.joinToString(",") { "${it.id}:${it.label}" })
                for(i in 0 until n.childCount) n.getChild(i)?.let { try { node(it) } finally { it.recycle() } }
                xml.endTag(null,"node")
            }
            xml.startTag(null,"windows")
            for(window in uiAutomation.windows) window.root?.let { root ->
                try { xml.startTag(null,"window"); xml.attribute(null,"type",window.type.toString()); xml.attribute(null,"package",root.packageName?.toString().orEmpty()); node(root); xml.endTag(null,"window") }
                finally { root.recycle() }
            }
            xml.endTag(null,"windows"); xml.endDocument(); xml.flush()
        }
    }
    private fun axClear(): Boolean { val nodes=activeNodes()
        return try { val node=nodes.single { it.isVisibleToUser }; val actions=node.actionList.filter { it.id==EXACT_SEARCH_CLEAR_ACTION_ID }; actions.size==1 && node.performAction(EXACT_SEARCH_CLEAR_ACTION_ID) } finally { nodes.forEach { it.recycle() } } }
    override fun onCreate(arguments: Bundle?) { super.onCreate(arguments); expectedTheme=arguments?.getString("theme").orEmpty(); start() }
    override fun onStart() {
        try {
            a=startActivitySync(Intent(targetContext,NativeSearchFixtureActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) as NativeSearchFixtureActivity
            uiAutomation.serviceInfo = uiAutomation.serviceInfo.apply { flags = flags or android.accessibilityservice.AccessibilityServiceInfo.FLAG_REPORT_VIEW_IDS or android.accessibilityservice.AccessibilityServiceInfo.FLAG_RETRIEVE_INTERACTIVE_WINDOWS }
            frames()
            ui { requireGate("actual Configuration theme",expectedTheme in listOf("light","dark") && a.dark==(expectedTheme=="dark")) }
            ui { requireGate("real 48dp target",a.editor().hasSearchClear && a.editor().clearTouchWidthPx >= (48*a.dp).roundToInt() && a.editor().compoundPaddingEnd>=a.editor().clearTouchWidthPx) }
            save("matched-stock-exact-populated"); saveAx("populated"); telemetry("populated")
            tap(false); ui { requireGate("ordinary caret unchanged",a.editor().text.toString()=="alpha" && a.editor().isFocused) }
            var before=0; ui { before=a.edits.size }; tap(true); ui { requireGate("touch clear dispatch once",a.editor().text.isEmpty() && a.edits.drop(before)==listOf("")) }
            ui { requireGate("accepted clear echoed to model",a.scene.nodes[10]?.text=="") }
            state { a.publish(text="alpha",rtl=true) }; ui { requireGate("RTL rearmed alpha after echo",a.editor().text.toString()=="alpha" && a.scene.nodes[10]?.text=="alpha"); requireGate("native RTL",a.editor().layoutDirection==View.LAYOUT_DIRECTION_RTL) }; tap(true)
            ui { requireGate("RTL clear",a.editor().text.isEmpty()) }
            state { a.publish(text="alpha",clipHeight=40f) }; ui { requireGate("clipped field accessible-only",!a.editor().hasSearchClear && (a.editor().viewportClip?.height() ?: Int.MAX_VALUE)<(48*a.dp).roundToInt()) }
            requireGate("actual AX clear",axClear()); frames(); ui { requireGate("AX clear applied",a.editor().text.isEmpty()) }
            for (rtl in listOf(false,true)) {
                state { a.publish(rtl=rtl) }
                var span=0f; var spanPx=0; ui { spanPx=a.editor().clearTouchWidthPx; span=spanPx/a.dp }
                for (size in listOf(47f,48f)) {
                    state { a.publish(rtl=rtl,clipHeight=size) }
                    ui { requireGate("vertical $size RTL=$rtl",a.editor().hasSearchClear==(size==48f)) }
                    telemetry("vertical-$size-rtl-$rtl"); saveAx("vertical-$size-rtl-$rtl")
                    clipProbe("vertical",size,rtl,spanPx)
                    val left=if(rtl) span-size else 0f
                    val right=if(rtl) 300f else 300f-span+size
                    state { a.publish(rtl=rtl,clipLeft=left,clipWidth=right-left) }
                    ui { requireGate("horizontal $size RTL=$rtl",a.editor().hasSearchClear==(size==48f)) }
                    telemetry("horizontal-$size-rtl-$rtl")
                    clipProbe("horizontal",size,rtl,spanPx)
                }
            }
            state { a.publish() }
            requireGate("eligible AX once",axCount()==1 && activeAxCount()==1)
            for (flag in intArrayOf(FLAG_DISABLED,FLAG_FIELD_READONLY,FLAG_AX_HIDDEN)) {
                state { a.publish(flags=flag) }; requireGate("AX ineligible flag $flag",axCount()==0 && activeAxCount()==0 && (flag!=FLAG_AX_HIDDEN || activeVisibleCount()==0))
            }
            state { a.publish(text="") }; requireGate("AX empty",axCount()==0 && activeAxCount()==0)
            state { a.publish(search=false) }; requireGate("AX ordinary IME search",axCount()==0 && activeAxCount()==0)
            state { a.publish(secure=true) }; requireGate("AX secure search",axCount()==0 && activeAxCount()==0)
            state { a.publish() }
            var foreignCalls=0; var foreignEdits=0; lateinit var original:View.AccessibilityDelegate
            ui {
                val editor=a.editor(); original=checkNotNull(editor.accessibilityDelegate); foreignEdits=a.edits.size
                editor.accessibilityDelegate=object: View.AccessibilityDelegate() {
                    override fun onInitializeAccessibilityNodeInfo(host:View,info:AccessibilityNodeInfo) {
                        original.onInitializeAccessibilityNodeInfo(host,info)
                        info.actionList.filter { it.id==EXACT_SEARCH_CLEAR_ACTION_ID }.forEach { info.removeAction(it) }
                        info.addAction(AccessibilityNodeInfo.AccessibilityAction(EXACT_SEARCH_CLEAR_ACTION_ID,"Foreign action"))
                    }
                    override fun performAccessibilityAction(host:View,action:Int,args:Bundle?):Boolean {
                        if(action!=EXACT_SEARCH_CLEAR_ACTION_ID) return original.performAccessibilityAction(host,action,args)
                        check(!original.performAccessibilityAction(host,action,args))
                        foreignCalls++; return true
                    }
                }
            }
            frames()
            val foreignNodes=activeNodes()
            try {
                val foreign=foreignNodes.single { it.isVisibleToUser }
                requireGate("foreign sole AX action",foreign.actionList.filter { it.id==EXACT_SEARCH_CLEAR_ACTION_ID }.map { it.label?.toString() }==listOf("Foreign action"))
                check(foreign.performAction(EXACT_SEARCH_CLEAR_ACTION_ID))
            } finally { foreignNodes.forEach { it.recycle() } }
            frames()
            ui {
                requireGate("foreign action replacement dispatch",foreignCalls==1 && a.editor().text.toString()=="alpha" && a.edits.size==foreignEdits)
                a.editor().accessibilityDelegate=original
            }
            state { a.publish(text="alpha",height=32f) }; ui { requireGate("short visual fallback",!a.editor().hasSearchClear) }
            state { a.publish(text="alpha",width=90f) }; ui { requireGate("narrow visual fallback",!a.editor().hasSearchClear) }
            for (terminal in intArrayOf(MotionEvent.ACTION_UP,MotionEvent.ACTION_CANCEL)) {
                state { a.publish() }; val p=xy(true); val t=SystemClock.uptimeMillis(); event(MotionEvent.ACTION_DOWN,t,p)
                state { a.publish(flags=FLAG_DISABLED) }; state { a.publish() }; event(terminal,t,p); frames()
                ui { requireGate("disabled midstream terminal $terminal",a.editor().text.toString()=="alpha") }
                for (kind in listOf("hide-search","resize","clip")) {
                    state { a.publish() }; val q=xy(true); val t2=SystemClock.uptimeMillis(); event(MotionEvent.ACTION_DOWN,t2,q)
                    state { when(kind) { "hide-search" -> a.publish(search=false); "resize" -> a.publish(width=90f); else -> a.publish(clipHeight=40f) } }
                    state { a.publish() }; event(terminal,t2,q); frames()
                    ui { requireGate("$kind midstream terminal $terminal",a.editor().text.toString()=="alpha") }
                }
            }
            state { a.publish(search=false) }; val v=a.editor(); var originalPadding=0; var originalDrawables=arrayOfNulls<android.graphics.drawable.Drawable>(4)
            ui { originalPadding=v.compoundDrawablePadding; originalDrawables=v.compoundDrawablesRelative.map { it }.toTypedArray() }
            state { a.publish() }; state { a.publish(search=false) }; ui { requireGate("same-binding drawable restoration",a.editor()===v && v.compoundDrawablePadding==originalPadding && v.compoundDrawablesRelative.contentEquals(originalDrawables)) }
            state { a.publish() }; var layouts=0; var globalLayouts=0; ui { v.viewTreeObserver.addOnGlobalLayoutListener { globalLayouts++ }; v.addOnLayoutChangeListener { _,_,_,_,_,_,_,_,_ -> layouts++ } }
            frames(); val settled=layouts; val globalSettled=globalLayouts; repeat(6) { frames() }; requireGate("stable layout callbacks",layouts==settled && globalLayouts==globalSettled); File(a.filesDir,"geometry.txt").appendText("layoutCallbacks=$layouts globalLayoutCallbacks=$globalLayouts\n")
            tap(false); ui { val info=EditorInfo(); val ic=checkNotNull(v.onCreateInputConnection(info)); requireGate("actual IME search action",(info.imeOptions and EditorInfo.IME_MASK_ACTION)==EditorInfo.IME_ACTION_SEARCH)
                val editable=v.text; ic.beginBatchEdit(); ic.setComposingText("日本語",1); check(v.onClearSearch?.invoke()==true); ic.finishComposingText(); ic.endBatchEdit()
                requireGate("programmatic InputConnection Editable identity",v.text===editable && v.text.isEmpty()) }
            state { a.publish() }; tap(false)
            ui { v.requestFocus(); a.getSystemService(InputMethodManager::class.java).showSoftInput(v, InputMethodManager.SHOW_IMPLICIT) }
            awaitGate("system IME visible") { var visible=false; ui { visible=v.rootWindowInsets?.isVisible(android.view.WindowInsets.Type.ime())==true }; visible }
            imeButton("Compose probe")
            ui { requireGate("installed test IME delivered composing span",v.text.contains("日本語") && android.view.inputmethod.BaseInputConnection.getComposingSpanStart(v.text)>=0) }
            save("installed-ime-composing"); saveAx("installed-ime-composing")
            imeButton("Finish composing")
            ui { requireGate("installed IME finished composing",android.view.inputmethod.BaseInputConnection.getComposingSpanStart(v.text)<0) }
            var submitCount=0; var expectedQuery=""; ui { submitCount=a.submits.size; expectedQuery=v.text.toString(); requireGate("installed IME text echoed",a.scene.nodes[10]?.text==expectedQuery) }
            imeButton("Search query")
            ui { requireGate("installed IME exact submit callback",a.submits.drop(submitCount)==listOf(null) && v.text.toString()==expectedQuery && a.edits.lastOrNull()==expectedQuery) }
            state { a.publish(submit=false) }; tap(false); ui { v.requestFocus(); a.getSystemService(InputMethodManager::class.java).showSoftInput(v,InputMethodManager.SHOW_IMPLICIT) }
            awaitGate("negative retained keyboard") { var visible=false; ui { visible=v.rootWindowInsets?.isVisible(android.view.WindowInsets.Type.ime())==true }; visible }
            ui { submitCount=a.submits.size }
            imeButton("Search query")
            ui { requireGate("absent FLAG_FIELD_SUBMIT prevents submit",a.submits.size==submitCount) }
            save("matched-stock-exact-final")
            finish(Activity.RESULT_OK,Bundle().apply { putString("stream","Native adapter fixture passed; no JNI or product proof") })
        } catch (t: Throwable) { finish(Activity.RESULT_CANCELED,Bundle().apply { putString("stream",t.stackTraceToString()) }) }
    }
}

// Installed test IME: normal Android IME service, not direct fixture calls.
// Only enabled inside the disposable emulator, never on the owner's device.
class NativeSearchFixtureIme : InputMethodService() {
    override fun onCreateInputView(): View = LinearLayout(this).apply {
        orientation=LinearLayout.VERTICAL
        fun button(label:String, action:()->Unit) {
            addView(Button(this@NativeSearchFixtureIme).apply { text=label; setOnClickListener { action() } })
        }
        button("Compose probe") {
            val connection=checkNotNull(currentInputConnection)
            connection.beginBatchEdit(); check(connection.setComposingText("日本語",1)); connection.endBatchEdit()
        }
        button("Finish composing") { checkNotNull(currentInputConnection).finishComposingText() }
        button("Search query") { checkNotNull(currentInputConnection).performEditorAction(EditorInfo.IME_ACTION_SEARCH) }
    }
}
