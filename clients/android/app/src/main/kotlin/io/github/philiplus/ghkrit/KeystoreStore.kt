package io.github.philiplus.ghkrit

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.core.content.edit
import io.github.philiplus.ghkrit.engine.SecretStore
import io.github.philiplus.ghkrit.engine.StoreException
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

private const val KEY = "sign-in"
private const val CIPHER = "AES/GCM/NoPadding"
private const val IV_BYTES = 12

/** Keeps the sign-in encrypted with a key that the Android Keystore never hands out. */
class KeystoreStore(context: Context) : SecretStore {
    private val prefs = context.getSharedPreferences("sign-in", Context.MODE_PRIVATE)

    override fun load(): String? {
        val kept = prefs.getString(KEY, null) ?: return null
        val key = key() ?: return null
        return try {
            val bytes = Base64.decode(kept, Base64.NO_WRAP)
            val cipher = Cipher.getInstance(CIPHER)
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, bytes, 0, IV_BYTES))
            String(cipher.doFinal(bytes, IV_BYTES, bytes.size - IV_BYTES))
        } catch (e: GeneralSecurityException) {
            throw StoreException.Failed("This phone couldn't open the saved sign-in: ${e.message}")
        }
    }

    override fun save(secret: String) = try {
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.ENCRYPT_MODE, key() ?: newKey())
        val bytes = cipher.iv + cipher.doFinal(secret.toByteArray())
        prefs.edit(commit = true) { putString(KEY, Base64.encodeToString(bytes, Base64.NO_WRAP)) }
    } catch (e: GeneralSecurityException) {
        throw StoreException.Failed("This phone couldn't keep the sign-in: ${e.message}")
    }

    override fun clear() {
        prefs.edit(commit = true) { remove(KEY) }
        KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.deleteEntry(KEY)
    }

    private fun key(): SecretKey? =
        KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.getKey(KEY, null) as SecretKey?

    private fun newKey(): SecretKey {
        val spec = KeyGenParameterSpec.Builder(KEY, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
    }
}
