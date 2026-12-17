package dev.mkzk.manifold.hub.network.stream

import kotlin.math.abs

// The spike memory keeps a stall that just happened from freezing the picture again. Picture and sound share one clock so
// they stay together, and the offset shrinks slowly because sound played faster than it was made changes pitch.
internal class PlayoutClock(
    private val window: Long = 3_000_000_000L,
    var maxDelay: Long = 60_000_000L,
    private val minDelay: Long = 2_000_000L,
    private val spikeFactor: Double = 0.0,
    private val maxShrinkRate: Double = 1.0,
    private val maxGrowRate: Double = 1.0,
    private val jumpOver: Long = 0L,
) {
    private class Span(val from: Long, var quickest: Long, var slowest: Long)

    private val spans = ArrayDeque<Span>()
    private val timestamps = LongArray(KINDS)
    private val previousTimestamps = IntArray(KINDS)
    private val started = BooleanArray(KINDS)
    private var origin = 0
    private var hasOrigin = false
    private var deviation = 0.0
    private var lead = Long.MIN_VALUE
    private var lastArrival = 0L

    var delay = 0L
        private set

    // Moves smoothly, which is why sound is paced by it.
    var ideal = 0L
        private set

    fun schedule(arrivedAt: Long, senderTimestamp: Int, kind: Int = 0): Long {
        if (!hasOrigin) {
            origin = senderTimestamp
            hasOrigin = true
        }
        // Every kind counts from the same first timestamp, not from its own, or the one that starts later would be off by that much.
        timestamps[kind] = if (started[kind]) timestamps[kind] + (senderTimestamp - previousTimestamps[kind]).toLong() else (senderTimestamp - origin).toLong()
        previousTimestamps[kind] = senderTimestamp
        started[kind] = true

        val madeAt = timestamps[kind] * 1_000_000_000L / 90_000L
        val offset = arrivedAt - madeAt
        val latest = spans.lastOrNull()
        if (latest == null || arrivedAt - latest.from >= SPAN) {
            spans.addLast(Span(arrivedAt, offset, offset))
        } else {
            latest.quickest = minOf(latest.quickest, offset)
            latest.slowest = maxOf(latest.slowest, offset)
        }
        while (spans.first().from < arrivedAt - window) spans.removeFirst()
        val quickest = spans.minOf { it.quickest }

        deviation += (abs(offset - quickest) - deviation) / 16.0
        val wanted = if (spikeFactor > 0.0) maxOf(deviation * 2, (spans.maxOf { it.slowest } - quickest) * spikeFactor) else deviation * 2
        delay = wanted.toLong().coerceAtMost(maxDelay) + minDelay

        val target = quickest + delay
        val elapsed = (arrivedAt - lastArrival).coerceAtLeast(0L)
        lead = when {
            lead == Long.MIN_VALUE || target - lead > jumpOver -> target
            target > lead -> minOf(target, lead + (elapsed * maxGrowRate).toLong())
            else -> maxOf(target, lead - (elapsed * maxShrinkRate).toLong())
        }
        lastArrival = arrivedAt
        ideal = madeAt + lead
        return maxOf(arrivedAt, ideal)
    }

    private companion object {
        const val KINDS = 2
        const val SPAN = 100_000_000L
    }
}
