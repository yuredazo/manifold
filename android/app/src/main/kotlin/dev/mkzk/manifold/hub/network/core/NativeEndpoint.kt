package dev.mkzk.manifold.hub.network.core

import dev.mkzk.manifold.hub.network.protocol.Address
import dev.mkzk.manifold.hub.network.protocol.Beacon
import dev.mkzk.manifold.hub.network.protocol.Control
import dev.mkzk.manifold.hub.network.protocol.Device
import dev.mkzk.manifold.hub.network.protocol.FeedInfo
import dev.mkzk.manifold.hub.network.protocol.Frame
import dev.mkzk.manifold.hub.network.protocol.Identity
import dev.mkzk.manifold.hub.network.protocol.MouseButton
import dev.mkzk.manifold.hub.network.protocol.PadState
import dev.mkzk.manifold.hub.network.protocol.fromHex
import dev.mkzk.manifold.hub.network.protocol.toHex
import java.nio.ByteBuffer
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.json.JSONArray
import org.json.JSONObject

// Not thread-safe: only the network thread may call it, and close() frees the native side.
internal class NativeEndpoint(
    identity: Identity,
    stored: String?,
    private val clock: () -> Long,
    private val transmit: (Address, ByteArray) -> Unit,
    private val listener: Listener,
    private val save: (String) -> Unit,
    private val log: (String) -> Unit = {},
    // Video and audio, which a sender may drop when it falls behind. Everything else goes through transmit.
    private val transmitMedia: (Address, ByteArray) -> Unit = transmit,
    // The streams' clock, as the encoders and decoders count.
    private val nanoClock: () -> Long = System::nanoTime,
) : AutoCloseable {
    interface Listener {
        fun onPairingCode(address: Address, remoteName: String, code: String) {}

        fun onPaired(device: Device) {}

        fun onPairingFailed(reason: String) {}

        fun onLinkUp(device: Device, address: Address) {}

        fun onLinkDown(device: Device) {}

        // Heard again after a silence. Nothing is lost, but a stream has a hole in its timeline.
        fun onLinkResumed(device: Device) {}

        fun onConnectFailed(device: Device) {}

        fun onFeeds(device: Device, feeds: List<FeedInfo>) {}

        fun onAddresses(device: Device, addresses: List<Address>) {}

        fun onSubscribe(device: Device, request: Control.Subscribe) {}

        fun onSubscribeRefused(device: Device, refusal: Control.SubscribeRefused) {}

        fun onUnsubscribe(device: Device, streamId: Int) {}

        fun onKeyframeRequest(device: Device, streamId: Int) {}

        fun onPointerCaptured(device: Device, streamId: Int, captured: Boolean) {}

        fun onRumble(device: Device, rumble: Control.Rumble) {}

        fun onCopied(device: Device, streamId: Int, text: String) {}

        fun onStreamReport(device: Device, report: Control.StreamReport) {}

        fun onSenderStats(device: Device, stats: Control.SenderStats) {}

        // Whole frames of a watched stream, and what the stream counted on the way, for its statistics.
        fun onReceived(device: Device, streamId: Int, counts: StreamCounts, frames: List<ReceivedFrame>) {}

        fun onBitrate(device: Device, streamId: Int, kbps: Int) {}

        // timestamp counts 90 kHz ticks on the same clock as the picture's.
        fun onAudio(device: Device, streamId: Int, timestamp: Int, frame: ByteArray) {}
    }

    private var handle = Core.create(identity.keys.private, identity.name, stored, clock())
    private val flow = MutableStateFlow(devicesOf(JSONArray(Core.devices(handle))))
    val devices: StateFlow<List<Device>> = flow

    fun find(publicKey: String): Device? = flow.value.firstOrNull { it.publicKey == publicKey }

    fun openPairing(durationMs: Long = PAIRING_WINDOW_MS) = command("openPairing") { put("durationMs", durationMs) }

    fun closePairing() = command("closePairing")

    fun pair(address: Address) = command("pair") { put("address", address.toString()) }

    fun confirmPairing(accept: Boolean) = command("confirmPairing") { put("accept", accept) }

    fun cancelPairing() = command("cancelPairing")

    fun connect(device: Device, addresses: List<Address>) = command("connect") {
        put("publicKey", device.publicKey)
        put("addresses", JSONArray(addresses.map(Address::toString)))
    }

    fun disconnect(publicKey: String) = command("disconnect") { put("publicKey", publicKey) }

    fun unpair(publicKey: String) = command("unpair") { put("publicKey", publicKey) }

    fun setReceive(publicKey: String, on: Boolean) = command("patch") {
        put("publicKey", publicKey)
        put("receive", on)
    }

    fun setSend(publicKey: String, on: Boolean) = command("patch") {
        put("publicKey", publicKey)
        put("send", on)
    }

    fun reachedAt(publicKey: String, address: String) = command("reachedAt") {
        put("publicKey", publicKey)
        put("address", address)
    }

    fun alsoAt(publicKey: String, addresses: List<String>) = command("alsoAt") {
        put("publicKey", publicKey)
        put("addresses", JSONArray(addresses))
    }

    fun sendFeeds(publicKey: String, feeds: List<FeedInfo>) = send(publicKey, Control.FeedList(feeds))

    fun sendAddresses(publicKey: String, addresses: List<Address>) = send(publicKey, Control.Addresses(addresses))

    fun subscribe(publicKey: String, request: Control.Subscribe) = send(publicKey, request)

    fun refuseSubscribe(publicKey: String, streamId: Int, reason: Control.Refusal) = send(publicKey, Control.SubscribeRefused(streamId, reason))

    fun unsubscribe(publicKey: String, streamId: Int) = send(publicKey, Control.Unsubscribe(streamId))

    fun sendInput(publicKey: String, input: Control.Input) = send(publicKey, input)

    fun copy(publicKey: String, streamId: Int, seq: Int, text: String) = command("copy") {
        put("publicKey", publicKey)
        put("streamId", streamId)
        put("seq", seq.toLong() and 0xFFFF_FFFFL)
        put("text", text)
    }

    // The core cuts a text message at MAX_TEXT_BYTES, so longer typing goes as several, each with its own seq.
    fun sendText(publicKey: String, streamId: Int, text: String, nextSeq: () -> Int) {
        var rest = text.toByteArray(Charsets.UTF_8)
        while (rest.isNotEmpty()) {
            var end = minOf(rest.size, MAX_TEXT_BYTES)
            while (end < rest.size && end > 0 && (rest[end].toInt() and 0xC0) == 0x80) end--
            send(publicKey, Control.Text(streamId, nextSeq(), rest.copyOf(end).toString(Charsets.UTF_8)))
            rest = rest.copyOfRange(end, rest.size)
        }
    }

    fun requestKeyframe(publicKey: String, streamId: Int) = send(publicKey, Control.KeyframeRequest(streamId))

    fun requestRetransmit(publicKey: String, nack: Control.Nack) = send(publicKey, nack)

    fun sendStreamReport(publicKey: String, report: Control.StreamReport) = send(publicKey, report)

    fun sendSenderStats(publicKey: String, stats: Control.SenderStats) = send(publicKey, stats)

    fun startSending(publicKey: String, streamId: Int, minKbps: Int, maxKbps: Int) = Core.startSending(handle, publicKey, streamId, minKbps, maxKbps)

    fun stopSending(publicKey: String, streamId: Int) = Core.stopSending(handle, publicKey, streamId)

    fun sendFrame(publicKey: String, streamId: Int, frame: Frame, producedNs: Long) =
        handle(Core.sendFrame(handle, clock(), producedNs, publicKey, streamId, frame.id, frame.timestamp, frame.keyframe, frame.encoded))

    fun watch(publicKey: String, streamId: Int, decoding: Boolean) = Core.watch(handle, publicKey, streamId, decoding)

    fun unwatch(publicKey: String, streamId: Int) = Core.unwatch(handle, publicKey, streamId)

    fun needKeyframe(publicKey: String, streamId: Int) = Core.needKeyframe(handle, publicKey, streamId)

    fun tune(publicKey: String, streamId: Int, nackIntervalNs: Long, maxWaitNs: Long, keyframeMaxWaitNs: Long) =
        Core.tune(handle, publicKey, streamId, nackIntervalNs, maxWaitNs, keyframeMaxWaitNs)

    fun poll() = handle(Core.poll(handle, clock(), nanoClock()))

    fun sendAudio(publicKey: String, streamId: Int, timestamp: Int, frame: ByteArray) =
        handle(Core.sendAudio(handle, clock(), publicKey, streamId, timestamp, frame))

    fun rttMs(publicKey: String): Float? = Core.rttMs(handle, publicKey).takeIf { it >= 0 }?.toFloat()

    fun isLinked(publicKey: String) = Core.isLinked(handle, publicKey)

    fun isDialing(publicKey: String) = Core.isDialing(handle, publicKey)

    // What arrives is from anyone on the network, so a failure in the core is logged rather than allowed to stop the network thread.
    fun onDatagram(from: Address, datagram: ByteArray) {
        try {
            handle(Core.datagram(handle, clock(), nanoClock(), from.host, from.port, datagram))
        } catch (failure: IllegalStateException) {
            log("a datagram from $from failed in the core: ${failure.message}")
        }
    }

    fun tick() = handle(Core.tick(handle, clock()))

    override fun close() {
        Core.destroy(handle)
        handle = 0
    }

    private fun send(publicKey: String, control: Control) = command("send") {
        put("publicKey", publicKey)
        put("control", controlJson(control))
    }

    private fun command(name: String, fields: JSONObject.() -> Unit = {}) {
        val command = JSONObject().put("command", name).apply(fields)
        handle(Core.command(handle, clock(), command.toString()))
    }

    // Laid out by the core's output(): datagrams, media to send, audio that arrived, each received stream's counts and frames, then JSON.
    private fun handle(output: ByteArray) {
        val buffer = ByteBuffer.wrap(output)
        repeat(buffer.int) { transmit(Address(buffer.text(), buffer.unsignedShort()), buffer.bytes()) }
        repeat(buffer.int) { transmitMedia(Address(buffer.text(), buffer.unsignedShort()), buffer.bytes()) }
        val audio = List(buffer.int) { Audio(buffer.text(), buffer.unsignedShort(), buffer.int, buffer.bytes()) }
        val received = List(buffer.int) {
            val key = buffer.text()
            val streamId = buffer.unsignedShort()
            val counts = StreamCounts(buffer.int, buffer.int.toLong() and 0xFFFF_FFFFL, buffer.int, buffer.int, buffer.get().toInt() != 0)
            val frames = List(buffer.int) {
                val id = buffer.int
                val timestamp = buffer.int
                val keyframe = buffer.get().toInt() != 0
                val assemblyNs = buffer.long
                ReceivedFrame(Frame(id, timestamp, keyframe, buffer.bytes()), assemblyNs)
            }
            Received(key, streamId, counts, frames)
        }
        val report = JSONObject(String(buffer.bytes(), Charsets.UTF_8))
        report.optJSONObject("book")?.let { book ->
            flow.value = devicesOf(book.getJSONArray("devices"))
            save(book.getString("saved"))
        }
        for (item in audio) find(item.publicKey)?.let { listener.onAudio(it, item.streamId, item.timestamp, item.frame) }
        for (item in received) find(item.publicKey)?.let { listener.onReceived(it, item.streamId, item.counts, item.frames) }
        val events = report.getJSONArray("events")
        for (index in 0 until events.length()) dispatch(events.getJSONObject(index))
    }

    private fun dispatch(event: JSONObject) {
        val device by lazy { deviceOf(event.getJSONObject("device")) }
        when (event.getString("event")) {
            "pairingCode" -> listener.onPairingCode(addressOf(event.getString("address")), event.getString("remoteName"), event.getString("code"))
            "paired" -> listener.onPaired(device)
            "pairingFailed" -> listener.onPairingFailed(event.getString("reason"))
            "linkUp" -> listener.onLinkUp(device, addressOf(event.getString("address")))
            "linkDown" -> listener.onLinkDown(device)
            "linkResumed" -> listener.onLinkResumed(device)
            "connectFailed" -> listener.onConnectFailed(device)
            "log" -> log(event.getString("text"))
            "bitrate" -> find(event.getString("publicKey"))?.let { listener.onBitrate(it, event.getInt("streamId"), event.getInt("kbps")) }
            "copied" -> find(event.getString("publicKey"))?.let { listener.onCopied(it, event.getInt("streamId"), event.getString("text")) }
            "control" -> when (val control = controlOf(event.getJSONObject("control"))) {
                is Control.FeedList -> listener.onFeeds(device, control.feeds)
                is Control.Addresses -> listener.onAddresses(device, control.addresses)
                is Control.Subscribe -> listener.onSubscribe(device, control)
                is Control.SubscribeRefused -> listener.onSubscribeRefused(device, control)
                is Control.Unsubscribe -> listener.onUnsubscribe(device, control.streamId)
                is Control.KeyframeRequest -> listener.onKeyframeRequest(device, control.streamId)
                is Control.PointerCaptured -> listener.onPointerCaptured(device, control.streamId, control.captured)
                is Control.Rumble -> listener.onRumble(device, control)
                is Control.StreamReport -> listener.onStreamReport(device, control)
                is Control.SenderStats -> listener.onSenderStats(device, control)
                else -> {}
            }
        }
    }

    private class Audio(val publicKey: String, val streamId: Int, val timestamp: Int, val frame: ByteArray)

    private class Received(val publicKey: String, val streamId: Int, val counts: StreamCounts, val frames: List<ReceivedFrame>)

    companion object {
        const val PAIRING_WINDOW_MS = 120_000L

        private const val MAX_TEXT_BYTES = 200
    }
}

