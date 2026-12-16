# Contract — Timeline and bin authoring

## Score and Clips editing

Selecting a timeline AudioClip exposes **Fit to Beats** through its context menu and keyboard-accessible editor. It works as soon as the project has a Score Track and an AudioClip, even if the Clips panel has never opened. A bin-owned AudioClip opens the same editor. Show the file waveform in source seconds, trim bounds, beat overlay, speed mode and equivalent BPM/beat inputs. Timeline position belongs only to timeline targets. The bin editor omits the timeline start control. Numeric controls provide an alternative to pointer gestures.

Use the existing typed ScoreObject target (timeline item or scene/group/Track/clip ID), document session and expected revision. A timing edit is one discriminated intent for fit by beats, fit by BPM, change mode, trim or slip. Main derives related fields and applies one ProjectHistory transaction. Route canvas edges and numeric duration through the same timing operation. A timeline move preserves the recording bounds. Use one edit preview per gesture. Escape, owner change, lost capture and window close restore canonical state. A fit, trim or mode change commits once on acceptance. [Canonical edits](../data-model.md)

Shared Properties owns drafts for the addressed AudioClip. Name accepts changes on Enter,
blur, Save and Save As through one **Rename Audio Clip** history entry. Escape restores the
committed text. Switching the addressed clip or project disposes of that editor and its drafts.

The Properties color picker previews a pointer or keyboard gesture locally and commits its final
value as one **Change Audio Clip Color** entry. Presets and completed hex edits each commit once.
Save and Save As settle the current valid preview before writing. Escape, pointer cancellation,
a superseded target or revision, and competing Undo or Redo discard the preview. Save and replay
use the same canonical signed ARGB bits regardless of how the picker was opened.

Waveform requests must carry the checked Score or Clips owner. Resolve `score` and `clip` relative media from their respective anchors, including after Save As. Cache source peaks by document, owner and validated media identity/revision. Beat overlays and fades derive from the current mapping. Peak decoding and opening an editor create zero history entries.

## Relink and Normalize

Relink keeps the clip identity, source start and end, source BPM, typed duration, fades and Clips
launch mode. The host reports a replacement that is shorter than the selected passage with the
candidate filename and requested range. Relinking checks both the chosen recording and the
file the project will use under its managed-copy or reference policy. The host resolves existing
files and the project directory with the same native filesystem operation before comparing them.
A file inside the project keeps a relative reference that resolves after moving the project
directory. An external selection keeps its original path spelling. Saving a Clips project through
another pathname for the same directory preserves its relative references. Saving in a different
directory preserves how the filesystem follows the authored path, including symlink parent
traversal and paths to temporarily missing recordings.

Normalize scans the verified source at native sample rate. It includes frames whose sample times
fall in the half-open source interval `[start, end)`. It measures peak magnitude across both
channels for Stereo and Swap, the selected channel for Left or Right, and the averaged channels
for Mono. It measures before gain, phase, rate conversion and fades. It applies the gain needed
to reach 0 dBFS, within the supported gain range. A silent or unreadable selection yields a
diagnostic and leaves gain and history alone. The waveform overview is for display.

| Owner and phase | Transition | Cleanup and publication |
| --- | --- | --- |
| Initiating editor and workbench window | Start Relink or Normalize | Send the stable target, document session and accepted revision. Attach the picker to this window. |
| Main media editor | Choose recording or measure source | The latest request for the AudioClip replaces the earlier one. Recheck the window, request and project after waits. Verify media identity across the measurement. |
| Editor and main | Target changes, window closes, Undo, project switch or cancellation | Abandon that request. Cancelled work discards only an unused managed copy it created. |
| Main and ProjectHistory | Verified and still current | Commit one labeled history entry. Keep an adopted recording available to Undo and Redo. |

Send picker and drop errors to the initiating Clips panel. Keep focus on the addressed bin when
the picker returns and let the panel announce its error without moving focus.

## Direct file import

| Boundary | Request and result |
| --- | --- |
| Renderer → preload → main | Capture the project session and revision, group/Track/scene and expected empty, Stop or clip ID. Specify one OS drop handle, File Manager reference or host picker action. Main validates the typed payload and origin. The native picker belongs to the initiating workbench window. |
| File acquisition | Resolve a regular file via existing host access. Check actual header, channel layout and positive source length. Reject multiple files, directories, missing/unsupported media and unreadable files before a durable edit. Keep the wider existing Score drop behavior for Original speed. |
| Adoption | Follow the existing reference or managed-copy policy. Serialize adoption of a shared managed destination across Score and bin imports. Roll back only an unadopted file the failed operation created. Retain successful media on Undo. Recheck document, destination and occupant after every asynchronous boundary before publication. |
| Publication | Import/replacement yields a new AudioClip at local beat zero in One-shot mode, with full verified source extent and a native duration. Open the correct editor after the commit. Cancelled picker, stale revision, removed target or failed write yields zero project/history changes. Return structured success, cancellation, stale target or diagnostic. |

For a native file drop into Clips, the isolated preload derives the path with Electron's `webUtils.getPathForFile` from one disk-backed `File`. The bridge rejects caller-provided path strings for this source. Main accepts the request only from a live top-level frame in a registered workbench window and applies the same destination and media checks to docked and detached bins.

Use the existing document service for `Import Audio Clip`, `Replace Audio Clip`, `Fit Audio Clip to Beats`, `Trim Audio Clip` and `Change Audio Clip Speed Mode`. Use the owner’s history scope and normal publication/reconciliation. Undo/Redo restore identities, previous Stop/clip, references, zero local start, dirty state and selection validity. Existing Score-to-Clips and supported clipboard transfers preserve the same source through path rebasing and use fresh destination identities.

## Placement

A whole synced copy preserves S/E, source BPM, typed duration, fades and file reference. For a zero-fade partial prefix use the source interval for the requested beat length at the existing rate. Revalidate the same pure preview against the destination revision before commit. An unsupported partial, overlap or stale preview returns one diagnostic and inserts zero items. Keep source and ordinary clipboard intact for Copy to Clips.
