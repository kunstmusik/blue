# Design: Disk export options and the Render and Open command

## Electron UI reference

Baseline source at `c69bd3c28`: `packages/blue-app/src/renderer/components/settings/DiskRenderSettings.tsx` for the view, `packages/blue-app/src/main/disk-render-command.ts` for argument planning, `packages/blue-app/src/main/render-to-disk.ts` for staging, `packages/blue-app/src/main/render-freeze-coordinator.ts` for the picker and external command, and `packages/blue-app/src/shared/program-settings.ts` for choices and defaults.

Captured the running Electron Settings window from a disposable profile on macOS at an 800 × 568 viewport, display scale 2, 100% zoom, dark theme, with default values at three scroll positions. Observations, in order:

- Black 180 px navigation rail, 24 px content inset, "Disk Render" title, then a muted paragraph about the managed runtime.
- Section headings ("Project Setting Defaults", "File Output Settings", "Message Level", "Other Settings", "Render and Open") in semibold emphasis text over a one-pixel blue rule spanning the form.
- File Output Settings: File Format Enabled checkbox, File Format select showing WAV (140 px wide), Sample Format Enabled checkbox, Sample Format select showing SHORT, then Save Peak Information in Header (on), Dither Output (off) and Rewrite Header While Rendering (on).
- Message Level: Note Amplitudes, Out-of-Range Messages, Warnings and Benchmark Information, all on.
- Other Settings: Disable Displays (on) and a 400 px Advanced Settings field with the placeholder "Additional Csound command-line options".
- Render and Open: a 400 px Render and Open Command field containing `command $outfile`.
- An amber note: "These settings are used by Render to Disk, Render and Play, and Render and Open. Project settings supply the CSD header and advanced disk options."
- Persistent Reset Panel, Cancel and Apply footer.

Intended differences:

- Electron's legacy executable sentence is dropped because GPUI stores no legacy executable.
- File Format adds OGG, which the owner requested. Electron omits it although the engine supports it.
- A recognized output extension selects the container. Electron always uses the setting, so its `take.flac` can contain WAV data. `.wav` accepts either WAV or WAVEX from the setting.
- Unsupported container and sample format pairs are refused at Apply and before rendering. Electron lets the engine fail.
- An unterminated quote is refused, and quotes may start inside a word (`--name="a b"`). Electron splits both on spaces.
- Complete override uses the last `-o`, `-oFILE` or `--output=FILE`, as Csound does. Electron takes the first `-o` or any token with an audio extension, which can mistake `-i in.wav` for the output. A leading `csound` token from legacy command lines is dropped. Realtime targets such as `dac` are refused.
- The amber note adds that Message Level and Advanced Settings are defaults for new projects. Electron applies them the same way without saying so.
- Existing destinations are never overwritten, as in the current GPUI export.
- Message colors stay off because the GPUI render log shows plain text.

## Constitution and license review

All code is original Rust inside the GPL-3.0-or-later `apps/blue-gpui` scope, ported from Blue's own GPL Electron sources above. No new runtime, build or packaging dependency, bundled asset, Node use or C++ change, so inventories and notices stay the same. The separately installed Csound library writes every format.

Rechecked Principle III: settings stay out of `.blue` XML except as initial values for new projects. Rechecked Principle IV: the host owns the renderer, staging and cleanup.

**Owner approval for one external command.** The [roadmap](../../../roadmap.md) requires separate approval for external commands. On 2026-12-22 the project owner approved this narrow rule: only the command typed in Program Settings, run only after a successful Render to Disk and Open, and never read from a project file. External SoundObjects, project scripts and MCP gain nothing from it.

## Native service review

`std::process::Command` covers macOS, Linux and Windows without new bindings, and passes arguments without a shell. The app already uses it for the engine. GPUI's `reveal_path` stays the fallback. SD2 stores its header in a macOS resource fork, so it survives only a same-volume rename, which staging beside the destination provides. SD2 on Linux and Windows is refused because the sidecar layout is unverified there.

## Verified engine behavior

Probed the staged `native/blue-engine/dist/darwin-arm64/blue-engine` with Csound 7.1.0 (`768571d52c`) through `--run-csound` on a 0.1 s stereo tone with `-R`. These sample formats opened and produced audio. Every other pair exits 255 with `sfinit: cannot open`:

| Container  | Supported sample formats                              |
| ---------- | ----------------------------------------------------- |
| WAV, WAVEX | ALAW, ULAW, UCHAR, FLOAT, SHORT, LONG, 24BIT          |
| W64        | ALAW, ULAW, UCHAR, FLOAT, SHORT, LONG, 24BIT          |
| AIFF       | all eight (compressed, UCHAR and FLOAT become AIFF-C) |
| AU         | all except UCHAR                                      |
| RAW        | all eight                                             |
| IRCAM      | ALAW, ULAW, FLOAT, SHORT, LONG                        |
| SD2        | SCHAR, SHORT, LONG, 24BIT                             |
| FLAC       | SCHAR, SHORT, 24BIT                                   |
| OGG        | Vorbis only, so the Sample Format setting is ignored  |

This describes one installed library. Another Csound build can support a different set, and its failure then appears in the render log.

The last `--format` and the last `-o` win. A bare `csound` argument is taken as the orchestra name and fails.

## Technical design

### Settings

`Defaults` gains `disk_output: DiskOutput` with `#[serde(default)]`, so profile version 1 stays readable. It holds the format and sample format with their enabled flags, peak, dither, rewrite header, four message flags, displays disabled, advanced options and the open command, with Electron's defaults. `project_xml` seeds the four message flags and advanced options into new projects. Everything else applies at render time. Validation runs on load and Apply: a supported pair when both flags are on, balanced quotes and no control characters in the two text fields, and an executable token that does not contain `$outfile`.

### Format selection

1. A recognized extension selects its container, except that `.wav` keeps a configured WAVEX.
2. Otherwise the File Format setting applies when enabled, else WAV.
3. A path without an extension gains the container's usual extension.
4. The sample format is the setting when enabled, else SHORT, and Vorbis for OGG.

The planner always emits an explicit `--format=container:sample`, so results do not depend on Csound's built-in default. Render and Play always produces WAV because the GPUI Audio Player reads only WAV, and refuses ALAW and ULAW, a configured name with another extension, and project options that select an unreadable format before rendering. A final check with the player's own header reader covers options Blue does not recognize.

### Argument planning

`engine/offline/command.rs` is pure. Normal mode orders `--format`, `-K` without peak information, `-Z`, `-R`, `-d`, `-m<level>`, project advanced tokens, then the staged `-o`. The managed output is always last, so an advanced `-o` cannot redirect it. Project text may span lines, which count as spaces. Override mode uses the project's advanced text, or its legacy command line when that is empty (exposed read-only by `ProjectDocument::legacy_disk_command`), removes every output option including clustered forms such as `-Wdo`, keeps the last as the destination and appends the staged `-o`. A relative override destination needs a saved project. The picker is skipped because the command names the file.

### Validation and publication

`stage_audio` runs the plan in the existing private sibling directory. Afterwards the output must be a regular nonempty file. PCM16 WAV and AIFF keep the strict validators. Other managed plans check the container's magic, declared sizes and audio payload where the format records them. RAW checks whole samples only. Advanced options or an override can change the container, so those runs identify the file from its own header and accept unrecognized nonempty data. Cancellation, version checks, exclusive publication and guarded cleanup are unchanged. Freeze keeps its own fixed WAV arguments.

### Render and Open command

The command is captured with the render's settings snapshot at start. Blank text and Electron's placeholder `command $outfile` mean reveal. Otherwise the host splits the text, replaces `$outfile` in each argument with the published path and spawns the program with null standard streams. A worker waits for it so no zombie remains. Blue never kills the program and does not wait for it at quit. Launch errors and nonzero exits appear in the render dialog while it is open and never undo the completed render. On Windows the verbatim prefix is removed from the published path first. Dismissing the dialog before completion, cancelling or a failed render launches nothing.

## Testing

- Planner tables ported from `disk-render-command.test.ts`, every container and sample pair, quoting, override outputs and refusals.
- Settings round-trip, old profile load, invalid pairs and text, Reset, Cancel, Apply and new-project seeding.
- Header checks with synthetic valid, truncated and mismatched files for each container.
- Workbench tests for extension selection, command versus reveal, exactly one launch, cancellation, launch failure and nonzero exit.
- An opt-in engine test renders every supported pair, advanced flags and an override.