internal class ReceivedFrame(val frame: Frame, val assemblyNs: Long)

internal class StreamCounts(val fragments: Int, val bytes: Long, val resends: Int, val lost: Int, val keyframeAsked: Boolean)

private fun ByteBuffer.unsignedShort(): Int = short.toInt() and 0xFFFF

private fun ByteBuffer.text(): String = ByteArray(unsignedShort()).also(::get).toString(Charsets.UTF_8)

private fun ByteBuffer.bytes(): ByteArray = ByteArray(int).also(::get)

private fun addressOf(text: String) = requireNotNull(Address.parse(text, 0)) { "the core sent '$text' as an address" }

private fun JSONArray.objects(): List<JSONObject> = List(length(), ::getJSONObject)

private fun JSONArray.strings(): List<String> = List(length(), ::getString)

internal fun beaconOf(text: String): Beacon {
    val json = JSONObject(text)
    return Beacon(json.getString("id"), json.getInt("port"), json.getString("name"))
}

internal fun devicesOf(list: JSONArray): List<Device> = list.objects().map(::deviceOf)

internal fun deviceOf(json: JSONObject) = Device(
    publicKey = json.getString("publicKey"),
    name = json.getString("name"),
    address = if (json.isNull("address")) null else json.getString("address"),
    receive = json.getBoolean("receive"),
    send = json.getBoolean("send"),
    others = json.getJSONArray("others").strings(),
)

