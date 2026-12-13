package dev.mkzk.manifold.hub.network.protocol

internal data class Address(val host: String, val port: Int) {
    override fun toString() = "$host:$port"

    companion object {
        fun parse(text: String, defaultPort: Int): Address? {
            val trimmed = text.trim()
            if (trimmed.isEmpty() || trimmed.any { it.isWhitespace() }) return null
            val colon = trimmed.lastIndexOf(':')
            val host = if (colon < 0) trimmed else trimmed.substring(0, colon)
            val port = if (colon < 0) defaultPort else trimmed.substring(colon + 1).toIntOrNull() ?: return null
            if (host.isEmpty() || host.contains(':') || port !in 1..65535) return null
            return Address(host, port)
        }
    }
}
