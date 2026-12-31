# Testing the Rust desktop

Choose a [Develop run](https://github.com/kunstmusik/blue/actions/workflows/develop.yml?query=branch%3Adevelop) or a PR run for the revision you want. Sign in to GitHub and download a file under Artifacts. The [package workflow](../../../.github/workflows/desktop-packages.yml) uploads individual files for 14 days. A green installer job verifies the payload for that target. Check the other jobs separately.

The installer job runs four checks in fresh temporary profiles. The delivered
app must start in probe mode, locate its metadata and resources, save and
reopen a test project, and remain able to do that after rejecting an
incompatible engine report. The AppImage compatibility job checks the
downloaded image and extracted launcher. These checks use no audio or MIDI
devices. They do not establish interactive playback or signing approval.

On Windows, check the installed loopback step as well as the EXE upload.
After upload, the [shared audio check](../../../.github/actions/verify-rust-loopback/action.yml)
runs the Rust host tests with the versioned installation's engine and client
DLL. It uses the CI runner's stock Csound 7 and silent capture. A failed
runtime check leaves the installer available for diagnosis. The test harness
supplies the installed paths explicitly. Interactive playback through Blue.exe
and physical device handling need separate verification.

With extraction enabled, the AppImage runtime can leave an extracted
tree in its temporary directory. Both package checks give that runtime
private scratch space. For verification only, AppRun restores Blue's
temporary and runtime directories to the fresh profile. Files left there
by Blue fail verification, including when running AppRun directly.

Installer jobs reuse vcpkg binary archives for the engine and isolated
client, Maven dependencies and Cargo release dependencies. Check the two
installer cache steps for exact hits, vcpkg restore counts and Cargo compile
logs before comparing run times. Changing the runner image or packaging
workflow invalidates both installer caches. Triplet or client recipe changes
invalidate the native archive key. Toolchain, lockfile or crate manifest
changes invalidate the release key. Each job still builds and verifies the
current engine, checks the client library, runs Maven clean verification,
renders the manual and builds Blue in release mode before staging.

These are unsigned or ad hoc signed test builds. They may trigger OS warnings. Use a test account, back up projects and the shared library database and keep your regular installation. Desktop builds can read the same user data as earlier Blue versions. Install Csound 7 with its plugins for audio and Java 17 for optional, explicitly authorized Java-backed scripts. No Node installation is needed to run Blue.

| Platform              | File     | Test installation                                                                                                                                                                                             |
| --------------------- | -------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Apple silicon         | DMG      | Open the disk image and copy Blue.app to a separate test folder. This build is ad hoc signed and has no notarization.                                                                                         |
| Windows x64           | EXE      | The per-user installer creates a versioned Blue Test folder under LocalAppData/Programs and a Start menu shortcut. Delete that specific folder and shortcut to remove it or reinstall the identical revision. |
| Linux x64             | AppImage | Install system ALSA (libasound.so.2), make it executable and launch it. If FUSE is unavailable, run with `APPIMAGE_EXTRACT_AND_RUN=1`.                                                                        |
| Debian-compatible x64 | DEB      | Install with `sudo apt install ./blue-linux-x64-…deb`. The package owns /opt/blue-test. Remove with `sudo apt remove blue-test`.                                                                              |

## Public Rust beta

Download the package for your platform from the [Blue release](https://github.com/kunstmusik/blue/releases). The beta uses separate installation paths from Electron and Blue Test. It still accesses shared user data. Close other versions and back up your projects, media, library database and settings before starting. To roll back, quit Blue, remove only the beta installation and restore your backup before reopening the earlier app.

- **macOS arm64** — Open the DMG and drag **Blue Beta.app** to Applications. The bundle identifier is `com.kunstmusik.blue.beta`. The app is ad hoc signed and unnotarized. Remove that app by moving it to Trash.
- **Windows x64** — Run the unsigned EXE as your regular user. Search Start for **Blue Beta 3.0.0-beta.8**. The installer claims a new `%LOCALAPPDATA%\Programs\Blue Beta\3.0.0-beta.8` folder. Remove this version in Settings → Apps → Installed apps before reinstalling. The uninstaller removes the packaged files and shortcut. It leaves additional files in place, so move any remaining folder elsewhere before reinstalling.
- **Linux x64 AppImage** — Save the file separately, make it executable and run it. If FUSE is unavailable, use `APPIMAGE_EXTRACT_AND_RUN=1`. Delete the file to remove it.
- **Debian-compatible x64** — Run `sudo apt install ./blue-linux-x64-3.0.0-beta.8.deb`. Start **Blue Beta** or run `/opt/blue-beta/Blue`. The package manager upgrades this beta channel in place. Remove it with `sudo apt remove blue-beta`.

## Build and checks

The macOS test job uses the macOS 26 arm64 image after repeated capacity cancellations on the macOS 15 image. Hosted staging checks the minimum OS recorded in Blue, blue-engine and the ZeroMQ client against the 15.0 deployment target. Running the app with Csound on macOS 15 is a separate compatibility check.

Follow the package workflow in a clean checkout on the native runner. It builds the stock-host engine, a separate loadable ZeroMQ client, the standalone Java distribution, the HTML manual and the locked release binary. The staged desktop probes its argument parser without a display. Staging checks architecture, revision, engine digest, protocol and feature list, stock host, client version and CURVE, resources, licenses and the Node boundary. The installer step mounts or extracts each result and compares its contents. Windows also checks an actual silent install and shortcut on a fresh hosted runner. The Linux compatibility job probes direct and extracted startup on three distributions. None of these checks exercises GUI editing or audio playback. Production signing and final release review remain separate.

With `BLUE_PACKAGE_TRACK` unset or set to `test`, staging and installation retain the commit or PR suffix. For the approved 3.0.0 beta series, both steps use `BLUE_PACKAGE_TRACK=beta` with the exact version in `apps/blue/Cargo.toml`. Pass the literal `release` as the fifth installer argument. This produces `blue-<target>-3.0.0-beta.8.<extension>` without a revision suffix. The macOS build number is [3.0.0b8](https://developer.apple.com/library/archive/documentation/General/Reference/InfoPlistKeyReference/Articles/CoreFoundationKeys.html#//apple_ref/doc/uid/TP40009249-SW1), Windows file version 3.0.0.8 and Debian package version `3.0.0~beta.8`. Run `bash apps/blue/packaging/test-identities.sh` for positive and negative checks. The hosted Windows beta job checks version registration, duplicate refusal, removal with an unrelated file present, then reinstalls for the delivered app and engine checks.

[Cargo Packager](https://docs.rs/crate/cargo-packager/latest/source/README.md) is a viable single tool for the four formats and [supports resources and external binaries](https://docs.rs/cargo-packager/latest/cargo_packager/config/struct.Config.html). [Tauri Bundler](https://github.com/tauri-apps/tauri/blob/dev/crates/tauri-bundler/README.md) exposes a programmatic alternative. Both would still require Blue-specific staging, library discovery, notices and native verification. The test pipeline uses hdiutil, NSIS, dpkg-deb and appimagetool directly to preserve the tested sibling paths and compare the installed tree with one staged payload. Revisit a unified packager if signing, updates or additional formats justify the extra integration.

## Provenance

The beta includes `licenses/Cargo-NOTICES.txt`. [The collector](cargo-notices.py) checks each target's locked normal dependency tree against [the reviewed declarations](../../../rust/licenses/gpui.json), records source locations and preserves license texts including embedded components. This list includes proc macros and can include code removed by the linker. [Additional MIT credits](Cargo-MIT.txt) cover archives missing their license files. The installer rebuilds and compares the notices before mounting or extracting packages. The versioned Blue release source contains the lockfile and build recipes. See [the distribution review](../../../LICENSING.md#rust-dependency-and-bundle-review) before publishing.

- Blue art copied unchanged from packages/blue-app/assets at `ddae24e43ac9837b89b7556858d2fc8b3c8d362e` under the existing Blue terms. The desktop stages the original example, manual, Java, Rust and font notices.
- [ZeroMQ 4.3.5](https://github.com/zeromq/libzmq/tree/v4.3.5) and [libsodium 1.0.22](https://github.com/jedisct1/libsodium/tree/1.0.22-RELEASE) use the engine's [vcpkg revision](https://github.com/microsoft/vcpkg/tree/9d7f79f56ae1a9b4704d6a7fb8237e347a974133). The client library includes static sodium. See bundled MPL and ISC notices and source links.
- [appimage-tools.sh](appimage-tools.sh) verifies exact asset digests for the build-only [appimagetool](https://github.com/AppImage/appimagetool/tree/11d54c9acc7f246df1398050a4b880314ac76862) and embedded [type 2 runtime](https://github.com/AppImage/type2-runtime/tree/fedfad51acc2860b2916a1eef32ba4a500ff31ef). Include the [runtime license](https://github.com/AppImage/type2-runtime/blob/fedfad51acc2860b2916a1eef32ba4a500ff31ef/LICENSE). Beta payloads include [runtime sources, the libfuse patch and relinking instructions](runtime-sources.md), dependency notices and checked upstream archives under `licenses/AppImage`. Recheck all inputs on version changes. A removed upstream asset requires a reviewed replacement and a new digest.
