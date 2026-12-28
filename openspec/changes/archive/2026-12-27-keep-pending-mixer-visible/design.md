## Context

The superseding Cut test in `apps/blue-gpui/src/workbench/mixer_test/live_delay/occupied/superseded.rs` loses the target chain after an unavailable paste. Explicitly showing Mixer again unblocks the next command.

## Goals and limits

Keep pending status readable without activating another panel. Preserve user access to the full log. Do not suppress unrelated errors, alter live adoption, dismiss drafts or create history.

## Decisions

Distinguish status at its owner without parsing formatted text. Tie the current notice to the playback session. Replacing the notice, resolving the pending update or ending the session must not leave an obsolete warning. Preserve the existing failure path. Revert the presentation and routing of notifications together if these distinctions cannot be maintained.

## Electron UI reference

At 21a91d830, `packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx` lines 194–196 and 479–486 display the Mixer runtime outcome as a warning Callout between the toolbar and channels. Compare the isolated Electron warning capture from Phase 305f6 at 1440 × 900 and 100% zoom and 900 × 650 and 120% zoom with the same native surface. Keep standard labels, control metrics, focus and horizontal scroll. Record synthetic status setup separately from real delivery.

## Verification and risks

Exercise the Cut row menu without explicitly reselecting Mixer. Check partial and terminal outcomes, retirement, focus, ordinary Output failures and the silent playback cases. Verify no stale run can republish status. Record untested environments separately.

## Constitution and license review

Original Rust in the existing GPL-3.0-or-later scope. No asset, packaging, dependency, platform service, permission, Node or attribution changes.
