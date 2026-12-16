# Quickstart — Library and grid transfers

## Baseline used for planning

On 2026-12-06, at `310512e64`, the four existing data suites below passed all 47 tests. The three existing app suites passed all 25 tests with the stock Csound traversal case enabled. These results cover existing ownership, placement, media and history behavior. The Spec 128 user journeys below are acceptance work for implementation.

```sh
pnpm --filter @blue/data test src/clips/clip-copy.test.ts src/clips/scene-placement.test.ts src/clips/clips-xml.test.ts src/libraries/library-transfer.test.ts
BLUE_REQUIRE_CSOUND_AUDIO_TESTS=1 pnpm --filter @blue/app test src/main/clips-copy-history.test.ts src/main/clips-placement-history.test.ts src/main/unified-library/project-item-editing.test.ts
```

## Desktop setup

Use the clip-launcher worktree and the repository’s pinned pnpm. Run `pnpm install --frozen-lockfile` on a fresh checkout, then `pnpm --filter @blue/app dev`. Stock Csound and an assigned instrument are needed for the listening checks. All editing checks can also run with the engine stopped.

1. Create a scratch Track-based project at fixed tempo in 4/4. Add root Tracks **Drums**, **Bass** and **Hit**. In a second Track group add another **Bass**. Add **Verse** and **Chorus** scenes. Save.
2. Prepare a one-bar Track-compatible SoundObject in **User Libraries → SoundObjects** and a separate editable phrase in **Project SoundObjects**. Give the two entries the same name. On the first Bass Track in Score add a linked Instance and an AudioClip with an identifiable file, trim and synced excerpt.
3. Open **Clips**, **Score**, **Libraries** and **Project SoundObjects**. Try a docked view and a detached panel using the same open project. Use Shift+F10 or the platform menu key for keyboard context commands and Cmd/Ctrl+V for bin Paste.

## Acceptance

| Story | Exercise | Pass condition |
| --- | --- | --- |
| US1 · copy/link | Drop the user phrase twice. Copy the project phrase once, paste it into two bins and use **Paste Independent Copy** once. Edit the reusable source and the project motif. Edit one wrapper’s name, color and Loop setting. Save, close and reopen. Preview deletion of the project definition. | Only the two linked bins play changes to the project motif. Their local placement settings stay independent. The two user copies and the deliberate variation retain their authored contents. The definition remains a single library entry. Deletion preview identifies linked uses including the two bins. |
| US1 · clipboard order | Copy a Score Instance, then a project definition, then an incompatible Library entry. Paste after each action. Repeat in the opposite order and let an earlier asynchronous copy finish last. Try a removed definition and an unresolved portable resource. | Each ordinary Paste refers to the latest explicit source. The original Score Instance keeps its own wrapper settings. Invalid inputs give a reason and preserve the target, project revision, clipboard and history. |
| US2 · arrange | Mark a Stop on the second Bass Track. Move a Loop there across groups, then copy it to a different scene. Repeat using **Move to bin** and **Copy to bin**. Reorder via header drag and via Move up/down. Undo to the saved state and redo. | Move empties the original to Keep Playing. Copy keeps both. Undo restores the Stop, previous ordering, clean state and original clip identities. Redo restores the same accepted clips. Same-bin and same-position drops add zero history entries. |
| US2 · active playback | With drums and bass sounding, queue a replacement, then move or displace that queued clip. Move a sounding clip and Undo. In a separate pass, copy a sounding clip and reorder its scene. | Affected former addresses lose their pending/sounding state. Other Tracks remain in phase. The copy and the restored source stay idle. Reordering preserves the sounding origins. |
| US3 · Score to Clips | Use **Copy** on a linked Score Instance and a synced AudioClip in turn, then **Paste** each into a bin on the other same-named Track. Repeat with **Copy to Clips…**, choosing a scene for each item. Try a multi-item clipboard and cancel a scene picker. Save As into another directory and reopen. | Paste uses the chosen eligible bin. **Copy to Clips…** routes to the source item’s Track and preserves the clipboard. Each accepted bin contains a One-shot at zero with the same duration, intentional definition or recording, trim and stretch. Both Score originals stay in place. Multi-item Paste and a cancelled picker leave the bins unchanged. Moving, resizing, slip and fade keep their usual Score behavior. |
| US4 · Clips to Score | Set Drums to a one-bar Loop, Bass to four bars and Hit to a one-beat One-shot. With the playhead elsewhere, drop the scene at the beginning of bar five. Repeat from the keyboard by entering that beat. Try a positive overlap, a touching edge and an unsupported partial. | Preview shows four drum items, one bass item and one hit on their own Tracks. Cancel produces zero items. A single conflict blocks all six. A valid confirmation commits six in one Undo step. Playhead motion, scroll and zoom do not displace the captured beat. |
| US4 · stale preview | Drop one clip back onto its own Score Track, edit the proposed beat or span, edit the project in the other window, and try to confirm the old proposal twice. Refresh, confirm, Undo and Redo. | Only the refreshed displayed proposal can write, once. Confirmation keeps the original clip and uses the entered beat. A wrong-Track drop identifies the owning Track. |
| Shared integration | On macOS, Windows and Linux, drag a Library entry, a bin and a scene between two real windows. Also exercise **Copy** and **Paste** between detached Score and docked Clips and open **Copy to Clips…** in the Score host. Cancel with Escape, close a participating window before submission and replace a target during a drag. Inspect announced copy, link, move and replace actions and focus. Drop one audio file from File Manager and from the desktop. Open a legacy Blue Live project with no root Tracks. | Applicable pointer and keyboard commands produce the same results, including moves and copies with the platform modifiers. Each drop has one handler. Cancellation leaves no ghost marker, stray Stop, editor, launch, paste or history entry. Existing audio import, Blue Live and no-Track behavior remain available. |

