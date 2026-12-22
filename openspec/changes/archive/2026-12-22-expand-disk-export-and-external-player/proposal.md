## Why

Render to Disk writes only PCM16 WAV or AIFF and refuses any project with advanced disk flags or a complete override, although Electron renders them. Render to Disk and Open can only reveal the file in the file manager. Composers who deliver FLAC, 24-bit or float audio, or who open renders in an editor, still need Electron.

## What Changes

- Add Electron's file output, message level, display, advanced option and Render and Open command settings to the Disk Render section of Program Settings, stored in the existing profile. Older profiles load unchanged.
- Plan the Csound arguments from Program Settings, then project message flags and advanced options, then the staged output. Support the project complete override.
- Render WAV, AIFF, AU, RAW, IRCAM, W64, WAVEX, SD2 and FLAC in Electron's sample formats, plus Ogg Vorbis. Refuse combinations the engine cannot open before starting it.
- Keep private staging, validation, cancellation and no-clobber publication for every format.
- Run the configured Render and Open command after successful publication, without a shell. Keep reveal as the behavior when no command is set, and show launch failures in the render dialog.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Disk Render output settings, format selection, advanced options and the Render and Open command.
- `host-execution`: Disk render argument planning, output validation for each container and external command launch.

## Impact

- `apps/blue-gpui/src/settings.rs`, `settings/{store,view,tests}.rs` and a new `settings/disk.rs`
- `apps/blue-gpui/src/engine.rs`, `engine/offline.rs` and new modules under `engine/offline/`
- `apps/blue-gpui/src/workbench/offline.rs` and its tests
- `rust/crates/blue-data` gains one read-only accessor for the retained legacy `diskCommandLine`. No XML, CSD generation, WASM or C++ change. Project disk fields already load, save and edit.
- `apps/blue-gpui/README.md` user guidance.
- Freeze keeps its fixed PCM16 WAV command and its refusal of advanced options.
