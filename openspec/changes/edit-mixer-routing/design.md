# Phase 61 — Subchannels and output routing

## Context

The current renderer orders returns for generation and checks enabled sends. The mixer editor must also validate all proposed dormant routes and preserve keyed chains when channel slots move. Use Phases 57 and 60 as prerequisites.

## Goals / Non-Goals

Add subchannel lifecycle and output selection with a shared validator for future send edits. Preserve `.blue` destination strings. Scope excludes editing source lists, rewriting arbitrary Csound and runtime graph replacement.

## Electron UI reference

Inspected the Electron build from `de8c8f666` against `a4abb4b42` with an isolated profile. Used a disposable copy of `rust/crates/blue-data/tests/mixer-insert-study.blue` on macOS, 2×, Blue dark theme, maximized Mixer at 1200×768 and 100% zoom. The second screenshot shows the 900×650 mixer at 120% zoom. Playback was stopped.

Use `packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx` and `mixer/ChannelStrip.tsx`. Add Subchannel has a plus and sits after Extra render time. With Bus present it adds SubChannel2 immediately to the left of fixed Master. The 88 px Bus header becomes a selected inline input on double-click. Its context menu has Remove SubChannel. The bottom arrow and destination open upward when space is short. Master has no output menu. Preserve focus and scrolling in a detached Mixer.

## Decisions

1. Base proposed graph checks on `packages/blue-data/src/mixer/live-routing-plan.ts`, `packages/blue-app/src/shared/mixer-routing-validation.ts` and `src/shared/project-editor/patch-mixer-bluelive.ts`. Model sources, returns, one sink and every output and send using stable keys. Resolve exact authored destinations and existing Master aliases at the boundary. Detect self, multihop and mixed feedback independent of list order. Include zero and bypassed sends to prevent a latent cycle.

2. Compare the proposed and previous graph by affected keys and error kind. Reject newly introduced faults and invalid proposed edges while allowing local repairs amid unrelated legacy issues. The chooser shows the reason using the same check the portable operation reruns. Reject empty or reserved names, invalid XML, duplicate labels and collisions under the actual CSD alias rules. Compare resolved identities before and after. Rust currently resolves outputs through aliases and sends by exact destination. Block an edit that would leave an alias-only output such as A_B pointing at a renamed or removed A B. Prevent silent capture of an orphan when adding or renaming a strip. Direct users to repair unresolved edges explicitly. Test JavaScript and Rust whitespace differences including U+FEFF and U+0085.

3. Insert a fresh return with new control IDs, unity level, empty chains and Master output. Rename rewrites every inbound output and send, even bypassed. Removal redirects each inbound edge to Master without combining duplicates. Reindex surviving keys in both directions and preserve their child entries. A private inverse stores the original slot, keys, channel, all owned bindings and a keyed list of changed edges. Replaying after branch or reload is invalid.

4. Before destructive edits check linked Tracks, effect drafts, open frames, score and Blue Live assignments, stored BSB subchannel choices and statically identifiable direct or expanded mixer writes. Follow the existing routing parser and typed traversals. Protect enabled and retained curves on the return, hidden pan controls and child entries even without an external assignment. A copied effect’s subchannel dropdown must reject a same-name replacement while detached. Block unsafe edits with the owner and reason. Never run external scripts or rewrite arbitrary code to validate a route. If an opaque writer cannot be classified safely, report the unresolved reference before allowing a destructive change. Electron can retain the running graph on a broken direct writer. The GPUI snapshot player lacks that fallback.

5. Support F2, Enter, Escape, IME, keyboard removal and focus recovery from `packages/blue-app/scripts/verify-mixer-routing-keyboard.mjs`. Revalidate revision, frame and target after every prompt. Retire removed frames only after successful publication. A reused label cannot attract an old editor.

## Risks / Trade-offs

Keep existing projection and load behavior usable for repairs. Exercise hidden feedback and acyclic reverse order separately. A legal route must also produce the intended generated order, gates and audible result after undo and reload.

## Constitution and license review

Checked the ownership, parity, lifecycle and provenance rules before research and after design. Original GPL-3.0-or-later work in the existing Rust and GPUI scopes. Use the in-tree MIT TypeScript data package and GPL-3.0-or-later Electron renderer as behavioral references. Preserve existing licensing and notices. No new dependency, copied asset, XML migration or distribution change is planned.