## Commands after implementation

Run from the worktree root. Include the feature-specific suites listed in the tasks alongside the existing load/save, history and placement suites above.

```sh
pnpm --filter @blue/data build
pnpm --filter @blue/app test
pnpm --filter @blue/app run test:browser src/renderer/browser/clips-transfers.browser.test.tsx src/renderer/browser/clips-panel.browser.test.tsx src/renderer/browser/host-gesture-adoption.browser.test.tsx
pnpm --filter @blue/app exec tsc -p tsconfig.host-tests.json --noEmit
pnpm --filter @blue/app build:main
pnpm --filter @blue/app build:preload
pnpm --filter @blue/app build:renderer
pnpm test
pnpm lint
git diff --check
```

After building the app, run `node packages/blue-app/scripts/verify-clips-transfers.mjs` on a desktop with a JDK. On headless Linux, run it under `xvfb-run --auto-servernum --server-args="-screen 0 1920x1080x24"`. The test opens an isolated fixture and uses the OS pointer to transfer material between two Electron windows. It also exercises keyboard Copy/Paste and **Copy to Clips…** with Score docked and detached. Record the OS, commit and result for each native run.

## Initial implementation verification

These results predate the US3 workflow revision. Local checks ran on macOS 27.0.1 (26A434), arm64, on 2026-12-06 against the Spec 128 implementation based on `e420ba3ca` and its follow-up renderer fixes.

