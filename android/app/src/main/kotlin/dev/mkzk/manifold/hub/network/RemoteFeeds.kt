package dev.mkzk.manifold.hub.network

import android.os.ParcelFileDescriptor
import android.os.Process
import android.util.Log
import dev.mkzk.manifold.hub.BuildConfig
import android.view.Surface
import dev.mkzk.manifold.Manifold
import dev.mkzk.manifold.SenderInfo
import dev.mkzk.manifold.Sound
import dev.mkzk.manifold.hub.broker.Owner
import dev.mkzk.manifold.hub.broker.Registry
import dev.mkzk.manifold.hub.broker.SenderLink
import dev.mkzk.manifold.hub.network.codec.AacDecoder
import dev.mkzk.manifold.hub.network.codec.AlphaUnpacker
import dev.mkzk.manifold.hub.network.codec.H264Decoder
import dev.mkzk.manifold.hub.network.core.NativeEndpoint
import dev.mkzk.manifold.hub.network.core.ReceivedFrame
import dev.mkzk.manifold.hub.network.core.StreamCounts
import dev.mkzk.manifold.hub.network.protocol.Control
import dev.mkzk.manifold.hub.network.protocol.Device
import dev.mkzk.manifold.hub.network.protocol.FeedInfo
import dev.mkzk.manifold.hub.network.protocol.Frame
import dev.mkzk.manifold.hub.network.protocol.MouseButton
import dev.mkzk.manifold.hub.network.protocol.PadState
import dev.mkzk.manifold.hub.network.stream.PictureWait
import dev.mkzk.manifold.hub.network.stream.PlayoutClock
import dev.mkzk.manifold.hub.network.stream.ReceiveStats
import dev.mkzk.manifold.hub.network.stream.StreamProfile
import dev.mkzk.manifold.hub.network.stream.StreamSnapshot
import dev.mkzk.manifold.hub.network.stream.describe
import kotlin.math.roundToInt

private const val TAG = "RemoteFeeds"
private const val STATS_TAG = "NetStats"
private const val MIN_BITRATE_KBPS = 500
private const val MAX_BITRATE_KBPS = 20_000
private const val DEFAULT_FPS = Control.Subscribe.DEFAULT_FPS
private const val NANOS_PER_MS = 1_000_000L

private const val UNKNOWN_RTT_MS = 20f
private const val MIN_NACK_INTERVAL_NS = 10_000_000L

// The delay grows when the link stalls and shrinks slowly afterwards, which keeps it short without freezing.
private const val SPIKE_FACTOR = 1.1

// Sound changes pitch if it is played faster than it was made, so the delay may shrink by this much of every second.
private const val MAX_SHRINK_RATE = 0.003
private const val MAX_GROW_RATE = 0.004

// The least a player holds back. A bigger step would run it dry, so the delay takes that one at once.
private const val SOUND_CUSHION_NS = 60_000_000L

// Leaves room to decode and draw a frame that was held back to its due time.
private const val HOLD_MARGIN_NS = 60_000_000L
private const val DECODE_LEAD_NS = 40_000_000L
private const val MAX_SOUND_LAG_NS = 500_000_000L

// Positions are shares of the picture, from 0 to 1.
internal sealed interface RemoteAction {
    data class Move(val x: Float, val y: Float) : RemoteAction

    data class Press(val button: MouseButton, val down: Boolean, val x: Float? = null, val y: Float? = null) : RemoteAction

    data class Scroll(val dx: Int, val dy: Int) : RemoteAction

    data class Motion(val dx: Int, val dy: Int) : RemoteAction

    data class Key(val usage: Int, val down: Boolean) : RemoteAction

    data class Text(val text: String) : RemoteAction

    data class Pad(val index: Int, val state: PadState) : RemoteAction

    data object Release : RemoteAction

    data class Clipboard(val text: String) : RemoteAction
}

internal class PadRumble(val subscriptionId: String, val pad: Int, val large: Int, val small: Int)

internal class CopiedText(val subscriptionId: String, val text: String)

