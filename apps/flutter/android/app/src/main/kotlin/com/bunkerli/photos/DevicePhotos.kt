package com.bunkerli.photos

import android.Manifest
import android.app.Activity
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.database.ContentObserver
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import android.provider.Settings
import android.util.Size
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.util.concurrent.Executors

/**
 * The device's own photo library (MediaStore) for backing it up: the Android side of the core's
 * `DevicePhotosHost`, reached from Dart over the `bunkerli/device_photos` channel. Queries run off
 * the main thread; a change to the library is reported back as `changed`.
 */
class DevicePhotos(private val activity: Activity, messenger: BinaryMessenger) : MethodChannel.MethodCallHandler {
    private val channel = MethodChannel(messenger, "bunkerli/device_photos")
    private val work = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())
    private val context: Context get() = activity.applicationContext
    private var observer: ContentObserver? = null
    private var pendingAsk: MethodChannel.Result? = null
    private var pendingTrash: MethodChannel.Result? = null

    init {
        channel.setMethodCallHandler(this)
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "authorization" -> authorization(call.argument<Boolean>("ask") == true, result)
            "observe" -> {
                observe()
                result.success(null)
            }
            "deviceName" -> result.success(deviceName())
            "trash" -> trash(call.argument<List<String>>("ids") ?: emptyList(), result)
            else -> work.execute {
                val answer: Any? = try {
                    when (call.method) {
                        "changesSince" -> assets(call.argument<Double>("cursor"))
                        "allAssets" -> assets(null)
                        "materialize" -> materialize(call.argument("id")!!, call.argument("destination")!!, call.argument("resource")!!)
                        "thumbnail" -> thumbnail(call.argument("id")!!, call.argument("destination")!!)
                        "albums" -> albums()
                        "albumAssetIds" -> albumAssetIds(call.argument("id")!!)
                        else -> NotImplemented
                    }
                } catch (e: Exception) {
                    main.post { result.error("device_photos", e.message, null) }
                    return@execute
                }
                main.post { if (answer === NotImplemented) result.notImplemented() else result.success(answer) }
            }
        }
    }

    private object NotImplemented

    private val readPermissions: Array<String>
        get() = when {
            Build.VERSION.SDK_INT >= 34 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)
            Build.VERSION.SDK_INT >= 33 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VIDEO)
            else -> arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE)
        }

    private fun granted(permission: String) = context.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED

    /** "authorized", "limited" (only photos the person picked), "denied" or "notDetermined". */
    private fun status(): String {
        val full = if (Build.VERSION.SDK_INT >= 33) granted(Manifest.permission.READ_MEDIA_IMAGES) && granted(Manifest.permission.READ_MEDIA_VIDEO) else granted(Manifest.permission.READ_EXTERNAL_STORAGE)
        if (full) return "authorized"
        if (Build.VERSION.SDK_INT >= 34 && granted(Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)) return "limited"
        val asked = prefs().getBoolean("asked", false)
        return if (asked) "denied" else "notDetermined"
    }

    private fun prefs() = context.getSharedPreferences("device_photos", Context.MODE_PRIVATE)

    private fun authorization(ask: Boolean, result: MethodChannel.Result) {
        val now = status()
        if (!ask || now != "notDetermined" || pendingAsk != null) {
            result.success(now)
            return
        }
        pendingAsk = result
        prefs().edit().putBoolean("asked", true).apply()
        activity.requestPermissions(readPermissions, REQUEST)
    }

    /** The activity's answer to the permission prompt. */
    fun onPermissionsResult(requestCode: Int) {
        if (requestCode != REQUEST) return
        pendingAsk?.success(status())
        pendingAsk = null
    }

    /** Moves the assets to the gallery's trash (Android keeps them 30 days), after the system's
     * own confirmation. True when they went or none of them is still here. */
    private fun trash(ids: List<String>, result: MethodChannel.Result) {
        if (pendingTrash != null) {
            result.success(false)
            return
        }
        work.execute {
            val uris = ids.mapNotNull { uriOf(it) }.filter { exists(it) }
            main.post {
                when {
                    uris.isEmpty() -> result.success(true)
                    Build.VERSION.SDK_INT < 30 -> result.success(false)
                    else -> try {
                        val request = MediaStore.createTrashRequest(context.contentResolver, uris, true)
                        pendingTrash = result
                        activity.startIntentSenderForResult(request.intentSender, TRASH, null, 0, 0, 0)
                    } catch (e: Exception) {
                        pendingTrash = null
                        result.success(false)
                    }
                }
            }
        }
    }

    private fun exists(uri: Uri): Boolean =
        context.contentResolver.query(uri, arrayOf(MediaStore.MediaColumns._ID), null, null, null)?.use { it.count > 0 } ?: false

    /** The activity's answer to the trash confirmation. */
    fun onActivityResult(requestCode: Int, resultCode: Int) {
        if (requestCode != TRASH) return
        pendingTrash?.success(resultCode == Activity.RESULT_OK)
        pendingTrash = null
    }

    private fun observe() {
        if (observer != null) return
        val watcher = object : ContentObserver(main) {
            override fun onChange(selfChange: Boolean) {
                channel.invokeMethod("changed", null)
            }
        }
        observer = watcher
        context.contentResolver.registerContentObserver(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, true, watcher)
        context.contentResolver.registerContentObserver(MediaStore.Video.Media.EXTERNAL_CONTENT_URI, true, watcher)
    }

    fun dispose() {
        observer?.let { context.contentResolver.unregisterContentObserver(it) }
        observer = null
        channel.setMethodCallHandler(null)
        work.shutdown()
    }

    private fun deviceName(): String =
        Settings.Global.getString(context.contentResolver, Settings.Global.DEVICE_NAME) ?: Build.MODEL ?: ""

    /** Everything created on or after `cursor` seconds (all of it for none), oldest first. */
    private fun assets(cursor: Double?): List<Map<String, Any?>> {
        val out = mutableListOf<Map<String, Any?>>()
        for (video in listOf(false, true)) out += query(video, cursor, null)
        return out.sortedBy { it["createdSeconds"] as Double }
    }

    private fun query(video: Boolean, cursor: Double?, bucket: String?): List<Map<String, Any?>> {
        val uri = if (video) MediaStore.Video.Media.EXTERNAL_CONTENT_URI else MediaStore.Images.Media.EXTERNAL_CONTENT_URI
        val columns = mutableListOf(
            MediaStore.MediaColumns._ID,
            MediaStore.MediaColumns.DISPLAY_NAME,
            MediaStore.MediaColumns.DATE_TAKEN,
            MediaStore.MediaColumns.DATE_ADDED,
        )
        if (video) columns += MediaStore.Video.VideoColumns.DURATION
        if (Build.VERSION.SDK_INT >= 30) columns += MediaStore.MediaColumns.IS_FAVORITE
        val created = "COALESCE(${MediaStore.MediaColumns.DATE_TAKEN}, ${MediaStore.MediaColumns.DATE_ADDED} * 1000)"
        val where = mutableListOf<String>()
        val args = mutableListOf<String>()
        if (cursor != null) {
            where += "$created >= ?"
            args += (cursor * 1000).toLong().toString()
        }
        if (bucket != null) {
            where += "${MediaStore.MediaColumns.BUCKET_ID} = ?"
            args += bucket
        }
        val out = mutableListOf<Map<String, Any?>>()
        context.contentResolver.query(uri, columns.toTypedArray(), where.joinToString(" AND ").ifEmpty { null }, args.toTypedArray(), "$created ASC")?.use { c ->
            val id = c.getColumnIndexOrThrow(MediaStore.MediaColumns._ID)
            val name = c.getColumnIndexOrThrow(MediaStore.MediaColumns.DISPLAY_NAME)
            val taken = c.getColumnIndexOrThrow(MediaStore.MediaColumns.DATE_TAKEN)
            val added = c.getColumnIndexOrThrow(MediaStore.MediaColumns.DATE_ADDED)
            val duration = if (video) c.getColumnIndex(MediaStore.Video.VideoColumns.DURATION) else -1
            val favorite = if (Build.VERSION.SDK_INT >= 30) c.getColumnIndex(MediaStore.MediaColumns.IS_FAVORITE) else -1
            while (c.moveToNext()) {
                val key = (if (video) "video:" else "image:") + c.getLong(id)
                val ms = if (c.isNull(taken)) c.getLong(added) * 1000 else c.getLong(taken)
                out += mapOf(
                    "id" to key,
                    "fileName" to (c.getString(name) ?: "$key.jpg"),
                    "createdSeconds" to ms / 1000.0,
                    "isVideo" to video,
                    "favorite" to (favorite >= 0 && c.getInt(favorite) == 1),
                    "durationSeconds" to if (duration >= 0 && !c.isNull(duration)) c.getLong(duration) / 1000.0 else null,
                )
            }
        }
        return out
    }

    private fun uriOf(id: String): Uri? {
        val (kind, number) = id.split(":").takeIf { it.size == 2 } ?: return null
        val base = if (kind == "video") MediaStore.Video.Media.EXTERNAL_CONTENT_URI else MediaStore.Images.Media.EXTERNAL_CONTENT_URI
        return ContentUris.withAppendedId(base, number.toLongOrNull() ?: return null)
    }

    /** Writes the asset's original to `destination`. Android keeps no live clip or separate edit. */
    private fun materialize(id: String, destination: String, resource: String): Boolean {
        if (resource != "original") return false
        val uri = uriOf(id) ?: return false
        val target = File(destination)
        target.delete()
        context.contentResolver.openInputStream(uri)?.use { input -> target.outputStream().use { input.copyTo(it) } } ?: return false
        return true
    }

    private fun thumbnail(id: String, destination: String): Boolean {
        val uri = uriOf(id) ?: return false
        val bitmap: Bitmap = if (Build.VERSION.SDK_INT >= 29) {
            context.contentResolver.loadThumbnail(uri, Size(480, 480), null)
        } else {
            if (id.startsWith("video:")) return false
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
            var sample = 1
            while (bounds.outWidth / (sample * 2) >= 480 && bounds.outHeight / (sample * 2) >= 480) sample *= 2
            val options = BitmapFactory.Options().apply { inSampleSize = sample }
            context.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, options) } ?: return false
        }
        File(destination).outputStream().use { bitmap.compress(Bitmap.CompressFormat.JPEG, 80, it) }
        return true
    }

    /** The folders photos sit in (Camera, Screenshots, a messaging app's), Android's albums. */
    private fun albums(): List<Map<String, String>> {
        val seen = linkedMapOf<String, String>()
        for (uri in listOf(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, MediaStore.Video.Media.EXTERNAL_CONTENT_URI)) {
            context.contentResolver.query(uri, arrayOf(MediaStore.MediaColumns.BUCKET_ID, MediaStore.MediaColumns.BUCKET_DISPLAY_NAME), null, null, null)?.use { c ->
                while (c.moveToNext()) {
                    val id = c.getString(0) ?: continue
                    seen.getOrPut(id) { c.getString(1) ?: "Untitled" }
                }
            }
        }
        return seen.map { (id, title) -> mapOf("id" to id, "title" to title) }
    }

    private fun albumAssetIds(id: String): List<String> =
        (query(false, null, id) + query(true, null, id)).map { it["id"] as String }

    companion object {
        private const val REQUEST = 4701
        private const val TRASH = 4702
    }
}
