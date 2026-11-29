package dev.mkzk.manifold.hub.app

import android.app.Application
import android.content.Context
import android.content.pm.ApplicationInfo
import android.content.SharedPreferences
import android.hardware.camera2.CameraManager
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Process
import android.provider.Settings
import dev.mkzk.manifold.hub.broker.AccessBook
import dev.mkzk.manifold.hub.camera.CameraShare
import dev.mkzk.manifold.hub.camera.Lens
import dev.mkzk.manifold.hub.broker.Registry
import dev.mkzk.manifold.hub.network.KeystoreSealer
import dev.mkzk.manifold.hub.network.Network
import dev.mkzk.manifold.hub.network.StreamPreference
import dev.mkzk.manifold.hub.network.loadIdentityKeys
import dev.mkzk.manifold.hub.network.protocol.DeviceBook
import dev.mkzk.manifold.hub.network.protocol.Identity
import dev.mkzk.manifold.hub.network.protocol.KeyPair
import dev.mkzk.manifold.hub.screen.ScreenShare
import dev.mkzk.manifold.hub.update.SessionInstaller
import dev.mkzk.manifold.hub.update.Updater
import java.io.Closeable
import java.util.concurrent.ConcurrentHashMap

private const val BOOK_KEY = "book"
private const val PRIVATE_KEY = "private"
private const val DEVICES_KEY = "devices"
private const val CHECK_KEY = "update_check"
private const val PROFILE_KEY = "stream_profile"
private const val MUTED_KEY = "screen_muted"
private const val CAMERA_LOCKED_KEY = "camera_locked"
private const val CAMERA_MIRRORED_KEY = "camera_mirrored"
private const val WALLPAPER_KEY = "wallpaper_colors"

/** The one place that knows how the features are connected. Services and receivers get theirs through [hubGraph]. */
internal class HubGraph(app: Application) {
    val registry: Registry
    val network: Network
    val updater: Updater
    val streamPreference: StreamPreference
    val screenShare: ScreenShare
    val cameraShare: CameraShare
    val theme: ThemePreference

    init {
        val access = app.getSharedPreferences("access", Context.MODE_PRIVATE)
        registry = Registry(
            book = AccessBook(access.getString(BOOK_KEY, null)) { access.edit().putString(BOOK_KEY, it).apply() },
            ownUid = Process.myUid(),
        )

        val net = app.getSharedPreferences("network", Context.MODE_PRIVATE)
        val phone = Settings.Global.getString(app.contentResolver, "device_name")?.takeIf { it.isNotBlank() } ?: Build.MODEL
        // A test build pairs as a device of its own, so its name has to tell it apart from the release app on the same phone.
        val name = if (app.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0) "$phone Dev" else phone
        val wifi = app.getSystemService(WifiManager::class.java)
        val settings = app.getSharedPreferences("settings", Context.MODE_PRIVATE)
        streamPreference = StreamPreference(settings.getString(PROFILE_KEY, null)) { settings.edit().putString(PROFILE_KEY, it).apply() }
        network = Network(
            Identity(identityKeys(net), name),
            DeviceBook(net.getString(DEVICES_KEY, null)) { net.edit().putString(DEVICES_KEY, it).apply() },
            registry,
            multicast = { wifi?.let { holdMulticast(it) } },
            profile = { streamPreference.profile.value },
            mobileInterfaces = app.getSystemService(ConnectivityManager::class.java)?.let(::watchMobileData) ?: { emptySet() },
        )

        val version = runCatching { app.packageManager.getPackageInfo(app.packageName, 0).versionName }.getOrNull().orEmpty()
        updater = Updater(
            currentVersion = version,
            installer = SessionInstaller(app),
            checkOnLaunch = settings.getBoolean(CHECK_KEY, true),
            saveCheckOnLaunch = { settings.edit().putBoolean(CHECK_KEY, it).apply() },
        )

        theme = ThemePreference(settings.getBoolean(WALLPAPER_KEY, true)) { settings.edit().putBoolean(WALLPAPER_KEY, it).apply() }

        screenShare = ScreenShare(registry, settings.getStringSet(MUTED_KEY, null).orEmpty().toSet()) {
            settings.edit().putStringSet(MUTED_KEY, it).apply()
        }
        val mirrored = settings.getStringSet(CAMERA_MIRRORED_KEY, null).orEmpty().mapNotNullTo(mutableSetOf()) { name ->
            Lens.entries.firstOrNull { it.name == name }
        }
        cameraShare = CameraShare(registry, app.getSystemService(CameraManager::class.java), settings.getBoolean(CAMERA_LOCKED_KEY, false), mirrored) { locked, lenses ->
            settings.edit().putBoolean(CAMERA_LOCKED_KEY, locked).putStringSet(CAMERA_MIRRORED_KEY, lenses.mapTo(mutableSetOf()) { it.name }).apply()
        }
    }

    /** Wi-Fi chips often drop broadcast packets to save power, which would hide devices that announce for pairing. */
    private fun holdMulticast(wifi: WifiManager): Closeable {
        val lock = wifi.createMulticastLock("manifold:discovery").apply { setReferenceCounted(false) }
        lock.acquire()
        return Closeable { if (lock.isHeld) lock.release() }
    }

    // Mobile data sits behind the carrier's NAT and gets a new address on every connection, so no device can dial it.
    private fun watchMobileData(connectivity: ConnectivityManager): () -> Set<String> {
        val interfaces = ConcurrentHashMap<android.net.Network, String>()
        val request = NetworkRequest.Builder().addTransportType(NetworkCapabilities.TRANSPORT_CELLULAR).build()
        connectivity.registerNetworkCallback(request, object : ConnectivityManager.NetworkCallback() {
            override fun onLinkPropertiesChanged(network: android.net.Network, properties: LinkProperties) {
                properties.interfaceName?.let { interfaces[network] = it }
            }

            override fun onLost(network: android.net.Network) {
                interfaces.remove(network)
            }
        })
        return { interfaces.values.toSet() }
    }

    /** The Keystore cannot hold X25519 keys before Android 13, so it seals the key instead of generating it. */
    private fun identityKeys(prefs: SharedPreferences): KeyPair =
        loadIdentityKeys({ prefs.getString(PRIVATE_KEY, null) }, { prefs.edit().putString(PRIVATE_KEY, it).apply() }, KeystoreSealer())
}

internal val Context.hubGraph: HubGraph get() = (applicationContext as HubApp).graph
