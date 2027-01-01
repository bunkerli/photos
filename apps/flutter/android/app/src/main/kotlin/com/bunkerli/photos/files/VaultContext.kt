package com.bunkerli.photos.files

import android.content.Context
import android.util.Log
import uniffi.bunkerli_api.Credentials
import uniffi.bunkerli_keep_api.FinderVault
import java.io.FileNotFoundException

/** The Files provider's log: `adb logcat -s bunkerli-files`. */
object FilesLog {
    fun info(message: String) = Log.i("bunkerli-files", message)
    fun error(message: String, e: Throwable? = null) = Log.e("bunkerli-files", message, e)
}

/**
 * The vault of one remembered account as the provider sees it, opened again when the account's
 * session changes (checked at most every 2 s), as Finder's `FinderContext`. Every call blocks.
 */
class VaultContext(private val context: Context, private val vaultId: String, private val opened: (FinderVault) -> Unit) {
    private var vault: FinderVault? = null
    private var credentials: Credentials? = null
    private var checkedAt = 0L

    @Synchronized
    fun get(): FinderVault {
        val now = System.currentTimeMillis()
        vault?.let { if (now - checkedAt < 2000) return it }
        checkedAt = now
        val saved = AppSession.credentials(context, vaultId)
        if (saved == null) {
            vault?.close()
            vault = null
            credentials = null
            throw SecurityException("Not signed in")
        }
        vault?.let { if (saved == credentials) return it }
        vault?.close()
        vault = null
        return try {
            val open = FinderVault.open(saved, AppSession.dataDir(context).path)
            vault = open
            credentials = saved
            FilesLog.info("opened the vault")
            opened(open)
            open
        } catch (e: Exception) {
            FilesLog.error("could not open the vault", e)
            throw FileNotFoundException(e.message)
        }
    }

    @Synchronized
    fun close() {
        vault?.close()
        vault = null
        credentials = null
    }
}
