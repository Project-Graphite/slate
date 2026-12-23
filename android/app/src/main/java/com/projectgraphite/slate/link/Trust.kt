package com.projectgraphite.slate.link

import android.content.Context
import android.os.Build
import android.provider.Settings
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.core.content.edit
import kotlinx.serialization.Serializable
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.MessageDigest
import java.security.SecureRandom
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocketFactory
import javax.net.ssl.X509TrustManager

@Serializable
data class Pc(val name: String, val host: String, val port: Int, val fingerprint: String, val token: String)

data class Paired(val current: Pc? = null, val others: List<Pc> = emptyList()) {
    val all get() = (listOfNotNull(current) + others).sortedBy { it.name.lowercase() }

    fun with(pc: Pc) = Paired(pc, (listOfNotNull(current) + others).filter { it.fingerprint != pc.fingerprint })

    fun switched(fingerprint: String) = others.firstOrNull { it.fingerprint == fingerprint }?.let(::with) ?: this

    fun without(fingerprint: String) = if (current?.fingerprint == fingerprint) Paired(others.firstOrNull(), others.drop(1)) else copy(others = others.filter { it.fingerprint != fingerprint })
}

class Trust(context: Context) {
    private val store = context.getSharedPreferences("trust", Context.MODE_PRIVATE)

    val deviceId: String = store.getString("device", null) ?: hex(randomBytes(16)).also { store.edit { putString("device", it) } }

    val deviceName: String = Settings.Global.getString(context.contentResolver, Settings.Global.DEVICE_NAME) ?: Build.MODEL

    val name: String? get() = store.getString("name", null)

    var macs: List<String>
        get() = store.getString("macs", null)?.split(' ').orEmpty()
        set(value) = store.edit { putString("macs", value.joinToString(" ")) }

    var follow: Boolean
        get() = store.getBoolean("follow", false)
        set(value) = store.edit { putBoolean("follow", value) }

    fun paired() = Paired(load(), others())

    private fun others(): List<Pc> = store.getString("others", null)?.let { wire.decodeFromString<List<Pc>>(it) }.orEmpty().mapNotNull {
        try {
            it.copy(token = open(it.token))
        } catch (_: GeneralSecurityException) {
            null
        }
    }

    fun load(): Pc? {
        val sealed = store.getString("token", null) ?: return null
        val token = try {
            open(sealed)
        } catch (_: GeneralSecurityException) {
            forget()
            return load()
        }
        return Pc(
            name = name ?: return null,
            host = store.getString("host", null) ?: return null,
            port = store.getInt("port", 0),
            fingerprint = store.getString("fingerprint", null) ?: return null,
            token = token,
        )
    }

    fun save(pc: Pc) = write(paired().with(pc))

    fun switch(fingerprint: String) = write(paired().switched(fingerprint))

    fun forget(fingerprint: String) = write(paired().without(fingerprint))

    private fun write(paired: Paired) = store.edit {
        val pc = paired.current
        if (pc?.fingerprint != store.getString("fingerprint", null)) remove("macs")
        if (pc == null) listOf("name", "host", "port", "fingerprint", "token").forEach(::remove) else {
            putString("name", pc.name)
            putString("host", pc.host)
            putInt("port", pc.port)
            putString("fingerprint", pc.fingerprint)
            putString("token", seal(pc.token))
        }
        putString("others", wire.encodeToString(paired.others.map { it.copy(token = seal(it.token)) }))
    }

    fun named(name: String) = store.edit { putString("name", name) }

    fun moved(host: String, port: Int) = store.edit {
        putString("host", host)
        putInt("port", port)
    }

    fun forget() {
        val others = others()
        write(Paired(others.firstOrNull(), others.drop(1)))
    }

    private fun key(): SecretKey {
        val keys = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (keys.getKey(ALIAS, null) as? SecretKey)?.let { return it }
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").run {
            init(
                KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .setKeySize(256)
                    .build(),
            )
            generateKey()
        }
    }

    private fun seal(text: String): String {
        val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, key()) }
        return Base64.encodeToString(cipher.iv + cipher.doFinal(text.toByteArray()), Base64.NO_WRAP)
    }

    private fun open(sealed: String): String {
        val bytes = Base64.decode(sealed, Base64.NO_WRAP)
        val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes, 0, 12)) }
        return String(cipher.doFinal(bytes, 12, bytes.size - 12))
    }

    private companion object {
        const val ALIAS = "slate-token"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
    }
}

class Pin(private val expected: String?) : X509TrustManager {
    @Volatile
    var seen: ByteArray = ByteArray(0)
        private set

    val sockets: SSLSocketFactory = SSLContext.getInstance("TLS").apply { init(null, arrayOf(this@Pin), null) }.socketFactory

    override fun checkServerTrusted(chain: Array<X509Certificate>, authType: String) {
        val fingerprint = sha256(chain.first().encoded)
        if (expected != null && hex(fingerprint) != expected) throw CertificateException("this is not the paired PC")
        seen = fingerprint
    }

    override fun checkClientTrusted(chain: Array<X509Certificate>, authType: String) = throw CertificateException("Slate accepts no clients")

    override fun getAcceptedIssuers(): Array<X509Certificate> = emptyArray()
}

fun pairingCode(fingerprint: ByteArray, tablet: ByteArray, pc: ByteArray): String {
    val hash = sha256("slate-pair-1".toByteArray() + fingerprint + tablet + pc)
    val number = hash.take(4).fold(0L) { sum, byte -> (sum shl 8) or (byte.toLong() and 0xff) } % 1_000_000
    return "%03d %03d".format(java.util.Locale.ROOT, number / 1_000, number % 1_000)
}

fun sha256(bytes: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(bytes)

fun randomBytes(count: Int) = ByteArray(count).also { SecureRandom().nextBytes(it) }

fun hex(bytes: ByteArray): String = bytes.joinToString("") { "%02x".format(java.util.Locale.ROOT, it) }

fun unhex(text: String): ByteArray = ByteArray(text.length / 2) { text.substring(it * 2, it * 2 + 2).toInt(16).toByte() }