- The Csound-enabled focused Clips/history suites passed 101 app cases. The four data copy, placement, XML, and Library suites passed 47 cases. Focused Unified Library, tuning and project history checks passed 300 cases with one opt-in case skipped. Clipboard ordering passed 40 focused tests. Track-canvas and gesture-owner checks passed 39 focused tests.
- `BLUE_REQUIRE_CSOUND_AUDIO_TESTS=1 pnpm test` passed with POSIX shared memory available. The workspace included 7,349 passing app cases with 22 skipped, 3,636 passing data cases with five skipped, 107 engine-client cases, 65 CLI cases, 18 CTest cases, and 163 repository script cases with one skipped. The initial sandboxed run hit a POSIX `shm_open` permission error. The same suite passed after running with shared-memory access.
- The data build and app main, preload, and renderer builds passed. The Quarto HTML manual build passed. The renderer typecheck, workspace lint, and `git diff --check` passed.
- Library history coverage checked two independent uses, two linked uses, and a separate variation through save/reopen, exact canonical reference identity during undo and redo, and the linked use count after removing and restoring the last use. Clips history checked score-to-bin Instance and synced AudioClip transfer through Save As and reopen, retained media excerpt/stretch, and path relocation with a synthetic Windows path. Runtime cases checked affected queued and sounding origins against unchanged neighboring Tracks.
- The three browser suites passed all 89 cases in Chrome. The transfer fixture uses real secondary documents to verify copy/link handoff, keyboard bin commands, Score Track routing, and equivalent pointer and keyboard placement previews.

## Verification after the Score transfer revision

- The CI host TypeScript project passed with `pnpm --filter @blue/app exec tsc -p tsconfig.host-tests.json --noEmit`. The renderer typecheck, workspace lint and `git diff --check` also passed.
- `BLUE_REQUIRE_CSOUND_AUDIO_TESTS=1 pnpm --filter @blue/app test` passed with POSIX shared memory available. All 587 suites completed with 7,353 tests passing and 22 skipped.
- Eight focused app suites passed 133 tests with one opt-in case skipped. The revised history matrix checks both same-Track **Copy to Clips…** and clipboard Paste across Tracks for a synced AudioClip with relative and synthetic Windows paths. Undo restores the old cell. Redo keeps the accepted clip ID, local start, media identity, excerpt and stretch.
- The transfer, Clips panel and host-gesture browser suites passed all 90 cases in Chrome. This included a linked Instance and a synced AudioClip through both Score copy workflows, real secondary documents for the two Library keyboard Copy menus, validated drag descriptors, source copy/link/cancel/failure feedback, the six-item pointed-beat preview, and source-window cancellation before an unclaimed drop. A receiving preview already claimed before the source closed stayed open. Seven Chromium Library tree coexistence tests passed independently.

- The T043 convergence check passed 14 browser cases and 74 focused app cases. In a secondary document, unclaimed `move` and `copy` drag-end hints cleared the hovered bin and left the clipboard, project history and Library apply count unchanged. Confirmed Clips placements still announced their resulting copy or link.

## Native desktop acceptance

On 2026-12-06, all three PR runners passed the 24 desktop checks for branch commit `5e5cb8853`. GitHub tested its merge with `develop` at `c7463a009`.

| Desktop | Result |
| --- | --- |
| macOS 15, arm64 | [Passed native transfers](https://github.com/kunstmusik/blue/actions/runs/47687693668/job/146202984117#step:5:1) |
| Windows Server 2022, x64 | [Passed native transfers](https://github.com/kunstmusik/blue/actions/runs/47687693668/job/146202984328#step:5:1) |
| Ubuntu 22.04, x64, Xvfb | [Passed native transfers](https://github.com/kunstmusik/blue/actions/runs/47687693668/job/146202984325#step:5:1) |

With Score detached, clipboard Paste placed a linked item on the other Track named **Bass**, and **Copy to Clips…** placed it on its original **Bass** Track. The runs also exercised linked and independent Library transfers, the platform copy modifier, and WAV drops from both File Manager and a separate desktop application. Dragging a scene onto bar five and entering the same beat from the keyboard produced the same six Score items. One Undo removed all six. Replacing a target or closing the source window during a drag preserved the project edit history.

The same 24 checks passed locally on macOS 27.0.1 arm64 and Debian 12 x64 under Xvfb at `5e5cb8853`. The full workspace suite passed with stock Csound, including 7,353 app tests, 3,636 data tests and 18 native CTest cases. Workspace lint and the whitespace check passed.
