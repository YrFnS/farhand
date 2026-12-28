package com.yrfns.farhand.adb

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.io.File
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.ProviderException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Keeps farhand's key for this phone's debugging. Whoever has it can do to
 * the phone what a trusted computer can, so its file is locked with another
 * key, which Android's key store makes and never gives out.
 */
internal class KeyVault(context: Context) {
    private val file = File(context.noBackupFilesDir, "debugging-key")

    /** Null when there is none, or none that can still be read. */
    fun read(): AdbKey? = try {
        val kept = file.readBytes()
        if (kept.size <= NONCE_BYTES) throw IOException("the file is cut off")
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.DECRYPT_MODE, lock() ?: throw IOException("the lock is gone"), GCMParameterSpec(TAG_BITS, kept, 0, NONCE_BYTES))
        AdbKey.read(cipher.doFinal(kept, NONCE_BYTES, kept.size - NONCE_BYTES))
    } catch (_: IOException) {
        null
    } catch (_: GeneralSecurityException) {
        null
    } catch (_: ProviderException) {
        // How Android's key store says that it is broken.
        null
    }

    fun make(): AdbKey {
        val key = AdbKey.make()
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.ENCRYPT_MODE, newLock())
        file.writeBytes(cipher.iv + cipher.doFinal(key.bytes))
        return key
    }

    fun forget() {
        file.delete()
        store().deleteEntry(LOCK)
    }

    private fun lock() = store().getKey(LOCK, null) as SecretKey?

    private fun newLock(): SecretKey = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).run {
        init(
            KeyGenParameterSpec.Builder(LOCK, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(LOCK_BITS)
                .build(),
        )
        generateKey()
    }

    private fun store() = KeyStore.getInstance(STORE).apply { load(null) }

    private companion object {
        const val STORE = "AndroidKeyStore"
        const val LOCK = "farhand-debugging"
        const val CIPHER = "AES/GCM/NoPadding"
        const val LOCK_BITS = 256
        const val TAG_BITS = 128

        /** What Android's key store always takes. */
        const val NONCE_BYTES = 12
    }
}