private fun feedJson(feed: FeedInfo) = JSONObject()
    .put("name", feed.name)
    .put("width", feed.width)
    .put("height", feed.height)
    .put("fps", feed.fps)
    .put("hasAudio", feed.hasAudio)
    .put("soundOnly", feed.soundOnly)
    .put("hasAlpha", feed.hasAlpha)
    .put("title", feed.title)
    .put("controllable", feed.controllable)
    .put("clipboard", feed.clipboard)

private fun feedOf(json: JSONObject) = FeedInfo(
    name = json.getString("name"),
    width = json.getInt("width"),
    height = json.getInt("height"),
    fps = json.getInt("fps"),
    hasAudio = json.getBoolean("hasAudio"),
    soundOnly = json.getBoolean("soundOnly"),
    hasAlpha = json.getBoolean("hasAlpha"),
    title = json.getString("title"),
    controllable = json.getBoolean("controllable"),
    clipboard = json.getBoolean("clipboard"),
)

private fun subscribeJson(request: Control.Subscribe) = JSONObject()
    .put("streamId", request.streamId)
    .put("feed", request.feed)
    .put("width", request.width)
    .put("height", request.height)
    .put("bitrateKbps", request.bitrateKbps)
    .put("audio", request.audio)
    .put("fps", request.fps)
    .put("alpha", request.alpha)

