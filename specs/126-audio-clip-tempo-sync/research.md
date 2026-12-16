# Research — AudioClip import and tempo sync

Research on 2026-12-04 used the clip-launcher branch at `946594abc`, Java Blue at `3ca3f40579c48a023299a68130d8ab6b9e950974` and the locally installed double-precision Csound 7 at `1a2665f95a96996a24049d18a6bc7e8a24914693`. These observations establish design choices. Product acceptance is recorded during implementation in the [quickstart](quickstart.md).

## 1. Extend the existing AudioClip and edit it from either owner

**Decision.** Keep one optional, class-local excerpt/tempo setting. Existing file start is source-in. Add an exclusive source-out, mode, and a single source BPM when calibrated. Beat count is an alternative input to that calibration. A Fit writes one traversal to the item’s duration in beats. Trim changes the source interval at the established rate. The timeline offers Fit directly on its selection in a project with zero scenes. Both owners open the existing AudioClip editor.

**Rationale.** Score and bin snapshots already resolve an AudioClip editor target. Today the timeline drag and generic shared-properties patch can change start/duration without keeping source time aligned. The model’s left resize also mixes beats and seconds. The existing waveform reader supports separate Score and Clips owners, but the waveform cache currently sends Score for every request. Correct these boundaries together. In a bin, the object’s local position is zero. [Model](../../packages/blue-data/src/score/audio/audio-clip.ts) · [Track canvas](../../packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/TrackLayerGroupCanvas.tsx) · [Editor target](../../packages/blue-app/src/shared/project-editor/snapshot-score-editor.ts) · [Waveform cache](../../packages/blue-app/src/renderer/components/workbench/panels/score/bar-renderers/waveform-cache.ts)

