# Implementation plan — Library and grid transfers

**Spec 128** · **Branch** `codex/clip-launcher` · **Date** 2026-12-06 · [Feature specification](spec.md)

## Summary

Add a Clips bin to Blue’s existing Library transfer destinations. Default to independent copies from User Libraries and linked Instances from Project SoundObjects. Add one atomic grid move/copy patch. Use shared Copy and Paste or the root-Track **Copy to Clips…** command to bring Score items into Clips. Use the existing placement preview for bin and scene drops onto Score. A scene dropped at bar five should produce the same Score items as entering that beat in the existing placement dialog.

## Technical context

| Area | Choice |
| --- | --- |
| Application | TypeScript, Electron 44, React 19 and the existing Dockview workbench on macOS, Windows and Linux. Use the workspace’s pinned pnpm and Vite+. |
| Data and storage | Existing `@blue/data` Clips, TrackItem, Instance and SoundObjectLibrary models. Canonical project data is `.blue` XML. The user Library remains in its existing host repository. |
| Host boundaries | Existing typed Library preview/apply and project document/history IPC. Main owns Library resolution, media paths, history and playback reconciliation. Popout windows share the main renderer JS context. |
| Workload | One source item or scene per gesture. Reuse placement’s existing 100,000-item bound. Hover classifies local descriptors and addresses. Expensive validation and planning run on drop, paste or explicit preview refresh. |
| Verification | Existing data suites, main history and IPC tests, Vite+ browser fixtures with a detached host, and real native drag acceptance. No new dependency, protocol or benchmark. |

## Constitution check