private fun subscribeOf(json: JSONObject) = Control.Subscribe(
    streamId = json.getInt("streamId"),
    feed = json.getString("feed"),
    width = json.getInt("width"),
    height = json.getInt("height"),
    bitrateKbps = json.getInt("bitrateKbps"),
    audio = json.getBoolean("audio"),
    fps = json.getInt("fps"),
    alpha = json.getBoolean("alpha"),
)

private fun refusalName(reason: Control.Refusal) = when (reason) {
    Control.Refusal.NOT_SHARED -> "notShared"
    Control.Refusal.NOT_FOUND -> "notFound"
    Control.Refusal.BUSY -> "busy"
    Control.Refusal.FAILED -> "failed"
}

private fun refusalOf(name: String) = when (name) {
    "notShared" -> Control.Refusal.NOT_SHARED
    "notFound" -> Control.Refusal.NOT_FOUND
    "busy" -> Control.Refusal.BUSY
    else -> Control.Refusal.FAILED
}

// The core counts seq as an unsigned 32-bit number; narrowing it wraps the way the Kotlin Int always did.
private fun JSONObject.seq(name: String) = getLong(name).toInt()

private fun inputJson(input: Control.Input): JSONObject {
    val json = JSONObject().put("streamId", input.streamId)
    return when (input) {
        is Control.Pointer -> json.put("type", "pointer").put("seq", input.seq).put("x", input.x).put("y", input.y)
        is Control.Motion -> json.put("type", "motion").put("dx", input.dx).put("dy", input.dy)
        is Control.Button -> json.put("type", "button").put("seq", input.seq).put("button", input.button.code).put("down", input.down)
            .put("x", input.x ?: JSONObject.NULL).put("y", input.y ?: JSONObject.NULL)
        is Control.Scroll -> json.put("type", "scroll").put("dx", input.dx).put("dy", input.dy)
        is Control.Key -> json.put("type", "key").put("seq", input.seq).put("usage", input.usage).put("down", input.down)
        is Control.Text -> json.put("type", "text").put("seq", input.seq).put("text", input.text)
        is Control.Release -> json.put("type", "release").put("seq", input.seq).put("keySeq", input.keySeq)
        is Control.Gamepad -> json.put("type", "gamepad").put("seq", input.seq).put("pad", input.pad)
            .put("buttons", input.state.buttons).put("leftTrigger", input.state.leftTrigger).put("rightTrigger", input.state.rightTrigger)
            .put("leftX", input.state.leftX).put("leftY", input.state.leftY).put("rightX", input.state.rightX).put("rightY", input.state.rightY)
    }
}

