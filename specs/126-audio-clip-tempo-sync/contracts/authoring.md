# Contract — Timeline and bin authoring

## Score and Clips editing

Selecting a timeline AudioClip exposes **Fit to Beats** through its context menu and keyboard-accessible editor. It works as soon as the project has a Score Track and an AudioClip, even if the Clips panel has never opened. A bin-owned AudioClip opens the same editor. Show the file waveform in source seconds, trim bounds, beat overlay, speed mode and equivalent BPM/beat inputs. Timeline position belongs only to timeline targets. The bin editor omits the timeline start control. Numeric controls provide an alternative to pointer gestures.

Use the existing typed ScoreObject target (timeline item or scene/group/Track/clip ID), document session and expected revision. A timing edit is one discriminated intent for fit by beats, fit by BPM, change mode, trim or slip. Main derives related fields and applies one ProjectHistory transaction. Route canvas edges and numeric duration through the same timing operation. A timeline move preserves the recording bounds. Use one edit preview per gesture. Escape, owner change, lost capture and window close restore canonical state. A fit, trim or mode change commits once on acceptance. [Canonical edits](../data-model.md)

Waveform requests must carry the checked Score or Clips owner. Resolve `score` and `clip` relative media from their respective anchors, including after Save As. Cache source peaks by document, owner and validated media identity/revision. Beat overlays and fades derive from the current mapping. Peak decoding and opening an editor create zero history entries.

## Direct file import

| Boundary | Request and result |
| --- | --- |
| Renderer → preload → main | Capture the project session and revision, group/Track/scene and expected empty, Stop or clip ID. Specify one OS drop handle, File Manager reference or host picker action. Main validates the typed payload and origin. The native picker belongs to the initiating workbench window. |
| File acquisition | Resolve a regular file via existing host access. Check actual header, channel layout and positive source length. Reject multiple files, directories, missing/unsupported media and unreadable files before a durable edit. Keep the wider existing Score drop behavior for Original speed. |
| Adoption | Follow the existing reference or managed-copy policy. Serialize adoption of a shared managed destination across Score and bin imports. Roll back only an unadopted file the failed operation created. Retain successful media on Undo. Recheck document, destination and occupant after every asynchronous boundary before publication. |
| Publication | Import/replacement yields a new AudioClip at local beat zero in One-shot mode, with full verified source extent and a native duration. Open the correct editor after the commit. Cancelled picker, stale revision, removed target or failed write yields zero project/history changes. Return structured success, cancellation, stale target or diagnostic. |

Use the existing document service for `Import Audio Clip`, `Replace Audio Clip`, `Fit Audio Clip to Beats`, `Trim Audio Clip` and `Change Audio Clip Speed Mode`. Use the owner’s history scope and normal publication/reconciliation. Undo/Redo restore identities, previous Stop/clip, references, zero local start, dirty state and selection validity. Existing Score-to-Clips and supported clipboard transfers preserve the same source through path rebasing and use fresh destination identities.

## Placement

A whole synced copy preserves S/E, source BPM, typed duration, fades and file reference. For a zero-fade partial prefix use the source interval for the requested beat length at the existing rate. Revalidate the same pure preview against the destination revision before commit. An unsupported partial, overlap or stale preview returns one diagnostic and inserts zero items. Keep source and ordinary clipboard intact for Copy to Clips.
