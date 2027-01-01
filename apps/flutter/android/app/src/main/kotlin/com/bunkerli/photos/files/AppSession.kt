package com.bunkerli.photos.files

import android.content.Context
import com.it_nomads.fluttersecurestorage.FlutterSecureStorage
import com.it_nomads.fluttersecurestorage.FlutterSecureStorageConfig
import com.it_nomads.fluttersecurestorage.SecurePreferencesCallback
import org.json.JSONObject
import uniffi.bunkerli_api.Credentials
import java.io.File
import java.util.concurrent.CountDownLatch

/** A remembered account: where it belongs (its secrets are read when the vault opens). */
data class Account(val serverUrl: String, val username: String, val vaultId: String)

/**
 * The app's sessions as `lib/app/session_store.dart` keeps them: `session.json` in the data folder
 * (`AppStorage.directory`, `<filesDir>/Bunkerli`) and each session's vault key and token in
 * `flutter_secure_storage`. A dev run's folder and secrets are never served.
 */
object AppSession {
    fun dataDir(context: Context): File = File(context.filesDir, "Bunkerli")

    fun accounts(context: Context): List<Account> = try {
        val list = JSONObject(File(dataDir(context), "session.json").readText()).getJSONArray("accounts")
        (0 until list.length()).map {
            val a = list.getJSONObject(it)
            Account(a.getString("serverUrl"), a.getString("username"), a.getString("vaultId"))
        }
    } catch (_: Exception) {
        emptyList()
    }

    /** The remembered session of [vaultId] (`SessionStore.load`), or null once it is signed out. */
    fun credentials(context: Context, vaultId: String): Credentials? {
        val account = accounts(context).firstOrNull { it.vaultId == vaultId } ?: return null
        val secret = readSecret(context, "com.bunkerli.session.$vaultId") ?: return null
        return try {
            val s = JSONObject(secret)
            Credentials(account.serverUrl, account.username, account.vaultId, s.getString("key"), s.getString("token"))
        } catch (_: Exception) {
            null
        }
    }

    /**
     * Reads a secret with the app's own `AndroidOptions`, except that this process never resets or
     * migrates the storage: the app owns it. The preferences are read again from disk first, as the
     * app writes them from its own process.
     */
    private fun readSecret(context: Context, key: String): String? {
        val config = FlutterSecureStorageConfig(
            mapOf<String, Any>(
                "resetOnError" to "false",
                "migrateOnAlgorithmChange" to "false",
                "migrateWithBackup" to "false",
                "enforceBiometrics" to "false",
                "requireBiometricsPerOperation" to "false",
                "keyCipherAlgorithm" to "RSA_ECB_OAEPwithSHA_256andMGF1Padding",
                "storageCipherAlgorithm" to "AES_GCM_NoPadding",
                "biometricType" to "biometricOrDeviceCredential",
                "requireBiometricConfirmation" to "true",
                "preferencesKeyPrefix" to "",
                "storageNamespace" to "",
            ),
        )
        @Suppress("DEPRECATION")
        for (name in listOf(config.effectiveDataPrefsName, config.effectiveKeyStoragePrefsName)) {
            context.getSharedPreferences(name, Context.MODE_MULTI_PROCESS)
        }
        val storage = FlutterSecureStorage(context)
        val done = CountDownLatch(1)
        var value: String? = null
        storage.initialize(config, object : SecurePreferencesCallback<Void?> {
            override fun onSuccess(result: Void?) {
                storage.read(storage.addPrefixToKey(key), object : SecurePreferencesCallback<String?> {
                    override fun onSuccess(result: String?) {
                        value = result
                        done.countDown()
                    }

                    override fun onError(e: Exception) {
                        FilesLog.error("reading the session failed", e)
                        done.countDown()
                    }
                })
            }

            override fun onError(e: Exception) {
                FilesLog.error("opening the secure storage failed", e)
                done.countDown()
            }
        })
        done.await()
        return value
    }
}