**Alternatives considered.** Launcher-only timing loses direct timeline authoring and copy fidelity. A general warp-marker array adds a second editing model for a single uniform ratio. Live and Bitwig both support manually calibrated steady audio and more advanced timing separately. [Ableton audio warping](https://www.ableton.com/en/live-manual/12/audio-clips-tempo-and-warping/) · [Bitwig audio event inspector](https://www.bitwig.com/userguide/latest/inspecting_audio_clips/)

## 2. Preserve historical roots and file ownership

**Decision.** Extend the shared AudioClip loader, writer and copy operation. The graph migrator continues to convert historical Audio Layers to Tracks before deserialization. Explicitly opted-in excerpts retain their per-copy timing across Track XML, bin XML and standalone clipboard XML. Missing files remain representable. Resolve relative references against their owner, including after Save As.

**Rationale.** Java revision `28c14ae6` wrote plain `start` and `duration`. By `6861d7e5` the writer used typed timing and the loader supported older forms. The present Java reference and Blue fixtures confirm seconds for file offsets/fades and legacy source looping. Java and Blue’s model mix a left-edge beat delta with file seconds. Correcting the edited native trim at tempos other than 60 BPM is an intentional divergence. Preserve untouched legacy playback and the supported typed time base for native edits. AudioClip is a Track item rather than a standalone instrument, effect or library SoundObject. The distinct Java AudioFile SoundObject keeps its own format. [Java AudioClip](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-score-layers-audio-core/src/main/java/blue/score/layers/audio/core/AudioClip.java) · [Migration fixtures](../../packages/blue-data/src/migration/fixtures/track-layer/) · [Clipboard reader](../../packages/blue-app/src/shared/project-editor/sound-object-clipboard.ts) · [Media path handling](../../packages/blue-app/src/main/clip-media-paths.ts)

**Alternatives considered.** A project-wide migration or a second copy of the file path in a tempo map would introduce extra owners and miss clipboard entry points.

### Background color compatibility

At Java revision `3ca3f40579c48a023299a68130d8ab6b9e950974`, AudioClip's
writer converts `Color.getRGB()` to a signed decimal using `Integer.toString`.
The reader passes `Integer.parseInt` to the RGB `Color` constructor. The signed
writer is present since `17956d2d87213ef1b44303191ea32147d7b0aef3`, and the
current constructor call dates to `2075ca1193bb0b0ba1d88cb9a5229061f144d88c`.
[Java writer](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-score-layers-audio-core/src/main/java/blue/score/layers/audio/core/AudioClip.java#L395-L396) ·
[Java reader](https://github.com/kunstmusik/blue/blob/3ca3f40579c48a023299a68130d8ab6b9e950974/blue-score-layers-audio-core/src/main/java/blue/score/layers/audio/core/AudioClip.java#L458-L462)

Blue's Properties picker at `62c2fc7e0d856666b061c2515384e3aad4b1ca47` packed
opaque RGB with unsigned `>>> 0` and sent the number in a shared-properties
patch. The AudioClip model stored it directly and wrote the decimal with
`toString()`. That model writer dates to `1adfa1fd85e2b38859d769fd6ab7d767535e7035`.
For the Red preset the emitted XML was
`<backgroundColor>4293870660</backgroundColor>`.
The explicit XML policy at `df32bed85ae0e3b56587a1b559a54b0c90a905f4`
restricted the AudioClip reader to signed values. The common reader used
by GenericScore at that same revision already accepts both representations
and normalizes the packed bits to signed. [Properties picker](https://github.com/kunstmusik/blue/blob/62c2fc7e0d856666b061c2515384e3aad4b1ca47/packages/blue-app/src/renderer/components/workbench/panels/score-object/ScoreObjectPropertiesForm.tsx#L61-L74) ·
[Project patch](https://github.com/kunstmusik/blue/blob/62c2fc7e0d856666b061c2515384e3aad4b1ca47/packages/blue-app/src/shared/project-editor.ts#L3852-L3860) ·
[Blue writer](https://github.com/kunstmusik/blue/blob/62c2fc7e0d856666b061c2515384e3aad4b1ca47/packages/blue-data/src/score/audio/audio-clip.ts#L207-L208) ·
[Common reader](../../packages/blue-data/src/sound-objects/sound-object-utilities.ts#L156-L157)

The project upgrader still migrates the owner graph from Audio Layers to
Tracks. The AudioClip reader alone normalizes the color after graph migration
or when reading an existing Track, a Clips payload, or standalone clipboard
XML. Library and BlueShare resource readers do not own this Track item codec.
The canonical write for the reproduced preset is
`<backgroundColor>-1096636</backgroundColor>`, with no project version or
second stored value. Fixtures cover the previous unsigned spelling across
those entry points and validate the original Blue integer range. The new
model logic is original Blue code in its existing MIT scope. Java provides
behavioral evidence. [Track loader](../../packages/blue-data/src/score/track/track.ts) ·
[Clips loader](../../packages/blue-data/src/clips/clips-xml.ts) ·
[Clipboard reader](../../packages/blue-app/src/shared/project-editor/sound-object-clipboard.ts)

## 3. Use one stock-Csound stretch recipe

**Decision.** Implement an original CSD generator for a bounded, unnormalized GEN01 table and stock `mincer`. Load only the selected source frames, using the source sample rate and the verified channel count. Keep stereo interleaved and use a shared time cursor and unity pitch. Generate the same source-to-output progression for portable Score CSD and for preparing launcher audio. Allocate Score tables at initialization, before audible playback. Establish deterministic analysis warm-up, source-boundary treatment and loop smoothing in the first audio tests. Keep the native-speed path for untouched clips.

| Local offline experiment | Observed result |
| --- | --- |
| Four mono 440 Hz bursts at 120 BPM played at 90 BPM | Native duration was 2 s. Slower `diskin2` produced 329.9 Hz. `mincer` produced 440.0 Hz in 2.667 s. |
| 44.1 kHz stereo, bounded source seconds 6–8, 48 kHz output, 0.75× source progress | One 176,400-value interleaved table preserved the 440/660 Hz and 550/770 Hz portions and their unequal levels. Entry halfway through yielded the second pair for the expected 1.333 s. Verify the emitted stereo form against the installed stock build. |
| Seek five seconds into a 44.1 kHz stereo source with a deliberately different opening | `filescal` returned the opening 440/660 Hz pair. A streaming `diskin2` plus inverse spectral pitch correction returned the expected 550/825 Hz pair. |
| Two cold `mincer` voices around a continuous 440 Hz loop boundary, 1024-point analysis | The wrap jumped 10,720 PCM counts versus a native maximum adjacent change of 691. A bare reader fails the seam criterion. The planned reader must warm the analysis and condition the boundary while preserving the exact musical period. |

**Rationale.** A source-time cursor supports excerpts, pitch independence and phase entry. A stereo tone and a partly read file establish feasibility. The cold-loop result makes seam and onset qualification a deliverable. Record exact edges, pitch, stereo correlation, attacks and a listening check on real engines. Use stock opcodes by public interface. The pinned source is evidence for the tested stereo overload and the circular offset limitation of `filescal`. [Csound GEN01](https://csound.com/manual/scoregens/gen01/) · [Csound mincer](https://csound.com/manual/opcodes/mincer/) · [Pinned opcode implementation](https://github.com/csound/csound/blob/1a2665f95a96996a24049d18a6bc7e8a24914693/Opcodes/pvlock.c) · [Csound filescal](https://csound.com/manual/opcodes/filescal/)

**Alternatives considered.** Resampling alone changes key. `filescal` failed the offset test on the target build. The streaming spectral chain needs a separate latency and transient qualification. A new bundled DSP library would also need a portable standalone CSD solution. The selected recipe advances to implementation with a pass/fail seam test.

## 4. Prepare live material before accepting it

**Decision.** For standalone or exported Score playback, generate the original-media recipe in the CSD. For Clips, main prepares dry float audio from that same recipe off the audio callback and supplies the verified result to Spec 125’s existing native-speed reader. The reader applies Track routing, fades and the audible phase once. Prepare selected sources on demand, share equal preparations and retain published files through engine teardown. Store only user-authored media references in the project and exported CSD.

**Rationale.** Spec 125 uses numeric filename bytes, a stable compiled orchestra and quantized publication of prepared revisions. Loading large tables at a live wrap would compete with the outgoing sound. Staging dry audio lets an unrelated bin launch mid-session and lets a loop adopt a prepared edit at its next available wrap without rebuilding the orchestra. Standard file-backed Score already has a working whole-CSD fallback. [Clips main coordinator](../../packages/blue-app/src/main/clip-playback.ts) · [Track file reader](../../packages/blue-data/src/score/track/track-audio-playback.ts) · [Native clip dispatch](../../native/blue-engine/src/engine/RuntimeScoreClips.cpp)

**Alternatives considered.** Eagerly transforming every bin would make unrelated or missing files affect performance startup. Embedding host cache names in CSD would make an export expire. A new engine resource-upload protocol is unnecessary for the selected design.

## 5. Resolve the clock of the audible Score interval

**Decision.** Use the tempo interpretation of the generated Score, including effective project tempo, independently authored Global Score tempo and window rebasing. Prove a constant positive BPM over each intersecting half-open synced interval. Evaluate the render window before requiring source media or tempo support. Clips keeps Spec 125’s constant whole-project clock. Diagnose an ambiguous clock or a processor transformation with an unprovable relationship to the synced audio before playback or output.

**Rationale.** A nonzero seek into a constant tail can be playable even if a ramp occurred before it. Source phase comes from local beats. Fade phase uses elapsed output seconds on the effective clock. Existing ordinary and launcher readers pass different p-field time units. Both mono/stereo routing variants and the panning-disabled path need explicit coverage. [Score CSD policy](../../packages/blue-data/src/blue-data/csd-policy.ts) · [Tempo statement generation](../../packages/blue-data/src/utilities/csd-render.ts) · [Clips clock](../../packages/blue-data/src/clips/clip-playback.ts)

**Alternatives considered.** A single project-wide tempo gate would exclude valid timeline usage. Reading only the first tempo marker misplays later clips or disagrees with exported CSD.

## 6. Reuse verified file import and project history

**Decision.** Extend the existing Score file import machinery with a bin destination and probed mono/stereo admission. A drop or picker captures project, revision, scene, Track and expected occupant. Validate again after async work. Serialize managed-file adoption through commit/rollback for competing imports. Store a project reference only after successful admission. Initial verified file types follow the existing header reader, including its supported WAV and AIFF variants.

**Rationale.** Score already implements referencing vs copying to the managed media folder and rollback of newly created files. Its best-effort timeline import also accepts unprobed formats. Preserve that behavior for native timeline items while reporting unavailable verified sync/import for other media. Use owner-aware waveform and relink APIs for Score and Clips. [File Manager service](../../packages/blue-app/src/main/file-manager-service.ts) · [Managed media operations](../../packages/blue-app/src/main/score-object-file-operations.ts) · [Header probe](../../packages/blue-app/src/main/audio-file-metadata.ts) · [Audio access](../../packages/blue-app/src/main/audio-file-access.ts)

**Alternatives considered.** Separate bin file copying, speculative renderer paths or automatic removal of media on undo would conflict with existing references and redo.

## 7. Verify command-line original media

The MIT CLI reads positioned chunk headers to verify the fixed-width source
payload selected by Score generation. It uses the existing MIT metadata
decoder for layout fields. The parser was implemented from the published
RIFF chunk layout and the AIFF Common and Sound Data chunk descriptions.
[Microsoft RIFF documentation](https://learn.microsoft.com/en-us/windows/win32/xaudio2/resource-interchange-file-format--riff-) · [Apple AIFF 1.3 specification](https://mmsp.ece.mcgill.ca/Documents/AudioFormats/AIFF/Docs/AIFF-1.3.pdf)

Both hosts use the original MIT `@blue/score-host` adapter for stock Windows
filename encoding. It uses the system ANSI code page with a lossless
round trip and checks file identity before accepting an existing short path.
The adapter follows the published Windows interfaces. [GetACP](https://learn.microsoft.com/en-us/windows/win32/api/winnls/nf-winnls-getacp) · [GetShortPathNameW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getshortpathnamew) · [FILE_ID_INFO](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_id_info)

## Provenance

All planned Blue implementation and synthetic tone/percussion fixtures are original work within their existing package scopes. The Java and Csound source revisions above are behavioral evidence. Csound is an external runtime. No third-party DSP code or sample pack is incorporated by this design. [Repository licensing](../../LICENSING.md)
