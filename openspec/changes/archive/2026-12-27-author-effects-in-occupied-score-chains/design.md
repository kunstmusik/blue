## Context

At 9e76715e5 compare Electron `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx` lines 833–859, 1645–1694 and 2178–2185 with `packages/blue-app/src/shared/project-editor/patch-mixer-bluelive.ts` lines 812–822 and 905–914. New appends. A drop directly on a row inserts after it. Duplicate follows its source. Use the menu actions in `EffectsChainContextMenu.tsx` lines 186–210. Duplicate works on either kind, Cut on effects only. The strip's Cmd/Ctrl+D handler covers Sends only. Effect keyboard shortcuts are GPUI extensions. Electron's distinct before-row markers, including before the first entry, require separate comparison. The history test at `packages/blue-app/src/main/live-mixer-history.integration.test.ts` lines 341–420 covers independent siblings and separate Cut and Paste actions through patches.

## Decisions

1. Reopen the occupied Score study from `apps/blue-gpui/src/workbench/mixer_test/live_delay/occupied.rs` with a saved asymmetric trim, manual Send and downstream Master cross-feedback delay. Exercise both taps with the existing draft, menu, library and history controls. Keep preparation of the project and disposable SQLite library distinct from simulated user input.
2. Cancel an edited New draft before any delivery. Confirm New with the trim selected, expect append past the Send, then Undo. Drop a library delay on the trim while another row is selected. Duplicate the dropped delay and Cut the duplicate. Verify the project buffer, selection on creation, precise sibling order, stable authored keys, dirty state, savepoint, Undo, Redo and canonical generation after reopening. Close the view before deleting the temporary profile.
3. Keep the draft in the definition editor, the clipboard and row target in the Mixer and the commit in ProjectHistory. Player owns a single Score run. Use the existing paced silent capture, independent stereo feedback histories, block-aligned adoption frames and the 10 ms wet transition to check the entire signal through the downstream tail. Restore a removed effect with fresh memory while preserving unaffected histories. Compare controlled wrong references to establish sensitivity.
4. The portable edit, playback admission and failure behavior remain unchanged. Keep stale destinations, rejected Cut and queue refusals covered by existing tests. Do not infer rapid reversal during retirement, hardware behavior or additional capabilities from settled transitions.

## Audio controls

Compare both captured lanes against a deliberately late processor that skips its first 64 samples. The missing input must be distinguishable in the first echo block. Separately render the reopened project from frame zero with fresh delay memory and compare both PCM16 lanes to the final saved arrangement through release. Keep these captures opt-in.

## UI scope

No visible change. Compare the existing controls with Electron `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx`.

Test existing controls without changing their appearance, geometry, interaction or layout. No visible port or new visual claim.

## Constitution and license review

Original GPL-3.0-or-later desktop tests and documentation. Reuse Blue's own study and existing licensed test helpers within their scope. Electron supplies behavioral references. Preserve existing notices and dependency inventories. No new runtime, build or packaging dependencies, assets, Node requirements, helper duties, native services or grants. Keep canonical XML, typed project history and opt-in private engine ownership. No script execution or device output.
