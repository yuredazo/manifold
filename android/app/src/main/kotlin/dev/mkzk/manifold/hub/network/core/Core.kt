package dev.mkzk.manifold.hub.network.core

// The functions stay public: Kotlin renames internal ones, and the native library looks them up by name.
internal object Core {
    init {
        System.loadLibrary("manifold_android")
    }

    @JvmStatic external fun create(privateKey: ByteArray, name: String, stored: String?, now: Long): Long

    @JvmStatic external fun destroy(handle: Long)

    @JvmStatic external fun devices(handle: Long): String

    @JvmStatic external fun datagram(handle: Long, now: Long, host: String, port: Int, datagram: ByteArray): ByteArray

    @JvmStatic external fun tick(handle: Long, now: Long): ByteArray

    @JvmStatic external fun command(handle: Long, now: Long, command: String): ByteArray

    @JvmStatic external fun sendVideo(handle: Long, now: Long, publicKey: String, streamId: Int, fragments: Array<ByteArray>): ByteArray

    @JvmStatic external fun sendAudio(handle: Long, now: Long, publicKey: String, streamId: Int, timestamp: Int, frame: ByteArray): ByteArray

    @JvmStatic external fun rttMs(handle: Long, publicKey: String): Double

    @JvmStatic external fun isLinked(handle: Long, publicKey: String): Boolean

    @JvmStatic external fun isDialing(handle: Long, publicKey: String): Boolean
}
