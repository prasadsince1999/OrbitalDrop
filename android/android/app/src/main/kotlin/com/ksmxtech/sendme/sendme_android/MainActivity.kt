package com.ksmxtech.sendme.sendme_android

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ClipboardManager
import android.content.ContentUris
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.BitmapDrawable
import android.graphics.drawable.Drawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.provider.Settings
import android.webkit.MimeTypeMap
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.EventChannel
import io.flutter.plugin.common.MethodChannel
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID
import java.util.concurrent.Executors

class MainActivity : FlutterActivity() {
    companion object {
        private const val METHOD_CHANNEL = "com.ksmxtech.sendme/platform"
        private const val SHARE_EVENT_CHANNEL = "com.ksmxtech.sendme/share_events"
        private const val PICK_FILES_REQ = 4102
        private const val PICK_MEDIA_REQ = 4103
        private const val PICK_DIR_REQ = 4104
        private const val SCAN_CLOUD_REQ = 4105
        private const val BLE_SCAN_PERM_REQ = 4106
        private const val LOCAL_NET_PERM_REQ = 4107
    }

    private val ioExecutor = Executors.newSingleThreadExecutor()
    private val mainHandler = Handler(Looper.getMainLooper())
    private var shareSink: EventChannel.EventSink? = null
    private var pendingPickResult: MethodChannel.Result? = null
    private var pendingCloudResult: MethodChannel.Result? = null
    private var pendingBleResult: MethodChannel.Result? = null
    private var pendingLocalNetResult: MethodChannel.Result? = null
    private var pendingLocalNetSettingsFallback: Boolean = false
    private var localNetAskedAtMs: Long = 0L
    private var pendingPickKind: String = "file"
    private var pendingInitialShare: Map<String, Any>? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        handleIncomingIntent(intent, isInitial = true)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIncomingIntent(intent, isInitial = false)
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)

        EventChannel(flutterEngine.dartExecutor.binaryMessenger, SHARE_EVENT_CHANNEL)
            .setStreamHandler(object : EventChannel.StreamHandler {
                override fun onListen(arguments: Any?, events: EventChannel.EventSink?) {
                    shareSink = events
                }

                override fun onCancel(arguments: Any?) {
                    shareSink = null
                }
            })

        MethodChannel(flutterEngine.dartExecutor.binaryMessenger, METHOD_CHANNEL)
            .setMethodCallHandler { call, result ->
                when (call.method) {
                    "getFilesDir" -> result.success(applicationContext.filesDir.absolutePath)
                    "getCacheDir" -> result.success(applicationContext.cacheDir.absolutePath)
                    "getDeviceModel" -> {
                        val brand = Build.MANUFACTURER?.trim().orEmpty()
                        val model = Build.MODEL?.trim().orEmpty()
                        val full = when {
                            model.isEmpty() -> "Android Phone"
                            brand.isEmpty() || model.startsWith(brand, ignoreCase = true) -> model
                            else -> "$brand $model"
                        }
                        result.success(full)
                    }
                    "consumeInitialShare" -> {
                        val payload = pendingInitialShare
                        pendingInitialShare = null
                        result.success(payload)
                    }
                    "pickFiles" -> launchDocumentPicker(result, mediaOnly = false)
                    "pickMedia" -> launchDocumentPicker(result, mediaOnly = true)
                    "pickDirectory" -> launchDirectoryPicker(result)
                    "listInstalledApps" -> {
                        ioExecutor.execute {
                            val apps = queryLaunchableApps()
                            mainHandler.post { result.success(apps) }
                        }
                    }
                    "getAppIcon" -> {
                        val pkg = call.argument<String>("packageName")
                        if (pkg.isNullOrBlank()) {
                            result.success(null)
                            return@setMethodCallHandler
                        }
                        ioExecutor.execute {
                            val bytes = loadAppIconBytes(pkg)
                            mainHandler.post { result.success(bytes) }
                        }
                    }
                    "readClipboardPayload" -> {
                        ioExecutor.execute {
                            val payload = readClipboardPayload()
                            mainHandler.post { result.success(payload) }
                        }
                    }
                    "scanOrbitalCloud" -> {
                        pendingCloudResult = result
                        val intent = Intent(this, OrbitalCloudScanActivity::class.java)
                        @Suppress("DEPRECATION")
                        startActivityForResult(intent, SCAN_CLOUD_REQ)
                    }
                    "materializeUri" -> {
                        val uriStr = call.argument<String>("uri")
                        val fallbackName = call.argument<String>("name") ?: "file"
                        if (uriStr.isNullOrBlank()) {
                            result.error("ARG", "Missing content URI", null)
                            return@setMethodCallHandler
                        }
                        ioExecutor.execute {
                            val (item, err) = copyUriToCache(Uri.parse(uriStr), "send", fallbackName)
                            mainHandler.post {
                                if (item != null) {
                                    result.success(item)
                                } else {
                                    result.error("READ_ERR", err ?: "Cannot read selected file", null)
                                }
                            }
                        }
                    }
                    "saveToDownloads" -> {
                        val srcPath = call.argument<String>("srcPath")
                        val fileName = call.argument<String>("fileName") ?: "download.bin"
                        if (srcPath.isNullOrEmpty()) {
                            result.error("ARG", "Missing srcPath", null)
                            return@setMethodCallHandler
                        }
                        ioExecutor.execute {
                            try {
                                val saved = saveFileToDownloads(File(srcPath), fileName)
                                mainHandler.post { result.success(saved) }
                            } catch (e: Exception) {
                                mainHandler.post { result.error("SAVE_ERR", e.message, null) }
                            }
                        }
                    }
                    "deleteCacheFile" -> {
                        val path = call.argument<String>("path")
                        if (!path.isNullOrEmpty()) {
                            runCatching { File(path).delete() }
                        }
                        result.success(true)
                    }
                    "openSavedFile" -> {
                        val fileName = call.argument<String>("fileName") ?: ""
                        if (fileName.isEmpty()) {
                            result.success(false)
                            return@setMethodCallHandler
                        }
                        ioExecutor.execute {
                            val ok = openDownloadedFile(fileName)
                            mainHandler.post { result.success(ok) }
                        }
                    }
                    "hasLocalNetworkPermission" -> {
                        result.success(BleBeaconScanner.hasLocalNetworkPermission(this))
                    }
                    "requestLocalNetworkPermission" -> {
                        val allowSettings = call.argument<Boolean>("allowSettingsFallback") ?: false
                        if (BleBeaconScanner.hasLocalNetworkPermission(this)) {
                            result.success(true)
                        } else if (Build.VERSION.SDK_INT >= 37) {
                            pendingLocalNetResult?.success(false)
                            pendingLocalNetResult = result
                            pendingLocalNetSettingsFallback = allowSettings
                            localNetAskedAtMs = SystemClock.elapsedRealtime()
                            requestPermissions(arrayOf(BleBeaconScanner.LOCAL_NETWORK_PERM), LOCAL_NET_PERM_REQ)
                        } else {
                            result.success(true)
                        }
                    }
                    "scanBleBeacons" -> {
                        val silent = call.argument<Boolean>("silent") ?: false
                        if (BleBeaconScanner.hasScanPermission(this)) {
                            BleBeaconScanner.scanBurst(this) { hits ->
                                mainHandler.post { result.success(hits) }
                            }
                        } else if (silent) {
                            // Never pop a permission dialog during background auto-reconnect.
                            result.success(emptyList<Map<String, Any>>())
                        } else {
                            pendingBleResult?.success(emptyList<Map<String, Any>>())
                            pendingBleResult = result
                            requestPermissions(BleBeaconScanner.requiredPermissions(), BLE_SCAN_PERM_REQ)
                        }
                    }
                    else -> result.notImplemented()
                }
            }
    }

    private fun queryLaunchableApps(): List<Map<String, Any>> {
        val pm = applicationContext.packageManager
        val selfPkg = applicationContext.packageName
        val launcherIntent = Intent(Intent.ACTION_MAIN, null).apply {
            addCategory(Intent.CATEGORY_LAUNCHER)
        }
        val resolveInfos = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            pm.queryIntentActivities(launcherIntent, android.content.pm.PackageManager.ResolveInfoFlags.of(0))
        } else {
            @Suppress("DEPRECATION")
            pm.queryIntentActivities(launcherIntent, 0)
        }
        val seen = HashSet<String>()
        val items = mutableListOf<Map<String, Any>>()
        for (ri in resolveInfos) {
            val appInfo = ri.activityInfo?.applicationInfo ?: continue
            val pkg = appInfo.packageName ?: continue
            if (pkg == selfPkg || !seen.add(pkg)) continue
            val srcDir = appInfo.sourceDir ?: continue
            val apkFile = File(srcDir)
            if (!apkFile.exists() || !apkFile.canRead()) continue
            val label = runCatching { pm.getApplicationLabel(appInfo).toString().trim() }
                .getOrNull()
                ?.takeIf { it.isNotEmpty() } ?: pkg
            val version = runCatching {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    pm.getPackageInfo(pkg, android.content.pm.PackageManager.PackageInfoFlags.of(0)).versionName
                } else {
                    @Suppress("DEPRECATION")
                    pm.getPackageInfo(pkg, 0).versionName
                }
            }.getOrNull().orEmpty()
            items.add(
                hashMapOf(
                    "label" to label,
                    "packageName" to pkg,
                    "versionName" to version,
                    "path" to apkFile.absolutePath,
                    "size" to apkFile.length()
                )
            )
        }
        items.sortBy { (it["label"] as String).lowercase() }
        return items
    }

    private fun loadAppIconBytes(packageName: String): ByteArray? {
        return runCatching {
            val drawable = applicationContext.packageManager.getApplicationIcon(packageName)
            val targetPx = 72
            val bmp = drawableToBitmap(drawable, targetPx)
            val out = ByteArrayOutputStream()
            bmp.compress(Bitmap.CompressFormat.PNG, 90, out)
            if (drawable !is BitmapDrawable) {
                bmp.recycle()
            }
            out.toByteArray()
        }.getOrNull()
    }

    private fun drawableToBitmap(drawable: Drawable, size: Int): Bitmap {
        if (drawable is BitmapDrawable && drawable.bitmap != null) {
            return Bitmap.createScaledBitmap(drawable.bitmap, size, size, true)
        }
        val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        drawable.setBounds(0, 0, canvas.width, canvas.height)
        drawable.draw(canvas)
        return bitmap
    }

    private fun readClipboardPayload(): Map<String, Any>? {
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager ?: return null
        val clip = cm.primaryClip ?: return null
        if (clip.itemCount == 0) return null
        val item = clip.getItemAt(0) ?: return null

        val uri = item.uri
        if (uri != null) {
            val mime = contentResolver.getType(uri)
            val ext = MimeTypeMap.getSingleton().getExtensionFromMimeType(mime ?: "")
                ?.takeIf { it.isNotBlank() }
                ?: if (mime?.startsWith("image/") == true) "png" else "bin"
            val ts = SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(Date())
            val rawName = resolveDisplayName(uri)
            val fallbackName = if (rawName.contains('.')) rawName else "clipboard_$ts.$ext"
            val (copied, _) = copyUriToCache(uri, "clipboard", fallbackName)
            if (copied != null) {
                return hashMapOf(
                    "kind" to "file",
                    "path" to (copied["path"] as String),
                    "uri" to uri.toString(),
                    "name" to (copied["name"] as String),
                    "size" to (copied["size"] as Long)
                )
            }
        }

        val text = runCatching { item.coerceToText(this)?.toString() }.getOrNull()?.trim().orEmpty()
        if (text.isNotEmpty()) {
            return hashMapOf(
                "kind" to "text",
                "text" to text
            )
        }
        return null
    }

    private fun launchDocumentPicker(result: MethodChannel.Result, mediaOnly: Boolean) {
        if (pendingPickResult != null) {
            result.error("BUSY", "File picker already open", null)
            return
        }
        pendingPickResult = result
        pendingPickKind = if (mediaOnly) "media" else "file"
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
            putExtra("multi-pick", true)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
            if (mediaOnly) {
                type = "image/*"
                putExtra(Intent.EXTRA_MIME_TYPES, arrayOf("image/*", "video/*"))
            } else {
                type = "*/*"
            }
        }
        startActivityForResult(intent, if (mediaOnly) PICK_MEDIA_REQ else PICK_FILES_REQ)
    }

    private fun launchDirectoryPicker(result: MethodChannel.Result) {
        if (pendingPickResult != null) {
            result.error("BUSY", "Picker already open", null)
            return
        }
        pendingPickResult = result
        pendingPickKind = "folder"
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION)
        }
        startActivityForResult(intent, PICK_DIR_REQ)
    }

    @SuppressLint("WrongConstant")
    @Deprecated("Deprecated in Java")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == SCAN_CLOUD_REQ) {
            val res = pendingCloudResult ?: return
            pendingCloudResult = null
            when (resultCode) {
                Activity.RESULT_OK -> {
                    val ip = data?.getStringExtra(OrbitalCloudScanActivity.EXTRA_IP).orEmpty()
                    val pin = data?.getStringExtra(OrbitalCloudScanActivity.EXTRA_PIN).orEmpty()
                    if (ip.isNotEmpty() && pin.isNotEmpty()) {
                        res.success(hashMapOf("ip" to ip, "pin" to pin))
                    } else {
                        res.success(null)
                    }
                }
                Activity.RESULT_FIRST_USER -> res.success(hashMapOf("fallback" to "qr"))
                else -> res.success(null)
            }
            return
        }
        if (requestCode != PICK_FILES_REQ && requestCode != PICK_MEDIA_REQ && requestCode != PICK_DIR_REQ) {
            return
        }
        val res = pendingPickResult ?: return
        val kind = pendingPickKind
        pendingPickResult = null

        if (resultCode != Activity.RESULT_OK || data == null) {
            res.success(emptyList<Map<String, Any>>())
            return
        }

        if (requestCode == PICK_DIR_REQ) {
            val treeUri = data.data
            if (treeUri == null) {
                res.error("PICK_ERR", "No folder returned", null)
                return
            }
            val takeFlags = data.flags and (Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
            runCatching { contentResolver.takePersistableUriPermission(treeUri, takeFlags) }
            ioExecutor.execute {
                val collected = mutableListOf<Map<String, Any>>()
                collectTreeFiles(FastDocumentFile.fromTreeUri(this, treeUri), collected)
                mainHandler.post { res.success(collected) }
            }
            return
        }

        val uris = extractUrisFromIntent(data)
        val takeFlags = data.flags and (Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        val selected = mutableListOf<Map<String, Any>>()
        for (uri in uris) {
            runCatching { contentResolver.takePersistableUriPermission(uri, takeFlags) }
            val fast = FastDocumentFile.fromDocumentUri(this, uri)
            val name = fast?.name ?: resolveDisplayName(uri)
            val size = fast?.size ?: resolveFileSize(uri)
            selected.add(
                hashMapOf(
                    "uri" to uri.toString(),
                    "path" to "",
                    "name" to name,
                    "size" to size,
                    "kind" to kind
                )
            )
        }
        res.success(selected)
    }

    private fun collectTreeFiles(dir: FastDocumentFile, out: MutableList<Map<String, Any>>) {
        for (entry in dir.listFiles()) {
            if (out.size >= 400) break
            if (entry.isDirectory) {
                collectTreeFiles(entry, out)
            } else if (entry.isFile) {
                out.add(
                    hashMapOf(
                        "uri" to entry.uri.toString(),
                        "path" to "",
                        "name" to entry.name,
                        "size" to entry.size,
                        "kind" to "folder"
                    )
                )
            }
        }
    }

    private fun handleIncomingIntent(intent: Intent?, isInitial: Boolean) {
        if (intent == null) return
        val action = intent.action ?: return
        if (action != Intent.ACTION_SEND && action != Intent.ACTION_SEND_MULTIPLE) return

        val sharedText = intent.getStringExtra(Intent.EXTRA_TEXT)
        val uris = extractUrisFromIntent(intent)
        if (uris.isEmpty() && sharedText.isNullOrBlank()) return

        ioExecutor.execute {
            val files = uris.mapNotNull { copyUriToCache(it, "shared", null).first }
            val payload = hashMapOf<String, Any>(
                "files" to files,
                "text" to (sharedText ?: "")
            )
            mainHandler.post {
                if (isInitial || shareSink == null) {
                    pendingInitialShare = payload
                } else {
                    shareSink?.success(payload)
                }
            }
        }
    }

    private fun extractUrisFromIntent(data: Intent): List<Uri> {
        val list = mutableListOf<Uri>()
        val clip = data.clipData
        if (clip != null) {
            for (i in 0 until clip.itemCount) {
                clip.getItemAt(i).uri?.let { list.add(it) }
            }
        }
        if (list.isEmpty()) {
            val single: Uri? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                data.getParcelableExtra(Intent.EXTRA_STREAM, Uri::class.java)
            } else {
                @Suppress("DEPRECATION")
                data.getParcelableExtra(Intent.EXTRA_STREAM)
            }
            if (single != null) {
                list.add(single)
            } else if (data.data != null) {
                data.data?.let { list.add(it) }
            }
        }
        return list
    }

    private fun copyUriToCache(uri: Uri, folder: String, nameHint: String?): Pair<Map<String, Any>?, String?> {
        return try {
            val displayName = nameHint?.takeIf { it.isNotBlank() } ?: resolveDisplayName(uri)
            val targetDir = File(applicationContext.cacheDir, folder).apply { mkdirs() }
            val destFile = File(targetDir, "${UUID.randomUUID()}_$displayName")
            val openedStream = contentResolver.openInputStream(uri)
                ?: contentResolver.openAssetFileDescriptor(uri, "r")?.createInputStream()
                ?: return Pair(null, "Cannot open selected file ($displayName)")
            openedStream.use { input ->
                FileOutputStream(destFile).use { output ->
                    input.copyTo(output, bufferSize = 64 * 1024)
                }
            }

            Pair(
                hashMapOf(
                    "path" to destFile.absolutePath,
                    "uri" to uri.toString(),
                    "name" to displayName,
                    "size" to destFile.length(),
                    "kind" to "file"
                ),
                null
            )
        } catch (e: Exception) {
            Pair(null, e.message ?: "Failed reading selected file")
        }
    }

    private fun resolveDisplayName(uri: Uri): String {
        contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
                val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (idx >= 0) {
                    val name = cursor.getString(idx)
                    if (!name.isNullOrBlank()) return name
                }
            }
        }
        return uri.lastPathSegment?.substringAfterLast('/')?.ifBlank { "shared_file" } ?: "shared_file"
    }

    private fun resolveFileSize(uri: Uri): Long {
        contentResolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)?.use { cursor ->
            if (cursor.moveToFirst()) {
                val idx = cursor.getColumnIndex(OpenableColumns.SIZE)
                if (idx >= 0 && !cursor.isNull(idx)) {
                    return cursor.getLong(idx)
                }
            }
        }
        return 0L
    }

    private fun sanitizeDownloadName(raw: String): String {
        val base = raw.substringAfterLast('/').substringAfterLast('\\')
            .replace(Regex("[\\x00-\\x1F<>:\"|?*]"), "_")
            .trim(' ', '.')
        return if (base.isEmpty()) "orbitaldrop_file" else base.take(180)
    }

    private fun uniqueFile(dir: File, safeName: String): File {
        var candidate = File(dir, safeName)
        if (!candidate.exists()) return candidate
        val dot = safeName.lastIndexOf('.')
        val stem = if (dot > 0) safeName.substring(0, dot) else safeName
        val ext = if (dot > 0) safeName.substring(dot) else ""
        for (n in 1..9999) {
            candidate = File(dir, "$stem ($n)$ext")
            if (!candidate.exists()) return candidate
        }
        return File(dir, "${UUID.randomUUID()}_$safeName")
    }

    private fun saveFileToDownloads(srcFile: File, fileName: String): String {
        val safeName = sanitizeDownloadName(fileName)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, safeName)
                put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/OrbitalDrop")
                put(MediaStore.Downloads.IS_PENDING, 1)
            }
            val resolver = contentResolver
            val itemUri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                ?: throw IllegalStateException("Could not create MediaStore Downloads entry")
            try {
                resolver.openOutputStream(itemUri)?.use { out ->
                    FileInputStream(srcFile).use { inp -> inp.copyTo(out, bufferSize = 64 * 1024) }
                } ?: throw IllegalStateException("Could not open Downloads output stream")
                values.clear()
                values.put(MediaStore.Downloads.IS_PENDING, 0)
                resolver.update(itemUri, values, null, null)
                srcFile.delete()
                return "Downloads/OrbitalDrop/$safeName"
            } catch (e: Exception) {
                runCatching { resolver.delete(itemUri, null, null) }
                throw e
            }
        } else {
            @Suppress("DEPRECATION")
            val dlDir = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), "OrbitalDrop")
            dlDir.mkdirs()
            val dest = uniqueFile(dlDir, safeName)
            FileInputStream(srcFile).use { inp ->
                FileOutputStream(dest).use { out -> inp.copyTo(out, bufferSize = 64 * 1024) }
            }
            srcFile.delete()
            return dest.absolutePath
        }
    }

    private fun openDownloadedFile(rawName: String): Boolean {
        val safeName = sanitizeDownloadName(rawName)
        return try {
            val ext = safeName.substringAfterLast('.', "").lowercase(Locale.US)
            val mime = if (ext.isNotEmpty()) {
                MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "*/*"
            } else {
                "*/*"
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                val projection = arrayOf(MediaStore.Downloads._ID, MediaStore.Downloads.DISPLAY_NAME)
                val selection = "${MediaStore.Downloads.DISPLAY_NAME} = ? AND ${MediaStore.Downloads.RELATIVE_PATH} LIKE ?"
                val cursor = contentResolver.query(
                    MediaStore.Downloads.EXTERNAL_CONTENT_URI,
                    projection,
                    selection,
                    arrayOf(safeName, "%OrbitalDrop%"),
                    "${MediaStore.Downloads.DATE_MODIFIED} DESC"
                )
                val targetUri = cursor?.use { c ->
                    if (c.moveToFirst()) {
                        val id = c.getLong(c.getColumnIndexOrThrow(MediaStore.Downloads._ID))
                        ContentUris.withAppendedId(MediaStore.Downloads.EXTERNAL_CONTENT_URI, id)
                    } else null
                } ?: return false
                val intent = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(targetUri, mime)
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                startActivity(intent)
                true
            } else {
                @Suppress("DEPRECATION")
                val dlDir = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), "OrbitalDrop")
                val target = File(dlDir, safeName)
                if (!target.isFile) return false
                val intent = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(Uri.fromFile(target), mime)
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                startActivity(intent)
                true
            }
        } catch (_: Exception) {
            false
        }
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray
    ) {
        if (requestCode == BLE_SCAN_PERM_REQ) {
            val cb = pendingBleResult
            pendingBleResult = null
            if (cb != null) {
                if (BleBeaconScanner.hasScanPermission(this)) {
                    BleBeaconScanner.scanBurst(this) { hits ->
                        mainHandler.post { cb.success(hits) }
                    }
                } else {
                    cb.success(emptyList<Map<String, Any>>())
                }
            }
            return
        }
        if (requestCode == LOCAL_NET_PERM_REQ) {
            val cb = pendingLocalNetResult
            val allowSettings = pendingLocalNetSettingsFallback
            val elapsedMs = SystemClock.elapsedRealtime() - localNetAskedAtMs
            pendingLocalNetResult = null
            pendingLocalNetSettingsFallback = false
            val granted = BleBeaconScanner.hasLocalNetworkPermission(this)
            if (!granted && allowSettings && Build.VERSION.SDK_INT >= 37 &&
                !shouldShowRequestPermissionRationale(BleBeaconScanner.LOCAL_NETWORK_PERM) &&
                elapsedMs < 350L
            ) {
                val settingsIntent = Intent(
                    Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    Uri.fromParts("package", packageName, null)
                )
                runCatching { startActivity(settingsIntent) }
            }
            cb?.success(granted)
            return
        }
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
    }
}
