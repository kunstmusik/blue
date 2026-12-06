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
2. Prepare a one-bar Track-compatible SoundObject in **User Libraries → SoundObjects** and a separate editable phrase in **Project SoundObjects**. Give the two entries the same name. On Score add a linked Instance and an AudioClip with an identifiable file, trim and synced excerpt.
3. Open **Clips**, **Score**, **Libraries** and **Project SoundObjects**. Try a docked view and a detached panel using the same open project. Use Shift+F10 or the platform menu key for keyboard context commands and Cmd/Ctrl+V for bin Paste.

## Acceptance

| Story | Exercise | Pass condition |
| --- | --- | --- |
| US1 · copy/link | Drop the user phrase twice. Copy the project phrase once, paste it into two bins and use **Paste Independent Copy** once. Edit the reusable source and the project motif. Edit one wrapper’s name, color and Loop setting. Save, close and reopen. Preview deletion of the project definition. | Only the two linked bins play changes to the project motif. Their local placement settings stay independent. The two user copies and the deliberate variation retain their authored contents. The definition remains a single library entry. Deletion preview identifies linked uses including the two bins. |
| US1 · clipboard order | Copy a Score Instance, then a project definition, then an incompatible Library entry. Paste after each action. Repeat in the opposite order and let an earlier asynchronous copy finish last. Try a removed definition and an unresolved portable resource. | Each ordinary Paste refers to the latest explicit source. The original Score Instance keeps its own wrapper settings. Invalid inputs give a reason and preserve the target, project revision, clipboard and history. |
| US2 · arrange | Mark a Stop on the second Bass Track. Move a Loop there across groups, then copy it to a different scene. Repeat using **Move to bin** and **Copy to bin**. Reorder via header drag and via Move up/down. Undo to the saved state and redo. | Move empties the original to Keep Playing. Copy keeps both. Undo restores the Stop, previous ordering, clean state and original clip identities. Redo restores the same accepted clips. Same-bin and same-position drops add zero history entries. |
| US2 · active playback | With drums and bass sounding, queue a replacement, then move or displace that queued clip. Move a sounding clip and Undo. In a separate pass, copy a sounding clip and reorder its scene. | Affected former addresses lose their pending/sounding state. Other Tracks remain in phase. The copy and the restored source stay idle. Reordering preserves the sounding origins. |
| US3 · Score to Clips | Use the transfer affordance on one Score Instance and one synced AudioClip, then repeat via **Copy to Clips**. Try the other same-named Track and try a multi-selection. Save As into another directory and reopen. | The correct bin contains a One-shot at zero with the same duration, intentional definition or recording, trim and stretch. The Score originals stay in place. Incorrect targets are rejected. Moving/resizing and AudioClip slip/fade edits on Score still work. |
| US4 · Clips to Score | Set Drums to a one-bar Loop, Bass to four bars and Hit to a one-beat One-shot. With the playhead elsewhere, drop the scene at the beginning of bar five. Repeat from the keyboard by entering that beat. Try a positive overlap, a touching edge and an unsupported partial. | Preview shows four drum items, one bass item and one hit on their own Tracks. Cancel produces zero items. A single conflict blocks all six. A valid confirmation commits six in one Undo step. Playhead motion, scroll and zoom do not displace the captured beat. |
| US4 · stale preview | Drop one clip back onto its own Score Track, edit the proposed beat or span, edit the project in the other window, and try to confirm the old proposal twice. Refresh, confirm, Undo and Redo. | Only the refreshed displayed proposal can write, once. Confirmation keeps the original clip and uses the entered beat. A wrong-Track drop identifies the owning Track. |
| Shared integration | On macOS, Windows and Linux, use one native drag across two real windows with each source family. Cancel with Escape, close a participating window before submission and replace a target during a drag. Inspect announced copy/link/move/replace actions and focus. Drop one audio file from File Manager and from the desktop. Open a legacy Blue Live project with no root Tracks. | Native and keyboard outcomes agree, including platform copy modifiers. Each drop has one handler. Cancellation leaves no ghost marker, stray Stop, editor, launch, paste or history entry. Existing audio import, Blue Live and no-Track behavior remain available. |

## Commands after implementation

Run from the worktree root. Include the feature-specific suites listed in the tasks alongside the existing load/save, history and placement suites above.

```sh
pnpm --filter @blue/data build
pnpm --filter @blue/app test
pnpm --filter @blue/app run test:browser src/renderer/browser/clips-panel.browser.test.tsx src/renderer/browser/host-gesture-adoption.browser.test.tsx
pnpm --filter @blue/app build:main
pnpm --filter @blue/app build:preload
pnpm --filter @blue/app build:renderer
pnpm test
pnpm lint
git diff --check
```

Record OS, commit and pass/fail for the native drag checks. Browser fixtures cover event ordering and detached host documents. Each OS run verifies the actual cross-window handoff and keyboard modifier on that host.
