package exact.local.wawona_present

import android.content.Context
import android.system.Os
import android.util.Base64
import android.util.Log
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.InputStream
import java.nio.file.Files
import java.security.MessageDigest
import java.util.zip.GZIPInputStream
import org.json.JSONObject

/** Install the Exact-admitted, app-bundled real keyboard database before the
 * Rust core's one-time XKB init. Never use a fake minimal keymap or host /tmp. */
internal object AndroidRuntimeData {
    private const val source = "5f0a5188398b606d723f1bed48ee38c11eaeb98357ab29a3bf33c451056815d1"
    private const val maxPayload = 8 * 1024 * 1024
    private const val maxEntries = 512
    private var prepared = false

    private fun readBounded(input: InputStream, cap: Int): ByteArray {
        input.use { stream ->
            val out = ByteArrayOutputStream()
            val buf = ByteArray(16384)
            while (true) {
                val count = stream.read(buf)
                if (count < 0) break
                require(out.size() <= cap - count) { "Native XKB payload exceeds bound" }
                out.write(buf, 0, count)
            }
            return out.toByteArray()
        }
    }

    private fun sha(bytes: ByteArray): String =
        MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }

    private fun safePath(name: String): Boolean = name.split('/').all {
        it.matches(Regex("[A-Za-z0-9_+-][A-Za-z0-9_.+-]*"))
    }

    @Synchronized
    fun prepare(context: Context) {
        if (prepared) return
        val resource = context.resources.getIdentifier("wawona_xkb_archive", "raw", context.packageName)
        require(resource != 0) { "Exact-admitted native XKB resource is missing" }
        val manifest = JSONObject(String(readBounded(context.resources.openRawResource(resource), maxPayload), Charsets.UTF_8))
        require(manifest.getString("version") == "2.41-2ubuntu1" && manifest.getString("source_sha256") == source)
        val compressed = Base64.decode(manifest.getString("payload_gzip_base64"), Base64.DEFAULT)
        require(compressed.size <= maxPayload)
        val payload = readBounded(GZIPInputStream(compressed.inputStream()), maxPayload)
        val digest = sha(payload)
        require(digest == manifest.getString("payload_sha256")) { "Native XKB payload hash disagrees" }
        val files = JSONObject(String(payload, Charsets.UTF_8))
        require(files.length() == manifest.getInt("entries") && files.length() in 1..maxEntries)
        val parent = File(context.noBackupFilesDir, "wwn-xkb")
        require(parent.isDirectory || parent.mkdirs())
        Os.chmod(parent.absolutePath, 448)
        val installed = File(parent, digest)
        val marker = File(installed, "verified.sha256")
        val valid = installed.isDirectory && marker.isFile && marker.readText() == digest &&
            files.keys().asSequence().all { name ->
                if (!safePath(name)) false else {
                    val file = File(installed, name).canonicalFile
                    file.path.startsWith(installed.canonicalPath + File.separator) &&
                        file.isFile && file.readText(Charsets.UTF_8) == files.getString(name)
                }
            }
        if (!valid) {
            val tmp = Files.createTempDirectory(parent.toPath(), "pending-").toFile()
            try {
                val root = tmp.canonicalFile
                val keys = files.keys()
                while (keys.hasNext()) {
                    val name = keys.next()
                    require(safePath(name)) { "Unsafe XKB resource path" }
                    val target = File(root, name).canonicalFile
                    require(target.path.startsWith(root.path + File.separator))
                    require(target.parentFile?.let { it.isDirectory || it.mkdirs() } == true)
                    target.writeText(files.getString(name), Charsets.UTF_8)
                    Os.chmod(target.absolutePath, 384)
                }
                require(File(root, "rules/evdev").readLines().any { it.startsWith("!") })
                require(File(root, "symbols").isDirectory && File(root, "keycodes").isDirectory && File(root, "types").isDirectory)
                File(root, "verified.sha256").writeText(digest)
                if (installed.exists()) require(installed.deleteRecursively())
                require(root.renameTo(installed)) { "Atomic XKB resource installation failed" }
            } finally {
                if (tmp.exists()) tmp.deleteRecursively()
            }
        }
        val runtime = File(context.noBackupFilesDir, "wwn-runtime")
        require(runtime.isDirectory || runtime.mkdirs())
        Os.chmod(runtime.absolutePath, 448)
        Os.setenv("WAWONA_XKB_DATAROOT", installed.absolutePath, true)
        Os.setenv("XDG_RUNTIME_DIR", runtime.absolutePath, true)
        Os.setenv("TMPDIR", context.cacheDir.absolutePath, true)
        prepared = true
        Log.i("WawonaPresent", "Native XKB rules installed entries=${files.length()} payload_sha256=$digest; private runtime selected")
    }
}
