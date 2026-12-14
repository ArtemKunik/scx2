# scx2

An open-source preset editor and librarian for the **Fender Super Champ X2**.

Fender FUSE is gone, and the amp has no software of its own. scx2 talks to the
amplifier directly over USB: it reads the presets stored in the amp, shows them
on a screen that mirrors the front panel, and writes edits back. No Silverlight,
no 2013 runtime. The same Rust core also runs the amp from an Android phone over
USB-C OTG.

![The scx2 editor: one amp on a black stage](docs/screenshots/editor.png)

The interface is deliberately quiet — a black stage, hairline geometry, type
where other apps put chrome, and exactly one amber action. The phone app carries
the same stage and type; the rules behind both are in
[docs/design.md](docs/design.md).

> **Status: read and write verified on hardware** (Super Champ X2, firmware
> `May 30 2013`). Dumping, polling, live parameter writes, effect editing,
> `.fuse` import/export, **store**, **rename** and **restore** work, and a saved
> slot survives a power cycle. Store and rename also work from the editor, which
> reads the slot back after each write; a restore re-dumps and compares every
> slot with the file. There is no host preset-load command, so the front-panel
> knob is the only way to recall a slot on the amp; the editor's preset list
> switches the **live buffer** instead, by copying the slot's blocks into it
> (stored memory is untouched). Writes stay dry-run unless you pass `--yes`. The
> decoder is also covered by tests against a real FUSE capture.
> See [docs/test-plan.md](docs/test-plan.md).

## What it does

- **Browse and back up** every preset stored in the amp, to a lossless JSON file.
- **Edit the front panel** — Volume, Gain, Treble, Middle, Bass and Voice — the
  built-in noise gate's Threshold and Depth, and the four effect slots: stomp,
  modulation, delay and reverb.
- **Pick amps and cabinets** from the fourteen Super Champ X2 voices and FUSE's
  cabinet list.
- **Save to a slot**, rename stored presets, and restore a whole backup.
- **Import and export** Fender FUSE `.fuse` presets.
- **Tune and record** using the amp's USB audio output.
- **Control effects with a MIDI foot controller.**
- **Run the amp from a phone** with the Android app, which shares the protocol
  core and connects over USB-C OTG.
- Works **without the amp**, using a bundled capture recorded from FUSE in 2021.

Reading, editing, saving, renaming and restoring are verified on a real Super
Champ X2 (firmware `May 30 2013`).

![The effect slots in the signal chain](docs/screenshots/chain.png)

Saving is the one operation that changes the amp, so it is the one that takes
the stage: the dialog states what it will replace, shows the slot name the amp
will store, and dims everything behind it.

![Saving the live buffer to a slot, with the stage dimmed](docs/screenshots/save-to-amp.png)

## The phone app

The Android app in [`android/`](android/README.md) is a controller for the same
amp. It owns Android's USB Host HID connection while every protocol detail —
frames, reports, dump assembly, voice map, FUSE presets — stays in the shared
Rust core. The phone can read and dump the amp, edit the front panel and all
four effect slots, save the live buffer to an amp or FX slot, recall presets
into the live buffer, and tune from the amp's USB audio input.

| Live | Presets | Tuner |
| :---: | :---: | :---: |
| <img src="docs/screenshots/android-live.png" width="220" alt="The live front panel on the phone"> | <img src="docs/screenshots/android-presets.png" width="220" alt="The stored preset list on the phone"> | <img src="docs/screenshots/android-tuner.png" width="220" alt="The tuner on the phone"> |

The phone in demo mode: the live front panel with the Clean Channel warning,
the 34 stored presets, and the tuner waiting for the amp's USB audio.

The UI follows the desktop design language: the black stage, graphite panels,
hairline geometry, IBM Plex type and one amber action per screen. Without an amp,
**Demo backup** on the Connect tab opens the bundled capture so every screen can
be explored on an emulator.

## Download

