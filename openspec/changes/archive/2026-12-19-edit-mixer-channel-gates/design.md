# Phase 57 — Channel identity and linked gates

## Context

The current projection distinguishes lists by start position and exposes inserts by key. The chain index in `project/editing/identity.rs` still uses positional channel slots. The Score header already resolves linked Audio flags through `project/score/layers.rs`. Extend those owners before changing topology.

## Goals / Non-Goals

Complete the existing strip groups and make gates and tail time editable. Exercise projects already authored in Event and Audio modes. A new Score mode chooser and live gate transport are outside this change.

## Electron UI reference

The live reference was Electron at `75bf3afbd` with the same app and data sources as `a4abb4b42`. Used a disposable copy of `rust/crates/blue-data/tests/mixer-insert-study.blue` on macOS, 2×, Blue dark theme, maximized Mixer at 1200×768 and 100% zoom. The second screenshot shows the 900×650 mixer at 120% zoom. Playback was stopped.

In `packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx` and `mixer/ChannelStrip.tsx`, the 38 px navy toolbar starts with Enabled and Extra render time. Group headers precede 88 px strips. Nonempty Track lists, Orchestra and Subchannels scroll together, with Master pinned right. M and S sit between the name and Pre list. Master has M alone. Leave the plus and settings actions to their owning phases.

Follow `renderer/browser/mixer-mute-solo.browser.test.tsx` and `specs/111-mixer-mute-solo/contracts/mixer-mute-solo.md` for pressed, unavailable and excluded states. Keep unnamed Track N captions italic and restart N for each list.

## Decisions

1. Add opaque channel keys beside the existing entry keys. Resolve each in the owning document and revision and keep a reverse slot lookup. Preserve keys and child order across history and later topology edits. Allocation never rewinds. Neither visible position nor a compiled gate locator identifies a durable edit. Preserve the existing playback locator wire shape.

2. Extend the existing named mixer commands and private inverses. Use a uniquely resolved list association for group rename. Double-click opens the linked rename dialog. Commit both list and score names together and restore both originals separately. Reject ambiguous or missing links. Reject blank names and the trimmed literal `null`, which both mixer readers treat as an empty caption. Extra render time is a finite nonnegative number of score beats. Use the existing score-time conversion, including tempo changes where applicable. At constant 120 BPM, 0.75 beats adds 0.375 seconds when enabled. See `packages/blue-data/src/score/runtime-score.ts`.

3. Reuse the channel lookup and gate decisions in `csd/orchestra/processing.rs` and `csd/playback/gates.rs`. Reconcile reverse traversal with `packages/blue-data/src/mixer/mute-solo-policy.ts`. An incoming send to a soloed, muted return is included even though the muted return blocks every route to the speakers. The Rust reverse walk currently stops at that return. Project output exclusion, included sends and reachability to Master separately from authored flags. A bypassed mixer leaves Event behavior active and strip gates unavailable. Reject Master solo as a whole and preserve legacy stored flags.

4. Use the active Mixer presentation and document stamp to finish drafts before a command. Cancel on Escape, suppress confirmation during composition and invalidate stale replies on reparent, reload or close. Each accepted edit uses a semantic history label, refreshes both views and invalidates prepared playback.

5. The shared `read_channel` currently rejects an empty name in any role. Pass the channel list role to validation. Preserve an explicitly empty name for a grouped Track source, and validate the association against the loaded Track data before publishing. Keep missing names and other roles under their current checks. Generate the numbered label only for display. Use `packages/blue-data/src/mixer/channel.ts`, Electron’s `renderer/tests/mixer-panel.test.tsx` and Java Blue `blue-core/src/main/java/blue/mixer/Channel.java` loadFromXML and saveAsXML at `3ca3f4057` as evidence. No new field, resource loader dependency or migration.

## Risks / Trade-offs

A derived indicator can disagree with actual gates. Check dry and wet paths independently, including a muted solo, multiple solos and Master mute. Compare XML, gate bindings, CSD and a rendered fixture through save, undo and redo.

## Constitution and license review

Checked the ownership, parity, lifecycle and provenance rules before research and after design. Original GPL-3.0-or-later work in the existing Rust and GPUI scopes. Use the in-tree MIT TypeScript data package and GPL-3.0-or-later Electron renderer as behavioral references. Preserve existing licensing and notices. No new dependency, copied asset, XML migration or distribution change is planned.
