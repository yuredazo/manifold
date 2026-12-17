Updated 17 December 2026

Manifold is made and published by Mikazuki Studio (MKZK), an independent studio owned by Mikazuki Yure. This policy covers Manifold for Windows and Android.

## In short

- Manifold has no accounts, no ads, no analytics, and no crash reporting.
- What you share goes straight to the devices you paired, encrypted, without passing through a server. Mikazuki Studio receives none of it.
- Manifold contacts an outside service only when you ask it to look up your public address.

## What leaves your device

While you pair, and for at most two minutes, Manifold announces this device's name and a short ID on your local network so the other device can find it. Other devices on the same network can read that announcement. Both devices then show a code for you to compare.

After pairing, your devices talk to each other directly, over your local network or an address you enter, such as a Tailscale address. They exchange their names, their network addresses, the names of the feeds they offer (which can include window titles), and figures about how well a stream is running. When a feed is watched, its picture and sound are sent. When a device controls your PC, its pointer, keyboard, and controller input is sent too. All of this is encrypted with the Noise protocol (Curve25519, ChaCha20-Poly1305, and SHA-256).

Copied text is shared only with a device you turned on Share clipboard for, and only while it controls your PC. Text copied before that stays where it is.

If you press Look up next to Public in the list of addresses, Manifold asks api.ipify.org for your public IP address. That service receives your IP address and the request details under its own privacy policy. Manifold shows you the answer and does not save it.

Lostscapes installs and updates Manifold, and its own Privacy Policy covers those downloads.

Links in Settings open external websites, such as GitHub, in your browser. Those websites follow their own privacy policies.

## What you share

Nothing is shared until you choose it. Each paired device sees only the kinds of feeds you allow it to see.

A shared screen or display shows everything on it, including notifications and messages. Manifold does not record or save the picture or sound it shares.

## Apps on your phone

Other Android apps can share feeds through Manifold. An app receives feeds only after you allow it, and that can include feeds from your paired devices. Pictures and sound pass directly between the apps. What an app does with a feed it receives is covered by that app's own privacy policy.

## What stays on your device

On Windows, Manifold keeps its files in %APPDATA%\Manifold: your settings, window position, its pairing key (encrypted by Windows DPAPI), the devices you paired with their addresses and what you allow them, the windows, displays, and cameras you share with their titles and program names, and a network log of up to 100 KB with device names, addresses, and the reasons connections dropped.

Three optional Windows features add something outside that folder, and turning each one off removes it:

- Starting with Windows adds a startup entry under HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run.
- Controlling programs that run as administrator adds a scheduled task named Manifold admin input.
- Showing administrator prompts and the lock screen adds a Windows service, kept in the Manifold Secure Desktop folder in Program Files.

On Android, Manifold keeps, in its private storage, its pairing key (encrypted with a key held in the Android Keystore), the devices you paired with their addresses, which apps may receive feeds, the apps you muted in screen shares, your button layouts, and your settings. Cloud backup is turned off for this private storage (allowBackup is false).

Unpairing a device removes it from the saved list. Uninstalling Manifold on Android deletes everything it saved. On Windows, uninstalling Manifold in Lostscapes removes the three features above and keeps %APPDATA%\Manifold for a later install. Delete that folder to remove the rest.

## Android permissions

- Camera: shares your camera only while you have camera sharing on.
- Microphone: Android requires this permission to share the sound your phone plays. Manifold asks for it when you share your screen with sound, and does not record from the microphone.
- Network access, including Wi-Fi multicast: finds nearby devices while you pair and exchanges feeds with your paired devices.
- Notifications, foreground services, and wake lock: show the ongoing notification and keep the connection awake while Manifold runs in the background.
- Vibration: passes on controller rumble from your PC and gives touch feedback.
- Installed launcher apps query: lists your apps so you can choose which ones to mute in a screen share. The list never leaves your phone.

## Children

Manifold is not directed at children under 13.

## Your rights

Where local law gives you rights to access, correct, or delete personal information held about you, or to complain to a local data protection authority, those rights remain intact.

## Changes

When this policy changes, the updated date at the top changes with the release.

## Contact

Questions or requests about privacy go to privacy@mkzk.dev (answered within 30 days at no cost). Other questions go to hello@mkzk.dev.