Get the latest build from the
[**releases page**](https://github.com/ArtemKunik/scx2/releases/latest):

| Platform | File |
| --- | --- |
| Linux x86-64 | `scx2-<version>-x86_64-unknown-linux-gnu.tar.gz` |
| Windows x86-64 | `scx2-<version>-x86_64-pc-windows-msvc.zip` |
| macOS Apple Silicon | `scx2-<version>-aarch64-apple-darwin.tar.gz` |
| macOS Intel | `scx2-<version>-x86_64-apple-darwin.tar.gz` |
| Android | `scx2-<version>-android.apk` |

Each release also carries `SHA256SUMS` covering every archive and the APK.

### Linux

```console
tar xzf scx2-*-x86_64-unknown-linux-gnu.tar.gz
cd scx2-*/
sudo ./install.sh     # once: lets your user open the amp without root
./scx2
```

A desktop session (X11 or Wayland) and ALSA are all it needs. The build targets
Ubuntu 22.04, so it runs on Ubuntu 22.04+, Debian 12 and anything newer.

### Windows

Unzip and run `scx2.exe`. Nothing to install and no runtime to download. The
executable is not code-signed, so SmartScreen may ask once: **More info → Run
anyway**.

### macOS

```console
tar xzf scx2-*-aarch64-apple-darwin.tar.gz     # x86_64 on an Intel Mac
cd scx2-*/
./scx2
```

The binary is not code-signed or notarized, so Gatekeeper may refuse the first
launch: right-click the binary and choose **Open**, or clear the download flag
with `xattr -d com.apple.quarantine scx2`. The builds come from GitHub's macOS
15 runners; older macOS versions usually work but are untested. There is no
`.app` bundle yet — run it from a terminal, or drag the binary into
`/Applications`.

### Android

Download `scx2-<version>-android.apk` and open it on the phone. The APK is
debug-signed rather than Play-signed, so Android asks once to allow installs
from your browser or file manager. It carries both `arm64-v8a` (phones) and
`x86_64` (emulators) and needs Android 8.0 (API 26) or newer.

Plug the amp into the phone with a **data-capable USB-C OTG cable**, accept the
USB permission prompt, and use the **Connect** tab. The always-current build is
also published to
<https://sptrainerbins.blob.core.windows.net/apk/SCX2.apk>, which the
SmartPositionAssistant download page points at. Build and release details are
in [android/README.md](android/README.md).

## Getting started

1. Connect the amp with a USB data cable and switch it on.
2. Start `scx2`. The window mirrors the amp: knobs follow the amp as you turn
   them, and your edits are heard immediately, with no write button.
3. Try a different voice, load an effect, save the result with **Save to Amp…**,
   which writes the live sound into a bank/slot and reads it back.
4. **Save Backup** stores the whole amp as JSON; **Restore…** writes it back.

Stored presets are switched from the sidebar: clicking one copies that slot's
blocks into the live buffer, so the amp plays that sound and every knob becomes
editable again. A `●` in the title means the live sound has unsaved changes, and
the slot itself is only written by **Save to Amp…** — there is no command to
recall a slot on the amp, so the front-panel knob stays the reference.

A stored amp slot reports its amplifier and stompbox blocks but not its
modulation, delay and reverb, so a switch keeps the effects that are on the amp
and says so in the status bar; **Import…** can copy effects in from a `.fuse`
file or a backup.

Without an amp connected, the editor opens the demo capture, so every screen can
be explored and edits stay in the file.

## Building from source

Rust 1.75 or newer.

```console
cargo build --release
cargo test
target/release/scx2
```

On Linux the editor also needs ALSA's development headers: `sudo apt install
libasound2-dev`, or `alsa-lib-devel` on Fedora and `alsa-lib` on Arch.

On macOS nothing else is needed: the Xcode Command Line Tools supply the
compiler and the CoreAudio, CoreMIDI and IOKit frameworks that `cpal`, `midir`
and `hidapi` link against. Install them once with `xcode-select --install`.

The Android app needs the NDK and `cargo-ndk` on top of Rust; Gradle drives the
Rust cross-build. See [android/README.md](android/README.md#build).

## Documentation

- [docs/cli.md](docs/cli.md) — command line reference
- [docs/design.md](docs/design.md) — the design language and the UX rules
- [docs/editor.md](docs/editor.md) — the editor in detail
- [docs/protocol.md](docs/protocol.md) — the amp's USB protocol
- [docs/parameters.md](docs/parameters.md) — parameter map
- [docs/fuse.md](docs/fuse.md) — Fender FUSE `.fuse` files
- [docs/recording.md](docs/recording.md) — audio capture
- [docs/linux.md](docs/linux.md) — Linux notes and delivery spec
- [docs/architecture.md](docs/architecture.md) — how the code is laid out
- [docs/test-plan.md](docs/test-plan.md) — hardware test plan
- [android/README.md](android/README.md) — the Android app, its build and release

## Credits

- The protocol capture comes from `rmduddy`, published on
  [snhirsch/mustang-midi-bridge issue #6](https://github.com/snhirsch/mustang-midi-bridge/issues/6).
- Model id tables and the Mustang framing reference:
  [snhirsch/mustang-midi-bridge](https://github.com/snhirsch/mustang-midi-bridge) (GPL-3.0).
- Effect parameter names, per-model defaults and the `.fuse` XML shape:
  [jtangelder/refuse](https://github.com/jtangelder/refuse).
- [midir](https://github.com/Boddlnagg/midir) (MIT) provides MIDI input for the
  foot-controller bridge.
- [OpenFUSE](https://github.com/dbarbashov/openfuse) (MIT) pointed to the meaning
  of the `0x05` and `0x1d` reports and the write acknowledgement.

## License

MIT. Unofficial project, not affiliated with Fender. Use it on hardware you own.
