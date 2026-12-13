package dev.mkzk.manifold.hub.network.protocol

// What a device broadcasts while it lets others pair with it. id is the first 8 bytes of its fingerprint, in hex.
internal class Beacon(val id: String, val port: Int, val name: String)

internal const val BEACON_PORT = 47201
