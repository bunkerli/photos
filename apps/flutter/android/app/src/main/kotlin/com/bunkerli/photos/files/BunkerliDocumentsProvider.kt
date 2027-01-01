package com.bunkerli.photos.files

import android.content.res.AssetFileDescriptor
import android.database.Cursor
import android.database.MatrixCursor
import android.graphics.Point
import android.net.Uri
import android.os.CancellationSignal
import android.os.FileObserver
import android.os.Handler
import android.os.HandlerThread
import android.os.OperationCanceledException
import android.os.ParcelFileDescriptor
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.provider.DocumentsContract.Root
import android.provider.DocumentsProvider
import android.util.Base64
import android.webkit.MimeTypeMap
import com.bunkerli.photos.R
import org.json.JSONArray
import uniffi.bunkerli_api.ChangeListener
import uniffi.bunkerli_keep_api.FinderException
import uniffi.bunkerli_keep_api.FinderItemInfo
import uniffi.bunkerli_keep_api.FinderThumbnailKey
import uniffi.bunkerli_keep_api.FinderVault
import uniffi.bunkerli_keep_api.FinderWriteMode
import uniffi.bunkerli_keep_api.WorkTicket
import uniffi.bunkerli_keep_api.finderIsExcluded
import java.io.File
import java.io.FileNotFoundException
import java.util.UUID

/**
 * The vault's `Files` folder in the system's Files app and file pickers, read and write: one
 * location per remembered account. It runs in its own process (`:files`) and opens the app's store
 * itself, so it works whether or not the app is running; when the app has the vault open, the
 * app runs the operations and this queues them, as the iOS File Provider extension does. Each
 * change is stored before the caller is told it worked. What is written is held in one batch and
 * committed as one version once no file is open for writing and 3 s have passed with no write
 * (the core decides; the provider only says whether a write is still open).
 */