| Gate | Before research | After design |
| --- | --- | --- |
| Portable data core | Pass. Use current models and placement planner. | Pass. Editing and validation use portable values. Host, DOM and filesystem work stay in their existing packages. |
| Java parity and migration | Pass. This feature changes authoring gestures. | Pass. Instance reference IDs, existing `<clips>` representation and standalone resource loaders can represent all outcomes. Java copy/Instance actions and reader/writer revision are recorded in [research](research.md). User resources with unsupported data or unresolved externals are diagnosed before mutation. The launcher is a Blue 3 extension. |
| State and interfaces | Pass. BlueData is the authoritative project. | Pass. Main revalidates exact revision, source and observed cell. Clipboard origin, gestures and preview are transient. [State and lifetimes](data-model.md) |
| History and runtime | Pass. Existing typed patches and structural adapter cover the writers. | Pass. One named commit per transfer or reorder. Private candidate and canonical publication preserve reference identity, dirty state and edit-driven voice retirement through Undo/Redo. Playback continues to use its existing engine interface. |
| Host paths | Pass. AudioClip media ownership is already implemented. | Pass. Reuse host relocation at Score/Clips boundaries and Save As. Include relative and synthetic Windows paths and actual reopened media in acceptance. |
| Gestures and module boundaries | Pass. Reuse existing semantic operations. | Pass. Each native gesture has one owner, one destination claim and terminal cleanup. Editing uses existing Score gesture ownership. Verify close, cancel, stale and competing actions. [Lifecycle review](../../docs/modularization.md#lifecycle-and-gesture-review) |
| Verification and performance | Pass. Use focused correctness coverage. | Pass. Test callbacks, command counts and atomic publication deterministically in ordinary CI. Desktop runs verify native drag across OS windows. No new timing claim or release performance gate. |
| Licensing and provenance | Pass. Repository component terms reviewed. | Pass. Original app glue belongs to the existing GPL-3.0-or-later scope. Blue-authored data code is MIT with the package’s existing Apache-2.0 notices. Java is a behavioral reference. The design adds no third-party material or dependencies. [Licensing](../../LICENSING.md) |

## Project structure

| Responsibility | Existing implementation seams |
| --- | --- |
| Library and project definitions | `packages/blue-app/src/shared/unified-library.ts`, `src/main/unified-library/{service,project-adapter,ipc}.ts` and `src/renderer/stores/library-store.ts` in the app. Reuse `packages/blue-data/src/libraries/library-transfer.ts` and `src/clips/clip-copy.ts` in the data package. |
| Grid edit transactions | App `src/shared/project-editor/{contract,patch-clips}.ts`, `src/main/project-history-bsb.ts` and `src/main/clip-playback.ts`. Existing portable cell/row operations live in `packages/blue-data/src/clips/clips.ts`. |
| Gestures and menu commands | App `src/renderer/components/workbench/panels/ClipsPanel.tsx`, `clips/{ClipBin,ClipDestinationDialog,ScenePlacementDialog}.tsx`, `clips/clip-commands.ts` and `score/layer-groups/TrackLayerGroupCanvas.tsx`. Keep the workbench drag classifier and ownership alongside Clips. Score uses it to receive bin and scene drops. |
| Score placement and media | App `src/main/ipc/project-document-ipc.ts`, `src/main/clip-media-paths.ts` and existing `packages/blue-data/src/clips/scene-placement.ts`. |
| Documentation and evidence | [Research](research.md) · [Data model](data-model.md) · [Transfer contracts](contracts/transfers.md) · [Validation guide](quickstart.md). Implementation updates the Clips and SoundObject Library manual pages. |

## Implementation sequence

1. **Library to bin is the MVP.** Add a `clipsBin` case to the existing exact Library target, decoder and conversion to insertion snapshot. At the Library service, derive the default from the resolved key and target, then run preview/apply without a mode dialog for an ordinary bin drop. The existing project adapter’s private graph and `commitPreparedStructuralMutation` path own the write. Only Clips content is edited. Include `clips` and `sObjLib` in the structural history scope so candidate creation and replay can resolve the definition, including its first or last linked placement. Materialize in that candidate, validate with `assertClipItem` and put the item at local zero. Verify canonical identity after commit, undo, redo, definition edit/delete and reload. Connect bin Paste to the latest explicit source and provide the deliberate independent-copy command.
2. **Grid editing.** Implement the `transferClip` patch against observed source and destination. Preflight both Track addresses in the same revision, prepare the copy if needed, and publish only the complete result. Use the existing `moveScene` patch for a header drop. Extend the existing destination chooser to express both scene and Track. Resolve editor focus from the committed destination. Test active, queued, displaced and unrelated playback sources through canonical edit reconciliation.
3. **Score into Clips.** Paste one eligible Score clipboard item into the chosen bin through `pasteClip`. Keep the authored item representation, including Instance wrapper settings and AudioClip media settings. For **Copy to Clips…**, identify one root Track item, restrict the scene picker to the owning Track, and send `copyScore` with the exact source, observed bin and current revision. This command leaves selection and clipboard alone. Reuse normal Score pointer editing.
4. **Clips into Score.** A bin or scene dropped on a valid root Track opens the existing placement dialog in the receiving host. Pass the captured finite, snapped Score beat. Expose an editable insertion beat alongside span, invalidate stale proposals and keep explicit refresh. Confirm with the existing preview revision and `place` patch. Verify single-Track and multi-group scenes against exact beat, repetitions, overlap and partial-tail behavior.

Keep Library and workbench drag lifetimes distinct. Implement the workbench gesture record when the first internal drag requires it. Overlay feedback, keyboard actions and pointer handlers converge on the same commands. Real window crossing must survive focus changes. Only terminal events and invalidated ownership cancel a pending operation. [Source/target matrix and cleanup](contracts/transfers.md)

## Verification and delivery

Implement and verify one user story at a time on `codex/clip-launcher`. The checked-in plan covers 3.1 authoring work. Shared transport, performance capture and recording remain separately schedulable. Use the [quickstart](quickstart.md) for the existing baseline, new story acceptance, package builds, workspace checks and cross-platform native gestures. No constitution exceptions were required.