private fun inputOf(json: JSONObject): Control.Input {
    val streamId = json.getInt("streamId")
    return when (val type = json.getString("type")) {
        "pointer" -> Control.Pointer(streamId, json.seq("seq"), json.getInt("x"), json.getInt("y"))
        "motion" -> Control.Motion(streamId, json.getInt("dx"), json.getInt("dy"))
        "button" -> Control.Button(
            streamId,
            json.seq("seq"),
            requireNotNull(MouseButton.of(json.getInt("button"))) { "no mouse button ${json.getInt("button")}" },
            json.getBoolean("down"),
            if (json.isNull("x")) null else json.getInt("x"),
            if (json.isNull("y")) null else json.getInt("y"),
        )
        "scroll" -> Control.Scroll(streamId, json.getInt("dx"), json.getInt("dy"))
        "key" -> Control.Key(streamId, json.seq("seq"), json.getInt("usage"), json.getBoolean("down"))
        "text" -> Control.Text(streamId, json.seq("seq"), json.getString("text"))
        "release" -> Control.Release(streamId, json.seq("seq"), json.seq("keySeq"))
        "gamepad" -> Control.Gamepad(
            streamId,
            json.seq("seq"),
            json.getInt("pad"),
            PadState(
                json.getInt("buttons"),
                json.getInt("leftTrigger"),
                json.getInt("rightTrigger"),
                json.getInt("leftX"),
                json.getInt("leftY"),
                json.getInt("rightX"),
                json.getInt("rightY"),
            ),
        )
        else -> throw IllegalArgumentException("no input called $type")
    }
}

