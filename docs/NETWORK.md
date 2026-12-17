# Network feeds

Hubs on different devices pair and share feeds over UDP port 47200. A feed from another device appears in the local hub as an ordinary sender. Both hubs run the same protocol code, the Rust crate in `core`.

There is no relay and no NAT traversal. To reach a hub from outside its network, forward UDP port 47200 to it and type its public address. Paired devices tell each other every address they listen on, VPN addresses such as Tailscale's included, and later dial all of them.

The first address that answers carries the link. While that is a VPN or public address, each hub also sends a round-trip probe to the device's private addresses every 3 seconds, and moves the link to one that answers. If the address in use goes silent for 2.5 seconds, the other known ones are probed the same way. The session and its streams carry on through a move.

## Pairing and identity

Every hub has a long-term X25519 key pair, and a device is identified by the SHA-256 of its public key. The private key is stored encrypted, with an Android Keystore key on Android and with DPAPI on Windows. If it cannot be decrypted, for instance after app data was copied to another device, the hub makes a new identity and has to be paired again.

Pairing runs the Noise XX handshake. Both sides derive the same six digit code from the handshake hash, and the owner compares it on both screens, which defeats a device in the middle. Nothing is stored until both sides confirm.

Later sessions use Noise IK, so a session starts in one round trip. A device not in the paired list gets no reply. Each hello carries a wall-clock time that must be newer than the last one from that device, so a recorded hello cannot be replayed. Hellos are rate limited per source address the way WireGuard does it: a burst of 5, then 20 a second.

The handshakes use the `snow` crate, which is checked against the official cacophony test vectors.

## Finding a device to pair with

While its pairing window is open (2 minutes), a device broadcasts a beacon once a second to `255.255.255.255` port 47201, from each of its private-range addresses (10/8, 172.16/12, 192.168/16).

| Field | Size | Meaning |
| --- | --- | --- |
| magic | 4 | `MNFD` |
| version | 1 | 1. Another version is ignored. |
| port | 2 | The port to pair on, big-endian. |
| id | 8 | The first 8 bytes of the sender's fingerprint. |
| name length | 1 | Up to 64. |
| name | n | UTF-8. |

Bytes after the name are ignored. Nothing in a beacon is authenticated; the six digit code is what decides a pairing.

## Packets

A datagram is at most 1200 bytes. A keyframe is sent as hundreds of them at once, so both hubs ask for a 4 MB receive buffer. Handshake packets are `type(1) | step(1) | sender index(4) | receiver index(4) | Noise message`. Data packets follow WireGuard:

| Field | Size | Meaning |
| --- | --- | --- |
| type | 1 | Handshake pair, handshake hello, or data. |
| session index | 4 | Picks the session on the receiver. |
| counter | 8 | Explicit nonce, rising with every packet. |
| ciphertext | n + 16 | ChaCha20-Poly1305 over the payload. |

The receiver drops repeated and too old counters with a sliding window. The payload starts with a stream byte: control, video or audio.

## Control messages

Each message is `kind(1) | id(4) | body`, big-endian. Feed lists, subscriptions, keyframe requests, refusals, addresses, pairing confirmations and most input messages are resent every 400 ms until acknowledged. Pings, round-trip measurements, stream reports and resend requests are sent once. A message the receiver does not understand is acknowledged and ignored, so a newer device cannot make an older one drop the link.

A session ends after 15 seconds without a packet; a ping every 3 seconds keeps an idle one alive.

| Message | Contents |
| --- | --- |
| Feed list | Every feed the other device may see, sent again on every change: name, width, height, frame rate and flags (bit 0 audio, 1 sound only, 2 alpha, 3 controllable, 4 clipboard), then an optional title per feed. The name never changes while the feed exists; the title may. |
| Subscribe | A feed name and the size, bitrate and frame rate wanted, whether sound is wanted, and a flags byte whose bit 0 asks for alpha. The publisher encodes only while someone is subscribed. |
| Refusal | The stream and a reason: not allowed, feed gone, too many streams (4 per device, 8 in all) or could not start. |
| Addresses (kind 15) | Up to 16 IPv4 addresses and ports the sender listens on. A phone leaves out its mobile data addresses. The receiver keeps up to 8 and dials them all at once. |

## Remote input

A feed the receiving device may control has bit 3 set in the feed list. Input messages start with the stream id; sizes in bytes.

