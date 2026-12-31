package app.charted

import android.app.KeyguardManager
import android.content.Context
import android.hardware.biometrics.BiometricManager
import android.hardware.biometrics.BiometricPrompt
import android.os.Build
import android.os.CancellationSignal
import android.os.SystemClock
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import java.io.File
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.charted_ffi.libraryLocked
import uniffi.charted_ffi.setLibraryLocked

internal fun libraryDir(context: Context): String = File(context.filesDir, "library").path

/** The library key, kept on disk only wrapped by a key that never leaves Android's Keystore. */
object LockKey {
    private const val ALIAS = "charted-lock"

    private fun file(context: Context) = File(context.filesDir, "lock.key")

    private fun wrapper(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(ALIAS, null) as SecretKey?)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .build()
        )
        return generator.generateKey()
    }

    fun stored(context: Context): ByteArray? {
        val file = file(context)
        if (!file.exists()) return null
        val bytes = file.readBytes()
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, wrapper(), GCMParameterSpec(128, bytes, 0, 12))
        return cipher.doFinal(bytes, 12, bytes.size - 12)
    }

    /** Saved before anything is encrypted with it. */
    fun create(context: Context): ByteArray {
        stored(context)?.let { return it }
        val key = ByteArray(32).also { SecureRandom().nextBytes(it) }
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, wrapper())
        val part = File(context.filesDir, "lock.key.part")
        part.outputStream().use {
            it.write(cipher.iv + cipher.doFinal(key))
            it.fd.sync()
        }
        check(part.renameTo(file(context))) { "Could not save the key" }
        return key
    }

    fun forget(context: Context) {
        file(context).delete()
    }
}

/** Lives as long as the process, so turning the phone does not ask again. */
private object Session {
    var locked by mutableStateOf<Boolean?>(null)
    var unlocked by mutableStateOf(false)
    var everUnlocked by mutableStateOf(false)
    var leftAt = 0L
}

/** True while the lock screen is up. Dialogs and menus are separate windows that
 *  would draw above it, so each one hides itself while this is true. */
internal val appCovered: Boolean get() = Session.locked == true && !Session.unlocked

/** Asks for the fingerprint or screen lock. */
@Composable
private fun rememberAuth(onSuccess: () -> Unit): () -> Unit {
    val context = LocalContext.current
    val success by rememberUpdatedState(onSuccess)
    val older = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        if (it.resultCode == android.app.Activity.RESULT_OK) success()
    }
    return {
        // No screen lock any more: there is nothing to ask for.
        if (!context.getSystemService(KeyguardManager::class.java).isDeviceSecure) success()
        else if (Build.VERSION.SDK_INT >= 30) {
            BiometricPrompt.Builder(context)
                .setTitle("Unlock Charted")
                .setAllowedAuthenticators(
                    BiometricManager.Authenticators.BIOMETRIC_WEAK or
                        BiometricManager.Authenticators.DEVICE_CREDENTIAL
                )
                .build()
                .authenticate(
                    CancellationSignal(), context.mainExecutor,
                    object : BiometricPrompt.AuthenticationCallback() {
                        override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) = success()
                    }
                )
        } else {
            val keyguard = context.getSystemService(KeyguardManager::class.java)
            @Suppress("DEPRECATION")
            val intent = keyguard.createConfirmDeviceCredentialIntent("Unlock Charted", null)
            if (intent == null) success() else older.launch(intent)
        }
    }
}

/** Covers the app until the person unlocks it. The screens stay underneath, so a
 *  photo or file picker can still return to them. */
@Composable
fun LockGate(content: @Composable () -> Unit) {
    val activity = LocalContext.current as ComponentActivity
    LaunchedEffect(Unit) {
        if (Session.locked == null) {
            Session.locked = withContext(Dispatchers.IO) {
                // If the check fails, ask rather than show.
                runCatching { libraryLocked(libraryDir(activity)) }.getOrDefault(true)
            }
        }
    }
    DisposableEffect(activity) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_STOP) Session.leftAt = SystemClock.elapsedRealtime()
            // A short trip to the camera or a picker does not lock.
            if (event == Lifecycle.Event.ON_START && Session.leftAt > 0 &&
                SystemClock.elapsedRealtime() - Session.leftAt > 60_000
            ) Session.unlocked = false
        }
        activity.lifecycle.addObserver(observer)
        onDispose { activity.lifecycle.removeObserver(observer) }
    }
    val locked = Session.locked ?: return
    LaunchedEffect(locked) {
        // Keeps pages out of screenshots and the recent apps preview.
        if (locked) activity.window.addFlags(WindowManager.LayoutParams.FLAG_SECURE)
        else activity.window.clearFlags(WindowManager.LayoutParams.FLAG_SECURE)
    }
    val closed = appCovered
    val ask = rememberAuth {
        Session.unlocked = true
        Session.everUnlocked = true
    }
    Box(Modifier.fillMaxSize()) {
        if (!closed || Session.everUnlocked) {
            Box(if (closed) Modifier.clearAndSetSemantics {} else Modifier) { content() }
        }
        if (closed) {
            BackHandler { activity.moveTaskToBack(true) }
            LaunchedEffect(Unit) { ask() }
            Surface(Modifier.fillMaxSize().clickable(enabled = true, onClick = {})) {
                Column(Modifier.fillMaxSize(), Arrangement.Center, Alignment.CenterHorizontally) {
                    Text("Charted is locked", style = MaterialTheme.typography.titleLarge)
                    TextButton(onClick = ask) { Text("Unlock") }
                }
            }
        }
    }
}

/** The switch in Settings. */
@Composable
fun LockSetting() {
    val context = LocalContext.current.applicationContext
    val scope = rememberCoroutineScope()
    var working by remember { mutableStateOf(false) }
    var message by remember { mutableStateOf("") }
    val locked = Session.locked == true

    val change = rememberAuth {
        val target = Session.locked != true
        working = true
        message = ""
        Session.unlocked = true
        Session.everUnlocked = true
        scope.launch {
            try {
                withContext(Dispatchers.IO) {
                    val key = LockKey.create(context)
                    // Page pictures shared earlier are not covered by the lock.
                    File(context.cacheDir, "share").deleteRecursively()
                    var tries = 0
                    while (true) {
                        try {
                            setLibraryLocked(libraryDir(context), key, target)
                            break
                        } catch (e: Exception) {
                            // Thumbnails may still be loading.
                            if (++tries == 20) throw e
                            delay(250)
                        }
                    }
                    if (!target) LockKey.forget(context)
                }
                Session.locked = target
            } catch (e: Exception) {
                message = "Could not change the lock: ${e.message}"
            }
            working = false
        }
    }
    BackHandler(enabled = working) {}

    Column(Modifier.fillMaxWidth()) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Text("App lock", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            Switch(
                colors = switchColours(),
                checked = locked,
                enabled = !working,
                onCheckedChange = {
                    if (context.getSystemService(KeyguardManager::class.java).isDeviceSecure) change()
                    else message = "Set a screen lock on your phone first."
                }
            )
        }
        Text("Encrypts scans. Exported files are not encrypted.")
        if (working) LinearProgressIndicator(Modifier.fillMaxWidth())
        if (message.isNotEmpty()) Text(message)
    }
}
