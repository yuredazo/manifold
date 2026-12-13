package dev.mkzk.manifold.hub.network.core

import dev.mkzk.manifold.hub.network.protocol.Address
import dev.mkzk.manifold.hub.network.protocol.Control
import dev.mkzk.manifold.hub.network.protocol.Device
import dev.mkzk.manifold.hub.network.protocol.FeedInfo
import dev.mkzk.manifold.hub.network.protocol.MouseButton
import dev.mkzk.manifold.hub.network.protocol.PadState
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Test

class NativeEndpointJsonTest {

    private fun roundTrip(control: Control) = controlOf(JSONObject(controlJson(control).toString()))

    @Test
    fun everyControlComesBackFromItsJson() {
        val controls = listOf(
            Control.Ping,
            Control.PairConfirm,
            Control.PairReject,
            Control.Bye,
            Control.FeedList(listOf(FeedInfo("alpha", 1280, 720, 60, true, soundOnly = true, hasAlpha = true, title = "Tab", controllable = true, clipboard = true))),
            Control.Subscribe(65_535, "alpha", 720, 1080, 2_000, audio = true, fps = 45, alpha = true),
            Control.SubscribeRefused(9, Control.Refusal.NOT_SHARED),
            Control.SubscribeRefused(9, Control.Refusal.BUSY),
            Control.Unsubscribe(3),
            Control.KeyframeRequest(4),
            Control.TimeRequest(Long.MIN_VALUE),
            Control.TimeReply(Long.MAX_VALUE),
            Control.Nack(1, -5, listOf(0, 4_095)),
            Control.StreamReport(5, 500, 420, 6, 1, 38),
            Control.SenderStats(9, 4_300, 598, 87, 12),
            Control.Addresses(listOf(Address("10.0.0.2", 47200))),
            Control.Pointer(1, Int.MIN_VALUE, 65_535, 0),
            Control.Motion(1, -3, 4),
            Control.Button(1, 2, MouseButton.FORWARD, true, 1, 2),
            Control.Button(1, 3, MouseButton.LEFT, false),
            Control.Scroll(1, 0, -120),
            Control.Key(1, 4, 0xE1, true),
            Control.Text(1, 5, "Grüße"),
            Control.Release(1, 6, 7),
            Control.Gamepad(1, 8, 2, PadState(0x1234, 1, 255, -32768, 32767, 5, -5)),
            Control.PointerCaptured(1, true),
            Control.Rumble(1, 0, 255, 3),
        )
        controls.forEach { assertEquals(it, roundTrip(it)) }
    }

    @Test
    fun clipboardBytesSurviveAsHex() {
        val back = roundTrip(Control.Clipboard(1, -1, 0, 2, byteArrayOf(0, 1, -2, -1))) as Control.Clipboard
        assertEquals(listOf(1, -1, 0, 2), listOf(back.streamId, back.seq, back.part, back.count))
        assertArrayEquals(byteArrayOf(0, 1, -2, -1), back.data)
    }

    @Test
    fun aSeqTheCoreCountsUnsignedWrapsIntoTheKotlinInt() {
        val pointer = JSONObject("""{"type":"input","input":{"type":"pointer","streamId":1,"seq":4294967295,"x":0,"y":0}}""")
        assertEquals(Control.Pointer(1, -1, 0, 0), controlOf(pointer))
    }

    @Test
    fun aDeviceReadsAsTheCoreWritesIt() {
        val key = "ab".repeat(32)
        val written = JSONObject("""{"publicKey":"$key","name":"Desk","address":null,"others":["10.0.0.3:47200"],"receive":true,"send":false}""")
        assertEquals(Device(key, "Desk", null, receive = true, send = false, others = listOf("10.0.0.3:47200")), deviceOf(written))
    }
}
