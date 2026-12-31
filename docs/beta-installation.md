# Installing Blue 3.0.0-beta.8

This is the first public beta of the Rust/GPUI desktop. [Download beta.8](https://github.com/kunstmusik/blue/releases/tag/v3.0.0-beta.8) and the matching `checksums-sha256.txt`. [Beta.7](https://github.com/kunstmusik/blue/releases/tag/v3.0.0-beta.7) remains available for Electron users.

## Before opening a project

1. Quit every copy of Blue. Back up each project folder and any referenced audio, samples, scripts or other resources outside it. Keep your existing app.
2. Copy the **whole Blue profile** to a separate location. Both desktops use `blue_libraries.sqlite`. Keep its journals, companion files, recovery data and settings together. If you use Java Blue, preserve the `.blue` folder in your home directory too.
3. Open a working copy of your project in Blue Beta. Check the media paths before editing or rendering. Choose a new output file. Avoid opening both apps against the same profile at once.

| System  | Usual profile folder                        |
| ------- | ------------------------------------------- |
| macOS   | `~/Library/Application Support/Blue`        |
| Windows | `%APPDATA%\Blue`                            |
| Linux   | `$XDG_CONFIG_HOME/Blue` or `~/.config/Blue` |

**Keep the original project even if installation succeeds.** Beta.7 rejects newer AudioClip timing data (`audioTiming`). Editing that XML by hand can lose timing information. Earlier applications may also interpret other new features differently.

## Choose one package

Compare the SHA-256 value of your download with the line for its exact filename in the release checksums. Stop if they differ.

### macOS on Apple silicon

Run `shasum -a 256 blue-macos-arm64-3.0.0-beta.8.dmg` in the download folder. Open the disk image, drag **Blue Beta.app** into Applications and open that copy. Keep **Blue.app** if you use Electron. The build targets macOS 15 or later. It has an ad hoc signature without notarization. If macOS blocks it, see [Apple’s guidance](https://support.apple.com/en-us/102445).

### Windows x64

In PowerShell, run `Get-FileHash .\blue-windows-x64-3.0.0-beta.8.exe -Algorithm SHA256`. Run the verified installer as your regular user. Windows may warn about the unsigned download. Start **Blue Beta 3.0.0-beta.8** from the Start menu. Use Installed apps to remove this version before reinstalling it.

### Linux x64

Run `sha256sum` followed by the downloaded filename. On Debian-compatible systems, use `sudo apt install ./blue-linux-x64-3.0.0-beta.8.deb`. Alternatively, use the portable AppImage.

```sh
chmod +x blue-linux-x64-3.0.0-beta.8.AppImage
./blue-linux-x64-3.0.0-beta.8.AppImage
```

If FUSE is unavailable, run `APPIMAGE_EXTRACT_AND_RUN=1 ./blue-linux-x64-3.0.0-beta.8.AppImage`. Both formats need system ALSA and a graphical desktop.

## First session

Install double-precision [Csound 7](https://csound.com/download.html) and its plugins for playback and disk rendering. Blue Engine is included. Java-backed features require Java 17 or later. No Node.js installation is needed.

Blue Beta keeps its settings in `desktop-settings.json` and leaves Electron's `program-settings.json` separate. Check your audio output, MIDI devices and routing. Start with **File → Open Example Project…**. Try Play, Stop, replay and a short render. Save a copy, close and reopen it before relying on the new version. Review permission prompts for scripts and external commands individually.

Some manual chapters describe the Electron interface. Use the [Rust desktop guide](../apps/blue/README.md) for current controls. Physical audio, MIDI hot-plug, assistive technology and GPU behavior need broader device testing. A short render can complete before cancellation takes effect. Please [report issues](https://github.com/kunstmusik/blue/issues) with the version, OS, device, reproduction steps and any relevant diagnostics.

## Return to beta.7

Quit Blue Beta and preserve a separate copy of any new work and the current profile. To roll back the library, move the current profile aside and restore the whole backup to its original path. Restoring just the database can leave mismatched journals. Reopen your pre-upgrade project and media in beta.7. Changes saved only in the beta.8 profile or working copy will remain in the separate copy.

You can remove Blue Beta independently. On macOS remove **Blue Beta.app**. On Windows use Installed apps. On Linux remove the AppImage or run `sudo apt remove blue-beta`. Keep your profile and backups.
