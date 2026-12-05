# Data model — AudioClip import and tempo sync

## Authored AudioClip

BlueData owns the timeline or bin AudioClip. Continue to use its existing file reference, channels/duration metadata, `fileStart` in source seconds, typed timeline start and subjective duration, fades in output seconds, and legacy file-loop flag. The new optional excerpt extends the same class. A bin owns One-shot/Loop, Track/scene identity and its independent copy. The render manifest and prepared media are separate transient data.

| Field | Meaning and validation |
| --- | --- |
| Existing file start `S` and excerpt end `E` | S and E are finite seconds with 0 ≤ S < E. E is exclusive. S is also the marked downbeat at local beat zero for a fitted excerpt. |
| Excerpt mode | Mode is original or sync. Absence of the entire extension denotes legacy Original speed. |
| Source BPM `B` | B is finite and positive when present. Sync requires B. Original can retain the most recent calibration so switching back restores the fit. A first-time Original trim needs no calibration. |
| Outer extent for an explicitly bounded excerpt | Bounded Original duration is E − S seconds. Synced duration is (E − S) × B / 60 beats. Existing subjective duration records that one traversal. Existing unbounded native items retain their independently authored extents. |
| Timeline/bin position | A bin item starts at local beat zero. Timeline moves preserve S, E, B and mode. |
| Existing fades | Each fade is finite and nonnegative. Their sum must fit the full authored pass in output seconds. Validate again at the requested tempo before playback. |
| Actual source during verified use | Verified media has one or two channels and includes all selected frames. Loading offline project data uses stored values without opening a file. |
| Serialization version | Excerpt version is 1. Use the closed class-local contract. [Project XML](contracts/project-xml.md) |

### Musical and source coordinates

Let `P` be the fixed project BPM over the audible interval and `N` the entered number of quarter-note beats. Entering N gives `B = 60 × N / (E − S)`. Entering B gives `N = (E − S) × B / 60`. The sync rate in source seconds per output second is `P / B`. At local beat `b`, read source `S + b × 60 / B` and leave pitch at unity. One pass spans `N × 60 / P` output seconds under a constant clock. A two-second phrase at 120 source BPM occupies four beats, or 2.667 seconds at 90 BPM.

Read the real source rate F at preparation. Round each absolute source boundary independently to its nearest frame. Require at least one frame. Preserve the mathematical beat length. Half-open intervals exclude the right endpoint. Use one absolute beat-to-frame origin for successive loop boundaries, so fractional frames do not accumulate. Only whole-file legacy mode can wrap past the authored file boundary. An explicitly bounded item occupies one selected traversal. Its saved legacy file-loop flag survives editing. The launcher can repeat the traversal with its own Loop setting. On the timeline the composer can duplicate or place repeated traversals.

### Edits and copies

| Intent | Atomic model result |
| --- | --- |
| Select an excerpt or Set Start to Downbeat | Update S/E in one commit. The chosen downbeat is the first frame to play. Keep the current rate when trimming. Fitting an older item with an independent duration or file repetition explicitly adopts one selected traversal. |
| Fit to Beats or source BPM | Preserve S/E and timeline start, set calibrated B and Sync, set the derived beat duration. Both inputs are views of a single calibration. |
| Switch to Original / back to Sync | Keep S/E. Original uses natural elapsed seconds and retains B. A switch back uses the retained B or asks for the first calibration. Undo restores the preceding typed timing exactly. |
| Timeline left/right trim | Keep B in Sync. Advancing the left edge by Δ beats advances S by Δ × 60/B. Changing the right edge changes E. In Original use the difference between absolute project seconds at the two edge beats. Preserve the legacy typed duration basis when editing an unbounded native clip. Refuse extension past verified media in bounded mode. |
| Numeric duration, move and slip | Ordinary duration editing acts as a right trim. A whole-item move changes only timeline position. An existing slip gesture shifts both source boundaries by the same source delta. Validate ranges and fades before publishing. |
| Duplicate / transfer / shorten a placement | Copy authored fields by value. Preserve the original file reference under the destination’s media anchor. A zero-fade synced prefix of L beats gets E′ = S + L × 60/B and duration L. Fades on a full copy survive. Block partial cuts with unrepresentable fades before creating any items. |

### Runtime and document ownership

- **History** owns one labeled transaction per import/replacement, final timing edit and placement, with the owner’s stable identity. Preview state is disposable. Undo restores a Stop or prior bin, prior source settings, placement identities and dirty state. Unordered async completions never mutate the current document.
- **Import** moves from captured target → verified file → managed reference ready → committed, cancelled or failed. Recheck session, revision, group, Track, scene and expected occupant before publication. The import service serializes managed-copy adoption and cleanup of a failed copy. Successful managed files survive Undo for other owners and Redo.
- **Clips preparation** moves from requested → preparing → ready → scheduled → applied, superseded or cancelled. An active Loop keeps a captured pass until a ready update wraps. A One-shot keeps its accepted material. Until reader-specific native release is observable, retain all published prepared files for that performance through engine teardown. Unpublished staging files have request-scoped cleanup.
- **Score** owns the playback/render window and generated CSD snapshot. Main owns file observations and original-media resolution. Waveform cache keys include document/session, owner, resolved media identity and source revision. Changing mode reprojects cached source peaks.
