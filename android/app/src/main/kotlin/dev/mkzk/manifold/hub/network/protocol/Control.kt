package dev.mkzk.manifold.hub.network.protocol

// soundOnly has no picture, and its size is 0. It travels in bit 1 of the audio byte, so an older hub still reads "has audio".
// hasAlpha travels in bit 2 and means the picture can be asked for with its transparency.
internal data class FeedInfo(
    // What subscribers ask for, so it stays the same for as long as the feed exists.
    val name: String,
    val width: Int,
    val height: Int,
    val fps: Int,
    val hasAudio: Boolean,
    val soundOnly: Boolean = false,
    val hasAlpha: Boolean = false,
    // What people read, such as a window's title, which changes while the feed keeps its name. Empty means name.
    val title: String = "",
    // The receiving device may steer this feed with its mouse. Bit 3 of the flags byte.
    val controllable: Boolean = false,
    // While steering it, the two devices share their clipboards. Bit 4.
    val clipboard: Boolean = false,
) {
    val label get() = title.ifEmpty { name }
}

internal enum class MouseButton(val code: Int) {
    LEFT(1),
    RIGHT(2),
    MIDDLE(3),
    BACK(4),
    FORWARD(5),
    ;

    companion object {
        fun of(code: Int) = entries.firstOrNull { it.code == code }
    }
}

// The XInput layout: buttons are its bits, triggers 0 to 255, sticks from -32768 to 32767 with up and right positive.
internal data class PadState(
    val buttons: Int = 0,
    val leftTrigger: Int = 0,
    val rightTrigger: Int = 0,
    val leftX: Int = 0,
    val leftY: Int = 0,
    val rightX: Int = 0,
    val rightY: Int = 0,
)

internal sealed interface Control {
    data object Ping : Control

    data object PairConfirm : Control

    data object PairReject : Control

    data object Bye : Control

    data class FeedList(val feeds: List<FeedInfo>) : Control

    data class Subscribe(
        val streamId: Int,
        val feed: String,
        val width: Int,
        val height: Int,
        val bitrateKbps: Int,
        val audio: Boolean = false,
        // Older senders of this message leave it out, which means DEFAULT_FPS.
        val fps: Int = DEFAULT_FPS,
        // Asks for the picture with its transparency, packed into the stream. A hub that does not know it sends an opaque picture.
        val alpha: Boolean = false,
    ) : Control {
        companion object {
            const val DEFAULT_FPS = 30
            const val MAX_FPS = 60

            // Colour and alpha share one picture twice as tall as the feed, which has to stay within what encoders take.
            const val MAX_ALPHA_WIDTH = 3840
            const val MAX_ALPHA_HEIGHT = 2048
        }
    }

    // A reason this version does not know reads as FAILED.
    enum class Refusal(val code: Int) {
        NOT_SHARED(1),
        NOT_FOUND(2),
        BUSY(3),
        FAILED(4),
        ;

        companion object {
            fun of(code: Int) = entries.firstOrNull { it.code == code } ?: FAILED
        }
    }

    data class SubscribeRefused(val streamId: Int, val reason: Refusal) : Control

    data class Unsubscribe(val streamId: Int) : Control

    data class KeyframeRequest(val streamId: Int) : Control

    data class TimeRequest(val sentAt: Long) : Control

    data class TimeReply(val sentAt: Long) : Control

    // Empty indexes means the whole frame. Never resent itself.
    data class Nack(val streamId: Int, val frameId: Int, val indexes: List<Int>) : Control

    // jitterMs10 is in tenths of a millisecond. Never resent.
    data class StreamReport(
        val streamId: Int,
        val windowMs: Int,
        val fragments: Int,
        val resendRequests: Int,
        val lostFrames: Int,
        val jitterMs10: Int,
    ) : Control

    // What the publisher sees of a stream, once a second. Times are in tenths of a millisecond so a fast
    // encoder still shows a number.
    data class SenderStats(val streamId: Int, val bitrateKbps: Int, val fps10: Int, val encodeMs10: Int, val sendMs10: Int) : Control

    // Every address the sender listens on, so the other side can still reach it from another network, such as over a VPN.
    data class Addresses(val addresses: List<Address>) : Control

    // Positions span the streamed picture, black bars included: 0 is the left or top edge, 65535 the other.
    // seq counts up per stream, so the publisher can drop a resent press that arrives after its release.
    sealed interface Input : Control {
        val streamId: Int
    }

    data class Pointer(override val streamId: Int, val seq: Int, val x: Int, val y: Int) : Input

    // Movement in pixels of the streamed picture, for games that turn the camera with the mouse.
    data class Motion(override val streamId: Int, val dx: Int, val dy: Int) : Input

    data class Button(override val streamId: Int, val seq: Int, val button: MouseButton, val down: Boolean, val x: Int? = null, val y: Int? = null) : Input

    // 120 to a wheel notch, positive up and to the right, as Windows counts.
    data class Scroll(override val streamId: Int, val dx: Int, val dy: Int) : Input

    // Keys and text have their own seq, and the publisher applies them strictly in that order, so typing is never jumbled.
    // usage is the USB HID keyboard usage, which names a physical key whatever the layout.
    data class Key(override val streamId: Int, val seq: Int, val usage: Int, val down: Boolean) : Input

    data class Text(override val streamId: Int, val seq: Int, val text: String) : Input

    // Lets go of everything held. keySeq is the last keyboard seq sent, so a late press from before it is dropped.
    data class Release(override val streamId: Int, val seq: Int, val keySeq: Int = 0) : Input

    // The whole state of one of the sender's controllers. It shares seq with the mouse, and is not acknowledged: the sender
    // repeats the latest state, so a lost one is replaced shortly.
    data class Gamepad(override val streamId: Int, val seq: Int, val pad: Int, val state: PadState) : Input

    // The publisher's cursor is held by the program under it, as a game does to turn its camera, so movement should be relative.
    data class PointerCaptured(val streamId: Int, val captured: Boolean) : Control

    // How hard a game drives the two motors of the receiver's controller, 0 to 255, large then small. The publisher repeats
    // it while the controller is in use, so the receiver stops on its own when it stops hearing it.
    data class Rumble(val streamId: Int, val pad: Int, val large: Int, val small: Int) : Control

    // One part of copied text, either way while a feed is controlled. seq names the copy; its parts are put back in order.
    class Clipboard(val streamId: Int, val seq: Int, val part: Int, val count: Int, val data: ByteArray) : Control
}
