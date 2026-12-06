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
* Effect slots: model name, slot, and the verified fast bypass frame.
* Save the live buffer to an amp or FX bank slot.
* Amp-native tuner with mute (the `0a`/`0b` frames).
* Demo mode: the replay dump in `app/src/main/assets/demo.json` opens without
  hardware, so the UI can be exercised on an emulator.

Not in this build yet: effect parameter editors, `.fuse` import/export, restore,
firmware update, USB recording level. The Rust surface for `.fuse`/backup JSON
exists in `src/android.rs`; the UI can grow into it.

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
    AmpViewModel.kt      state machine + Rust calls
    ui/AmpApp.kt         Compose tabs: Connect, Live, Presets, Tuner
    ui/Theme.kt          dark tweed-ish Material 3 colours
```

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