| Kind | Message | Body | Acknowledged |
| --- | --- | --- | --- |
| 16 | Pointer | stream 2, seq 4, x 2, y 2 | no |
| 17 | Motion | stream 2, dx 2, dy 2 | no |
| 18 | Mouse button | stream 2, seq 4, button 1, flags 1, x 2, y 2 | yes |
| 19 | Scroll | stream 2, dx 2, dy 2 | yes |
| 20 | Release | stream 2, seq 4, key seq 4 | yes |
| 21 | Pointer captured, publisher to receiver | stream 2, captured 1 | yes |
| 22 | Key | stream 2, key seq 4, usage 2, down 1 | yes |
| 23 | Text | stream 2, key seq 4, length 1, UTF-8 | yes |
| 24 | Gamepad | stream 2, seq 4, pad 1, buttons 2, left trigger 1, right trigger 1, four sticks 2 each | no |
| 25 | Rumble, publisher to receiver | stream 2, pad 1, large motor 1, small motor 1 | no |
| 26 | Clipboard, either way | stream 2, seq 4, part 2, count 2, UTF-8 | yes |

- Positions span the streamed picture from 0 to 65535. Motion is signed pixels. Buttons are 1 left, 2 right, 3 middle, 4 back, 5 forward; flag bit 0 is down and bit 1 says the position is filled in. Scroll counts 120 to a notch.
- A key is a USB HID usage, so it names a physical key on any layout. Text is cut between characters at 200 bytes.
- A gamepad state uses the XInput layout. Gamepad states are repeated every 200 ms and rumble every 250 ms, since neither is acknowledged.
- Pointer, button, release and gamepad messages share one seq per stream, and older ones are dropped. Keys and text have their own seq and are applied in order. The publisher releases everything held when control ends.
- Clipboard text is at most 64 KB, split into parts that fit a datagram. It is sent only while a feed with bit 4 is controlled, and text just received is not sent back.

## Video

The publisher encodes H.264 Baseline at constant bitrate, with a keyframe every 2 seconds or on request and SPS and PPS on every keyframe. Each frame is split into fragments with a 13 byte header: frame id (4), timestamp at 90 kHz (4), flags (1), fragment index (2) and count (2).

The receiver asks for missing fragments again, with growing waits, up to six times per piece; the publisher keeps the last second of fragments (up to 4 MB) to answer. A frame still incomplete after the hold time is given up, and the receiver asks for a keyframe. A publisher ignores a second keyframe request within 400 ms.

Twice a second the receiver reports fragments received, resends asked and frames given up. The publisher lowers the bitrate by 15% when frames were given up and raises it by 8% plus 50 kbit/s after three clean reports, never above what the receiver asked for.

The receiving hub has three profiles, under "Delay when watching":

| Profile | Hold time | Android playout delay | Bitrate asked | Windows sound buffer |
| --- | --- | --- | --- | --- |
| Lowest delay | 120 ms | 15 to 150 ms | 70% | 60 ms |
| Balanced | 300 ms | 30 to 470 ms | 100% | 120 ms |
| Smoothest | 900 ms | 150 ms to 1.5 s | 140% | 300 ms |

An Android receiver shows each picture and sound at the time it was made plus a delay that follows the link's lateness. It remembers a stall for a minute, or 10 seconds with the lowest delay, and takes up to 60 ms more delay gradually, so stalls that keep coming do not make the sound jump. In the hub's own preview the picture also waits for as long as the phone takes to play sound, except in the lowest delay profile. An app that receives a feed plays the sound itself, so the hub cannot measure that for it. The Windows player leaves smoothing to its own buffer.

### Transparency

H.264 has no alpha channel, so a feed with alpha is sent twice as tall: premultiplied color in the top half, alpha as grey in the bottom. The half a watcher asks for is at most 3840 by 2048. A hub that does not know the alpha bit sends an opaque picture.

### Sound-only feeds

A feed with width 0, height 0, audio and flag bit 1 carries only sound. Nothing but sound is encoded and no keyframes are asked for.

## Audio

AAC-LC, 48 kHz, two channels, 128 kbit/s. A packet is the stream id (2 bytes), a timestamp in 90 kHz ticks (4 bytes) and one raw AAC frame, which is 1920 ticks long.

The receiver finds lost frames by the steps between timestamps and asks for up to four in a row with control message 27: the stream id (2 bytes), then the timestamp each missing frame should have (4 bytes each, 64 at most). It asks again every 1.3 round trips, at least 15 ms apart, and holds the frames after the gap for four round trips, between 40 and 80 ms, so sound comes out in order. On a link where an answer would take longer than that, nothing is held. The publisher keeps the last 48 frames of each stream, about a second, and sends each again at most six times. A longer step means the sound paused, and is not a loss. A hole that remains is covered with the sound before it, fading out.

Sound and picture of a feed share one clock. On Windows, sound plays as it arrives and is not synchronized with the picture.

## Known gaps

- Two devices both behind strict NATs cannot connect.
- Every local app watching a remote feed gets its own stream.
- Only hellos are rate limited, and the port cannot be changed.
- The mouse cursor is part of the captured picture.
- Some phone firmware throttles the hub's traffic while another app plays video in front. An app cannot lift that limit.
