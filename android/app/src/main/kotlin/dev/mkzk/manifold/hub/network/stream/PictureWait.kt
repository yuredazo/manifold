package dev.mkzk.manifold.hub.network.stream

private const val CHANGE_PER_SECOND = 0.03

// Players sound later than they are given it, so the picture waits as long. It changes slowly, or the picture would freeze or skip.
internal class PictureWait {
    var current = 0L
        private set
    private var changedAt = 0L

    fun towards(target: Long, now: Long): Long {
        if (changedAt != 0L) {
            val step = ((now - changedAt) * CHANGE_PER_SECOND).toLong()
            current += (target - current).coerceIn(-step, step)
        }
        changedAt = now
        return current
    }
}
