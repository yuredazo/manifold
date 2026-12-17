# Architecture

## Data flow

On one phone the hub only introduces the two apps. Once a subscription is delivered, the sender draws into the receiver's `Surface` and no frame passes through the hub.

Between devices the hub is in the stream. To publish a local feed it subscribes to it with the `Surface` of an H.264 encoder and sends the output over UDP. To receive, it registers the remote feed as a sender, so a local app subscribes to it like any other, and decodes into that app's `Surface`.

```text
sender app -> encoder Surface (hub A) -> UDP -> decoder (hub B) -> receiver app's Surface
```

## Repository layout

| Directory | Contents |
| --- | --- |
| `core` | The network protocol in Rust (crate `manifold-protocol`), used by both hubs. `Endpoint` does no I/O: it is fed datagrams and ticks, and queues datagrams and events. |
| `desktop` | The Windows hub (crate `manifold-hub`). Its capture and encoding code is C++. |
| `android/sdk` | The Android library: `ManifoldSender`, `ManifoldReceiver` and the AIDL files. |
| `android/app` | The Android hub. |
| `android/rust` | The JNI bridge that runs `core` inside the Android hub. |
| `android/probe` | The cross-process test app. |
| `fixtures` | Reference packets and the official Noise test vectors, read by the `core` tests. |
| `scripts` | The licence notices that releases carry. |

## Android hub

The code is in `android/app/src/main/kotlin/dev/mkzk/manifold/hub/`, one package per feature, with tests under `android/app/src/test`.

| Package | What it does |
| --- | --- |
| `app` | `HubApp`, `HubGraph`, the activity, the tab shell and the theme. |
| `broker` | The service apps bind to, the `Registry` of senders, receivers and subscriptions, and the per-app access decisions. |
| `live` | The Live tab, the full-screen preview and, in `live/control`, remote control. |
| `network` | The link to other devices. `Network` owns the socket and its thread and routes events to `NetworkPublisher` (feeds sent) and `RemoteFeeds` (feeds received). |
| `network/core` | `NativeEndpoint`, the Kotlin side of the bridge. Control messages cross it as JSON and media as packed bytes. |
| `network/protocol` | Kotlin types for the messages the bridge passes up. |
| `network/stream` | The playout clock, stream profiles and statistics. |
| `network/codec` | `MediaCodec` wrappers for H.264 and AAC, and the alpha passes. |
| `screen`, `camera` | Sharing the phone's screen and cameras as feeds. |
| `gl`, `ui`, `settings`, `notify` | Shared drawing, UI parts, the settings page and notification channels. |

`HubApp.onCreate` builds one `HubGraph`, which creates the `Registry`, `Network`, `ScreenShare` and `CameraShare`. Components the system creates reach it with `context.hubGraph`; everything else gets its dependencies as parameters. `Network` runs on its own `HandlerThread` and is the only code that calls the bridge. Encoders and decoders have their own threads.

## Windows hub

| Path | What it does |
| --- | --- |
| `desktop/src/hub.rs` | `Hub`, the network thread. It owns the socket, the `Endpoint`, `Sharing` and `Watching`, and publishes a `Snapshot` for the window. |
| `desktop/src/sharing.rs` | Offers windows, displays, cameras, and Spout and Lantern senders, and finds a saved share again. |
| `desktop/src/watching.rs`, `desktop/src/player` | Rebuild frames and play each feed in its own window. |
| `desktop/src/remote` | Applies a phone's mouse, keyboard and controller input. |
| `desktop/src/view`, `desktop/assets` | The window, drawn with iced, and its fonts and icons. |
| `desktop/native` | C++ capture, GPU color conversion and Media Foundation encoding. |

Everything that reaches the network thread arrives on one channel: datagrams, window commands, encoded frames and address lookups. Only that thread touches the `Endpoint`.
