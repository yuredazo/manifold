package dev.mkzk.manifold.hub.live

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTimestamp
import android.media.AudioTrack
import android.os.ParcelFileDescriptor
import android.view.Surface
import dev.mkzk.manifold.Manifold
import dev.mkzk.manifold.SenderInfo
import dev.mkzk.manifold.hub.broker.Access
import dev.mkzk.manifold.hub.broker.Owner
import dev.mkzk.manifold.hub.broker.ReceiverLink
import dev.mkzk.manifold.hub.broker.Registry
import java.io.FileInputStream
import java.io.IOException
import java.nio.ByteBuffer
import java.nio.ByteOrder

// A muted preview still drains the pipe, so the sender is never held up.
internal class PreviewSound(private val onLag: (Long) -> Unit) {
    private val pipe = ParcelFileDescriptor.createPipe()
    private val track: AudioTrack
    private val cushion: SoundCushion

    @Volatile private var playing = true

    val sink: ParcelFileDescriptor get() = pipe[1]

    var muted: Boolean = false
        set(value) {
            field = value
            if (playing) runCatching { track.setVolume(if (value) 0f else 1f) }
        }

    init {
        val format = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(Manifold.AUDIO_SAMPLE_RATE)
            .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
            .build()
        val minimum = AudioTrack.getMinBufferSize(Manifold.AUDIO_SAMPLE_RATE, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT)
        val buffer = maxOf(minimum, LEAST_BUFFER_BYTES)
        cushion = SoundCushion(buffer / BYTES_PER_FRAME)
        track = AudioTrack.Builder()
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MOVIE).build())
            .setAudioFormat(format)
            .setBufferSizeInBytes(buffer * 2)
            .setTransferMode(AudioTrack.MODE_STREAM)
            .build()
        Thread(::pump, "manifold-sound").start()
    }

    // The thread ends once the sender has closed its end too, which it does when it is told to stop.
    fun stop() {
        playing = false
        runCatching { pipe[0].close() }
        runCatching { pipe[1].close() }
    }

    private fun pump() {
        val chunk = ByteArray(CHUNK_BYTES)
        val lags = ArrayDeque<Long>()
        var written = 0L
        var underruns = 0
        var chunks = 0
        try {
            // The stream wraps the pipe's descriptor without owning it, so it is never closed here.
            val input = FileInputStream(pipe[0].fileDescriptor)
            while (playing) {
                var read = input.read(chunk)
                // Silence put in the middle of a sample would swap the channels for everything after it.
                while (read > 0 && read % BYTES_PER_FRAME != 0) {
                    val more = input.read(chunk, read, BYTES_PER_FRAME - read % BYTES_PER_FRAME)
                    if (more < 0) return
                    read += more
                }
                if (read < 0) break
                val played = track.playbackHeadPosition.toLong() and 0xFFFF_FFFFL
                if (played > 0) {
                    val waiting = (written - played).toInt()
                    val ranDry = track.underrunCount != underruns
                    underruns = track.underrunCount
                    val correction = cushion.correction(waiting, read / BYTES_PER_FRAME, ranDry, isSilent(chunk, read))
                    if (correction == SoundCushion.LEAVE_OUT) continue
                    if (correction > 0) {
                        track.write(ByteArray(correction * BYTES_PER_FRAME), 0, correction * BYTES_PER_FRAME)
                        written += correction
                    }
                    if (++chunks % LAG_EVERY_CHUNKS == 0) {
                        lagOf(written)?.let(lags::addLast)
                        if (lags.size > LAGS_KEPT) lags.removeFirst()
                        if (lags.isNotEmpty()) onLag(lags.sorted()[lags.size / 2])
                    }
                }
                track.write(chunk, 0, read)
                written += read / BYTES_PER_FRAME
                if (track.playState != AudioTrack.PLAYSTATE_PLAYING && written >= cushion.start) track.play()
            }
        } catch (_: IOException) {
            // The pipe was closed.
        } finally {
            playing = false
            runCatching { track.stop() }
            track.release()
        }
    }

    // How long from now until the given frame is heard, the phone's own output or a Bluetooth headset included.
    private fun lagOf(frame: Long): Long? {
        val heard = AudioTimestamp()
        if (!track.getTimestamp(heard) || heard.framePosition == 0L) return null
        return heard.nanoTime + (frame - heard.framePosition) * 1_000_000_000L / Manifold.AUDIO_SAMPLE_RATE - System.nanoTime()
    }

    private fun isSilent(chunk: ByteArray, length: Int): Boolean {
        val samples = ByteBuffer.wrap(chunk, 0, length).order(ByteOrder.LITTLE_ENDIAN).asShortBuffer()
        return (0 until samples.limit()).all { samples[it] in -SILENT_BELOW..SILENT_BELOW }
    }

    private companion object {
        const val BYTES_PER_FRAME = 4
        const val LEAST_BUFFER_BYTES = Manifold.AUDIO_SAMPLE_RATE * BYTES_PER_FRAME * 12 / 100
        const val CHUNK_BYTES = 4096
        const val SILENT_BELOW = 32
        const val LAG_EVERY_CHUNKS = 24
        const val LAGS_KEPT = 5
    }
}

// A receiver like any other, except the hub does not ask itself for permission.
internal class PreviewSession(
    private val registry: Registry,
    private val owner: Owner,
    private val feedName: String,
    private val newSound: ((onLag: (Long) -> Unit) -> PreviewSound)? = null,
    private val onSoundLag: (String, Long) -> Unit = { _, _ -> },
) {
    private val link = object : ReceiverLink {
        override val key = Any()
        override fun sendersChanged(senders: List<SenderInfo>) {}
        override fun accessChanged(subscriptionId: String, access: Access) {}
    }
    @Volatile private var subscriptionId: String? = null
    private var sound: PreviewSound? = null

    val subscription: String? get() = subscriptionId

    var muted: Boolean = false
        set(value) {
            field = value
            sound?.muted = value
        }

    fun start(surface: Surface?, width: Int, height: Int): Boolean {
        check(subscriptionId == null) { "the preview is already running" }
        if (!registry.addReceiver(link, owner)) return false
        val playing = newSound?.invoke { lag -> subscriptionId?.let { onSoundLag(it, lag) } }?.also { it.muted = muted }
        val id = registry.subscribe(link.key, owner.uid, feedName, surface, width, height, playing?.sink)
        if (id == null) {
            playing?.stop()
            registry.removeReceiver(link.key, owner.uid)
            return false
        }
        subscriptionId = id
        sound = playing
        return true
    }

    fun stop() {
        val id = subscriptionId ?: return
        subscriptionId = null
        registry.unsubscribe(id, owner.uid)
        registry.removeReceiver(link.key, owner.uid)
        sound?.stop()
        sound = null
    }
}
