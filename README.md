# Swaralaya native desktop

Indian classical practice studio written in Rust: iced 0.14 for the interface, cpal 0.18 for audio, and symphonia 0.6 for decoding. The native app lives in `native/`.

## Download

Swaralaya 2.0.0 (native):

| Platform | Download |
| --- | --- |
| Windows x64 | [Swaralaya-Setup-2.0.0-windows-x64.exe](https://github.com/MadhurSikarwar/Swarlaya-Desktop-App/releases/download/v2.0.0/Swaralaya-Setup-2.0.0-windows-x64.exe) |
| macOS Apple silicon | [Swaralaya-2.0.0-macos-arm64.dmg](https://github.com/MadhurSikarwar/Swarlaya-Desktop-App/releases/download/v2.0.0/Swaralaya-2.0.0-macos-arm64.dmg) |
| macOS Intel | [Swaralaya-2.0.0-macos-x64.dmg](https://github.com/MadhurSikarwar/Swarlaya-Desktop-App/releases/download/v2.0.0/Swaralaya-2.0.0-macos-x64.dmg) |
| Linux x64 | [Swaralaya-2.0.0-linux-x64.tar.gz](https://github.com/MadhurSikarwar/Swarlaya-Desktop-App/releases/download/v2.0.0/Swaralaya-2.0.0-linux-x64.tar.gz) |

All versions, including the earlier Electron 1.x builds, are on the [Releases page](https://github.com/MadhurSikarwar/Swarlaya-Desktop-App/releases).

## Features

- Lehra player with tempo and Sa controls, tanpura, metronome, laya trainer, practice timer, presets, mini player, and WAV/MP3 export.
- Microphone recorder, playback, and intonation reports; swar tuner.
- Bhatkhande and Paluskar notation editing, undo/redo, saved compositions, playback, and PDF export.
- Carnatic shruti and talam; Swar Pehchaan and Sam Pakdo games; local riyaz history.
- Windows system play/pause/stop controls, enabled by the **Lock-screen controls** switch in Studio Effects.

Audio recordings, fonts, and catalogue are included. Normal practice works offline. Data is stored locally; the native app does not implement Electron's Google account sync or automatic updater. Download and install newer releases manually. Native and Electron settings are separate; browser local storage is not automatically imported.

Guided tours are deliberately omitted in this version. The native interface retains keyboard help and the Notation Studio Guide; the web tour's DOM selectors and automatic first-visit popup are retired. This is an intentional difference from Electron, not an unfinished button.

## Build and run

Install stable Rust and the platform C/C++ toolchain. Windows requires the Visual Studio C++ build tools and Windows SDK. macOS requires Xcode command-line tools. On Ubuntu:

```sh
sudo apt-get install build-essential pkg-config libasound2-dev libudev-dev libxkbcommon-dev libwayland-dev
```

From the repository root:

```sh
cd native
cargo test --locked
cargo run
cargo build --release --locked
cargo test --locked
```

Release builds use fat LTO and one codegen unit, so linking can take several minutes. Audio comes from `native/assets` during development and an `assets` directory beside the installed executable (macOS: `Contents/Resources/assets`). `SWARALAYA_ASSETS` can override this path. Keep the audio with the executable when copying it elsewhere.

## Installers and releases

After a release build, from the repository root:

```sh
python native/packaging/package.py
```

Requires Python 3.11+. Windows also requires Inno Setup 6. Outputs go to `release/`:

| Platform | Package |
| --- | --- |
| Windows x64 | `Swaralaya-Setup-<version>-windows-x64.exe` |
| macOS Apple silicon / Intel | `Swaralaya-<version>-macos-arm64.dmg` / `-x64.dmg` |
| Linux x64 | `Swaralaya-<version>-linux-x64.tar.gz` |

Windows installs per user into `Swaralaya Native`, with shortcuts and an uninstaller. It coexists with the old Electron installation. macOS: drag the app into Applications. Linux: extract the archive and run `Swaralaya/swaralaya`; the distribution needs ALSA, X11/Wayland and graphics runtime libraries. The Linux archive is built on Ubuntu 24.04; older distributions are not guaranteed compatible.

Packages are not publisher-signed or notarized. macOS bundles receive an ad-hoc signature. System media controls are currently implemented on Windows only.

Set the version in `native/Cargo.toml`, refresh `native/Cargo.lock`, update the links under **Download** above, and tag the commit `v<version>`. `.github/workflows/release.yml` runs tests before and after release builds on Windows, macOS arm64, macOS Intel and Linux, then packages all four. It verifies Windows installation contents and publishes only after all platforms succeed. Manual workflow runs build downloadable artifacts without publishing a release.

## Validation and migration

All 54 original native tests pass, plus a Windows media-control regression test (55 total on Windows). Windows debug and fat-LTO release builds and installer generation are checked locally; macOS and Linux require their CI jobs and subsequent hardware testing. Manual checks are deferred to the owner: mini player after scrolling; tempo button hold/release; notation typing, Enter, Ctrl+S/Z/Y and opening PDF; wired-headphone Sam Pakdo timing; microphone recording and intonation report.

The owner approved retiring the Electron source and tooling with the differences listed above. The native application is now the maintained app on `main`. The previous Electron implementation remains available in Git history; its installed application and user data are not deleted by this repository migration.

## Layout

- `native/src/`: application, DSP, audio, storage and views.
- `native/assets/`: offline recordings.
- `native/fonts/`, `native/icons/`, `native/data/`: bundled fonts, icons and catalogue.
- `native/build.rs`, `native/app.rc`: Windows executable icon resources.
- `native/packaging/`: installer definition and platform packaging script.

Font license notices are included in `native/fonts/`. Swaralaya is by Madhur Sikarwar.
