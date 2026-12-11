# SCX2 Android app

A phone/tablet controller for the **Fender Super Champ X2**, talking to the amp
over USB-C OTG. The Kotlin app owns Android's USB Host HID connection; all
protocol knowledge (frames, reports, dump assembly, model names, voice map,
FUSE preset files) stays in the Rust core and is shared with the desktop
`scx2` editor.

## What works in this build

* Connect/disconnect, USB permission flow, attach/detach handling.
* Handshake and full preset dump; live buffer and all 33 stored presets.
* Live front-panel knobs: Volume, Gain, Treble, Middle, Bass.
* Voice picker (14 voices), with the Clean Channel caveat the desktop editor
  also warns about.
* Effect slots: model name, slot, and a full editor for each block.
* The effect editor matches the desktop pedal card: pick a model (the SCX2
  marker follows the bundled capture), turn the named parameters FUSE defines,
  reset them to factory defaults, toggle bypass, and edit all 32 raw payload
  bytes when a model has no labels.
* Parameter and bypass writes use the same block frame plus execute frame as
  the desktop editor. Reverb bypass still uses FUSE's verified fast frame.
* Preset recall from the Presets tab: **Load to Live** copies the slot's blocks
  into the live buffer (retargeted to bank 0) exactly like the desktop editor,
  then the Live tab edits them. An amp slot's mod/delay/reverb stay as they are
  because the amp does not report them in a dump.
* Save the live buffer to an amp or FX bank slot.
* Polyphonic tuner fed by the amp's USB audio output (the phone microphone is
  the fallback), with the same Rust tracker the desktop editor uses: the big
  note plus the six-string row, each string with its own cents. The screen
  names the input it picked (`AMP USB AUDIO` / `PHONE MICROPHONE`) above the
  device name.
* Demo mode: the replay dump in `app/src/main/assets/demo.json` opens without
  hardware, so the UI can be exercised on an emulator.

The SCX2 (USB PID `0x000e`) has no amp-side tuner: the `0a`/`0b` frames FUSE
uses on the Mustang are never answered, and openfuse's device profile marks
the tuner unavailable for that PID. The phone therefore tunes from the amp's
USB capture input, exactly like the desktop editor, instead of sending those
frames.

Not in this build yet: `.fuse` import/export, restore, firmware update, USB
recording level. The Rust surface for `.fuse`/backup JSON exists in
`src/android.rs`; the UI can grow into it.

## Build

Requirements:

* Android SDK with platform 35, build-tools 34+, NDK 27
* Rust with `aarch64-linux-android` (phones) and optionally
  `x86_64-linux-android` (emulator)
* `cargo-ndk` on `PATH`
* JDK 17 or newer (the project compiles to Java 17)

```console
rustup target add aarch64-linux-android x86_64-linux-android
cargo install cargo-ndk          # once
android/build-rust.sh android/app/build/generated/uniffi android/app/build/rustJniLibs
cd android && ./gradlew :app:assembleDebug
```

Gradle runs `android/build-rust.sh` automatically before compiling the app, so
`./gradlew :app:assembleDebug` is the only command you normally need. The Rust
task is skipped when nothing under `src/`, `Cargo.toml`, `Cargo.lock` or
`uniffi.toml` changed.

`local.properties` needs `sdk.dir=...` (or set `ANDROID_HOME`); it is ignored by
git.

## Releases

[`azure-pipelines-android.yml`](../azure-pipelines-android.yml) builds the debug
APK on every push to `main` that touches the app or Rust core (and can be queued
by hand). It publishes two blobs, which the SmartPositionAssistant download page
(`scx2-android` in `Capp/capp.client/src/config/appBuilds.js`) reads:

<https://sptrainerbins.blob.core.windows.net/apk/SCX2.apk>
<https://sptrainerbins.blob.core.windows.net/apk/scx2-version.json>

`versionCode` is `1000 + Azure build id`, so each release installs over the
previous one. APKs are signed with the committed
`android/keystore/scx2-debug.keystore` (`alias scx2debug`, store/key password
`android`) instead of the per-agent Android debug key, which would change the
signature every run.

Tagged releases also build the app in
[`.github/workflows/build.yml`](../.github/workflows/build.yml) and attach
`scx2-<version>-android.apk` to the GitHub Release. That copy uses
`100 + GitHub run number` as `versionCode`, which keeps it below the Azure band
so the blob-storage build always installs over it. `versionName` tracks the
desktop crate (`0.4.0`).

## Run

```console
android/run.sh                  # install on a connected device and launch
android/run.sh --avd music_pixel
```

On the emulator (no USB amp) open the **Connect** tab and tap **Open demo
backup**. Edits update the local buffer and log a dry-run line; no frames are
sent.

On a phone, plug the amp in with a **data-capable USB-C OTG cable** and accept
the USB permission prompt. The app claims the HID interface (`1ed8:000e`,
interface 0, interrupt endpoints `0x81`/`0x01`).

## Layout

```text
android/
  build-rust.sh          cargo-ndk + uniffi-bindgen
  run.sh                 build, install, launch
  app/src/main/kotlin/com/scx2/amp/
    AmpUsb.kt            UsbManager, permission, claim, interrupt reader
    AudioTuner.kt        USB/mic capture -> pitch_estimate
    AmpViewModel.kt      state machine + Rust calls
    ui/AmpApp.kt         Compose screens: Live, Presets, Tuner, Connect
    ui/Theme.kt          the desktop palette, IBM Plex, square surfaces
```

The UI follows `docs/design.md`: black stage, graphite panels, one-pixel
hairlines, amber for the one action, IBM Plex Sans/Mono (bundled from
`assets/fonts`), tracked caps labels and mono numbers. There is no tab bar made
of icons or pills; the four screens are tracked words under the header.

The generated binding lands in
`app/build/generated/uniffi/com/scx2/core/scx2.kt` and the native libraries in
`app/build/rustJniLibs/<abi>/libscx2.so`. Both are build outputs, not commits.

## Protocol notes carried over from the desktop app

* The amp ignores amp/stomp block writes while the analogue Clean Channel
  (`0x00eb`) is live; the app shows that warning instead of silently failing.
* Amp parameters are written with the Mustang direct-control frame
  (`05 c3 …`), using the byte-to-magic mapping from `params::magic_from_byte`.
* Live writes go to the amp's live buffer only. Stored slots change only when
  **Save live…** sends `1c 01 03 <bank> <slot> 00 01 01 <name>`.
* Recall is not available: the front-panel knob is still the only way to load
  a stored preset, exactly as on the desktop.
