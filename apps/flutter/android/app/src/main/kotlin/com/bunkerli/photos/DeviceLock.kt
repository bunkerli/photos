package com.bunkerli.photos

import android.app.Activity
import android.app.KeyguardManager
import android.hardware.biometrics.BiometricManager.Authenticators
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

/**
 * Asks for the device's fingerprint, face, PIN, pattern or password, over the
 * `bunkerli/device_lock` channel. A device with no screen lock can't ask, so it answers yes.
 */
class DeviceLock(private val activity: Activity, messenger: BinaryMessenger) : MethodChannel.MethodCallHandler {
    private val channel = MethodChannel(messenger, "bunkerli/device_lock")
    private var asking: MethodChannel.Result? = null
    private var prompt: CancellationSignal? = null

    init {
        channel.setMethodCallHandler(this)
    }

    fun dispose() {
        channel.setMethodCallHandler(null)
        prompt?.cancel()
        answer(false)
    }

    override fun onMethodCall(call: MethodCall, result: MethodChannel.Result) {
        if (call.method != "confirm") return result.notImplemented()
        val keyguard = activity.getSystemService(KeyguardManager::class.java)
        if (!keyguard.isDeviceSecure) return result.success(true)
        if (asking != null) return result.success(false)
        asking = result
        val title = call.argument<String>("title") ?: ""
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val signal = CancellationSignal()
            prompt = signal
            BiometricPrompt.Builder(activity)
                .setTitle(title)
                .setAllowedAuthenticators(Authenticators.BIOMETRIC_WEAK or Authenticators.DEVICE_CREDENTIAL)
                .build()
                .authenticate(signal, activity.mainExecutor, object : BiometricPrompt.AuthenticationCallback() {
                    override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = answer(true)
                    override fun onAuthenticationError(code: Int, message: CharSequence) = answer(false)
                })
        } else {
            @Suppress("DEPRECATION")
            val intent = keyguard.createConfirmDeviceCredentialIntent(title, null) ?: return answer(true)
            @Suppress("DEPRECATION")
            activity.startActivityForResult(intent, REQUEST)
        }
    }

    fun onActivityResult(requestCode: Int, resultCode: Int) {
        if (requestCode == REQUEST) answer(resultCode == Activity.RESULT_OK)
    }

    private fun answer(confirmed: Boolean) {
        prompt = null
        asking?.success(confirmed)
        asking = null
    }

    companion object {
        private const val REQUEST = 4703
    }
}
