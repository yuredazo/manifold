package dev.mkzk.manifold.hub.network.core

import dev.mkzk.manifold.hub.network.protocol.Control
import dev.mkzk.manifold.hub.network.protocol.Device
import dev.mkzk.manifold.hub.network.protocol.FeedInfo
import dev.mkzk.manifold.hub.network.protocol.MouseButton
import dev.mkzk.manifold.hub.network.protocol.PadState
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Test

// The JSON here is what the bridge's own tests in android/rust/src/json.rs read and write.
class NativeEndpointJsonTest {

    private fun JSONObject.fields(): Map<String, Any?> = keys().asSequence().associateWith { key -> opt(key).let { if (it is JSONObject) it.fields() else it } }

    private fun assertWritten(expected: String, control: Control) {
        assertEquals(JSONObject(expected).fields(), controlJson(control).fields())
    }

    @Test
    fun everyKindOfInputIsWrittenAsTheCoreReadsIt() {
        assertWritten("""{"type":"input","input":{"type":"pointer","streamId":1,"seq":-1,"x":65535,"y":0}}""", Control.Pointer(1, -1, 65_535, 0))
        assertWritten("""{"type":"input","input":{"type":"motion","streamId":1,"dx":-3,"dy":4}}""", Control.Motion(1, -3, 4))
        assertWritten(
            """{"type":"input","input":{"type":"button","streamId":1,"seq":2,"button":5,"down":true,"x":1,"y":2}}""",
            Control.Button(1, 2, MouseButton.FORWARD, true, 1, 2),
        )
        assertWritten(
            """{"type":"input","input":{"type":"button","streamId":1,"seq":3,"button":1,"down":false,"x":null,"y":null}}""",
            Control.Button(1, 3, MouseButton.LEFT, false),
        )
        assertWritten("""{"type":"input","input":{"type":"scroll","streamId":1,"dx":0,"dy":-120}}""", Control.Scroll(1, 0, -120))
        assertWritten("""{"type":"input","input":{"type":"key","streamId":1,"seq":4,"usage":225,"down":true}}""", Control.Key(1, 4, 0xE1, true))
        assertWritten("""{"type":"input","input":{"type":"text","streamId":1,"seq":5,"text":"Grüße"}}""", Control.Text(1, 5, "Grüße"))
        assertWritten("""{"type":"input","input":{"type":"release","streamId":1,"seq":6,"keySeq":7}}""", Control.Release(1, 6, 7))
        assertWritten(
            """{"type":"input","input":{"type":"gamepad","streamId":1,"seq":8,"pad":2,"buttons":4660,"leftTrigger":1,"rightTrigger":255,""" +
                """"leftX":-32768,"leftY":32767,"rightX":5,"rightY":-5}}""",
            Control.Gamepad(1, 8, 2, PadState(0x1234, 1, 255, -32768, 32767, 5, -5)),
        )
    }

    @Test
    fun streamMessagesAreWrittenAsTheCoreReadsThem() {
        assertWritten("""{"type":"subscribeRefused","streamId":9,"reason":"busy"}""", Control.SubscribeRefused(9, Control.Refusal.BUSY))
        assertWritten("""{"type":"unsubscribe","streamId":3}""", Control.Unsubscribe(3))
        assertWritten(
            """{"type":"streamReport","streamId":5,"windowMs":500,"fragments":420,"resendRequests":6,"lostFrames":1,"jitterMs10":38}""",
            Control.StreamReport(5, 500, 420, 6, 1, 38),
        )
        assertWritten(
            """{"type":"senderStats","streamId":9,"bitrateKbps":4300,"fps10":598,"encodeMs10":87,"sendMs10":12}""",
            Control.SenderStats(9, 4_300, 598, 87, 12),
        )
    }

    @Test
    fun aFeedAndARequestComeBackFromTheirJson() {
        val feed = FeedInfo("alpha", 1280, 720, 60, true, soundOnly = true, hasAlpha = true, title = "Tab", controllable = true, clipboard = true)
        val list = controlJson(Control.FeedList(listOf(feed)))
        assertEquals("feedList", list.getString("type"))
        assertEquals(feed, feedOf(list.getJSONArray("feeds").getJSONObject(0)))

        val request = Control.Subscribe(65_535, "alpha", 720, 1080, 2_000, audio = true, fps = 45, alpha = true)
        assertEquals(request, subscribeOf(controlJson(request).getJSONObject("request")))
    }

    @Test
    fun aDeviceReadsAsTheCoreWritesIt() {
        val key = "ab".repeat(32)
        val written = JSONObject("""{"publicKey":"$key","name":"Desk","address":null,"others":["10.0.0.3:47200"],"receive":true,"send":false}""")
        assertEquals(Device(key, "Desk", null, receive = true, send = false, others = listOf("10.0.0.3:47200")), deviceOf(written))
    }
}