internal fun controlJson(control: Control): JSONObject = when (control) {
    Control.Ping -> JSONObject().put("type", "ping")
    Control.PairConfirm -> JSONObject().put("type", "pairConfirm")
    Control.PairReject -> JSONObject().put("type", "pairReject")
    Control.Bye -> JSONObject().put("type", "bye")
    is Control.FeedList -> JSONObject().put("type", "feedList").put("feeds", JSONArray(control.feeds.map(::feedJson)))
    is Control.Subscribe -> JSONObject().put("type", "subscribe").put("request", subscribeJson(control))
    is Control.SubscribeRefused -> JSONObject().put("type", "subscribeRefused").put("streamId", control.streamId).put("reason", refusalName(control.reason))
    is Control.Unsubscribe -> JSONObject().put("type", "unsubscribe").put("streamId", control.streamId)
    is Control.KeyframeRequest -> JSONObject().put("type", "keyframeRequest").put("streamId", control.streamId)
    is Control.TimeRequest -> JSONObject().put("type", "timeRequest").put("sentAt", control.sentAt)
    is Control.TimeReply -> JSONObject().put("type", "timeReply").put("sentAt", control.sentAt)
    is Control.Nack -> JSONObject().put("type", "nack").put("streamId", control.streamId).put("frameId", control.frameId).put("indexes", JSONArray(control.indexes))
    is Control.StreamReport -> JSONObject().put("type", "streamReport").put("streamId", control.streamId).put("windowMs", control.windowMs)
        .put("fragments", control.fragments).put("resendRequests", control.resendRequests).put("lostFrames", control.lostFrames).put("jitterMs10", control.jitterMs10)
    is Control.SenderStats -> JSONObject().put("type", "senderStats").put("streamId", control.streamId).put("bitrateKbps", control.bitrateKbps)
        .put("fps10", control.fps10).put("encodeMs10", control.encodeMs10).put("sendMs10", control.sendMs10)
    is Control.Addresses -> JSONObject().put("type", "addresses").put("addresses", JSONArray(control.addresses.map(Address::toString)))
    is Control.Input -> JSONObject().put("type", "input").put("input", inputJson(control))
    is Control.PointerCaptured -> JSONObject().put("type", "pointerCaptured").put("streamId", control.streamId).put("captured", control.captured)
    is Control.Rumble -> JSONObject().put("type", "rumble").put("streamId", control.streamId).put("pad", control.pad).put("large", control.large).put("small", control.small)
    is Control.Clipboard -> JSONObject().put("type", "clipboard").put("streamId", control.streamId).put("seq", control.seq)
        .put("part", control.part).put("count", control.count).put("data", control.data.toHex())
}

internal fun controlOf(json: JSONObject): Control = when (val type = json.getString("type")) {
    "ping" -> Control.Ping
    "pairConfirm" -> Control.PairConfirm
    "pairReject" -> Control.PairReject
    "bye" -> Control.Bye
    "feedList" -> Control.FeedList(json.getJSONArray("feeds").objects().map(::feedOf))
    "subscribe" -> subscribeOf(json.getJSONObject("request"))
    "subscribeRefused" -> Control.SubscribeRefused(json.getInt("streamId"), refusalOf(json.getString("reason")))
    "unsubscribe" -> Control.Unsubscribe(json.getInt("streamId"))
    "keyframeRequest" -> Control.KeyframeRequest(json.getInt("streamId"))
    "timeRequest" -> Control.TimeRequest(json.getLong("sentAt"))
    "timeReply" -> Control.TimeReply(json.getLong("sentAt"))
    "nack" -> json.getJSONArray("indexes").let { list -> Control.Nack(json.getInt("streamId"), json.getInt("frameId"), List(list.length(), list::getInt)) }
    "streamReport" -> Control.StreamReport(
        json.getInt("streamId"),
        json.getInt("windowMs"),
        json.getInt("fragments"),
        json.getInt("resendRequests"),
        json.getInt("lostFrames"),
        json.getInt("jitterMs10"),
    )
    "senderStats" -> Control.SenderStats(json.getInt("streamId"), json.getInt("bitrateKbps"), json.getInt("fps10"), json.getInt("encodeMs10"), json.getInt("sendMs10"))
    "addresses" -> Control.Addresses(json.getJSONArray("addresses").strings().map(::addressOf))
    "input" -> inputOf(json.getJSONObject("input"))
    "pointerCaptured" -> Control.PointerCaptured(json.getInt("streamId"), json.getBoolean("captured"))
    "rumble" -> Control.Rumble(json.getInt("streamId"), json.getInt("pad"), json.getInt("large"), json.getInt("small"))
    "clipboard" -> Control.Clipboard(
        json.getInt("streamId"),
        json.seq("seq"),
        json.getInt("part"),
        json.getInt("count"),
        requireNotNull(json.getString("data").fromHex()) { "clipboard data is not hex" },
    )
    else -> throw IllegalArgumentException("no control called $type")
}
