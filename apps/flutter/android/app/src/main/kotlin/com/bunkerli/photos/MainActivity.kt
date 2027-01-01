package com.bunkerli.photos

import android.content.pm.ApplicationInfo
import android.os.Bundle
import android.system.Os
import android.util.Log
import java.io.FileInputStream
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine

private var stderrForwarded = false

class MainActivity : FlutterActivity() {
    private var devicePhotos: DevicePhotos? = null
    private var deviceLock: DeviceLock? = null

    // A dev run's stderr (the Rust core's log) goes to logcat, tag `bunkerli`, as Android drops it.
    override fun onCreate(savedInstanceState: Bundle?) {
        if (getDartEntrypointArgs() != null) forwardStderr()
        super.onCreate(savedInstanceState)
    }

    private fun forwardStderr() {
        if (stderrForwarded) return
        stderrForwarded = true
        val (read, write) = Os.pipe()
        Os.dup2(write, 2)
        Thread {
            FileInputStream(read).bufferedReader().forEachLine { Log.i("bunkerli", it) }
        }.apply { isDaemon = true }.start()
    }

    // Dev options for a debuggable build (the UI tests): `am start ... --es bunkerli_dev "--ui-test ..."`.
    override fun getDartEntrypointArgs(): List<String>? {
        if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE == 0) return null
        val dev = intent?.getStringExtra("bunkerli_dev") ?: return null
        return listOf(dev)
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        devicePhotos = DevicePhotos(this, flutterEngine.dartExecutor.binaryMessenger)
        deviceLock = DeviceLock(this, flutterEngine.dartExecutor.binaryMessenger)
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        devicePhotos?.dispose()
        devicePhotos = null
        deviceLock?.dispose()
        deviceLock = null
        super.cleanUpFlutterEngine(flutterEngine)
    }

    @Deprecated("The trash confirmation is started with startIntentSenderForResult.")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: android.content.Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        devicePhotos?.onActivityResult(requestCode, resultCode)
        deviceLock?.onActivityResult(requestCode, resultCode)
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        devicePhotos?.onPermissionsResult(requestCode)
    }
}
