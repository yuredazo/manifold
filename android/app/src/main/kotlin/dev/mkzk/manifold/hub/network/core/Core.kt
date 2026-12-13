package dev.mkzk.manifold.hub.network.core

// The functions stay public: Kotlin renames internal ones, and the native library looks them up by name.
internal object Core {
    init {
        System.loadLibrary("manifold_android")
    }

    @JvmStatic external fun create(privateKey: ByteArray, name: String, stored: String?, now: Long): Long

    @JvmStatic external fun destroy(handle: Long)

    @JvmStatic external fun devices(handle: Long): String

    @JvmStatic external fun datagram(handle: Long, now: Long, nowNs: Long, host: String, port: Int, datagram: ByteArray): ByteArray

    @JvmStatic external fun tick(handle: Long, now: Long): ByteArray

    @JvmStatic external fun command(handle: Long, now: Long, command: String): ByteArray

    @JvmStatic external fun startSending(handle: Long, publicKey: String, streamId: Int, minKbps: Int, maxKbps: Int)

    @JvmStatic external fun stopSending(handle: Long, publicKey: String, streamId: Int)

    @JvmStatic external fun sendFrame(
        handle: Long,
        now: Long,
        producedNs: Long,
        publicKey: String,
        streamId: Int,
        id: Int,
        timestamp: Int,
        keyframe: Boolean,
        encoded: ByteArray,
    ): ByteArray

    @JvmStatic external fun watch(handle: Long, publicKey: String, streamId: Int, decoding: Boolean)

    @JvmStatic external fun unwatch(handle: Long, publicKey: String, streamId: Int)

    @JvmStatic external fun needKeyframe(handle: Long, publicKey: String, streamId: Int)

    @JvmStatic external fun tune(handle: Long, publicKey: String, streamId: Int, nackIntervalNs: Long, maxWaitNs: Long, keyframeMaxWaitNs: Long)

    @JvmStatic external fun poll(handle: Long, now: Long, nowNs: Long): ByteArray

    @JvmStatic external fun sendAudio(handle: Long, now: Long, publicKey: String, streamId: Int, timestamp: Int, frame: ByteArray): ByteArray

    @JvmStatic external fun rttMs(handle: Long, publicKey: String): Double

    @JvmStatic external fun isLinked(handle: Long, publicKey: String): Boolean

    @JvmStatic external fun isDialing(handle: Long, publicKey: String): Boolean

    @JvmStatic external fun newPrivateKey(): ByteArray

    @JvmStatic external fun publicKeyOf(privateKey: ByteArray): ByteArray

    @JvmStatic external fun encodeBeacon(id: String, port: Int, name: String): ByteArray

    // Null when the datagram is not a beacon.
    @JvmStatic external fun decodeBeacon(datagram: ByteArray): String?
}
