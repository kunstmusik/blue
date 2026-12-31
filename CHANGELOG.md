# Changelog

This file records notable changes in Blue 3. It follows
[Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/) and uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html) for release versions.
Stable entries cover the changes since the previous stable release. Prerelease
entries summarize changes for testers since the preceding preview.

See the [Blue 2 changelog](https://github.com/kunstmusik/blue/blob/2.10.3/ChangeLog.md)
and the [GitHub release archive](https://github.com/kunstmusik/blue/releases) for
earlier versions.

## [Unreleased]

Draft for Blue 3.0.0, covering the upgrade from Java Blue 2.10.x.
These notes include changes introduced in the Electron betas. The bundled
manual describes those betas. Use the [desktop guide](apps/blue/README.md)
for current controls and supported workflows.

**Upgrading from Blue 2?** Open a copy of your `.blue` project and keep the
original and its media if you still work in Blue 2. Blue 3 migrates supported
projects on open and saves them in the current `.blue` format. Blue 2 may be
unable to open or preserve Blue 3 project data. Before replacing your working
copy, check playback, automation, and a disk render in Blue 3.

**Coming from an Electron beta?** Back up your projects, media and shared
user library. Check audio and MIDI settings in the [Rust desktop](apps/blue/README.md#set-application-defaults).
Blue keeps the beta settings file separate. Test a copy of your project
before switching, especially if it uses scripts or external commands.

### Added

- Blue writes [recovery copies](apps/blue/README.md#recover-unsaved-work) after project edits. Open a `.blue~` file with the regular **Open** command and save the recovered project under a new name. Keep versioned backups for important work.
- Choose **View Messages** after opening a project to review compatibility warnings in **Output → Project Messages**. Engine output stays separate.
- Project-wide undo and redo with a history panel for reviewing edits.
- Real-time mixer meters, channel mute and solo, and configurable mono pan laws and stereo Balance, Stereo Pan, and Dual Pan modes. In Score settings, Track header mute and solo can control mixer audio or filter score events. These modes keep separate states.
- A File Manager panel for browsing and dragging media into the project. Drag an audio file onto a Track or use **Add AudioClip**. Drag its ends to trim or use the upper handles to adjust fades. See [Track audio](apps/blue/README.md#use-local-track-audio).
- Freeze or unfreeze multiple supported SoundObjects in one action. Blue renders them in order and applies the batch together. Keep the generated audio alongside the project when moving it.
- Drop-frame SMPTE timecode at 29.97 and 59.94 fps, with consistent formatting across rulers, transport, markers, and score object fields. See the [timecode guide](docs/manual/time.qmd).
- Context-aware Csound opcode completion and links to the Csound manual in code editors.
- Enable [local MCP](apps/blue/README.md#local-control-services) to inspect the active project. Blue asks separately for permission to edit, control transport or render audio.
- Generate a disk CSD without opening a window with `Blue --compile project.blue --output project.csd`. Choose a new output filename. The separate [Blue CLI](packages/blue-cli/README.md) also supports realtime and Blue Live output.
- A bundled Blue 3 user manual and an **Open Example Project** command that opens an editable copy of a factory example.

### Changed

- **Blue’s main desktop now uses Rust and GPUI.** The Electron beta is retired as the primary desktop. Use the [test installers](apps/blue/packaging/README.md) to try the Rust app. Earlier Electron betas remain available separately.
- External SoundObjects and Machines that run shell commands need [separate permission](apps/blue/README.md#allow-project-scripts). Changing the command or its input text requires a fresh decision.
- **Machine replaces Sound and ObjectBuilder.** Supported legacy Sound objects open as Audio Machines and ObjectBuilder objects open as Score Machines. Both mode lets one clip play its own instrument alongside project instruments. Existing user libraries refresh their Machine entries automatically and preserve the original XML. See the [Machine guide](docs/manual/soundobject-types.qmd#machine).
- **Audio Layers become Tracks.** Blue converts legacy Audio Layer Groups and their Audio Layers to Track Layer Groups and Tracks on open. It keeps the clips, layer order, automation assignments, mute/solo state, and associated mixer settings. Migrated Tracks start without an assigned instrument. Saving writes the new Track format.
- **Tracks can contain audio clips and compatible SoundObjects together.** Each Track has a mixer channel and can have its own instrument and Note Processor Chain. Assigning an instrument retargets eligible generated notes to that instrument while audio clips keep their own playback. Existing SoundObject and Patterns layers remain available. `AudioFile` SoundObjects still belong on SoundObject layers.
- The new workbench has dockable panels and floating editor windows, and remembers your layout across restarts. The Windows and Linux Electron betas also have a menu bar visibility option.
- Blue bundles Blue Engine and loads a separately installed Csound 7 shared library for playback, disk rendering, and freeze. An old Csound executable preference does not select the runtime. Use **Check Engine and Csound** in Realtime Render settings to verify discovery, then check your audio and MIDI device selections. Basic editing works without Csound. Java 17 or later is required for Java-backed features such as Clojure and Jython. See [runtime settings](apps/blue/README.md#set-application-defaults).
- The **Libraries** panel brings reusable instruments, UDOs, effects and SoundObjects together. Use **Project SoundObjects** for definitions shared within the project. Check [library storage](apps/blue/README.md#library-storage) before migrating a library.
- Blue Share imports now go into the User Library as independent resources for later use in a project. You can browse and import without signing in. Sign in to publish or manage your submissions. Publishing resources, including Machines, requires accepting the publishing terms. See the [Blue Share guide](apps/blue/README.md#blue-share).
- BlueX7 uses a new six-operator renderer and tabbed voice editor with parameter automation. Supported Blue 2 voices load, but the new synthesis can sound different. Audition existing voices before replacing a reference render. Saving back through Java Blue does not preserve Blue 3's BlueX7 automation metadata. See the [BlueX7 compatibility notes](docs/blue-x7-modern-renderer.md).
- Existing JMask objects without a saved generation mode open in **Mode 1 (Legacy)** to preserve playback. New JMask objects default to **Mode 2 (Corrected)**, which preserves fractional instrument IDs, stops note generation before the object's end, and runs oscillator frequency sweeps across its full duration. Check generated events when moving a project between apps. [JMask Heap](apps/blue/README.md#jmask-and-tracker) can produce a different order from Electron.
- Legacy **Symmetric** clip fades load as **S-Curve**. Mixer panning is opt-in for legacy projects, preserving their existing routing until enabled.
- Legacy SMPTE projects open in non-drop-frame mode unless a mode is saved. Stored event times stay intact, but corrected fractional-rate arithmetic can change displayed labels and the time represented by newly entered labels.
- Project and library loading reports unsupported or invalid serialized data. Blue rejects unexpected content that would otherwise be lost on save. If a project or import is rejected, keep the original and use the diagnostic to identify the unsupported field or type.
- Reduced work during score editing, waveform display, mixer updates, and undo to improve responsiveness in larger projects.

### Removed

- The old Script Library and its Java application scripting API are unavailable in Blue 3. Supported Jython project code still runs through the Java helper. Review scripts that call Java Blue application APIs before relying on them in a render.
- The old **Scanned Synthesis Matrix Editor** and **Manage Tools** menu are absent. Blue Live's old **SCO Pad** and toolbar MIDI Input toggle are absent as well. Enable physical inputs once in **Settings → MIDI** on Apple silicon, Windows or Linux. **Apply** connects them and remembers them for future launches. **Window → Properties → MIDI Mapping** and Virtual Keyboard share the project’s routing choice. Hardware testing is still in progress. MIDI file import and the virtual keyboard remain available.

### Fixed

- The Electron beta added keyboard navigation to the JMask parameter visibility menu in docked and floating editors.
- The Electron beta fixed External score generator working directories and failure diagnostics for **Test** and playback.

## [3.0.0-beta.8] - 2026-12-31

This is the first public Rust/GPUI desktop beta. Keep beta.7 available and back up your projects, media and shared user library before opening a copy. Beta.7 rejects newer AudioClip timing data. See the [installation and rollback guide](https://github.com/kunstmusik/blue/blob/v3.0.0-beta.8/docs/beta-installation.md).

### Changed

- Blue Beta runs as a native desktop app on Apple silicon, Windows x64 and Linux x64. It includes Blue Engine and uses Csound 7 for audio.
- Docking, editor panels, the Score and the Mixer now use the Rust desktop. Please retest your arrangements, live Mixer edits, playback, MIDI input and renders.
- The desktop shares user libraries with Electron and keeps separate application settings. Check your audio and MIDI preferences before playing.

### Known limitations

- Device handling and accessibility need broader testing. Very short renders can finish before cancellation takes effect. Some bundled manual chapters still show Electron controls.

## [3.0.0-beta.7] - 2026-12-02

Highlights since `3.0.0-beta.6`.

### Added

- Local MCP support lets compatible clients inspect the active project and engine. Enable read-write access if the client needs to edit, play, or render. See the [Blue MCP setup guide](https://kunstmusik.github.io/blue/mcp/).

### Changed

- **Machine replaces Sound and ObjectBuilder.** Existing objects open as Audio and Score Machines, respectively. Use the gear beside **Test** to choose Audio, Score, or Both. Both can play the Machine's own instrument and other project instruments. The local library updates automatically. Retest playback and automation in your existing projects before replacing your originals.
- Blue Share supports publishing Machines after accepting the publishing terms. Older Sound and ObjectBuilder submissions import as Machines.
- Existing JMask objects keep Legacy generation by default. New objects use Corrected generation, which preserves fractional instrument IDs and applies frequency sweeps across the object duration.
- Refreshed the app icons on macOS, Windows, and Linux.

### Fixed

- The score object editors’ **Test** action and playback report errors with diagnostics. External score generators run in the project directory, including directories with spaces. Blue also finds common Homebrew and user command directories when launched from the macOS Finder.
- The JMask parameter visibility menu supports keyboard navigation in docked and floating editors.

### Security

- Updated bundled dependencies to address security advisories.

## [3.0.0-beta.6] - 2026-11-16

Highlights since `3.0.0-beta.5`.

### Added

- A menu bar visibility option on Windows and Linux.

### Changed

- Improved responsiveness in the score, Piano Roll, Tracker, mixer, and output logs, and reduced memory use for undo history.

### Fixed

- Fixed blank editor popouts and improved cleanup when editing gestures or playback are interrupted.
- Fixed a case where rendering to disk could lose audio clip routing, and preserved frozen audio still needed by saved projects, other clips, or undo.
- Fixed Csound 7 library detection on Windows and stopped playback from creating an unnecessary media folder.
- Fixed several command-line compilation issues for projects that use Java, external score generators, Scala tuning files, or audio file layout information.

[3.0.0-beta.8]: https://github.com/kunstmusik/blue/compare/v3.0.0-beta.7...v3.0.0-beta.8
[3.0.0-beta.7]: https://github.com/kunstmusik/blue/compare/v3.0.0-beta.6...v3.0.0-beta.7
[3.0.0-beta.6]: https://github.com/kunstmusik/blue/compare/v3.0.0-beta.5...v3.0.0-beta.6
