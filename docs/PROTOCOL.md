# Manifold protocol and security model

How the hub and the SDK behave on one phone, protocol version 2. Most apps should use `ManifoldSender` and `ManifoldReceiver` and never touch the AIDL. The registry and access rules are in `android/app/src/main/kotlin/dev/mkzk/manifold/hub/broker`.

## Connecting

Clients bind with the action `dev.mkzk.manifold.BIND`, restricted to the package `dev.mkzk.manifold`, which the SDK declares in `<queries>`. The first call is `protocolVersion()`, which stays the first method in every version. The SDK refuses a hub with a different version and tells the app through `onHubIncompatible`.

If the hub dies or is updated, the SDK rebinds after 1 second, backing off to 30 seconds. If the hub is not installed, it picks up a later install within seconds.

## The interface

Defined in `android/sdk/src/main/aidl/dev/mkzk/manifold/`.

| Call | Who | Meaning |
| --- | --- | --- |
| `registerSender(info, callback)` | Sender | Announce a feed. Returns the name it got, or null if refused. |
| `updateSender(info, callback)` | Sender | Change size, fps, sound or transparency. The name cannot change. |
| `unregisterSender(callback)` | Sender | Remove the feed. |
| `registerReceiver(callback)` | Receiver | Start getting the sender list, pushed at once. |
| `unregisterReceiver(callback)` | Receiver | Stop, and drop this receiver's subscriptions. |
| `subscribe(receiver, senderName, surface, width, height, audioSink)` | Receiver | Watch a sender. Returns a subscription id, or null if refused. Without a surface it takes only sound, needs an `audioSink` and reaches only a sound-only sender. |
| `unsubscribe(subscriptionId)` | Receiver | Stop watching. |

Callbacks from the hub are `oneway`: `IManifoldSender.onSubscribe(id, surface, width, height, audioSink)`, with a null surface for a sound-only feed, and `onUnsubscribe(id)`; `IManifoldReceiver.onSenders(list)`, always the full list, and `onAccess(id, access)` with 0 pending, 1 allowed or 2 blocked.

`SenderInfo` carries `name`, `label`, `packageName`, `width`, `height`, `fps`, `sound` (0 none, 1 with the picture, 2 alone) and `hasAlpha`. The SDK hands receivers a read-only `Sender` made from it.

## Behavior

| Topic | Behavior |
| --- | --- |
| Names | 1 to 64 characters after trimming, no control characters. A name another app holds becomes `name (2)`, `name (3)` and so on. The same app announcing its own name again takes over its old entry. |
| Waiting subscriptions | A subscription to a name nobody holds is delivered when a sender with that name registers, and waits again if that sender goes away. |
| Approval | The hub keeps a decision per receiving app: allowed, blocked or ask. A new app's subscriptions wait and the owner gets a notification. Blocking takes back every feed the app has. |
| What a decision is tied to | The package name and the SHA-256 of its signing certificate. A different certificate is asked about again. |
| Several receivers | A sender with three watchers gets three surfaces. |
| Cleanup | When a client's process dies, the hub drops its senders and receivers and releases the surfaces and pipes it held. |
| Audio | 48 kHz, 2 channel, signed 16-bit little-endian PCM. Receivers that do not want audio pass null. |
| Hub restart | Every subscription ends and the SDK subscribes again. Decisions survive. |

## Limits

Enforced in `broker/Registry.kt`:

| Limit | Value |
| --- | --- |
| Announced senders | 32 |
| Connected receivers | 16 |
| Subscriptions per app | 32 |
| Width and height | 1 to 8192 |
| Frame rate | Up to 240 |

Sizes and rates are clamped. A call over a count limit is refused: `registerSender` and `subscribe` return null, and `registerReceiver` throws `IllegalStateException`.

## Versioning

The AIDL files are the wire contract. Add methods and `SenderInfo` fields at the end, and raise `Manifold.PROTOCOL_VERSION` for any change an older client cannot handle.

## Security model

This describes how the code behaves; it is not an audit.

The hub guarantees:

- Caller identity comes from Binder. The hub overwrites `label` and `packageName` in every `SenderInfo`, so a sender cannot claim to be another app.
- Callers change only their own senders, receivers and subscriptions.
- Names are validated, numbers clamped and counts limited.
- The hub forwards a surface and a pipe and never reads either.
- Receivers need the owner's approval, bound to the package and its signing certificate.

It does not guarantee:

- That only known apps bind. The service is exported without a permission, because Android grants a custom permission only to apps installed after the hub.
- Per-feed approval. An allowed receiver can watch every feed, and a sender is not told which app watches.
- Hidden feed names. Any receiver gets the sender list until it is blocked.
- Approval for senders. Any app can announce a feed.
- Unique names. An app that announces `my-avatar` first keeps it. A receiver that cares should check the `Sender`'s `packageName` before subscribing.
- Safe pictures. A receiver should treat what a sender draws as untrusted content.
- Rate limits on calls.
- A trustworthy hub. A modified build of `dev.mkzk.manifold` gets all of this trust, so install the hub only from a source you trust.
