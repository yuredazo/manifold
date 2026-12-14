# Manifold hub for Windows

The Windows hub pairs with Manifold hubs on Android phones. It plays the feeds a paired device shares, each in its own window, and shares windows, displays, cameras, and Spout and Lantern senders of this PC. It is one Rust executable with a [Slint](https://slint.dev) interface.

## Requirements

64-bit Windows 10 or 11. Sharing one application's sound needs Windows 10 build 20348 or later. Controllers sent from a phone need the [ViGEmBus](https://github.com/nefarius/ViGEmBus/releases/latest) driver.

To install, unzip `manifold-hub-windows-v<version>.zip` from the [releases page](https://github.com/yuredazo/manifold/releases) into a folder you can write to and run `manifold_hub.exe`.

## Build and run

You need Rust stable and Visual Studio with the "Desktop development with C++" workload, plus Python 3 to package. The first build downloads the Spout sources, so it needs internet access. From the repository root:

```sh
cargo run -p manifold-hub
cargo build --release -p manifold-hub
./scripts/package.ps1 -Out manifold-hub-windows.zip
```

`package.ps1` zips `target/release/manifold_hub.exe` with a `licenses` folder for Manifold, Spout and every linked Rust crate.

## Pairing with a phone

1. On the phone, open Devices, tap Pair a device and choose "Let another device pair with this one".
2. In this app, open Devices, click "Pair a device", then click the phone under Nearby or type the address it shows.
3. Confirm the six digit code on both screens.

It works the other way round too, with "Allow pairing for two minutes" on this side. Click a paired device to open its switches, which all start off:

| Switch | Effect |
| --- | --- |
| Show its feeds here | What the device shares appears on the Watch page. |
| Windows and displays | The device can watch the windows and displays you share. |
| Cameras | The device can watch cameras you share. |
| Spout and Lantern senders | The device can watch Spout and Lantern senders you share. |
| Control PC | The device can control the windows and displays it watches. |
| Share clipboard | While the device controls a share, copied text goes both ways, up to 64 KB. |

## Watching and sharing

The Watch page lists the feeds of paired devices. Click one to open it in its own window, and close the window to stop. A sound-only feed plays without a window.

On the Share page, "Share a window, display or camera" opens a picker. A window is shared with its application's sound, a display with everything the PC plays except Manifold. Options per share hide the picture, the title bar or the pointer and set the frame rate (24, 30, 45 or 60). Cameras appear once "Offer cameras" is on in Settings. Spout and Lantern senders are shared without sound, with their transparency unless "Keep transparency" is off.

A source is captured only while a device watches it. Shares are remembered and found again after a restart or when the source comes back. "Stop all sharing", on the Share page and in the tray, withdraws every feed until you press Resume.

## Tray and startup

With "Keep running in the tray" on, closing the window keeps the hub running. "Start with Windows" starts it at sign-in as a tray icon. Only one hub runs per Windows session.

## Programs run as administrator

The hub runs with your normal rights, and Windows keeps such a program from sending input to one that runs as administrator. "Control programs run as administrator" in Settings, after one UAC prompt, adds a scheduled task that starts a small helper with administrator rights when you sign in. It carries the mouse and keyboard input from controlling devices, and accepts it only from this copy of the hub. Switching it off removes the task, again after a UAC prompt.

The switch works only when Manifold is installed under Program Files, as Lostscapes installs it, because the task starts whatever program is at that path and only administrators can change files there. A program running as you could still take over the running hub and control programs that run as administrator through it.

## UAC prompts and the lock screen

UAC prompts and the lock screen are on Windows' secure desktop, which ordinary programs cannot capture or control. "Show UAC prompts and lock screen" in Settings installs a service, "Manifold secure desktop", that runs a copy of the hub as SYSTEM from `C:\Program Files\Manifold Secure Desktop` and streams the secure desktop while it is up.

The switch works only when Manifold is installed under Program Files. The service records the hub's path when it is installed, and its helper accepts input only from the program at that path. A program running as you could still take over the running hub and answer a UAC prompt through it, so leave it off on a PC where that matters. Switching it off removes the service. After the hub updates, switch it off and on to update the service.

## Files

Everything the app stores is in `%APPDATA%\Manifold`: paired devices, shares, settings, a log of why links went down (`network.log`) and the identity key, encrypted for the signed-in user.