class BunkerliDocumentsProvider : DocumentsProvider() {
    private val contexts = HashMap<String, VaultContext>()
    private val watched = object : LinkedHashMap<Uri, Unit>(16, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<Uri, Unit>?) = size > 64
    }
    private var openWrites = 0
    private lateinit var writes: Handler
    private var sessions: FileObserver? = null

    private val authority get() = "${context!!.packageName}.files"

    override fun onCreate(): Boolean {
        writes = Handler(HandlerThread("bunkerli-files-writes").apply { start() }.looper)
        val dir = AppSession.dataDir(context!!)
        @Suppress("DEPRECATION")
        sessions = object : FileObserver(dir.path, CLOSE_WRITE or MOVED_TO) {
            override fun onEvent(event: Int, path: String?) {
                if (path == "session.json") sessionsChanged()
            }
        }.apply { startWatching() }
        return true
    }

    /** Accounts were remembered or forgotten: the locations follow and a forgotten one closes. */
    private fun sessionsChanged() {
        val ids = AppSession.accounts(context!!).map { it.vaultId }.toSet()
        synchronized(contexts) {
            contexts.keys.filter { it !in ids }.forEach { contexts.remove(it)?.close() }
        }
        context!!.contentResolver.notifyChange(DocumentsContract.buildRootsUri(authority), null)
    }

    private fun vaultContext(vaultId: String): VaultContext = synchronized(contexts) {
        contexts.getOrPut(vaultId) {
            VaultContext(context!!, vaultId) { vault -> vault.watch(Changed()) }
        }
    }

    /** Tells whoever shows a folder of this provider to look again. */
    private inner class Changed : ChangeListener {
        override fun changed() {
            val uris = synchronized(watched) { watched.keys.toList() }
            uris.forEach { context?.contentResolver?.notifyChange(it, null) }
        }
    }

    private fun watch(cursor: MatrixCursor, uri: Uri) {
        cursor.setNotificationUri(context!!.contentResolver, uri)
        synchronized(watched) { watched[uri] = Unit }
    }

    // Identifiers: `<vault id>/` for a location's top, `<vault id>/i:<item id>` for an item, or
    // `<vault id>/p:<base64url of the JSON path>` for an entry written before items had ids.

    private sealed class Ref {
        object Top : Ref()
        data class Id(val id: String) : Ref()
        data class Path(val path: List<String>) : Ref()
    }

    private fun split(documentId: String): Pair<String, Ref> {
        val slash = documentId.indexOf('/')
        if (slash < 0) throw FileNotFoundException(documentId)
        val vaultId = documentId.substring(0, slash)
        val rest = documentId.substring(slash + 1)
        val ref = when {
            rest.isEmpty() -> Ref.Top
            rest.startsWith("i:") -> Ref.Id(rest.substring(2))
            rest.startsWith("p:") -> {
                val json = String(Base64.decode(rest.substring(2), Base64.URL_SAFE or Base64.NO_WRAP))
                val array = JSONArray(json)
                Ref.Path((0 until array.length()).map { array.getString(it) })
            }
            else -> throw FileNotFoundException(documentId)
        }
        return vaultId to ref
    }

    private fun documentId(vaultId: String, item: FinderItemInfo): String {
        if (item.path.isEmpty()) return "$vaultId/"
        val id = item.id
        if (id != null) return "$vaultId/i:$id"
        val json = JSONArray(item.path).toString().toByteArray()
        return "$vaultId/p:" + Base64.encodeToString(json, Base64.URL_SAFE or Base64.NO_WRAP)
    }

    private fun <T> vault(vaultId: String, work: (FinderVault) -> T): T = try {
        work(vaultContext(vaultId).get())
    } catch (e: FinderException.Cancelled) {
        throw OperationCanceledException()
    } catch (e: FinderException.Failed) {
        FilesLog.error("${e.kind}: ${e.message}")
        if (e.kind == "not_found") throw FileNotFoundException(e.message)
        throw IllegalStateException(e.message)
    }

    /** The item a document id names, where it is in the vault now; null for a location's top. */
    private fun resolve(vault: FinderVault, ref: Ref): FinderItemInfo? = when (ref) {
        Ref.Top -> null
        is Ref.Id -> vault.locate(ref.id)
        is Ref.Path -> vault.item(ref.path)
    }

    private fun folderPath(vault: FinderVault, ref: Ref): List<String> {
        val item = resolve(vault, ref) ?: return emptyList()
        if (!item.isDir) throw FileNotFoundException("not a folder")
        return item.path
    }

    // Listing.

    private fun mimeType(item: FinderItemInfo): String {
        if (item.isDir) return Document.MIME_TYPE_DIR
        val ext = item.path.lastOrNull()?.substringAfterLast('.', "")?.lowercase() ?: ""
        return MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
    }

    private fun addRow(cursor: MatrixCursor, vaultId: String, item: FinderItemInfo) {
        val mime = mimeType(item)
        var flags = Document.FLAG_SUPPORTS_DELETE or Document.FLAG_SUPPORTS_RENAME or Document.FLAG_SUPPORTS_MOVE
        flags = flags or if (item.isDir) Document.FLAG_DIR_SUPPORTS_CREATE else Document.FLAG_SUPPORTS_WRITE
        if (!item.isDir && item.id != null && (mime.startsWith("image/") || mime.startsWith("video/") || mime == "application/pdf")) {
            flags = flags or Document.FLAG_SUPPORTS_THUMBNAIL
        }
        val summary = when (item.status) {
            "pending" -> "Uploading"
            "failed" -> item.error ?: "The change could not be sent."
            "conflicted" -> "Conflicted"
            else -> null
        }
        cursor.newRow().apply {
            add(Document.COLUMN_DOCUMENT_ID, documentId(vaultId, item))
            add(Document.COLUMN_DISPLAY_NAME, item.path.lastOrNull() ?: "Bunkerli")
            add(Document.COLUMN_MIME_TYPE, mime)
            add(Document.COLUMN_SIZE, if (item.isDir) null else item.size)
            add(Document.COLUMN_LAST_MODIFIED, item.modified?.takeIf { it > 0 })
            add(Document.COLUMN_FLAGS, flags)
            add(Document.COLUMN_SUMMARY, summary)
        }
    }

    private fun addTop(cursor: MatrixCursor, vaultId: String) {
        cursor.newRow().apply {
            add(Document.COLUMN_DOCUMENT_ID, "$vaultId/")
            add(Document.COLUMN_DISPLAY_NAME, "Bunkerli")
            add(Document.COLUMN_MIME_TYPE, Document.MIME_TYPE_DIR)
            add(Document.COLUMN_FLAGS, Document.FLAG_DIR_SUPPORTS_CREATE)
        }
    }

    override fun queryRoots(projection: Array<out String>?): Cursor {
        val cursor = MatrixCursor(projection ?: ROOT_COLUMNS)
        for (account in AppSession.accounts(context!!)) {
            cursor.newRow().apply {
                add(Root.COLUMN_ROOT_ID, account.vaultId)
                add(Root.COLUMN_DOCUMENT_ID, "${account.vaultId}/")
                add(Root.COLUMN_TITLE, "Bunkerli")
                add(Root.COLUMN_SUMMARY, account.username)
                add(Root.COLUMN_ICON, R.mipmap.ic_launcher)
                add(Root.COLUMN_FLAGS, Root.FLAG_SUPPORTS_CREATE or Root.FLAG_SUPPORTS_IS_CHILD)
            }
        }
        cursor.setNotificationUri(context!!.contentResolver, DocumentsContract.buildRootsUri(authority))
        return cursor
    }

    override fun queryDocument(documentId: String, projection: Array<out String>?): Cursor {
        val cursor = MatrixCursor(projection ?: DOCUMENT_COLUMNS)
        val (vaultId, ref) = split(documentId)
        if (ref == Ref.Top) {
            addTop(cursor, vaultId)
            return cursor
        }
        val item = vault(vaultId) { resolve(it, ref) } ?: throw FileNotFoundException(documentId)
        addRow(cursor, vaultId, item)
        return cursor
    }

    override fun queryChildDocuments(parentDocumentId: String, projection: Array<out String>?, sortOrder: String?): Cursor {
        val cursor = MatrixCursor(projection ?: DOCUMENT_COLUMNS)
        val (vaultId, ref) = split(parentDocumentId)
        val items = vault(vaultId) { it.list(folderPath(it, ref)) }
        items.forEach { addRow(cursor, vaultId, it) }
        watch(cursor, DocumentsContract.buildChildDocumentsUri(authority, parentDocumentId))
        return cursor
    }

    override fun isChildDocument(parentDocumentId: String, documentId: String): Boolean = try {
        val (vaultId, parentRef) = split(parentDocumentId)
        val (childVault, ref) = split(documentId)
        if (vaultId != childVault) {
            false
        } else {
            vault(vaultId) {
                val parent = folderPath(it, parentRef)
                val item = resolve(it, ref)
                item != null && item.path.size > parent.size && item.path.subList(0, parent.size) == parent
            }
        }
    } catch (_: Exception) {
        false
    }

    // Reading and writing.

    private fun scratch(name: String): File = File(context!!.cacheDir, name).apply { mkdirs() }

    private fun fetchTo(vault: FinderVault, item: FinderItemInfo, target: File, signal: CancellationSignal?) {
        val hash = item.hash ?: throw FileNotFoundException("not uploaded yet")
        val ticket = WorkTicket()
        signal?.setOnCancelListener { ticket.cancel() }
        vault.fetch(hash, item.path.lastOrNull() ?: "", target.path, ticket)
    }

    override fun openDocument(documentId: String, mode: String, signal: CancellationSignal?): ParcelFileDescriptor {
        val (vaultId, ref) = split(documentId)
        val writing = mode.contains('w') || mode.contains('a')
        return vault(vaultId) { vault ->
            val item = resolve(vault, ref)?.takeIf { !it.isDir } ?: throw FileNotFoundException(documentId)
            val file = File(scratch("files-open"), UUID.randomUUID().toString())
            if (!writing) {
                fetchTo(vault, item, file, signal)
                val pfd = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
                file.delete()
                return@vault pfd
            }
            val keepsContent = mode.contains('a') || (mode.contains('r') && !mode.contains('t'))
            if (keepsContent && item.hash != null) fetchTo(vault, item, file, signal) else file.createNewFile()
            beginWrite(vault)
            ParcelFileDescriptor.open(file, ParcelFileDescriptor.parseMode(mode), writes) { e ->
                try {
                    if (e == null) {
                        val written = vault.writeFile(item.path, file.path, FinderWriteMode.Replace(item.contentVersion), null, null)
                        written.kept?.let { FilesLog.info("the file changed elsewhere; this edit went beside it as a conflicted copy") }
                    } else {
                        FilesLog.error("a write was not finished", e)
                    }
                } catch (x: Exception) {
                    FilesLog.error("handing over a write failed", x)
                } finally {
                    file.delete()
                    endWrite(vault)
                }
            }
        }
    }

    @Synchronized
    private fun beginWrite(vault: FinderVault) {
        openWrites++
        vault.setPendingEmpty(false)
    }

    @Synchronized
    private fun endWrite(vault: FinderVault) {
        openWrites--
        if (openWrites == 0) vault.setPendingEmpty(true)
    }

    override fun openDocumentThumbnail(documentId: String, sizeHint: Point?, signal: CancellationSignal?): AssetFileDescriptor {
        val (vaultId, ref) = split(documentId)
        val bytes = vault(vaultId) { vault ->
            val item = resolve(vault, ref) ?: throw FileNotFoundException(documentId)
            val id = item.id ?: throw FileNotFoundException("no thumbnail")
            val ticket = WorkTicket()
            signal?.setOnCancelListener { ticket.cancel() }
            vault.thumbnails(listOf(FinderThumbnailKey(item.path, id)), ticket).firstOrNull()
        } ?: throw FileNotFoundException("no thumbnail")
        val file = File(scratch("files-thumbs"), UUID.randomUUID().toString())
        file.writeBytes(bytes)
        val pfd = ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY)
        file.delete()
        return AssetFileDescriptor(pfd, 0, bytes.size.toLong())
    }

    // Changing. Each returns once the change is stored in the shared store.

    override fun createDocument(parentDocumentId: String, mimeType: String, displayName: String): String {
        val (vaultId, ref) = split(parentDocumentId)
        val isDir = mimeType == Document.MIME_TYPE_DIR
        val name = displayName.replace('/', '_')
        if (finderIsExcluded(name, isDir)) throw IllegalArgumentException("$name is kept out of the vault")
        return vault(vaultId) { vault ->
            val path = folderPath(vault, ref) + name
            val item = if (isDir) {
                vault.createFolder(path, false)
            } else {
                val empty = File(scratch("files-open"), UUID.randomUUID().toString()).apply { createNewFile() }
                try {
                    vault.writeFile(path, empty.path, FinderWriteMode.Create, null, null).item
                } finally {
                    empty.delete()
                }
            }
            documentId(vaultId, item)
        }
    }

    override fun deleteDocument(documentId: String) {
        val (vaultId, ref) = split(documentId)
        vault(vaultId) { vault ->
            val item = try {
                resolve(vault, ref)
            } catch (_: FinderException.Failed) {
                null
            } ?: return@vault
            vault.remove(item.path, true)
        }
    }

    override fun renameDocument(documentId: String, displayName: String): String? {
        val (vaultId, ref) = split(documentId)
        return vault(vaultId) { vault ->
            val item = resolve(vault, ref) ?: throw FileNotFoundException(documentId)
            val name = displayName.replace('/', '_')
            if (finderIsExcluded(name, item.isDir)) throw IllegalArgumentException("$name is kept out of the vault")
            val moved = vault.moveItem(item.path, item.path.dropLast(1), name)
            documentId(vaultId, moved).takeIf { it != documentId }
        }
    }

    override fun moveDocument(sourceDocumentId: String, sourceParentDocumentId: String, targetParentDocumentId: String): String? {
        val (vaultId, ref) = split(sourceDocumentId)
        val (targetVault, targetRef) = split(targetParentDocumentId)
        if (targetVault != vaultId) throw UnsupportedOperationException("move between accounts")
        return vault(vaultId) { vault ->
            val item = resolve(vault, ref) ?: throw FileNotFoundException(sourceDocumentId)
            val moved = vault.moveItem(item.path, folderPath(vault, targetRef), item.path.last())
            documentId(vaultId, moved)
        }
    }

    companion object {
        private val ROOT_COLUMNS = arrayOf(
            Root.COLUMN_ROOT_ID, Root.COLUMN_DOCUMENT_ID, Root.COLUMN_TITLE, Root.COLUMN_SUMMARY, Root.COLUMN_ICON, Root.COLUMN_FLAGS,
        )
        private val DOCUMENT_COLUMNS = arrayOf(
            Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE, Document.COLUMN_SIZE,
            Document.COLUMN_LAST_MODIFIED, Document.COLUMN_FLAGS, Document.COLUMN_SUMMARY,
        )
    }
}
