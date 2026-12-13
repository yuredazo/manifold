package dev.mkzk.manifold.hub.network.protocol

import java.security.MessageDigest

internal fun ByteArray.toHex(): String = joinToString("") { "%02x".format(it) }

internal fun String.fromHex(): ByteArray? {
    if (length % 2 != 0) return null
    return try {
        ByteArray(length / 2) { substring(it * 2, it * 2 + 2).toInt(16).toByte() }
    } catch (_: NumberFormatException) {
        null
    }
}

internal class KeyPair(val private: ByteArray, val public: ByteArray)

internal class Identity(val keys: KeyPair, val name: String) {
    val fingerprint: String get() = fingerprintOf(keys.public)
}

// SHA-256 of a public key, in hex. This, not an address or a name, is what identifies a device.
internal fun fingerprintOf(publicKey: ByteArray): String = MessageDigest.getInstance("SHA-256").digest(publicKey).toHex()

internal fun readableFingerprint(fingerprint: String): String = fingerprint.take(16).chunked(4).joinToString(" ")

// address is where the device was last reached; others are the rest of the addresses it told us about.
internal data class Device(
    val publicKey: String,
    val name: String,
    val address: String?,
    val receive: Boolean = false,
    val send: Boolean = false,
    val others: List<String> = emptyList(),
) {
    val fingerprint: String get() = publicKey.fromHex()?.let(::fingerprintOf).orEmpty()

    val addresses: List<String> get() = listOfNotNull(address) + others

    fun reachedAt(where: String) = copy(address = where, others = addresses.filter { it != where }.distinct().take(MAX_OTHER_ADDRESSES))

    // What the device reports comes first, and older entries, such as a public address typed by hand, stay behind it until pushed out.
    fun alsoAt(told: List<String>) = copy(others = (told + others).filter { it != address }.distinct().take(MAX_OTHER_ADDRESSES))

    companion object {
        const val MAX_OTHER_ADDRESSES = 8
    }
}
