# Manifold

Manifold lets one Android app send live video, and optionally audio, to another app on the same phone. The receiving app hands over a `Surface` and the sending app draws straight into it, so nothing is captured or encoded in between.

A hub app introduces the two sides and lets the phone's owner decide which apps may receive. It never sees a frame. Hubs on different devices (Android phones, a Windows PC) can also pair and share feeds over an encrypted link, and a feed from another device shows up to local apps as an ordinary sender.

Requirements: Android 7.0 (API 24) for the SDK, Android 10 (API 29) for the hub, 64-bit Windows 10 or 11 for the PC hub.

## Install

Download the hub from the [releases page](https://github.com/yuredazo/manifold/releases).

- Android: `manifold-hub-v<version>.apk`. Apps that use Manifold work only while the hub is installed. To update, install a newer APK over the old one.
- Windows: `manifold-hub-windows-v<version>.zip`. Unzip it into a folder you can write to and run `manifold_hub.exe`. The build is not code signed, so SmartScreen may warn the first time.

## Using the SDK

There is no public Maven artifact yet. Publish the SDK to a local repository from the `android` folder:

```sh
./gradlew :sdk:publishReleasePublicationToLocalRepository
```

This writes `dev.mkzk.manifold:manifold-sdk:1.1.0` to `android/sdk/build/repo`. Add that folder as a Maven repository, or include the `sdk` module as a Gradle project.

### Sending

```kotlin
val sender = ManifoldSender(
    context,
    ManifoldSender.Config(name = "my-avatar", width = 720, height = 1080, fps = 30),
    object : ManifoldSender.Listener {
        override fun onSubscribe(subscription: ManifoldSender.Subscription) {
            // Draw into subscription.surface at subscription.width x subscription.height.
        }

        override fun onUnsubscribe(subscriptionId: String) {
            // Stop drawing for this subscription.
        }
    },
)
sender.start()
sender.stop()
```

- With `Config(name, sound = Sound.WITH_PICTURE)`, `Subscription.audioSink` takes 48 kHz stereo signed 16-bit little-endian PCM. It is null when the receiver does not want audio.
- A sound-only feed sets `Config(name, sound = Sound.ONLY)`. Its subscriptions have no surface.
- A feed with transparent pixels sets `hasAlpha = true` and draws premultiplied color.
- Run the sender in a foreground service. Android can take about 20 seconds to restart a killed background service.

### Receiving

```kotlin
val receiver = ManifoldReceiver(context, object : ManifoldReceiver.Listener {
    override fun onSenders(senders: List<Sender>) {
        // The full list of announced senders, on every change.
    }
})
receiver.start()
val subscription = receiver.subscribe("my-avatar", surface, width = 720, height = 1080)
receiver.unsubscribe(subscription)
receiver.stop()
```

The receiver owns the surface it passes in. Nothing is delivered until the owner allows the app in the hub; `Listener.onAccessChanged` reports `PENDING`, `ALLOWED` or `BLOCKED`.

`start()` can be called once per instance, `stop()` any number of times. Callbacks run on the main thread unless you pass an `Executor`. When the installed hub speaks another protocol version, both listeners get `onHubIncompatible(hubIsNewer)`: if `hubIsNewer` is true your app needs the newer SDK, otherwise the hub needs updating. Sender names are 1 to 64 characters with no control characters. The public API is in `android/sdk/api/sdk.api`, and the hub's behavior in [PROTOCOL.md](docs/PROTOCOL.md).

## Between devices

Hubs pair once by comparing a six digit code shown on both screens, then reconnect on their own. Devices on the same network that are open for pairing appear in a list; otherwise you type the other device's address, and forward UDP port 47200 to reach a hub from outside its network. There is no relay. Each paired device has switches for what it may watch. See [NETWORK.md](docs/NETWORK.md) and [desktop/README.md](desktop/README.md).

## Remote control

A paired phone can control a window or display the PC shares, once "Control PC" is on for it in the PC hub. On the phone, open the feed and tap the pointer button. You get a pointer mode, a game mode with on-screen buttons, a full PC keyboard, controllers that appear on the PC as Xbox 360 controllers (needs the [ViGEmBus](https://github.com/nefarius/ViGEmBus/releases/latest) driver), and with "Share clipboard" on, copied text both ways.

Input from the phone reaches the PC as if typed there, so give control only to devices you trust. The hub never runs as administrator. Programs that do, UAC prompts and the lock screen need optional helpers, see [desktop/README.md](desktop/README.md#programs-run-as-administrator).

## Security

Any app can bind to the hub and announce a feed, but an app receives video only after the owner allows it. The hub learns who is calling from the system and ties each decision to the app's package and signing certificate. The full model and its limits are in [PROTOCOL.md](docs/PROTOCOL.md#security-model). To report a vulnerability, see [SECURITY.md](SECURITY.md).

## License

Apache License 2.0. See [LICENSE](LICENSE).
