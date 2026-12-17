package dev.mkzk.manifold.hub.live

private const val WINDOW_CHUNKS = 48
private const val SETTLING_CHUNKS = 12

// Players take sound in bites, so only the lowest level over about a second says how close one is to running dry.
internal class SoundCushion(playerBuffer: Int) {
    val start = playerBuffer / 2
    private val least = playerBuffer / 6
    private val most = playerBuffer / 2
    private var lowest = Int.MAX_VALUE
    private var lowestBefore = Int.MAX_VALUE
    private var chunks = 0
    private var surplus = 0

    // Sound piles up while a player starts, and leaving it out then is heard less than later.
    private var settling = true

    // Frames of silence to play before the next chunk, or LEAVE_OUT. A player that ran dry is heard anyway, so it does not wait for silence.
    fun correction(waiting: Int, frames: Int, ranDry: Boolean, silent: Boolean): Int {
        if (ranDry) {
            measureAgain()
            return least * 2
        }
        if (surplus > 0 && (silent || settling)) {
            surplus -= frames
            if (surplus <= 0) measureAgain()
            return LEAVE_OUT
        }
        lowest = minOf(lowest, waiting)
        if (++chunks == if (settling) SETTLING_CHUNKS else WINDOW_CHUNKS) {
            lowestBefore = lowest
            lowest = Int.MAX_VALUE
            chunks = 0
            surplus = if (lowestBefore > most) lowestBefore - least * 2 else 0
            if (surplus == 0) settling = false
        }
        if (!silent || lowestBefore == Int.MAX_VALUE) return 0
        val missing = least - minOf(lowest, lowestBefore)
        if (missing <= 0) return 0
        measureAgain()
        return missing
    }

    private fun measureAgain() {
        lowest = Int.MAX_VALUE
        lowestBefore = Int.MAX_VALUE
        chunks = 0
        surplus = 0
        settling = false
    }

    companion object {
        const val LEAVE_OUT = -1
    }
}
