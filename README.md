# Charted

An offline document scanner for Android and Linux. Photograph or import a page and get its text, on your own device.

![Charted overview](docs/charted-1-overview.png)

<p align="center">
  <img src="docs/charted-2-library.png" width="32%" alt="Library of scans">
  <img src="docs/charted-3-fix-words.png" width="32%" alt="Fixing recognised words">
  <img src="docs/charted-4-mucephei.png" width="32%" alt="Saving a note to MuCephei">
</p>

## Features
- Reads Arabic, English and other languages with Tesseract, on the device
- Fix words, search your scans, export searchable PDFs
- Optional app lock with encryption (Android)
- Saves notes to [MuCephei](https://github.com/mohammadsalih0/MuCephei)
- Linux: desktop window and a command line for batch jobs

## Install
Get the APK or AppImage from [Releases](https://github.com/mohammadsalih0/Charted/releases). Each APK has a SHA-256 file.

The Android app checks GitHub for updates (at most every six hours) and verifies the download. That is its only use of the network; scans are never uploaded.

## Build
Android (needs the SDK, NDK 28.2.13676358, Rust and `cargo-ndk`):

```sh
scripts/android-tesseract.sh   # once: Tesseract and language models
scripts/android-libs.sh
cd android && ./gradlew installDebug
```

Linux (packages are listed at the top of the script):

```sh
scripts/linux.sh build | install | uninstall | appimage
```

## Command line
```sh
charted scan -r folder --out results --format both
charted watch folder --out results
charted help
```

## Releasing
1. Once: `scripts/signing-setup.sh`, then back up the key it creates.
2. Raise `versionCode` and `versionName` in `android/app/build.gradle.kts`, and match them in `version.json`.
3. `git tag v0.1.0 && git push origin main v0.1.0`

## Licence
Apache-2.0. See `LICENSE` and `NOTICE` for third-party components.