internal class RemoteFeeds(
    private val endpoint: NativeEndpoint,
    private val registry: Registry,
    private val post: (() -> Unit) -> Unit,
    private val onStats: (List<StreamSnapshot>) -> Unit = {},
    private val onRefused: (deviceKey: String, feed: String, reason: Control.Refusal) -> Unit = { _, _, _ -> },
    private val onTitles: (Map<String, String>) -> Unit = {},
    private val onControllable: (Set<String>) -> Unit = {},
    private val onCaptured: (Set<String>) -> Unit = {},
    private val onRumble: (PadRumble) -> Unit = {},
    private val onClipboard: (CopiedText) -> Unit = {},
    private val profile: () -> StreamProfile = { StreamProfile.Balanced },
) {
    private class Received(
        val deviceKey: String,
        val deviceName: String,
        val streamId: Int,
        val feed: String,
        val subscriptionId: String,
        val decoder: H264Decoder?,
        val audio: AacDecoder?,
        val unpacker: AlphaUnpacker?,
        profile: StreamProfile,
    ) {
        // Picture and sound share it, which is what keeps them together.
        val playout = PlayoutClock(
            window = profile.stallMemoryMs * NANOS_PER_MS,
            maxDelay = maxExtraDelay(profile),
            minDelay = profile.minDelayMs * NANOS_PER_MS,
            spikeFactor = SPIKE_FACTOR,
            maxShrinkRate = MAX_SHRINK_RATE,
            maxGrowRate = MAX_GROW_RATE,
            jumpOver = SOUND_CUSHION_NS,
        )
        val videoDue = ArrayDeque<DueFrame>()
        val pictureWait = PictureWait()
        var soundLag = 0L
        val stats = ReceiveStats(System.nanoTime())
        val subscribedAt = System.nanoTime()
        var shown = false
        var sender: Control.SenderStats? = null
        var inputSeq = 0
        var keySeq = 0
        var latest: StreamSnapshot? = null
    }

    private class DueFrame(val frame: Frame, val showAt: Long)

    private inner class RemoteSender(
        val deviceKey: String,
        val deviceName: String,
        val feed: String,
        var listed: FeedInfo,
    ) : SenderLink {
        override val key = Any()

        // What the registry named it, which local apps subscribe by.
        var registryName = ""

        override fun deliver(subscriptionId: String, surface: Surface?, width: Int, height: Int, audioSink: ParcelFileDescriptor?) {
            if (surface == null && !listed.soundOnly) return
            post { start(this, subscriptionId, surface, width, height, audioSink) }
        }

        override fun revoke(subscriptionId: String) {
            post { stopStream(subscriptionId) }
        }
    }

    private val ownUid = Process.myUid()
    private val senders = HashMap<String, MutableMap<String, RemoteSender>>()
    private val streams = HashMap<Pair<String, Int>, Received>()
    private val lastStreamId = HashMap<String, Int>()

    // Titles of the feeds each device sends, by registry name. A feed keeps its name when its title changes, so nobody is dropped.
    private val titles = HashMap<String, Map<String, String>>()
    private val controllable = HashMap<String, Set<String>>()
    private val captured = HashSet<String>()
    private val clipboardFeeds = HashMap<String, Set<String>>()

    // The text both sides hold, sent or received, so a copy is never sent back to where it came from.
    private var lastClipboard: String? = null
    private var clipboardSeq = 0

    fun update(device: Device, feeds: List<FeedInfo>) {
        val known = senders.getOrPut(device.publicKey) { HashMap() }
        val offered = feeds.associateBy { it.name }
        known.keys.filter { it !in offered }.forEach { removeSender(device.publicKey, it) }
        for (feed in feeds) {
            val existing = known[feed.name]
            if (existing != null) {
                val changed = existing.listed.copy(title = feed.title) != feed
                existing.listed = feed
                if (changed) registry.updateSender(existing.key, announcement(device, feed), ownUid)
                continue
            }
            val sender = RemoteSender(device.publicKey, device.name, feed.name, feed)
            val owner = Owner(ownUid, REMOTE_PREFIX + device.fingerprint, device.name)
            registry.addSender(sender, announcement(device, feed), owner)?.let {
                sender.registryName = it
                known[feed.name] = sender
            }
        }
        publishTitles(device.publicKey, feeds.mapNotNull { feed -> known[feed.name]?.let { it.registryName to feed.title } }.filter { it.second.isNotEmpty() }.toMap())
        publishControllable(device.publicKey, feeds.filter { it.controllable }.mapNotNullTo(HashSet()) { known[it.name]?.registryName })
        clipboardFeeds[device.publicKey] = feeds.filter { it.clipboard }.mapTo(HashSet()) { it.name }
    }

    private fun announcement(device: Device, feed: FeedInfo) = SenderInfo().also {
        it.name = "${feed.name} (${device.name})".take(Manifold.MAX_NAME_LENGTH)
        it.width = feed.width
        it.height = feed.height
        it.fps = feed.fps
        it.sound = feed.sound.wire
        it.hasAlpha = feed.hasAlpha
    }

    private fun publishControllable(deviceKey: String, mine: Set<String>) {
        val before = controllable.values.flatten().toSet()
        if (mine.isEmpty()) controllable.remove(deviceKey) else controllable[deviceKey] = mine
        val now = controllable.values.flatten().toSet()
        if (now != before) onControllable(now)
    }

    fun setSoundLag(subscriptionId: String, lagNs: Long) {
        streams.values.firstOrNull { it.subscriptionId == subscriptionId }?.soundLag = lagNs.coerceIn(0, MAX_SOUND_LAG_NS)
    }

    fun sendInput(subscriptionId: String, action: RemoteAction) {
        val stream = streams.values.firstOrNull { it.subscriptionId == subscriptionId } ?: return
        val id = stream.streamId
        if (action is RemoteAction.Clipboard) {
            if (stream.feed !in clipboardFeeds[stream.deviceKey].orEmpty() || action.text == lastClipboard) return
            lastClipboard = action.text
            endpoint.copy(stream.deviceKey, id, ++clipboardSeq, action.text)
            return
        }
        if (action is RemoteAction.Text) {
            endpoint.sendText(stream.deviceKey, id, action.text) { ++stream.keySeq }
            return
        }
        val input = when (action) {
            is RemoteAction.Move -> Control.Pointer(id, ++stream.inputSeq, wire(action.x), wire(action.y))
            is RemoteAction.Press -> Control.Button(id, ++stream.inputSeq, action.button, action.down, action.x?.let(::wire), action.y?.let(::wire))
            is RemoteAction.Scroll -> Control.Scroll(id, action.dx, action.dy)
            is RemoteAction.Motion -> Control.Motion(id, action.dx, action.dy)
            is RemoteAction.Key -> Control.Key(id, ++stream.keySeq, action.usage, action.down)
            is RemoteAction.Text -> return
            is RemoteAction.Pad -> Control.Gamepad(id, ++stream.inputSeq, action.index, action.state)
            RemoteAction.Release -> Control.Release(id, ++stream.inputSeq, stream.keySeq)
            is RemoteAction.Clipboard -> return
        }
        endpoint.sendInput(stream.deviceKey, input)
    }

    fun onCopied(device: Device, streamId: Int, text: String) {
        val stream = streams[device.publicKey to streamId] ?: return
        if (stream.feed !in clipboardFeeds[device.publicKey].orEmpty()) return
        if (text == lastClipboard) return
        lastClipboard = text
        onClipboard(CopiedText(stream.subscriptionId, text))
    }

    fun onRumble(device: Device, streamId: Int, pad: Int, large: Int, small: Int) {
        val stream = streams[device.publicKey to streamId] ?: return
        onRumble(PadRumble(stream.subscriptionId, pad, large, small))
    }

    fun onPointerCaptured(device: Device, streamId: Int, held: Boolean) {
        val stream = streams[device.publicKey to streamId] ?: return
        val changed = if (held) captured.add(stream.subscriptionId) else captured.remove(stream.subscriptionId)
        if (changed) onCaptured(captured.toSet())
    }

    private fun wire(share: Float) = (share.coerceIn(0f, 1f) * 0xFFFF).roundToInt()

    private fun publishTitles(deviceKey: String, mine: Map<String, String>) {
        val before = titles.toMap()
        if (mine.isEmpty()) titles.remove(deviceKey) else titles[deviceKey] = mine
        if (titles != before) onTitles(titles.values.fold(emptyMap()) { all, each -> all + each })
    }

    fun clear(deviceKey: String) {
        senders[deviceKey]?.keys?.toList()?.forEach { removeSender(deviceKey, it) }
        senders.remove(deviceKey)
        publishTitles(deviceKey, emptyMap())
        publishControllable(deviceKey, emptySet())
    }

    // The other device will not send this stream, so waiting for its picture would never end.
    fun onRefused(device: Device, refusal: Control.SubscribeRefused) {
        val stream = streams[device.publicKey to refusal.streamId] ?: return
        stopStream(stream.subscriptionId)
        onRefused(device.publicKey, stream.feed, refusal.reason)
    }

    fun onReceived(device: Device, streamId: Int, counts: StreamCounts, frames: List<ReceivedFrame>) {
        val stream = streams[device.publicKey to streamId] ?: return
        val now = System.nanoTime()
        stream.stats.fragments(counts.fragments, counts.bytes)
        if (counts.resends > 0) stream.stats.resendRequested(counts.resends)
        if (counts.lost > 0) stream.stats.framesLost(counts.lost)
        if (counts.keyframeAsked) stream.stats.keyframeRequested()
        for (received in frames) {
            stream.stats.frame(now, received.frame.timestamp, received.assemblyNs)
            stream.playout.maxDelay = maxExtraDelay(profile()) - stream.pictureWait.current
            stream.playout.schedule(now, received.frame.timestamp)
            // With the lowest delay chosen, a quick picture matters more than matching the sound.
            val wait = stream.pictureWait.towards(if (profile() == StreamProfile.LowLatency) 0 else stream.soundLag, now)
            val showAt = maxOf(now, stream.playout.ideal + wait)
            stream.stats.playout(showAt - now)
            stream.videoDue.addLast(DueFrame(received.frame, showAt))
        }
    }

    // Every few milliseconds because a missing piece is only waited for a few frames.
    fun poll(now: Long) {
        val chosen = profile()
        for (stream in streams.values) {
            val roundTrip = ((endpoint.rttMs(stream.deviceKey) ?: UNKNOWN_RTT_MS) * NANOS_PER_MS).toLong()
            endpoint.tune(
                stream.deviceKey,
                stream.streamId,
                nackIntervalNs = (roundTrip * 13 / 10).coerceAtLeast(MIN_NACK_INTERVAL_NS),
                maxWaitNs = (stream.playout.delay - HOLD_MARGIN_NS).coerceIn(chosen.holdMinMs * NANOS_PER_MS, chosen.holdMaxMs * NANOS_PER_MS),
                keyframeMaxWaitNs = chosen.keyframeWaitMs * NANOS_PER_MS,
            )
        }
        endpoint.poll()
        for (stream in streams.values) release(stream, now)
    }

    private fun release(stream: Received, now: Long) {
        while (stream.videoDue.firstOrNull()?.let { it.showAt - DECODE_LEAD_NS <= now } == true) {
            val due = stream.videoDue.removeFirst()
            stream.decoder?.push(due.frame, due.showAt)
        }
    }

    fun hasStreams() = streams.isNotEmpty()

    fun onSenderStats(device: Device, stats: Control.SenderStats) {
        streams[device.publicKey to stats.streamId]?.sender = stats
    }

    fun onAudio(device: Device, streamId: Int, timestamp: Int, frame: ByteArray) {
        val stream = streams[device.publicKey to streamId] ?: return
        stream.playout.schedule(System.nanoTime(), timestamp, kind = 1)
        stream.audio?.push(frame, stream.playout.ideal)
    }

    // The first request may be lost, so it is repeated while a stream waits.
    fun tick(now: Long) {
        var updated = false
        for (stream in streams.values) {
            stream.stats.report(stream.streamId, System.nanoTime())?.let { endpoint.sendStreamReport(stream.deviceKey, it) }
            val window = stream.stats.window(System.nanoTime()) ?: continue
            val snapshot = StreamSnapshot(stream.feed, stream.deviceName, stream.deviceKey, window, endpoint.rttMs(stream.deviceKey), stream.sender)
            stream.latest = snapshot
            updated = true
            if (BuildConfig.DEBUG) {
                Log.i(STATS_TAG, "recv ${snapshot.describe()}")
                stream.audio?.let { Log.i(STATS_TAG, "audio ${it.speedPpm} ppm against the sender, ${it.cutChunks} chunks cut, delay ${stream.playout.delay / 1_000_000} ms, picture waits ${stream.pictureWait.current / 1_000_000} of ${stream.soundLag / 1_000_000} ms for it") }
            }
        }
        if (updated) publishStats()
    }

    private fun publishStats() {
        onStats(streams.values.mapNotNull { it.latest })
    }

    fun stopAll() {
        streams.values.map { it.subscriptionId }.forEach(::stopStream)
        senders.keys.toList().forEach(::clear)
    }

    private fun start(
        sender: RemoteSender,
        subscriptionId: String,
        surface: Surface?,
        width: Int,
        height: Int,
        audioSink: ParcelFileDescriptor?,
    ) {
        // Sound alone has nothing to play without a pipe to play it into.
        if (sender.listed.soundOnly && audioSink == null) return
        val streamId = nextStreamId(sender.deviceKey)
        // Colour and alpha come as one picture twice as tall, so both ends have to agree on the size.
        val unpacker = if (sender.listed.hasAlpha && !sender.listed.soundOnly && surface != null) try {
            AlphaUnpacker(surface)
        } catch (e: RuntimeException) {
            Log.w(TAG, "cannot unpack the alpha of a remote feed, asking for it opaque", e)
            null
        } else null
        val rows = if (unpacker != null) 2 else 1
        val pictureWidth = if (unpacker != null) minOf(width, Control.Subscribe.MAX_ALPHA_WIDTH) else width
        val pictureHeight = if (unpacker != null) minOf(height, Control.Subscribe.MAX_ALPHA_HEIGHT) else height
        val decoder = if (sender.listed.soundOnly || surface == null) null else try {
            H264Decoder(
                unpacker?.surface ?: surface,
                pictureWidth,
                pictureHeight * rows,
                onStall = {
                    post {
                        streams[sender.deviceKey to streamId]?.let {
                            endpoint.needKeyframe(it.deviceKey, it.streamId)
                            it.stats.stall()
                        }
                    }
                },
                onShown = { nanos ->
                    post {
                        val stream = streams[sender.deviceKey to streamId] ?: return@post
                        stream.stats.decoded(nanos)
                        if (!stream.shown) {
                            stream.shown = true
                            if (BuildConfig.DEBUG) Log.i(STATS_TAG, "first picture of ${stream.feed} ${(System.nanoTime() - stream.subscribedAt) / 1_000_000} ms after subscribing")
                        }
                    }
                },
            )
        } catch (e: RuntimeException) {
            Log.w(TAG, "cannot decode a remote feed", e)
            unpacker?.release()
            return
        }
        // A feed that cannot be decoded for sound still shows its picture.
        val audio = audioSink?.let {
            try {
                AacDecoder(it)
            } catch (e: RuntimeException) {
                Log.w(TAG, "cannot decode the sound of a remote feed", e)
                null
            }
        }
        if (sender.listed.soundOnly && audio == null) return
        streams[sender.deviceKey to streamId] = Received(sender.deviceKey, sender.deviceName, streamId, sender.feed, subscriptionId, decoder, audio, unpacker, profile())
        endpoint.watch(sender.deviceKey, streamId, decoding = decoder != null)
        val fps = sender.listed.fps.takeIf { it > 0 }?.coerceAtMost(Control.Subscribe.MAX_FPS) ?: DEFAULT_FPS
        val kbps = (pictureWidth.toLong() * pictureHeight * rows * fps * 7 / 100 / 1000 * profile().bitratePercent / 100).toInt().coerceIn(MIN_BITRATE_KBPS, MAX_BITRATE_KBPS)
        endpoint.subscribe(sender.deviceKey, Control.Subscribe(streamId, sender.feed, pictureWidth, pictureHeight, kbps, audio = audio != null, fps = fps, alpha = unpacker != null))
    }

    private fun stopStream(subscriptionId: String) {
        val entry = streams.entries.firstOrNull { it.value.subscriptionId == subscriptionId } ?: return
        streams.remove(entry.key)
        endpoint.unwatch(entry.value.deviceKey, entry.value.streamId)
        endpoint.unsubscribe(entry.value.deviceKey, entry.value.streamId)
        entry.value.decoder?.stop()
        entry.value.unpacker?.release()
        entry.value.audio?.stop()
        if (captured.remove(subscriptionId)) onCaptured(captured.toSet())
        publishStats()
    }

    private fun removeSender(deviceKey: String, feed: String) {
        val sender = senders[deviceKey]?.remove(feed) ?: return
        registry.removeSender(sender.key, ownUid)
        // The registry only marks local subscriptions as waiting, so the streams are ended here.
        streams.values.filter { it.deviceKey == deviceKey && it.feed == feed }.map { it.subscriptionId }.forEach(::stopStream)
    }

    private fun nextStreamId(deviceKey: String): Int {
        val next = (lastStreamId[deviceKey] ?: 0) % 0xFFFF + 1
        lastStreamId[deviceKey] = next
        return next
    }
}

private fun maxExtraDelay(profile: StreamProfile) = profile.maxExtraDelayMs * NANOS_PER_MS
