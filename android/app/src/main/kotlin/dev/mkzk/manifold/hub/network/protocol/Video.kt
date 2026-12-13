package dev.mkzk.manifold.hub.network.protocol

// timestamp counts 90 kHz ticks. captureLagMs never leaves the publishing side.
internal class Frame(val id: Int, val timestamp: Int, val keyframe: Boolean, val encoded: ByteArray, val captureLagMs: Float = -1f)
