# Contributing

Bug reports and pull requests are welcome. For a vulnerability, follow [SECURITY.md](SECURITY.md) instead. Before a larger change, open an issue to say what you plan. [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) explains where code belongs.

## Building and testing

Android needs JDK 17, the Android SDK (compile SDK 37), NDK 28.2.13676358, Rust with the `aarch64-linux-android` and `armv7-linux-androideabi` targets, and [cargo-ndk](https://github.com/bbqsrc/cargo-ndk). From the `android` folder:

```sh
./gradlew :app:assembleDebug
./gradlew :probe:assembleDebug
./gradlew :sdk:testDebugUnitTest :app:testDebugUnitTest
```

The Windows hub's requirements are in [desktop/README.md](desktop/README.md#build-and-run). From the repository root:

```sh
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

### Across processes

The probe app runs senders and receivers in separate processes to check what unit tests cannot: hub death, sender death, a receiver that disappears and API misuse. Install the hub, then set "Manifold probe" to Allowed under Apps in the hub before the first run.

```sh
adb install -r android/probe/build/outputs/apk/debug/probe-debug.apk
adb shell am force-stop dev.mkzk.manifold.probe
adb shell am start -n dev.mkzk.manifold.probe/.MainActivity --es phase basic
adb logcat -s PROBE
```

Force-stop the probe before each phase. Each result is logged as `RESULT PASS` or `RESULT FAIL`. The phases are `basic`, `hubkill`, `senderkill` (add `--ei seconds 40` on phones slow to restart services), `consumerlost`, `misuse`, `alpha`, `screensound` and `screensync` (both need the hub's screen share running with sound), and `sender`, which leaves a sender named by `--es name` running.

## Changing the API or the protocols

- SDK API: `android/sdk/api/sdk.api` lists it. Update the file by hand when the API changes, since the compatibility check does not run on AGP 9's built-in Kotlin.
- AIDL: add methods and `SenderInfo` fields at the end, and raise `Manifold.PROTOCOL_VERSION` for any change an older client cannot handle. See [PROTOCOL.md](docs/PROTOCOL.md#versioning).
- Packets between hubs: both hubs run the Rust code in `core`. `core/tests/compat.rs` compares its output with `fixtures/compat.txt`, so a format change fails until the fixture is updated on purpose. Installed hubs cannot be updated with yours, so a device must keep acknowledging and ignoring control messages it does not understand.

## Signing

`:app:assembleRelease` reads `android/keystore.properties`, which is not committed:

```properties
storeFile=path/to/release.jks
storePassword=...
keyAlias=...
keyPassword=...
```

Without it the release build is signed with the debug key; do not publish such a build.

## Releases

Releases are signed and published to Lostscapes by the maintainer. Both hubs carry the same version, so raise `versionName` and `versionCode` in `android/app/build.gradle.kts` and `version` in `desktop/Cargo.toml` together, and add the new lines at the top of `CHANGELOG.md` (Windows) and `android/CHANGELOG.md`. Both hubs show theirs in Settings, Lostscapes shows the newest lines as What's New, and a test on each side checks that the newest entry is the current version. There is no CI.

## Style

Comments say why, not what. Match the surrounding code. Add a test for behavior you change; for hardware codec and native capture code, say in the pull request what you ran.
